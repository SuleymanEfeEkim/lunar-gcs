//! Terminal test tool for `lunar-core` (no UI).
//!
//! ```text
//! lunar-cli udp:0.0.0.0:14550     # listen like a GCS (SITL --serial2=udpclient:127.0.0.1:14550)
//! lunar-cli tcp:127.0.0.1:5762    # SITL spare TCP port
//! ```

use std::time::{Duration, Instant};

use anyhow::Context;
use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
use lunar_core::link::{LinkConfig, LinkStats, MavMessage, usb_ids};

/// Console print rate for high-rate messages (ATTITUDE comes at 20 Hz).
const PRINT_EVERY: Duration = Duration::from_millis(500);
const STATS_EVERY: Duration = Duration::from_secs(5);

const USAGE: &str = "usage: lunar-cli <udp:IP:PORT | udpout:HOST:PORT | tcp:HOST:PORT | \
                     serial:PORT[:BAUD] | serial:auto[:BAUD]>\n       \
                     lunar-cli --list-ports\n       \
                     lunar-cli --version";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_target(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let arg = std::env::args().nth(1);
    let config: LinkConfig = match arg.as_deref() {
        Some("--version" | "-V") => {
            println!(
                "lunar-cli {} (lunar-core {})",
                env!("CARGO_PKG_VERSION"),
                lunar_core::VERSION
            );
            return Ok(());
        }
        Some("--help" | "-h") | None => {
            println!("{USAGE}");
            return Ok(());
        }
        Some("--list-ports") => {
            list_ports();
            return Ok(());
        }
        Some(addr) if addr.starts_with("serial:auto") => {
            let baud = addr
                .rsplit_once(':')
                .and_then(|(_, b)| b.parse().ok())
                .unwrap_or(usb_ids::USB_DEFAULT_BAUD);
            let port = usb_ids::find_autopilot_port()
                .context("no flight controller found on USB (run --list-ports)")?;
            println!(
                "[serial] auto-detected {} ({})",
                port.name,
                port.autopilot.unwrap_or("?")
            );
            LinkConfig::Serial {
                port: port.name,
                baud,
            }
        }
        Some(addr) => addr.parse()?,
    };

    let mut conn = Connection::open(config.clone(), ConnectionOptions::default())
        .await
        .with_context(|| format!("cannot open {config}"))?;
    println!("[link] {config} open — waiting for vehicle HEARTBEAT (Ctrl+C to quit)");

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
            ConnectionEvent::LinkClosed => {}
            ConnectionEvent::Message(frame) => match &frame.message {
                MavMessage::HEARTBEAT(hb) if due(&mut self.last_hb, Duration::from_secs(2)) => {
                    let armed = hb.base_mode.bits() & 0x80 != 0;
                    println!(
                        "[HEARTBEAT] sysid={} custom_mode={} armed={} status={:?} mav{}",
                        frame.header.system_id,
                        hb.custom_mode,
                        armed,
                        hb.system_status,
                        if matches!(frame.version, lunar_core::link::MavlinkVersion::V2) {
                            2
                        } else {
                            1
                        }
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
        }
    }

    fn maybe_stats(&mut self, s: LinkStats) {
        if due(&mut self.last_stats, STATS_EVERY) && s.rx_packets > 0 {
            println!(
                "[link] rx={} tx={} lost={} ({:.1}%) {:.0} B/s",
                s.rx_packets, s.tx_packets, s.lost_packets, s.loss_percent, s.rx_bytes_per_sec
            );
        }
    }
}
