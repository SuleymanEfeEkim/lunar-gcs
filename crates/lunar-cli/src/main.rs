//! Terminal test tool for `lunar-core` (no UI).
//!
//! ```text
//! lunar-cli udp:0.0.0.0:14550                 # listen like a GCS (SITL --serial2=udpclient:127.0.0.1:14550)
//! lunar-cli tcp:127.0.0.1:5762 --key team     # enforce MAVLink 2 signing with stored key "team"
//! lunar-cli ports                             # serial ports, autopilots first
//! lunar-cli key new team                      # random key in ~/.lunaruav/keys/team.key
//! lunar-cli key install serial:auto team      # load the key into the flight controller (USB)
//! lunar-cli key remove serial:auto team       # disable signing on the vehicle
//! lunar-cli udp:0.0.0.0:14550 arm             # arm vehicle
//! lunar-cli udp:0.0.0.0:14550 mode GUIDED     # change mode
//! lunar-cli udp:0.0.0.0:14550 takeoff 10      # takeoff 10 m
//! lunar-cli udp:0.0.0.0:14550 rtl             # return to launch
//! ```

use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use lunar_core::command::CommandError;
use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions, VehicleIdentity};
use lunar_core::link::{
    LinkConfig, LinkOptions, LinkStats, MavMessage, MavlinkVersion, Signature, usb_ids,
};
use lunar_core::security::{self, KeyStore, RejectReason, Signer, SigningKey};

/// Console print rate for high-rate messages (ATTITUDE comes at 20 Hz).
const PRINT_EVERY: Duration = Duration::from_millis(500);
const STATS_EVERY: Duration = Duration::from_secs(5);
const VEHICLE_WAIT: Duration = Duration::from_secs(8);

#[derive(Parser)]
#[command(name = "lunar-cli", version, about = "LunarUAV core test tool")]
struct Cli {
    /// Link: udp:IP:PORT | udpout:HOST:PORT | tcp:HOST:PORT | serial:PORT[:BAUD] | serial:auto[:BAUD]
    #[arg(global = true)]
    link: Option<String>,
    #[command(flatten)]
    key: KeyArgs,
    /// Allow arming even if security arm-gate blockers exist (dev/SITL override).
    #[arg(long, global = true)]
    allow_blocked_arm: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(clap::Args, Clone, Default)]
struct KeyArgs {
    /// Enforce MAVLink 2 signing with this stored key (~/.lunaruav/keys/NAME.key).
    #[arg(long, global = true, conflicts_with = "passphrase")]
    key: Option<String>,
    /// Enforce MAVLink 2 signing with SHA-256(passphrase), compatible with Mission Planner / QGC.
    #[arg(long, global = true)]
    passphrase: Option<String>,
}

#[derive(Subcommand)]
enum Command {
    /// List serial ports (flight controllers first).
    Ports,
    /// Manage MAVLink 2 signing keys.
    #[command(subcommand)]
    Key(KeyCommand),
    /// Arm vehicle motors.
    Arm {
        /// Force arming (disables autopilot pre-arm checks).
        #[arg(long)]
        force: bool,
    },
    /// Disarm vehicle motors.
    Disarm {
        /// Force disarming.
        #[arg(long)]
        force: bool,
    },
    /// Set flight mode by name (e.g. GUIDED, RTL, LOITER) or custom_mode number.
    Mode { mode: String },
    /// Takeoff to target altitude in meters (1..=120 m). Requires vehicle armed and in GUIDED mode.
    Takeoff { alt: f32 },
    /// Switch to LAND mode.
    Land,
    /// Switch to RTL mode.
    Rtl,
    /// Manage vehicle parameters.
    #[command(subcommand)]
    Params(ParamsCommand),
    /// Manage vehicle missions (download/upload QGC .plan, clear).
    #[command(subcommand)]
    Mission(MissionCommand),
}

#[derive(Subcommand)]
enum MissionCommand {
    /// Download mission from vehicle to a .plan file.
    Download {
        /// Target file path (e.g. mission.plan).
        file: std::path::PathBuf,
    },
    /// Upload mission from a .plan file to the vehicle.
    Upload {
        /// Source file path (e.g. mission.plan).
        file: std::path::PathBuf,
    },
    /// Clear all missions, fences, and rallies on the vehicle.
    Clear,
}

#[derive(Subcommand)]
enum ParamsCommand {
    /// Pull all parameters from vehicle and save to cache.
    Pull,
    /// Get a parameter value by name.
    Get { name: String },
    /// Set a parameter value.
    Set {
        name: String,
        value: f64,
        /// Explicit confirmation for protected parameters (e.g. FS_*, ARMING_*).
        #[arg(long)]
        confirm_critical: bool,
    },
    /// Save current parameters to a .param file.
    Save { file: std::path::PathBuf },
    /// Compare current parameters against a .param file.
    Diff { file: std::path::PathBuf },
}

#[derive(Subcommand)]
enum KeyCommand {
    /// Create a key: random, or derived from --passphrase.
    New {
        name: String,
        #[arg(long)]
        passphrase: Option<String>,
        /// Overwrite an existing key file.
        #[arg(long)]
        force: bool,
    },
    /// List stored keys with their fingerprints.
    List,
    /// Load a key into the vehicle (SETUP_SIGNING) and verify it signs back.
    Install {
        link: String,
        name: String,
        /// Allow sending the key over a non-USB link (it travels in clear text!).
        #[arg(long)]
        insecure_link: bool,
    },
    /// Disable signing on the vehicle (sends an all-zero key, signed with the current key).
    Remove {
        link: String,
        /// Key the vehicle currently uses.
        #[arg(required_unless_present = "from_zero_key")]
        name: Option<String>,
        #[arg(long)]
        insecure_link: bool,
        /// Recover a vehicle stuck on an all-zero key (bad "disable" from another GCS).
        #[arg(long, conflicts_with = "name")]
        from_zero_key: bool,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_target(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();
    match cli.command {
        Some(Command::Ports) => {
            list_ports();
            Ok(())
        }
        Some(Command::Key(cmd)) => key_command(cmd).await,
        Some(
            cmd @ (Command::Arm { .. }
            | Command::Disarm { .. }
            | Command::Mode { .. }
            | Command::Takeoff { .. }
            | Command::Land
            | Command::Rtl),
        ) => {
            let Some(link) = cli.link else {
                bail!("missing link address (e.g. `lunar-cli udp:0.0.0.0:14550 arm`)");
            };
            execute_vehicle_command(&link, &cli.key, cli.allow_blocked_arm, cmd).await
        }
        Some(Command::Params(cmd)) => {
            let Some(link) = cli.link else {
                bail!("missing link address (e.g. `lunar-cli udp:0.0.0.0:14550 params pull`)");
            };
            execute_param_command(&link, &cli.key, cmd).await
        }
        Some(Command::Mission(cmd)) => {
            let Some(link) = cli.link else {
                bail!(
                    "missing link address (e.g. `lunar-cli udp:0.0.0.0:14550 mission download mission.plan`)"
                );
            };
            execute_mission_command(&link, &cli.key, cmd).await
        }
        None => {
            let Some(link) = cli.link else {
                bail!("missing link address (see --help)");
            };
            let config = parse_link(&link)?;
            let signer = load_signer(&cli.key)?;
            monitor(config, signer).await
        }
    }
}

async fn execute_vehicle_command(
    link_str: &str,
    key_args: &KeyArgs,
    allow_blocked_arm: bool,
    cmd: Command,
) -> anyhow::Result<()> {
    let config = parse_link(link_str)?;
    let signer = load_signer(key_args)?;
    let mut conn = Connection::open_with(
        config.clone(),
        LinkOptions {
            signer,
            ..Default::default()
        },
        ConnectionOptions {
            allow_blocked_arm,
            ..ConnectionOptions::default()
        },
    )
    .await
    .with_context(|| format!("cannot open link {config}"))?;

    println!("[link] connected to {config}, waiting for vehicle HEARTBEAT...");
    let (vehicle, _sig) = wait_vehicle(&mut conn).await?;
    println!(
        "[vehicle] sysid={} compid={} locked ({:?})",
        vehicle.system_id, vehicle.component_id, vehicle.mav_type
    );

    let client = conn.commands();

    let result = match cmd {
        Command::Arm { force } => {
            println!("[cmd] sending ARM (force={force})...");
            client.arm(force).await
        }
        Command::Disarm { force } => {
            println!("[cmd] sending DISARM (force={force})...");
            client.disarm(force).await
        }
        Command::Mode { mode } => {
            let mode_num = lunar_core::vehicle::copter_mode_from_name(&mode).ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown mode '{mode}'. Use a name (e.g. GUIDED, RTL, LOITER) or a number"
                )
            })?;
            let mode_name = lunar_core::vehicle::copter_mode_name(mode_num).unwrap_or("CUSTOM");
            println!("[cmd] sending SET_MODE to {mode_name} ({mode_num})...");
            client.set_mode(mode_num).await
        }
        Command::Takeoff { alt } => {
            println!("[cmd] sending TAKEOFF to {alt} m...");
            client.takeoff(alt).await
        }
        Command::Land => {
            println!("[cmd] sending LAND...");
            client.land().await
        }
        Command::Rtl => {
            println!("[cmd] sending RTL...");
            client.rtl().await
        }
        _ => unreachable!(),
    };

    match result {
        Ok(mav_result) => {
            println!("OK: command accepted ({mav_result:?})");
            Ok(())
        }
        Err(CommandError::Rejected { result, reasons }) => {
            eprintln!("REJECTED: vehicle returned {result:?}");
            if reasons.is_empty() {
                eprintln!("rejection reasons: (no STATUSTEXT received from vehicle)");
            } else {
                eprintln!("rejection reasons:");
                for r in reasons {
                    eprintln!("  - {r}");
                }
            }
            bail!("command rejected by vehicle: {result:?}");
        }
        Err(CommandError::Blocked(blockers)) => {
            eprintln!("BLOCKED: arm prevented by safety gates:");
            for b in blockers {
                eprintln!("  - {b:?}");
            }
            eprintln!("Pass --allow-blocked-arm to override (dev/SITL only).");
            bail!("arm blocked by safety gates");
        }
        Err(CommandError::Timeout) => {
            eprintln!("FAILED: command timed out (no ACK received from vehicle)");
            bail!("command timed out");
        }
        Err(CommandError::NoVehicle) => {
            eprintln!("FAILED: no vehicle connected");
            bail!("no vehicle connected");
        }
        Err(CommandError::InvalidInput(msg)) => {
            eprintln!("INVALID INPUT: {msg}");
            bail!("invalid input: {msg}");
        }
        Err(CommandError::PreconditionFailed(msg)) => {
            eprintln!("PRECONDITION FAILED: {msg}");
            bail!("precondition failed: {msg}");
        }
        Err(CommandError::Link(err)) => {
            eprintln!("LINK ERROR: {err}");
            bail!("link error: {err}");
        }
    }
}

async fn execute_param_command(
    link_str: &str,
    key_args: &KeyArgs,
    cmd: ParamsCommand,
) -> anyhow::Result<()> {
    let config = parse_link(link_str)?;
    let signer = load_signer(key_args)?;
    let mut conn = Connection::open_with(
        config.clone(),
        LinkOptions {
            signer,
            ..Default::default()
        },
        ConnectionOptions::default(),
    )
    .await
    .with_context(|| format!("cannot open link {config}"))?;

    println!("[link] connected to {config}, waiting for vehicle HEARTBEAT...");
    let (vehicle, _sig) = wait_vehicle(&mut conn).await?;
    println!(
        "[vehicle] sysid={} compid={} locked ({:?})",
        vehicle.system_id, vehicle.component_id, vehicle.mav_type
    );

    let params = conn.params();

    // Event pump background task to process incoming PARAM_VALUE frames
    let mut event_conn = conn;
    let pump = tokio::spawn(async move {
        while let Some(ev) = event_conn.next_event().await {
            if let ConnectionEvent::Param(lunar_core::params::ParamEvent::Progress {
                received,
                total,
            }) = ev
                && total > 0
                && (received % 50 == 0 || received == total)
            {
                println!("[params] progress: {received}/{total}");
            }
        }
    });

    match cmd {
        ParamsCommand::Pull => {
            println!("[params] requesting full parameter list...");
            params.pull_all().await?;
            let status = params.status();
            match status {
                lunar_core::params::ParamPullStatus::Complete { total } => {
                    println!(
                        "OK: Successfully pulled {total} parameters. Cache updated at ~/.lunaruav/cache/{}.param",
                        vehicle.system_id
                    );
                }
                lunar_core::params::ParamPullStatus::Incomplete {
                    received,
                    total,
                    missing,
                } => {
                    eprintln!(
                        "WARNING: Pull incomplete ({received}/{total}). Missing {} indices: {missing:?}",
                        missing.len()
                    );
                }
                _ => {}
            }
        }
        ParamsCommand::Get { name } => {
            println!("[params] pulling parameters to read '{name}'...");
            let _ = params.pull_all().await;
            if let Some(param) = params.get(&name).await {
                println!("{} = {}", param.name, param.value);
                if let Some(meta) = lunar_core::params::metadata(&param.name) {
                    if let Some(h) = &meta.human_name {
                        println!("  Display Name: {h}");
                    }
                    if let Some(u) = &meta.units {
                        println!("  Units: {u}");
                    }
                    if let Some((low, high)) = meta.range {
                        println!("  Range: {low} .. {high}");
                    }
                    if let Some(doc) = &meta.documentation {
                        println!("  Description: {doc}");
                    }
                }
            } else {
                bail!("parameter '{name}' not found");
            }
        }
        ParamsCommand::Set {
            name,
            value,
            confirm_critical,
        } => {
            println!("[params] pulling parameter list for validation...");
            let _ = params.pull_all().await;
            println!("[params] setting '{name}' to {value}...");
            let result = params.set(&name, value, confirm_critical).await;
            match result {
                Ok(pv) => {
                    println!("OK: {} set to {}", pv.name, pv.value);
                }
                Err(err) => {
                    eprintln!("FAILED: {err}");
                    bail!("could not set parameter: {err}");
                }
            }
        }
        ParamsCommand::Save { file } => {
            println!("[params] pulling parameters from vehicle...");
            params.pull_all().await?;
            let floats = params.get_all_floats().await;
            let formatted = lunar_core::params::format_param_file(&floats);
            std::fs::write(&file, formatted)
                .with_context(|| format!("cannot write parameter file to {}", file.display()))?;
            println!(
                "OK: Saved {} parameters to {}",
                floats.len(),
                file.display()
            );
        }
        ParamsCommand::Diff { file } => {
            println!("[params] pulling parameters from vehicle...");
            params.pull_all().await?;
            let current = params.get_all_floats().await;
            let content = std::fs::read_to_string(&file)
                .with_context(|| format!("cannot read file {}", file.display()))?;
            let file_params = lunar_core::params::parse_param_file(&content)?;
            let diffs = lunar_core::params::diff_params(&current, &file_params);
            if diffs.is_empty() {
                println!("Parameters match perfectly (0 differences).");
            } else {
                println!(
                    "{:<20} {:<15} {:<15} {:<10}",
                    "NAME", "CURRENT", "FILE", "PROTECTED"
                );
                println!("{}", "-".repeat(65));
                for d in &diffs {
                    let curr_str = d
                        .current_value
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "(none)".into());
                    println!(
                        "{:<20} {:<15} {:<15} {:<10}",
                        d.name,
                        curr_str,
                        d.file_value,
                        if d.is_protected { "YES" } else { "NO" }
                    );
                }
                println!("\nTotal differences: {}", diffs.len());
            }
        }
    }

    pump.abort();
    Ok(())
}

async fn execute_mission_command(
    link_str: &str,
    key_args: &KeyArgs,
    cmd: MissionCommand,
) -> anyhow::Result<()> {
    let config = parse_link(link_str)?;
    let signer = load_signer(key_args)?;
    let mut conn = Connection::open_with(
        config.clone(),
        LinkOptions {
            signer,
            ..Default::default()
        },
        ConnectionOptions::default(),
    )
    .await
    .with_context(|| format!("cannot open link {config}"))?;

    println!("[link] connected to {config}, waiting for vehicle HEARTBEAT...");
    let (vehicle, _sig) = wait_vehicle(&mut conn).await?;
    println!(
        "[vehicle] sysid={} compid={} locked ({:?})",
        vehicle.system_id, vehicle.component_id, vehicle.mav_type
    );

    let missions = conn.missions();

    let mut event_conn = conn;
    let pump = tokio::spawn(async move {
        while let Some(ev) = event_conn.next_event().await {
            if let ConnectionEvent::Mission(lunar_core::mission::MissionEvent::Progress(p)) = ev {
                let action = if p.is_upload { "upload" } else { "download" };
                let type_name = match p.mission_type {
                    0 => "mission",
                    1 => "fence",
                    2 => "rally",
                    _ => "unknown",
                };
                println!("[{type_name} {action}] progress: {}/{}", p.done, p.total);
            }
        }
    });

    match cmd {
        MissionCommand::Download { file } => {
            println!("[mission] downloading mission, geofence, and rally points...");
            let mission_items = missions
                .download(lunar_core::mission::MissionType::Mission)
                .await?;
            let fence_items = missions
                .download(lunar_core::mission::MissionType::Fence)
                .await?;
            let rally_items = missions
                .download(lunar_core::mission::MissionType::Rally)
                .await?;

            let home_pos = if !mission_items.is_empty() && mission_items[0].seq == 0 {
                Some([
                    mission_items[0].lat(),
                    mission_items[0].lon(),
                    mission_items[0].alt() as f64,
                ])
            } else {
                None
            };

            let plan = lunar_core::mission::PlanFile::from_mission_items(
                home_pos,
                &mission_items,
                &fence_items,
                &rally_items,
            )?;
            let json = plan.to_json()?;
            std::fs::write(&file, json)
                .with_context(|| format!("cannot write to {}", file.display()))?;
            println!(
                "OK: Downloaded {} mission items, {} fence items, {} rally points to {}",
                mission_items.len(),
                fence_items.len(),
                rally_items.len(),
                file.display()
            );
        }
        MissionCommand::Upload { file } => {
            println!("[mission] reading .plan from {}...", file.display());
            let content = std::fs::read_to_string(&file)
                .with_context(|| format!("cannot read {}", file.display()))?;
            let plan = lunar_core::mission::PlanFile::from_json(&content)?;
            let (m_items, f_items, r_items) = plan.to_mission_items()?;

            let home = plan
                .mission
                .planned_home_position
                .map(|[lat, lon, alt]| (lat, lon, alt as f32));

            println!("[mission] uploading {} mission items...", m_items.len());
            missions
                .upload(
                    lunar_core::mission::MissionType::Mission,
                    m_items,
                    home,
                    false,
                )
                .await?;

            if !f_items.is_empty() {
                println!("[mission] uploading {} fence items...", f_items.len());
                missions
                    .upload(
                        lunar_core::mission::MissionType::Fence,
                        f_items,
                        None,
                        false,
                    )
                    .await?;
            }

            if !r_items.is_empty() {
                println!("[mission] uploading {} rally items...", r_items.len());
                missions
                    .upload(
                        lunar_core::mission::MissionType::Rally,
                        r_items,
                        None,
                        false,
                    )
                    .await?;
            }

            println!("OK: Successfully uploaded plan to vehicle.");
        }
        MissionCommand::Clear => {
            println!("[mission] clearing all missions, fences, and rallies...");
            missions
                .clear(lunar_core::mission::MissionType::Mission)
                .await?;
            missions
                .clear(lunar_core::mission::MissionType::Fence)
                .await?;
            missions
                .clear(lunar_core::mission::MissionType::Rally)
                .await?;
            println!("OK: Cleared all missions, fences, and rally points on vehicle.");
        }
    }

    pump.abort();
    Ok(())
}

fn parse_link(s: &str) -> anyhow::Result<LinkConfig> {
    if let Some(rest) = s.strip_prefix("serial:auto") {
        let baud = rest
            .strip_prefix(':')
            .map(str::parse)
            .transpose()
            .context("invalid baud")?
            .unwrap_or(usb_ids::USB_DEFAULT_BAUD);
        let port = usb_ids::find_autopilot_port()
            .context("no flight controller found on USB (run `lunar-cli ports`)")?;
        println!(
            "[serial] auto-detected {} ({})",
            port.name,
            port.autopilot.unwrap_or("?")
        );
        return Ok(LinkConfig::Serial {
            port: port.name,
            baud,
        });
    }
    Ok(s.parse()?)
}

fn load_signer(args: &KeyArgs) -> anyhow::Result<Option<Signer>> {
    let key = match (&args.key, &args.passphrase) {
        (Some(name), _) => KeyStore::default_location()
            .load(name)
            .with_context(|| format!("cannot load key '{name}'"))?,
        (None, Some(p)) => SigningKey::from_passphrase(p)?,
        (None, None) => return Ok(None),
    };
    Ok(Some(Signer::new(&key, 0)))
}

async fn monitor(config: LinkConfig, signer: Option<Signer>) -> anyhow::Result<()> {
    let signing = signer.as_ref().map_or_else(
        || "OFF".to_owned(),
        |s| format!("ON (key {})", s.fingerprint()),
    );
    let mut conn = Connection::open_with(
        config.clone(),
        LinkOptions {
            signer,
            ..Default::default()
        },
        ConnectionOptions::default(),
    )
    .await
    .with_context(|| format!("cannot open {config}"))?;
    println!(
        "[link] {config} open, signing {signing} — waiting for vehicle HEARTBEAT (Ctrl+C to quit)"
    );

    let mut printer = Printer::default();
    loop {
        tokio::select! {
            ev = conn.next_event() => match ev {
                Some(ConnectionEvent::LinkClosed) | None => {
                    println!("[link] closed");
                    break;
                }
                Some(ev) => printer.handle(ev),
            },
            _ = tokio::time::sleep(Duration::from_millis(250)) => {}
            _ = tokio::signal::ctrl_c() => break,
        }
        printer.maybe_stats(conn.stats());
    }
    Ok(())
}

async fn key_command(cmd: KeyCommand) -> anyhow::Result<()> {
    let store = KeyStore::default_location();
    match cmd {
        KeyCommand::New {
            name,
            passphrase,
            force,
        } => {
            let key = match passphrase {
                Some(p) => SigningKey::from_passphrase(&p)?,
                None => SigningKey::generate()?,
            };
            let path = store.save(&name, &key, force)?;
            println!(
                "key '{name}' saved to {} (fingerprint {})",
                path.display(),
                key.fingerprint()
            );
            println!("keep this file private; anyone with it can command the vehicle");
            Ok(())
        }
        KeyCommand::List => {
            let names = store.list()?;
            if names.is_empty() {
                println!("no keys in {}", store.dir().display());
            }
            for name in names {
                match store.load(&name) {
                    Ok(k) => println!("{name:<24} {}", k.fingerprint()),
                    Err(e) => println!("{name:<24} unreadable: {e}"),
                }
            }
            Ok(())
        }
        KeyCommand::Install {
            link,
            name,
            insecure_link,
        } => {
            let key = store
                .load(&name)
                .with_context(|| format!("cannot load key '{name}'"))?;
            let config = parse_link(&link)?;
            guard_insecure(&config, insecure_link)?;
            install_key(config, &key).await
        }
        KeyCommand::Remove {
            link,
            name,
            insecure_link,
            from_zero_key,
        } => {
            let signer = match (name, from_zero_key) {
                (_, true) => Signer::zero_key_recovery(0),
                (Some(name), false) => {
                    let key = store
                        .load(&name)
                        .with_context(|| format!("cannot load key '{name}'"))?;
                    Signer::new(&key, 0)
                }
                (None, false) => bail!("key name required"),
            };
            let config = parse_link(&link)?;
            guard_insecure(&config, insecure_link)?;
            remove_key(config, signer).await
        }
    }
}

/// The key travels in clear text inside SETUP_SIGNING: only over a wire unless explicitly allowed.
fn guard_insecure(config: &LinkConfig, allowed: bool) -> anyhow::Result<()> {
    if matches!(config, LinkConfig::Serial { .. }) || allowed {
        if !matches!(config, LinkConfig::Serial { .. }) {
            println!(
                "WARNING: sending the signing key over {config} in clear text (--insecure-link)"
            );
        }
        return Ok(());
    }
    bail!(
        "refusing to send the signing key over {config}: it travels unencrypted. \
         Use the USB cable (serial:auto), or pass --insecure-link for SITL/bench tests"
    )
}

/// Wait for the vehicle's HEARTBEAT; returns its identity and the signature state of that heartbeat.
async fn wait_vehicle(conn: &mut Connection) -> anyhow::Result<(VehicleIdentity, Signature)> {
    let deadline = tokio::time::Instant::now() + VEHICLE_WAIT;
    let mut identity = None;
    loop {
        let ev = tokio::time::timeout_at(deadline, conn.next_event())
            .await
            .map_err(|_| anyhow::anyhow!("no vehicle HEARTBEAT within {VEHICLE_WAIT:?}"))?;
        match ev {
            Some(ConnectionEvent::VehicleConnected(v)) => identity = Some(v),
            Some(ConnectionEvent::Message(f)) if matches!(f.message, MavMessage::HEARTBEAT(_)) => {
                if let Some(v) = identity
                    .clone()
                    .filter(|v| u32::from(v.system_id) == f.header.system_id)
                {
                    return Ok((v, f.signature));
                }
            }
            Some(ConnectionEvent::SecurityAlert(a)) => {
                println!(
                    "[security] rejected {:?} from sysid {} ({} packet(s))",
                    a.reason, a.system_id, a.count
                );
            }
            Some(ConnectionEvent::LinkClosed) | None => bail!("link closed"),
            _ => {}
        }
    }
}

async fn send_setup_signing(
    conn: &Connection,
    v: &VehicleIdentity,
    key: Option<&SigningKey>,
) -> anyhow::Result<()> {
    for _ in 0..3 {
        conn.sender()
            .send(&security::setup_signing_message(
                v.system_id,
                v.component_id,
                key,
            ))
            .await?;
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Ok(())
}

async fn install_key(config: LinkConfig, key: &SigningKey) -> anyhow::Result<()> {
    {
        let mut conn = Connection::open(config.clone(), ConnectionOptions::default()).await?;
        let (v, sig) = wait_vehicle(&mut conn).await?;
        println!(
            "[key] vehicle sysid {} found (heartbeat signature: {sig:?}), sending key {}",
            v.system_id,
            key.fingerprint()
        );
        send_setup_signing(&conn, &v, Some(key)).await?;
    }

    let signer = Signer::new(key, 0);
    let mut conn = Connection::open_with(
        config.clone(),
        LinkOptions {
            signer: Some(signer),
            ..Default::default()
        },
        ConnectionOptions::default(),
    )
    .await?;
    let (v, sig) = wait_vehicle(&mut conn)
        .await
        .context("vehicle did not answer with signed packets — key not accepted (ArduPilot refuses SETUP_SIGNING while armed)")?;
    if sig != Signature::Verified {
        bail!("vehicle heartbeat not verified ({sig:?})");
    }
    println!(
        "[key] OK: vehicle sysid {} signs with key {} — unsigned traffic is now rejected on its telemetry ports",
        v.system_id,
        key.fingerprint()
    );
    Ok(())
}

async fn remove_key(config: LinkConfig, signer: Signer) -> anyhow::Result<()> {
    {
        let mut conn = Connection::open_with(
            config.clone(),
            LinkOptions {
                signer: Some(signer),
                ..Default::default()
            },
            ConnectionOptions::default(),
        )
        .await?;
        let (v, _) = wait_vehicle(&mut conn)
            .await
            .context("vehicle not reachable with this key")?;
        println!("[key] disabling signing on vehicle sysid {}", v.system_id);
        send_setup_signing(&conn, &v, None).await?;
    }
    let mut conn = Connection::open(config, ConnectionOptions::default()).await?;
    let (v, sig) = wait_vehicle(&mut conn).await?;
    if sig != Signature::None {
        bail!("vehicle still signs its packets ({sig:?})");
    }
    println!("[key] signing disabled on vehicle sysid {}", v.system_id);
    Ok(())
}

fn list_ports() {
    let ports = usb_ids::list_serial_ports();
    if ports.is_empty() {
        println!("no serial ports found");
    }
    for p in ports {
        let ids = match (p.vid, p.pid) {
            (Some(v), Some(pid)) => format!("{v:04X}:{pid:04X}"),
            _ => "----:----".into(),
        };
        println!(
            "{:<14} {ids}  {:<28} {}",
            p.name,
            p.autopilot.unwrap_or("-"),
            p.product.or(p.manufacturer).unwrap_or_default()
        );
    }
}

#[derive(Default)]
struct Printer {
    last_attitude: Option<Instant>,
    last_position: Option<Instant>,
    last_gps: Option<Instant>,
    last_hb: Option<Instant>,
    last_stats: Option<Instant>,
}

fn due(last: &mut Option<Instant>, every: Duration) -> bool {
    let now = Instant::now();
    if last.is_none_or(|t| now.duration_since(t) >= every) {
        *last = Some(now);
        true
    } else {
        false
    }
}

fn reason_text(r: RejectReason) -> &'static str {
    match r {
        RejectReason::Unsigned => "UNSIGNED (no key / foreign GCS)",
        RejectReason::BadSignature => "BAD SIGNATURE (wrong key, tampered or replayed)",
        RejectReason::MavlinkV1 => "MAVLINK1 (cannot be signed)",
    }
}

impl Printer {
    fn handle(&mut self, ev: ConnectionEvent) {
        match ev {
            ConnectionEvent::VehicleConnected(v) => println!(
                "[vehicle] CONNECTED sysid={} compid={} type={:?} autopilot={:?}",
                v.system_id, v.component_id, v.mav_type, v.autopilot
            ),
            ConnectionEvent::VehicleLost {
                system_id,
                silent_for,
            } => println!(
                "[vehicle] LINK LOST — bağlantı koptu (sysid={system_id}, no HEARTBEAT for {:.1}s)",
                silent_for.as_secs_f32()
            ),
            ConnectionEvent::SecurityAlert(a) => println!(
                "[SECURITY] rejected {} from sysid={} compid={} msg={} ×{}",
                reason_text(a.reason),
                a.system_id,
                a.component_id,
                a.last_message_id,
                a.count
            ),
            ConnectionEvent::Security(e) => println!("[SECURITY] {e:?}"),
            ConnectionEvent::Param(e) => match e {
                lunar_core::params::ParamEvent::ParamChanged {
                    name,
                    old,
                    new,
                    source,
                } => {
                    println!("[PARAM] {name} changed: {old:?} -> {new} ({source:?})");
                }
                lunar_core::params::ParamEvent::ExternalParamChange {
                    name,
                    is_protected: true,
                } => {
                    println!("[SECURITY] external change on protected parameter: {name}");
                }
                _ => {}
            },
            ConnectionEvent::LinkClosed => {}
            ConnectionEvent::Message(frame) => match &frame.message {
                MavMessage::HEARTBEAT(hb) if due(&mut self.last_hb, Duration::from_secs(2)) => {
                    let armed = hb.base_mode.bits() & 0x80 != 0;
                    let version = if frame.version == MavlinkVersion::V2 {
                        2
                    } else {
                        1
                    };
                    println!(
                        "[HEARTBEAT] sysid={} custom_mode={} armed={} status={:?} mav{version} signature={:?}",
                        frame.header.system_id,
                        hb.custom_mode,
                        armed,
                        hb.system_status,
                        frame.signature
                    );
                }
                MavMessage::ATTITUDE(a) if due(&mut self.last_attitude, PRINT_EVERY) => println!(
                    "[ATTITUDE] roll={:+7.2}° pitch={:+7.2}° yaw={:+7.2}°",
                    a.roll.to_degrees(),
                    a.pitch.to_degrees(),
                    a.yaw.to_degrees()
                ),
                MavMessage::GLOBAL_POSITION_INT(p) if due(&mut self.last_position, PRINT_EVERY) => {
                    println!(
                        "[POSITION] lat={:.7} lon={:.7} alt_rel={:.2} m hdg={:.1}°",
                        f64::from(p.lat) / 1e7,
                        f64::from(p.lon) / 1e7,
                        f64::from(p.relative_alt) / 1000.0,
                        f64::from(p.hdg) / 100.0
                    );
                }
                MavMessage::GPS_RAW_INT(g) if due(&mut self.last_gps, Duration::from_secs(2)) => {
                    println!(
                        "[GPS] fix={:?} sats={} hdop={:.2}",
                        g.fix_type,
                        g.satellites_visible,
                        f32::from(g.eph) / 100.0
                    );
                }
                MavMessage::STATUSTEXT(t) => {
                    let text: String = t
                        .text
                        .iter()
                        .take_while(|&&b| b != 0)
                        .map(|&b| char::from(b))
                        .collect();
                    println!("[STATUSTEXT] {:?}: {text}", t.severity);
                }
                _ => {}
            },
            ConnectionEvent::Mission(m) => match m {
                lunar_core::mission::MissionEvent::Current { seq } => {
                    println!("[mission] current waypoint seq={seq}");
                }
                lunar_core::mission::MissionEvent::ItemReached { seq } => {
                    println!("[mission] reached waypoint seq={seq}");
                }
                lunar_core::mission::MissionEvent::Progress(p) => {
                    let action = if p.is_upload { "upload" } else { "download" };
                    println!("[mission {action}] progress: {}/{}", p.done, p.total);
                }
            },
        }
    }

    fn maybe_stats(&mut self, s: LinkStats) {
        if due(&mut self.last_stats, STATS_EVERY) && s.rx_packets > 0 {
            println!(
                "[link] rx={} tx={} lost={} ({:.1}%) {:.0} B/s rejected={}",
                s.rx_packets,
                s.tx_packets,
                s.lost_packets,
                s.loss_percent,
                s.rx_bytes_per_sec,
                s.rejected_total()
            );
        }
    }
}
