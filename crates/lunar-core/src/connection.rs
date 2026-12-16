//! Vehicle connection on top of a [`Link`]: GCS heartbeat, vehicle discovery,
//! loss detection (SPEC 2.1) and telemetry rate requests (SPEC 2.3).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::Duration;

use mavlink::dialects::ardupilotmega::{
    COMMAND_LONG_DATA, FILE_TRANSFER_PROTOCOL_DATA, HEARTBEAT_DATA, MavAutopilot, MavCmd,
    MavModeFlag, MavProtocolCapability, MavResult, MavState, MavType,
};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until};

use crate::command::{CmdOpts, CommandClient, CommandError, CommandTaskMsg, LiveVehicleState};
use crate::identity::SourceIdentity;
use crate::link::{
    Frame, Incoming, Link, LinkConfig, LinkError, LinkOptions, LinkSender, LinkStats, MavMessage,
    MavlinkVersion, RejectReason, RejectedFrame, Signature,
};

/// Timing knobs. Defaults follow SPEC 2.1; tests shorten them.
#[derive(Debug, Clone)]
pub struct ConnectionOptions {
    pub heartbeat_interval: Duration,
    /// No vehicle HEARTBEAT for this long ⇒ [`ConnectionEvent::VehicleLost`].
    pub vehicle_timeout: Duration,
    /// Send `SET_MESSAGE_INTERVAL` requests when a vehicle appears.
    pub request_streams: bool,
    /// Re-send the rate requests if no ATTITUDE arrived this long after asking.
    pub stream_retry_after: Duration,
    pub stream_max_retries: u8,
    pub monitor: crate::security::MonitorConfig,
    /// Allow arming even if security arm-gate blockers exist (dev/SITL override). Default false.
    pub allow_blocked_arm: bool,
    /// Start a full parameter pull once when a vehicle connects. Default false (the GCS bridge turns it on).
    pub auto_param_pull: bool,
    /// Optional `.tlog` sink for recording accepted incoming MAVLink packets.
    pub tlog: Option<crate::logs::tlog::TlogSink>,
    /// How long a parameter pull waits for AUTOPILOT_VERSION to learn whether MAVFTP is
    /// supported before falling back to PARAM_REQUEST_LIST. Default 3 s.
    pub ftp_capability_wait: Duration,
}

impl Default for ConnectionOptions {
    fn default() -> Self {
        Self {
            heartbeat_interval: Duration::from_secs(1),
            vehicle_timeout: Duration::from_secs(3),
            request_streams: true,
            stream_retry_after: Duration::from_secs(2),
            stream_max_retries: 3,
            monitor: crate::security::MonitorConfig::default(),
            allow_blocked_arm: false,
            auto_param_pull: false,
            tlog: None,
            ftp_capability_wait: Duration::from_secs(3),
        }
    }
}

/// Telemetry rates requested from the vehicle (SPEC 2.3): (message id, Hz).
pub const DEFAULT_STREAM_RATES: &[(u32, f32)] = &[
    (30, 20.0), // ATTITUDE
    (33, 10.0), // GLOBAL_POSITION_INT
    (74, 10.0), // VFR_HUD
    (1, 2.0),   // SYS_STATUS
    (24, 2.0),  // GPS_RAW_INT
    (147, 2.0), // BATTERY_STATUS
    (193, 2.0), // EKF_STATUS_REPORT
    (241, 1.0), // VIBRATION
    (65, 5.0),  // RC_CHANNELS
    (242, 0.2), // HOME_POSITION every 5 s
    // Only emitted while an onboard compass calibration runs; without an
    // explicit interval the EXTRA3 stream rate may be 0 and no progress arrives.
    (191, 4.0), // MAG_CAL_PROGRESS
    (192, 1.0), // MAG_CAL_REPORT
    // Camera / gimbal (073) and traffic (074): not in a default stream group on
    // every ArduPilot setup, so ask explicitly. Ignored when the vehicle has none.
    (285, 2.0), // GIMBAL_DEVICE_ATTITUDE_STATUS
    (246, 2.0), // ADSB_VEHICLE
];

const ATTITUDE_ID: u32 = 30;

/// The vehicle we are talking to, identified from its HEARTBEAT.
#[derive(Debug, Clone, PartialEq)]
pub struct VehicleIdentity {
    pub system_id: u8,
    pub component_id: u8,
    pub mav_type: MavType,
    pub autopilot: MavAutopilot,
}

/// Lightweight live status of an autopilot seen on the link.
#[derive(Debug, Clone, PartialEq)]
pub struct VehicleSummary {
    pub system_id: u8,
    pub component_id: u8,
    pub mav_type: MavType,
    pub autopilot: MavAutopilot,
    pub armed: bool,
    pub custom_mode: u32,
    pub mode_name: Option<&'static str>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt_rel_m: Option<f32>,
    pub heading_deg: Option<f32>,
    pub battery_pct: Option<i8>,
    pub last_seen: Instant,
}

#[derive(Debug, Clone)]
pub enum ConnectionEvent {
    /// First HEARTBEAT from an autopilot, or the first one after it was lost.
    VehicleConnected(VehicleIdentity),
    /// No HEARTBEAT from the vehicle within `vehicle_timeout`.
    VehicleLost { system_id: u8, silent_for: Duration },
    /// Every accepted frame, including heartbeats.
    Message(Box<Frame>),
    /// Security monitor detection events (foreign GCS, foreign commands, link degradation, etc.).
    Security(crate::security::SecurityEvent),
    /// Packets refused by the signing policy (throttled per source and reason).
    SecurityAlert(SecurityAlert),
    /// Parameter protocol events (progress, pull completion, parameter changes).
    Param(crate::params::ParamEvent),
    /// Mission protocol events (progress, current sequence, item reached).
    Mission(crate::mission::MissionEvent),
    /// The transport closed (e.g. TCP peer disconnected). No more events follow.
    LinkClosed,
}

/// "Someone is talking on this link without our key." Raised on the first rejected packet from a
/// source, then at most every [`ALERT_REPEAT`] while it continues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityAlert {
    pub system_id: u32,
    pub component_id: u8,
    pub reason: RejectReason,
    /// Rejected packets from this source/reason since the previous alert (≥ 1).
    pub count: u64,
    /// Last rejected message id, e.g. 0 = HEARTBEAT, 76 = COMMAND_LONG.
    pub last_message_id: u32,
}

/// Minimum spacing between repeated alerts for the same source and reason.
pub const ALERT_REPEAT: Duration = Duration::from_secs(5);

/// Throttles rejected-packet reports into [`SecurityAlert`]s.
#[derive(Debug, Default)]
struct AlertThrottle {
    sources: HashMap<(u32, u8, RejectReason), (Option<Instant>, u64)>,
}

impl AlertThrottle {
    fn on_rejected(&mut self, r: &RejectedFrame, now: Instant) -> Option<SecurityAlert> {
        let key = (r.header.system_id, r.header.component_id, r.reason);
        let (last, count) = self.sources.entry(key).or_insert((None, 0));
        *count += 1;
        if last.is_some_and(|t| now.duration_since(t) < ALERT_REPEAT) {
            return None;
        }
        *last = Some(now);
        let alert = SecurityAlert {
            system_id: r.header.system_id,
            component_id: r.header.component_id,
            reason: r.reason,
            count: *count,
            last_message_id: r.message_id,
        };
        *count = 0;
        Some(alert)
    }
}

/// Message rate statistics for a single MAVLink message type seen from the vehicle.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageRateStat {
    pub message_id: u32,
    pub name: String,
    pub count: u64,
    pub rate_hz: f32,
    pub last_received_ms_ago: u64,
    pub last_json: String,
}

#[derive(Debug, Default)]
pub(crate) struct InspectorTracker {
    messages: HashMap<u32, MessageInspectorEntry>,
}

#[derive(Debug)]
struct MessageInspectorEntry {
    name: String,
    count: u64,
    timestamps: VecDeque<Instant>,
    last_received: Instant,
    last_json: String,
}

/// Handle for querying MAVLink inspector statistics.
#[derive(Debug, Clone)]
pub struct InspectorClient {
    tracker: std::sync::Arc<std::sync::Mutex<InspectorTracker>>,
}

impl InspectorClient {
    pub(crate) fn new(tracker: std::sync::Arc<std::sync::Mutex<InspectorTracker>>) -> Self {
        Self { tracker }
    }

    pub fn stats(&self) -> Vec<MessageRateStat> {
        self.tracker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .snapshot(Instant::now())
    }
}

impl InspectorTracker {
    fn record(&mut self, id: u32, name: &str, now: Instant, debug_json: String) {
        let entry = self
            .messages
            .entry(id)
            .or_insert_with(|| MessageInspectorEntry {
                name: name.to_string(),
                count: 0,
                timestamps: VecDeque::new(),
                last_received: now,
                last_json: String::new(),
            });
        entry.count += 1;
        entry.last_received = now;
        entry.last_json = debug_json;
        entry.timestamps.push_back(now);
        while let Some(&t) = entry.timestamps.front() {
            if now.saturating_duration_since(t) > Duration::from_secs(5) {
                entry.timestamps.pop_front();
            } else {
                break;
            }
        }
    }

    fn snapshot(&mut self, now: Instant) -> Vec<MessageRateStat> {
        let mut stats = Vec::with_capacity(self.messages.len());
        for (&id, entry) in &mut self.messages {
            while let Some(&t) = entry.timestamps.front() {
                if now.saturating_duration_since(t) > Duration::from_secs(5) {
                    entry.timestamps.pop_front();
                } else {
                    break;
                }
            }
            let rate_hz = entry.timestamps.len() as f32 / 5.0;
            let last_received_ms_ago = now
                .saturating_duration_since(entry.last_received)
                .as_millis() as u64;
            stats.push(MessageRateStat {
                message_id: id,
                name: entry.name.clone(),
                count: entry.count,
                rate_hz,
                last_received_ms_ago,
                last_json: entry.last_json.clone(),
            });
        }
        stats.sort_by_key(|s| s.message_id);
        stats
    }
}

/// A running connection. Dropping it closes the link.
#[derive(Debug)]
pub struct Connection {
    config: LinkConfig,
    local_addr: Option<std::net::SocketAddr>,
    events: mpsc::Receiver<ConnectionEvent>,
    sender: LinkSender,
    stats: watch::Receiver<LinkStats>,
    vehicles: watch::Receiver<BTreeMap<u8, VehicleSummary>>,
    commands: CommandClient,
    params: crate::params::ParamClient,
    missions: crate::mission::MissionClient,
    calibrations: crate::calibration::CalibrationClient,
    logs: crate::logs::LogClient,
    ftp: crate::ftp::FtpClient,
    inspector: std::sync::Arc<std::sync::Mutex<InspectorTracker>>,
    task: JoinHandle<()>,
}

impl Connection {
    pub async fn open(config: LinkConfig, options: ConnectionOptions) -> Result<Self, LinkError> {
        Self::open_with(config, LinkOptions::default(), options).await
    }

    /// Open with link options, e.g. a signing key.
    pub async fn open_with(
        config: LinkConfig,
        link_options: LinkOptions,
        options: ConnectionOptions,
    ) -> Result<Self, LinkError> {
        let link = Link::open_with(config, link_options).await?;
        Ok(Self::start(link, options))
    }

    /// Whether outgoing packets are signed and unsigned incoming ones rejected.
    pub fn is_signing(&self) -> bool {
        self.sender.is_signing()
    }

    /// Run on an already opened link.
    pub fn start(link: Link, options: ConnectionOptions) -> Self {
        let config = link.config().clone();
        let local_addr = link.local_addr();
        let sender = link.sender();
        let (event_tx, events) = mpsc::channel(1024);
        let (stats_tx, stats) = watch::channel(link.stats());

        let (cmd_tx, cmd_rx) = mpsc::channel(32);
        let (live_state_tx, live_state_rx) = watch::channel(LiveVehicleState {
            allow_blocked_arm: options.allow_blocked_arm,
            ..Default::default()
        });
        let commands = CommandClient::new(cmd_tx, live_state_rx.clone(), sender.clone());

        let (ftp_target_tx, ftp_target_rx) = watch::channel::<Option<VehicleIdentity>>(None);
        let (ftp_armed_tx, ftp_armed_rx) = watch::channel(false);
        let (ftp_capable_tx, ftp_capable_rx) = watch::channel::<Option<bool>>(None);
        let (ftp_rx_tx, _) = tokio::sync::broadcast::channel::<FILE_TRANSFER_PROTOCOL_DATA>(256);
        let ftp = crate::ftp::FtpClient::new(
            sender.clone(),
            ftp_target_rx,
            ftp_armed_rx,
            ftp_rx_tx.clone(),
        );

        let (param_tx, param_rx) = mpsc::channel(64);
        let (param_status_tx, param_status_rx) =
            watch::channel(crate::params::ParamPullStatus::Idle);
        let (param_pull_info_tx, param_pull_info_rx) = watch::channel(None);
        let (param_writing_tx, param_writing_rx) = watch::channel(false);
        let param_store = std::sync::Arc::new(tokio::sync::RwLock::new(HashMap::new()));
        let params = crate::params::ParamClient::new(
            param_tx,
            param_store.clone(),
            param_status_rx,
            param_pull_info_rx,
            Some(ftp.clone()),
            ftp_capable_rx,
            options.ftp_capability_wait,
            param_writing_rx,
        );

        let (mission_tx, mission_rx) = mpsc::channel(32);
        let (mission_current_tx, mission_current_rx) = watch::channel(None);
        let (mission_reached_tx, mission_reached_rx) = watch::channel(None);
        let (mission_progress_tx, mission_progress_rx) = watch::channel(None);
        let missions = crate::mission::MissionClient::new(
            mission_tx,
            mission_current_rx,
            mission_reached_rx,
            mission_progress_rx,
        );

        let (calib_tx, calib_rx) = mpsc::channel(32);
        let (calib_event_tx, _) = tokio::sync::broadcast::channel(128);
        let calibrations = crate::calibration::CalibrationClient::new(
            calib_tx,
            calib_event_tx.clone(),
            commands.clone(),
            live_state_rx.clone(),
        );

        let (log_tx, log_rx) = mpsc::channel(32);
        let (log_progress_tx, log_progress_rx) = watch::channel(None);
        let logs = crate::logs::LogClient::new(log_tx, log_progress_rx);
        let inspector = std::sync::Arc::new(std::sync::Mutex::new(InspectorTracker::default()));
        let (vehicles_tx, vehicles) = watch::channel(BTreeMap::new());

        let task = tokio::spawn(run(
            link,
            options,
            event_tx,
            stats_tx,
            vehicles_tx,
            cmd_rx,
            live_state_tx,
            param_rx,
            param_store,
            param_status_tx,
            param_pull_info_tx,
            param_writing_tx,
            params.clone(),
            mission_rx,
            mission_current_tx,
            mission_reached_tx,
            mission_progress_tx,
            calib_rx,
            calib_event_tx,
            log_rx,
            log_progress_tx,
            ftp_target_tx,
            ftp_armed_tx,
            ftp_capable_tx,
            ftp_rx_tx,
            inspector.clone(),
        ));
        Self {
            config,
            local_addr,
            events,
            sender,
            stats,
            vehicles,
            commands,
            params,
            missions,
            calibrations,
            logs,
            ftp,
            inspector,
            task,
        }
    }

    pub fn config(&self) -> &LinkConfig {
        &self.config
    }

    /// Actual bound local address of the link.
    pub fn local_addr(&self) -> Option<std::net::SocketAddr> {
        self.local_addr
    }

    pub async fn next_event(&mut self) -> Option<ConnectionEvent> {
        self.events.recv().await
    }

    pub fn sender(&self) -> LinkSender {
        self.sender.clone()
    }

    /// Command client handle for issuing commands to the connected vehicle.
    pub fn commands(&self) -> CommandClient {
        self.commands.clone()
    }

    /// Parameter client handle for querying and modifying vehicle parameters.
    pub fn params(&self) -> crate::params::ParamClient {
        self.params.clone()
    }

    /// Mission client handle for uploading, downloading, and clearing missions/fences/rallies.
    pub fn missions(&self) -> crate::mission::MissionClient {
        self.missions.clone()
    }

    /// Calibration client handle for sensor, RC, and actuator calibrations.
    pub fn calibrations(&self) -> crate::calibration::CalibrationClient {
        self.calibrations.clone()
    }

    /// DataFlash log download client handle.
    pub fn logs(&self) -> crate::logs::LogClient {
        self.logs.clone()
    }

    /// MAVFTP file transfer client handle.
    pub fn ftp(&self) -> crate::ftp::FtpClient {
        self.ftp.clone()
    }

    /// Latest inspector message rate statistics.
    pub fn inspector_stats(&self) -> Vec<MessageRateStat> {
        self.inspector
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .snapshot(Instant::now())
    }

    /// Handle for querying inspector stats.
    pub fn inspector(&self) -> InspectorClient {
        InspectorClient::new(self.inspector.clone())
    }

    /// Latest link statistics (refreshed with every GCS heartbeat tick).
    pub fn stats(&self) -> LinkStats {
        *self.stats.borrow()
    }

    /// Snapshot of all tracked autopilots seen on the link within `vehicle_timeout`.
    pub fn vehicles(&self) -> BTreeMap<u8, VehicleSummary> {
        self.vehicles.borrow().clone()
    }

    /// Watch receiver for tracked autopilots seen on the link.
    pub fn vehicles_receiver(&self) -> watch::Receiver<BTreeMap<u8, VehicleSummary>> {
        self.vehicles.clone()
    }

    /// Currently active target vehicle identity, if connected.
    pub fn active_vehicle(&self) -> Option<VehicleIdentity> {
        self.commands.identity()
    }

    /// Switches the active vehicle to `sysid`, resetting per-vehicle client state and
    /// re-requesting streams for the newly selected vehicle. Refuses if `sysid` is not present.
    pub async fn set_active_vehicle(&self, sysid: u8) -> Result<VehicleIdentity, CommandError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.commands
            .cmd_tx
            .send(CommandTaskMsg::SetActiveVehicle {
                sysid,
                reply: reply_tx,
            })
            .await
            .map_err(|_| CommandError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CommandError::Link(LinkError::Closed))?
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Is this HEARTBEAT from a flight controller (not another GCS, gimbal, camera ...)?
fn is_autopilot_heartbeat(hb: &HEARTBEAT_DATA) -> bool {
    hb.autopilot != MavAutopilot::MAV_AUTOPILOT_INVALID
        && !matches!(
            hb.mavtype,
            MavType::MAV_TYPE_GCS
                | MavType::MAV_TYPE_GIMBAL
                | MavType::MAV_TYPE_CAMERA
                | MavType::MAV_TYPE_ADSB
                | MavType::MAV_TYPE_ONBOARD_CONTROLLER
        )
}

/// Build a HEARTBEAT message for the given [`SourceIdentity`].
pub fn heartbeat_for(source: SourceIdentity) -> MavMessage {
    MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        custom_mode: 0,
        mavtype: source.mav_type,
        autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
        base_mode: MavModeFlag::empty(),
        system_status: MavState::MAV_STATE_ACTIVE,
        mavlink_version: 3,
    })
}

/// Build the default GCS HEARTBEAT message.
pub fn gcs_heartbeat() -> MavMessage {
    heartbeat_for(SourceIdentity::gcs())
}

/// `MAV_CMD_SET_MESSAGE_INTERVAL` for one message at `hz` (0 ⇒ disable).
pub fn set_message_interval(target: &VehicleIdentity, message_id: u32, hz: f32) -> MavMessage {
    let interval_us = if hz > 0.0 { 1_000_000.0 / hz } else { -1.0 };
    MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: target.system_id,
        target_component: target.component_id,
        command: MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
        confirmation: 0,
        param1: message_id as f32,
        param2: interval_us,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    })
}

struct VehicleTrack {
    identity: VehicleIdentity,
    last_heartbeat: Instant,
    connected: bool,
    streams_requested_at: Option<Instant>,
    stream_retries: u8,
    attitude_seen: bool,
}

struct VehicleEntry {
    summary: VehicleSummary,
    last_signature: Signature,
}

fn summary_mode_name(mav_type: MavType, custom_mode: u32) -> Option<&'static str> {
    match mav_type {
        MavType::MAV_TYPE_QUADROTOR
        | MavType::MAV_TYPE_HEXAROTOR
        | MavType::MAV_TYPE_OCTOROTOR
        | MavType::MAV_TYPE_TRICOPTER
        | MavType::MAV_TYPE_HELICOPTER
        | MavType::MAV_TYPE_COAXIAL => crate::vehicle::copter_mode_name(custom_mode),
        _ => None,
    }
}

fn publish_vehicles(
    tx: &watch::Sender<BTreeMap<u8, VehicleSummary>>,
    entries: &HashMap<u8, VehicleEntry>,
) {
    let next: BTreeMap<u8, VehicleSummary> = entries
        .iter()
        .map(|(&id, e)| (id, e.summary.clone()))
        .collect();
    tx.send_if_modified(|cur| {
        if *cur == next {
            false
        } else {
            *cur = next;
            true
        }
    });
}

fn update_summary_telemetry(summary: &mut VehicleSummary, msg: &MavMessage) -> bool {
    let mut changed = false;
    match msg {
        MavMessage::GLOBAL_POSITION_INT(p) => {
            if p.lat != 0 || p.lon != 0 {
                let lat = f64::from(p.lat) / 1e7;
                let lon = f64::from(p.lon) / 1e7;
                if lat.is_finite()
                    && lon.is_finite()
                    && (-90.0..=90.0).contains(&lat)
                    && (-180.0..=180.0).contains(&lon)
                {
                    if summary.lat != Some(lat) {
                        summary.lat = Some(lat);
                        changed = true;
                    }
                    if summary.lon != Some(lon) {
                        summary.lon = Some(lon);
                        changed = true;
                    }
                }
            }
            let alt_rel = p.relative_alt as f32 / 1000.0;
            if summary.alt_rel_m != Some(alt_rel) {
                summary.alt_rel_m = Some(alt_rel);
                changed = true;
            }
            if p.hdg != u16::MAX && p.hdg <= 36000 {
                let hdg = f32::from(p.hdg) / 100.0;
                if summary.heading_deg != Some(hdg) {
                    summary.heading_deg = Some(hdg);
                    changed = true;
                }
            }
        }
        MavMessage::SYS_STATUS(s) => {
            if s.battery_remaining >= 0 && summary.battery_pct != Some(s.battery_remaining) {
                summary.battery_pct = Some(s.battery_remaining);
                changed = true;
            }
        }
        MavMessage::VFR_HUD(v) => {
            if (0..=360).contains(&v.heading) && summary.heading_deg.is_none() {
                summary.heading_deg = Some(v.heading as f32);
                changed = true;
            }
            if summary.alt_rel_m.is_none() && v.alt.is_finite() {
                summary.alt_rel_m = Some(v.alt);
                changed = true;
            }
        }
        _ => {}
    }
    changed
}

struct InFlightCommand {
    cmd: MavCmd,
    params: [f32; 7],
    opts: CmdOpts,
    target: VehicleIdentity,
    confirmation: u8,
    started_at: Instant,
    next_deadline: Instant,
    in_progress_until: Option<Instant>,
    ack_received: Option<(MavResult, Instant)>,
    reply: oneshot::Sender<Result<MavResult, CommandError>>,
}

async fn request_streams(sender: &LinkSender, target: &VehicleIdentity) {
    for &(id, hz) in DEFAULT_STREAM_RATES {
        if let Err(err) = sender.send(&set_message_interval(target, id, hz)).await {
            tracing::warn!(%err, id, "failed to queue SET_MESSAGE_INTERVAL");
            return;
        }
    }
    // AUTOPILOT_VERSION (148) is only sent on request; it carries the board ID that the
    // firmware page needs (without it "Flash firmware" stays disabled).
    if let Err(err) = sender.send(&request_message(target, 148)).await {
        tracing::warn!(%err, "failed to queue AUTOPILOT_VERSION request");
    }
    tracing::info!(sysid = target.system_id, "requested telemetry rates");
}

/// `MAV_CMD_REQUEST_MESSAGE` for one message id (fire-and-forget; the message is the reply).
pub fn request_message(target: &VehicleIdentity, message_id: u32) -> MavMessage {
    MavMessage::COMMAND_LONG(mavlink::dialects::ardupilotmega::COMMAND_LONG_DATA {
        target_system: target.system_id,
        target_component: target.component_id,
        command: mavlink::dialects::ardupilotmega::MavCmd::MAV_CMD_REQUEST_MESSAGE,
        confirmation: 0,
        param1: message_id as f32,
        param2: 0.0,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    })
}

// Snapshot of many independent loop variables; a struct would just mirror them.
#[allow(clippy::too_many_arguments)]
fn update_live_state(
    tx: &watch::Sender<LiveVehicleState>,
    vehicle: &Option<VehicleTrack>,
    armed: bool,
    custom_mode: u32,
    last_sig: Signature,
    mavlink1_seen: bool,
    foreign_seen_at: Option<Instant>,
    link_degraded: bool,
    allow_blocked_arm: bool,
    params_loaded: bool,
    failsafe_danger: bool,
) {
    let now = Instant::now();
    let foreign_gcs_recent =
        foreign_seen_at.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(30));
    let identity = vehicle
        .as_ref()
        .filter(|v| v.connected)
        .map(|v| v.identity.clone());
    let state = LiveVehicleState {
        identity,
        armed,
        custom_mode,
        last_heartbeat_signature: last_sig,
        mavlink1_seen,
        foreign_gcs_recent,
        link_degraded,
        allow_blocked_arm,
        params_loaded,
        failsafe_danger,
    };
    tx.send_replace(state);
}

#[allow(clippy::too_many_arguments)]
async fn run(
    mut link: Link,
    options: ConnectionOptions,
    events: mpsc::Sender<ConnectionEvent>,
    stats: watch::Sender<LinkStats>,
    vehicles_tx: watch::Sender<BTreeMap<u8, VehicleSummary>>,
    mut cmd_rx: mpsc::Receiver<CommandTaskMsg>,
    live_state_tx: watch::Sender<LiveVehicleState>,
    mut param_rx: mpsc::Receiver<crate::params::protocol::ParamTaskMsg>,
    param_store: std::sync::Arc<tokio::sync::RwLock<HashMap<String, crate::params::ParamValue>>>,
    param_status_tx: watch::Sender<crate::params::ParamPullStatus>,
    param_pull_info_tx: watch::Sender<Option<crate::params::ParamPullInfo>>,
    param_writing_tx: watch::Sender<bool>,
    auto_param_client: crate::params::ParamClient,
    mut mission_rx: mpsc::Receiver<crate::mission::protocol::MissionTaskMsg>,
    mission_current_tx: watch::Sender<Option<u16>>,
    mission_reached_tx: watch::Sender<Option<u16>>,
    mission_progress_tx: watch::Sender<Option<crate::mission::MissionProgress>>,
    mut calib_rx: mpsc::Receiver<crate::calibration::CalibrationTaskMsg>,
    calib_event_tx: tokio::sync::broadcast::Sender<crate::calibration::CalibrationEvent>,
    mut log_rx: mpsc::Receiver<crate::logs::LogTaskMsg>,
    log_progress_tx: watch::Sender<Option<crate::logs::LogDownloadProgress>>,
    ftp_target_tx: watch::Sender<Option<VehicleIdentity>>,
    ftp_armed_tx: watch::Sender<bool>,
    ftp_capable_tx: watch::Sender<Option<bool>>,
    ftp_rx_tx: tokio::sync::broadcast::Sender<FILE_TRANSFER_PROTOCOL_DATA>,
    inspector: std::sync::Arc<std::sync::Mutex<InspectorTracker>>,
) {
    let sender = link.sender();
    let mut heartbeat = interval(options.heartbeat_interval);
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut vehicle: Option<VehicleTrack> = None;
    let mut vehicles_map: HashMap<u8, VehicleEntry> = HashMap::new();
    let mut alerts = AlertThrottle::default();
    let mut monitor = crate::security::SecurityMonitor::new(options.monitor.clone());
    let mut param_engine = crate::params::ParamEngine::new(
        param_store,
        param_status_tx,
        param_pull_info_tx,
        param_writing_tx,
    );
    let mut mission_engine = crate::mission::protocol::MissionEngine::new(
        mission_current_tx,
        mission_reached_tx,
        mission_progress_tx,
    );
    let mut calib_engine = crate::calibration::CalibrationEngine::new(calib_event_tx);
    let mut log_engine = crate::logs::LogEngine::new(log_progress_tx);
    let mut pending_auto_pull_at: Option<Instant> = None;

    let mut in_flight: HashMap<u16, InFlightCommand> = HashMap::new();
    let mut statustext_log: VecDeque<(Instant, String)> = VecDeque::new();
    let mut foreign_seen_at: Option<Instant> = None;
    let mut link_degraded = false;
    let mut mavlink1_seen = false;
    let mut armed = false;
    let mut custom_mode = 0;
    let mut last_sig = Signature::None;
    let mut allow_blocked_arm = options.allow_blocked_arm;
    let mut params_loaded = false;
    let mut failsafe_danger = false;

    loop {
        let lost_deadline = vehicle
            .as_ref()
            .filter(|v| v.connected)
            .map(|v| v.last_heartbeat + options.vehicle_timeout);

        let vehicle_expiry_deadline = vehicles_map
            .values()
            .map(|e| e.summary.last_seen + options.vehicle_timeout)
            .min();

        let earliest_cmd_deadline = in_flight.values().map(|c| c.next_deadline).min();
        let earliest_param_deadline = param_engine.next_deadline();
        let earliest_mission_deadline = mission_engine.next_deadline();
        let earliest_deadline = [
            earliest_cmd_deadline,
            earliest_param_deadline,
            earliest_mission_deadline,
            pending_auto_pull_at,
            vehicle_expiry_deadline,
        ]
        .into_iter()
        .flatten()
        .min();

        tokio::select! {
            incoming = link.recv() => {
                let frame = match incoming {
                    None => {
                        for (_, cmd) in in_flight.drain() {
                            let _ = cmd.reply.send(Err(CommandError::Link(LinkError::Closed)));
                        }
                        let _ = events.send(ConnectionEvent::LinkClosed).await;
                        return;
                    }
                    Some(Incoming::Rejected(rejected)) => {
                        if let Some(alert) = alerts.on_rejected(&rejected, Instant::now()) {
                            tracing::warn!(?alert, "packet rejected by signing policy");
                            if events.send(ConnectionEvent::SecurityAlert(alert)).await.is_err() {
                                return;
                            }
                        }
                        continue;
                    }
                    Some(Incoming::Frame(frame)) => *frame,
                };
                if let Some(sink) = &options.tlog {
                    sink.record(frame.header, &frame.message);
                }
                let now = Instant::now();

                let msg_id = mavlink::Message::message_id(&frame.message);
                let msg_name = {
                    let s = format!("{:?}", frame.message);
                    s.split(['(', ' ']).next().unwrap_or("UNKNOWN").to_string()
                };
                let debug_str = format!("{:#?}", frame.message);
                let pretty_json = serde_json::to_string_pretty(&serde_json::json!({
                    "message": msg_name,
                    "id": msg_id,
                    "raw": debug_str,
                }))
                .unwrap_or(debug_str);

                if let Ok(mut guard) = inspector.lock() {
                    guard.record(msg_id, &msg_name, now, pretty_json);
                }

                let frame_sysid = u8::try_from(frame.header.system_id).unwrap_or(u8::MAX);
                if let Some(v) = &vehicle
                    && v.identity.system_id == frame_sysid
                    && frame.version == MavlinkVersion::V1
                {
                    mavlink1_seen = true;
                }

                if let MavMessage::HEARTBEAT(hb) = &frame.message
                    && frame.header.component_id == 1
                    && is_autopilot_heartbeat(hb)
                {
                    let identity = VehicleIdentity {
                        system_id: frame_sysid,
                        component_id: frame.header.component_id,
                        mav_type: hb.mavtype,
                        autopilot: hb.autopilot,
                    };
                    let hb_armed = hb.base_mode.bits() & 0x80 != 0;
                    let mode_name = summary_mode_name(hb.mavtype, hb.custom_mode);
                    if let Some(entry) = vehicles_map.get_mut(&frame_sysid) {
                        entry.summary.component_id = frame.header.component_id;
                        entry.summary.mav_type = hb.mavtype;
                        entry.summary.autopilot = hb.autopilot;
                        entry.summary.armed = hb_armed;
                        entry.summary.custom_mode = hb.custom_mode;
                        entry.summary.mode_name = mode_name;
                        entry.summary.last_seen = now;
                        entry.last_signature = frame.signature;
                    } else {
                        vehicles_map.insert(
                            frame_sysid,
                            VehicleEntry {
                                summary: VehicleSummary {
                                    system_id: frame_sysid,
                                    component_id: frame.header.component_id,
                                    mav_type: hb.mavtype,
                                    autopilot: hb.autopilot,
                                    armed: hb_armed,
                                    custom_mode: hb.custom_mode,
                                    mode_name,
                                    lat: None,
                                    lon: None,
                                    alt_rel_m: None,
                                    heading_deg: None,
                                    battery_pct: None,
                                    last_seen: now,
                                },
                                last_signature: frame.signature,
                            },
                        );
                    }
                    publish_vehicles(&vehicles_tx, &vehicles_map);

                    match &mut vehicle {
                        None => {
                            monitor.set_vehicle(frame_sysid);
                            vehicle = Some(VehicleTrack {
                                identity: identity.clone(),
                                last_heartbeat: now,
                                connected: false,
                                streams_requested_at: None,
                                stream_retries: 0,
                                attitude_seen: false,
                            });
                        }
                        Some(v) if v.identity.system_id == frame_sysid => {
                            monitor.set_vehicle(frame_sysid);
                            v.last_heartbeat = now;
                        }
                        Some(_) => {}
                    }
                    if let Some(v) = vehicle.as_mut().filter(|v| v.identity.system_id == frame_sysid && !v.connected) {
                        v.connected = true;
                        v.identity = identity.clone();
                        v.attitude_seen = false;
                        v.stream_retries = 0;
                        ftp_target_tx.send_replace(Some(identity.clone()));
                        ftp_capable_tx.send_replace(None);
                        tracing::info!(sysid = frame_sysid, ?identity.mav_type, "vehicle connected");
                        if events.send(ConnectionEvent::VehicleConnected(identity)).await.is_err() {
                            return;
                        }
                        if options.request_streams {
                            request_streams(&sender, &v.identity).await;
                            v.streams_requested_at = Some(now);
                        }
                        if options.auto_param_pull {
                            if options.request_streams {
                                pending_auto_pull_at = Some(now + Duration::from_millis(300));
                            } else if let Err(e) =
                                param_engine.start_pull(v.identity.clone(), &sender).await
                            {
                                tracing::warn!(error = %e, "automatic parameter pull failed to start");
                            }
                        }
                    }

                    if vehicle.as_ref().is_some_and(|v| v.identity.system_id == frame_sysid) {
                        armed = hb_armed;
                        ftp_armed_tx.send_replace(armed);
                        custom_mode = hb.custom_mode;
                        last_sig = frame.signature;
                        update_live_state(
                            &live_state_tx,
                            &vehicle,
                            armed,
                            custom_mode,
                            last_sig,
                            mavlink1_seen,
                            foreign_seen_at,
                            link_degraded,
                            allow_blocked_arm,
                            params_loaded,
                            failsafe_danger,
                        );
                    }
                } else if frame.header.component_id == 1
                    && let Some(entry) = vehicles_map.get_mut(&frame_sysid)
                    && update_summary_telemetry(&mut entry.summary, &frame.message)
                {
                    publish_vehicles(&vehicles_tx, &vehicles_map);
                }

                if let Some(v) = vehicle.as_mut()
                    && u32::from(v.identity.system_id) == frame.header.system_id
                    && mavlink::Message::message_id(&frame.message) == ATTITUDE_ID
                {
                    v.attitude_seen = true;
                }

                if let Some(v) = &vehicle
                    && u32::from(v.identity.system_id) == frame.header.system_id {
                        match &frame.message {
                            MavMessage::STATUSTEXT(t) => {
                                let text: String = t
                                    .text
                                    .iter()
                                    .take_while(|&&b| b != 0)
                                    .map(|&b| char::from(b))
                                    .collect();
                                statustext_log.push_back((now, text));
                                while let Some(&(t, _)) = statustext_log.front() {
                                    if now.saturating_duration_since(t) > Duration::from_secs(10) {
                                        statustext_log.pop_front();
                                    } else {
                                        break;
                                    }
                                }
                                calib_engine.on_statustext(t);
                            }
                            MavMessage::COMMAND_ACK(ack) => {
                                if let Some(entry) = in_flight.get_mut(&(ack.command as u16)) {
                                    if ack.result == MavResult::MAV_RESULT_IN_PROGRESS {
                                        let max_deadline = entry.started_at + Duration::from_secs(30);
                                        entry.in_progress_until = Some(max_deadline);
                                        entry.next_deadline = max_deadline;
                                        tracing::info!(
                                            cmd = ?entry.cmd,
                                            "command in progress, extending deadline up to 30s"
                                        );
                                    } else if ack.result == MavResult::MAV_RESULT_ACCEPTED {
                                        tracing::info!(
                                            source = %entry.opts.source,
                                            cmd = ?entry.cmd,
                                            params = ?entry.params,
                                            result = "ACCEPTED",
                                            "command accepted"
                                        );
                                        if let Some(cmd_entry) = in_flight.remove(&(ack.command as u16)) {
                                            let _ = cmd_entry.reply.send(Ok(MavResult::MAV_RESULT_ACCEPTED));
                                        }
                                    } else {
                                        // Wait 500 ms post-ACK for any arriving pre-arm STATUSTEXTs
                                        entry.ack_received = Some((ack.result, now));
                                        entry.next_deadline = now + Duration::from_millis(500);
                                    }
                                }
                            }
                            MavMessage::AUTOPILOT_VERSION(av) => {
                                let has_ftp = av
                                    .capabilities
                                    .contains(MavProtocolCapability::MAV_PROTOCOL_CAPABILITY_FTP);
                                ftp_capable_tx.send_replace(Some(has_ftp));
                                if pending_auto_pull_at.take().is_some() {
                                    let pc = auto_param_client.clone();
                                    tokio::spawn(async move {
                                        if let Err(e) = pc.pull_all().await {
                                            tracing::warn!(
                                                error = %e,
                                                "automatic parameter pull failed"
                                            );
                                        }
                                    });
                                }
                            }
                            MavMessage::FILE_TRANSFER_PROTOCOL(ftp_data) => {
                                let _ = ftp_rx_tx.send(ftp_data.clone());
                            }
                            _ => {}
                        }
                    }

                let is_active_vehicle_frame = vehicle
                    .as_ref()
                    .is_some_and(|v| v.identity.system_id == frame_sysid);

                if is_active_vehicle_frame
                    && let MavMessage::PARAM_VALUE(pv) = &frame.message
                {
                    if pending_auto_pull_at.take().is_some()
                        && let Some(v) = vehicle.as_ref().filter(|v| v.connected)
                        && let Err(e) = param_engine.start_pull(v.identity.clone(), &sender).await
                    {
                        tracing::warn!(error = %e, "automatic parameter pull failed to start");
                    }
                    param_engine.on_param_value(pv, &sender, &events).await;
                    params_loaded = param_engine.is_complete();
                    failsafe_danger = param_engine.failsafe_danger().await;
                    update_live_state(
                        &live_state_tx,
                        &vehicle,
                        armed,
                        custom_mode,
                        last_sig,
                        mavlink1_seen,
                        foreign_seen_at,
                        link_degraded,
                        allow_blocked_arm,
                        params_loaded,
                        failsafe_danger,
                    );
                }

                if is_active_vehicle_frame {
                    #[allow(deprecated)]
                    match &frame.message {
                        MavMessage::MISSION_REQUEST_INT(_)
                        | MavMessage::MISSION_REQUEST(_)
                        | MavMessage::MISSION_COUNT(_)
                        | MavMessage::MISSION_ITEM_INT(_)
                        | MavMessage::MISSION_ITEM(_)
                        | MavMessage::MISSION_ACK(_)
                        | MavMessage::MISSION_CURRENT(_)
                        | MavMessage::MISSION_ITEM_REACHED(_) => {
                            mission_engine.on_frame(&frame, &sender, &events).await;
                        }
                        _ => {}
                    }
                }

                // Calibration traffic is only trusted from our own vehicle (autopilot component).
                let from_our_vehicle = vehicle.as_ref().is_some_and(|v| {
                    u32::from(v.identity.system_id) == frame.header.system_id
                        && frame.header.component_id == 1
                });
                if from_our_vehicle {
                    match &frame.message {
                        MavMessage::COMMAND_LONG(cl)
                            if cl.command == MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS =>
                        {
                            calib_engine.on_accelcal_pos_from_vehicle(cl);
                        }
                        MavMessage::MAG_CAL_PROGRESS(p) => calib_engine.on_mag_cal_progress(p),
                        MavMessage::MAG_CAL_REPORT(r) => calib_engine.on_mag_cal_report(r),
                        MavMessage::COMPASSMOT_STATUS(s) => calib_engine.on_compassmot_status(s),
                        MavMessage::RC_CHANNELS(rc) => calib_engine.on_rc_channels(rc),
                        MavMessage::LOG_ENTRY(e) => log_engine.on_log_entry(e),
                        MavMessage::LOG_DATA(d) => {
                            let target = vehicle.as_ref().filter(|v| v.connected).map(|v| &v.identity);
                            log_engine.on_log_data(d, target, &sender).await;
                        }
                        _ => {}
                    }
                }

                for sec_ev in monitor.on_frame(&frame, now) {
                    match &sec_ev {
                        crate::security::SecurityEvent::ForeignGcs { .. }
                        | crate::security::SecurityEvent::ForeignCommand { .. } => {
                            foreign_seen_at = Some(now);
                        }
                        crate::security::SecurityEvent::LinkDegraded { .. } => {
                            link_degraded = true;
                        }
                        crate::security::SecurityEvent::LinkRecovered => {
                            link_degraded = false;
                        }
                        _ => {}
                    }
                    update_live_state(
                        &live_state_tx,
                        &vehicle,
                        armed,
                        custom_mode,
                        last_sig,
                        mavlink1_seen,
                        foreign_seen_at,
                        link_degraded,
                        allow_blocked_arm,
                        params_loaded,
                        failsafe_danger,
                    );
                    if events.send(ConnectionEvent::Security(sec_ev)).await.is_err() {
                        return;
                    }
                }

                if vehicle
                    .as_ref()
                    .is_none_or(|v| v.identity.system_id == frame_sysid)
                    && events
                        .send(ConnectionEvent::Message(Box::new(frame)))
                        .await
                        .is_err()
                {
                    return;
                }
            }

            _ = async {
                if let Some(d) = earliest_deadline {
                    tokio::time::sleep_until(d).await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                let now = Instant::now();
                let before_len = vehicles_map.len();
                vehicles_map.retain(|_, e| {
                    now.saturating_duration_since(e.summary.last_seen) < options.vehicle_timeout
                });
                if vehicles_map.len() != before_len {
                    publish_vehicles(&vehicles_tx, &vehicles_map);
                }
                if pending_auto_pull_at.is_some_and(|d| d <= now) {
                    pending_auto_pull_at = None;
                    if let Some(v) = vehicle.as_ref().filter(|v| v.connected)
                        && let Err(e) = param_engine.start_pull(v.identity.clone(), &sender).await
                    {
                        tracing::warn!(error = %e, "automatic parameter pull failed to start");
                    }
                }
                param_engine.check_deadlines(now, &sender, &events).await;
                mission_engine.check_deadlines(now, &sender).await;
                params_loaded = param_engine.is_complete();
                failsafe_danger = param_engine.failsafe_danger().await;
                let mut finished = Vec::new();
                for (&k, cmd) in in_flight.iter_mut() {
                    if cmd.next_deadline <= now {
                        if let Some((result, ack_at)) = cmd.ack_received {
                            let window_start = ack_at
                                .checked_sub(Duration::from_secs(2))
                                .unwrap_or(ack_at);
                            let window_end = ack_at + Duration::from_millis(500);
                            let mut reasons = Vec::new();
                            for (t, text) in &statustext_log {
                                if *t >= window_start && *t <= window_end && !reasons.contains(text) {
                                    reasons.push(text.clone());
                                }
                            }
                            tracing::info!(
                                source = %cmd.opts.source,
                                cmd = ?cmd.cmd,
                                params = ?cmd.params,
                                result = ?result,
                                reasons = ?reasons,
                                "command rejected"
                            );
                            finished.push((k, CommandError::Rejected { result, reasons }));
                        } else if cmd.confirmation < cmd.opts.retries && cmd.in_progress_until.is_none() {
                            cmd.confirmation += 1;
                            cmd.next_deadline = now + cmd.opts.timeout;
                            let resend_msg = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
                                target_system: cmd.target.system_id,
                                target_component: cmd.target.component_id,
                                command: cmd.cmd,
                                confirmation: cmd.confirmation,
                                param1: cmd.params[0],
                                param2: cmd.params[1],
                                param3: cmd.params[2],
                                param4: cmd.params[3],
                                param5: cmd.params[4],
                                param6: cmd.params[5],
                                param7: cmd.params[6],
                            });
                            tracing::info!(
                                source = %cmd.opts.source,
                                cmd = ?cmd.cmd,
                                confirmation = cmd.confirmation,
                                "command timeout, resending"
                            );
                            let _ = sender.send(&resend_msg).await;
                        } else {
                            tracing::info!(
                                source = %cmd.opts.source,
                                cmd = ?cmd.cmd,
                                params = ?cmd.params,
                                result = "TIMEOUT",
                                "command timed out"
                            );
                            finished.push((k, CommandError::Timeout));
                        }
                    }
                }
                // Reply after the loop: the oneshot sender must be moved out of the map.
                for (k, err) in finished {
                    if let Some(cmd) = in_flight.remove(&k) {
                        let _ = cmd.reply.send(Err(err));
                    }
                }
            }

            Some(cmd_msg) = cmd_rx.recv() => {
                match cmd_msg {
                    CommandTaskMsg::ExecuteCommandLong { cmd, params, opts, reply } => {
                        let target = match &vehicle {
                            Some(v) if v.connected => v.identity.clone(),
                            _ => {
                                let _ = reply.send(Err(CommandError::NoVehicle));
                                continue;
                            }
                        };
                        if in_flight.contains_key(&(cmd as u16)) {
                            let _ = reply.send(Err(CommandError::InvalidInput(format!(
                                "command {cmd:?} is already in-flight"
                            ))));
                            continue;
                        }
                        let msg = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
                            target_system: target.system_id,
                            target_component: target.component_id,
                            command: cmd,
                            confirmation: 0,
                            param1: params[0],
                            param2: params[1],
                            param3: params[2],
                            param4: params[3],
                            param5: params[4],
                            param6: params[5],
                            param7: params[6],
                        });
                        if let Err(err) = sender.send(&msg).await {
                            let _ = reply.send(Err(CommandError::Link(err)));
                            continue;
                        }
                        let now = Instant::now();
                        tracing::info!(
                            source = %opts.source,
                            cmd = ?cmd,
                            params = ?params,
                            "command sent"
                        );
                        let deadline = now + opts.timeout;
                        in_flight.insert(
                            cmd as u16,
                            InFlightCommand {
                                cmd,
                                params,
                                opts,
                                target,
                                confirmation: 0,
                                started_at: now,
                                next_deadline: deadline,
                                in_progress_until: None,
                                ack_received: None,
                                reply,
                            },
                        );
                    }
                    CommandTaskMsg::NoteModeRequest(mode) => {
                        monitor.note_own_mode_request(mode, Instant::now());
                    }
                    CommandTaskMsg::SetAllowBlockedArm(allow) => {
                        allow_blocked_arm = allow;
                        update_live_state(
                            &live_state_tx,
                            &vehicle,
                            armed,
                            custom_mode,
                            last_sig,
                            mavlink1_seen,
                            foreign_seen_at,
                            link_degraded,
                            allow_blocked_arm,
                            params_loaded,
                            failsafe_danger,
                        );
                    }
                    CommandTaskMsg::SetActiveVehicle { sysid, reply } => {
                        let now = Instant::now();
                        vehicles_map.retain(|_, e| {
                            now.saturating_duration_since(e.summary.last_seen)
                                < options.vehicle_timeout
                        });
                        publish_vehicles(&vehicles_tx, &vehicles_map);

                        let Some(entry) = vehicles_map.get(&sysid) else {
                            let _ = reply.send(Err(CommandError::InvalidInput(format!(
                                "vehicle #{sysid} not present"
                            ))));
                            continue;
                        };
                        if let Some(v) = vehicle
                            .as_ref()
                            .filter(|v| v.identity.system_id == sysid && v.connected)
                        {
                            let _ = reply.send(Ok(v.identity.clone()));
                            continue;
                        }

                        let new_identity = VehicleIdentity {
                            system_id: entry.summary.system_id,
                            component_id: entry.summary.component_id,
                            mav_type: entry.summary.mav_type,
                            autopilot: entry.summary.autopilot,
                        };
                        let last_seen = entry.summary.last_seen;
                        let entry_armed = entry.summary.armed;
                        let entry_custom_mode = entry.summary.custom_mode;
                        let entry_sig = entry.last_signature;

                        for (_, cmd) in in_flight.drain() {
                            let _ = cmd.reply.send(Err(CommandError::PreconditionFailed(
                                "active vehicle switched".to_string(),
                            )));
                        }
                        statustext_log.clear();
                        foreign_seen_at = None;
                        mavlink1_seen = false;
                        pending_auto_pull_at = None;
                        params_loaded = false;
                        failsafe_danger = false;

                        param_engine.reset().await;
                        mission_engine.reset();
                        calib_engine.reset();
                        log_engine.reset();
                        monitor.set_vehicle(sysid);

                        armed = entry_armed;
                        custom_mode = entry_custom_mode;
                        last_sig = entry_sig;
                        vehicle = Some(VehicleTrack {
                            identity: new_identity.clone(),
                            last_heartbeat: last_seen,
                            connected: true,
                            streams_requested_at: None,
                            stream_retries: 0,
                            attitude_seen: false,
                        });
                        ftp_target_tx.send_replace(Some(new_identity.clone()));
                        ftp_armed_tx.send_replace(armed);
                        ftp_capable_tx.send_replace(None);
                        update_live_state(
                            &live_state_tx,
                            &vehicle,
                            armed,
                            custom_mode,
                            last_sig,
                            mavlink1_seen,
                            foreign_seen_at,
                            link_degraded,
                            allow_blocked_arm,
                            params_loaded,
                            failsafe_danger,
                        );
                        tracing::info!(sysid, "switched active vehicle");
                        if events
                            .send(ConnectionEvent::VehicleConnected(new_identity.clone()))
                            .await
                            .is_err()
                        {
                            return;
                        }
                        if options.request_streams {
                            request_streams(&sender, &new_identity).await;
                            if let Some(v) = vehicle.as_mut() {
                                v.streams_requested_at = Some(Instant::now());
                            }
                        }
                        if options.auto_param_pull {
                            if options.request_streams {
                                pending_auto_pull_at = Some(Instant::now() + Duration::from_millis(300));
                            } else if let Err(e) =
                                param_engine.start_pull(new_identity.clone(), &sender).await
                            {
                                tracing::warn!(
                                    error = %e,
                                    "automatic parameter pull failed to start on switch"
                                );
                            }
                        }
                        let _ = reply.send(Ok(new_identity));
                    }
                }
            }

            Some(param_msg) = param_rx.recv() => {
                match param_msg {
                    crate::params::protocol::ParamTaskMsg::PullAll { reply } => {
                        let target = match &vehicle {
                            Some(v) if v.connected => v.identity.clone(),
                            _ => {
                                let _ = reply.send(Err(crate::params::ParamError::NoVehicle));
                                continue;
                            }
                        };
                        let res = param_engine.start_pull(target, &sender).await;
                        let _ = reply.send(res);
                    }
                    crate::params::protocol::ParamTaskMsg::ApplyFtpParams {
                        params,
                        duration_secs,
                        reply,
                    } => {
                        let target = match &vehicle {
                            Some(v) if v.connected => v.identity.clone(),
                            _ => {
                                let _ = reply.send(Err(crate::params::ParamError::NoVehicle));
                                continue;
                            }
                        };
                        param_engine
                            .apply_ftp_params(params, target.system_id, duration_secs, &events)
                            .await;
                        params_loaded = param_engine.is_complete();
                        failsafe_danger = param_engine.failsafe_danger().await;
                        update_live_state(
                            &live_state_tx,
                            &vehicle,
                            armed,
                            custom_mode,
                            last_sig,
                            mavlink1_seen,
                            foreign_seen_at,
                            link_degraded,
                            allow_blocked_arm,
                            params_loaded,
                            failsafe_danger,
                        );
                        let _ = reply.send(Ok(()));
                    }
                    crate::params::protocol::ParamTaskMsg::Set {
                        name,
                        value,
                        confirm_critical,
                        reply,
                    } => {
                        let target = match &vehicle {
                            Some(v) if v.connected => v.identity.clone(),
                            _ => {
                                let _ = reply.send(Err(crate::params::ParamError::NoVehicle));
                                continue;
                            }
                        };
                        param_engine
                            .start_set(name, value, confirm_critical, target, &sender, reply)
                            .await;
                    }
                }
            }

            Some(mission_msg) = mission_rx.recv() => {
                let target = match &vehicle {
                    Some(v) if v.connected => v.identity.clone(),
                    _ => {
                        match mission_msg {
                            crate::mission::protocol::MissionTaskMsg::Upload { reply, .. } => {
                                let _ = reply.send(Err(crate::mission::MissionError::NoVehicle));
                            }
                            crate::mission::protocol::MissionTaskMsg::Download { reply, .. } => {
                                let _ = reply.send(Err(crate::mission::MissionError::NoVehicle));
                            }
                            crate::mission::protocol::MissionTaskMsg::Clear { reply, .. } => {
                                let _ = reply.send(Err(crate::mission::MissionError::NoVehicle));
                            }
                        }
                        continue;
                    }
                };
                match mission_msg {
                    crate::mission::protocol::MissionTaskMsg::Upload {
                        mission_type,
                        items,
                        home,
                        reply,
                    } => {
                        mission_engine
                            .start_upload(target, mission_type, items, home, &sender, reply)
                            .await;
                    }
                    crate::mission::protocol::MissionTaskMsg::Download {
                        mission_type,
                        reply,
                    } => {
                        mission_engine
                            .start_download(target, mission_type, &sender, reply)
                            .await;
                    }
                    crate::mission::protocol::MissionTaskMsg::Clear {
                        mission_type,
                        reply,
                    } => {
                        mission_engine
                            .start_clear(target, mission_type, &sender, reply)
                            .await;
                    }
                }
            }

            Some(calib_msg) = calib_rx.recv() => {
                let target = vehicle.as_ref().filter(|v| v.connected).map(|v| &v.identity);
                calib_engine
                    .handle_task_msg(calib_msg, &sender, target)
                    .await;
            }

            Some(log_msg) = log_rx.recv() => {
                let target = vehicle.as_ref().filter(|v| v.connected).map(|v| &v.identity);
                log_engine.handle_task_msg(log_msg, target, &sender);
            }

            _ = heartbeat.tick() => {
                if let Err(err) = sender.send(&heartbeat_for(sender.source())).await {
                    tracing::warn!(%err, "failed to queue heartbeat");
                }
                let target = vehicle.as_ref().filter(|v| v.connected).map(|v| &v.identity);
                log_engine.tick(target, &sender).await;
                let current_stats = link.stats();
                stats.send_replace(current_stats);
                for sec_ev in monitor.on_stats(&current_stats, Instant::now()) {
                    match &sec_ev {
                        crate::security::SecurityEvent::LinkDegraded { .. } => {
                            link_degraded = true;
                        }
                        crate::security::SecurityEvent::LinkRecovered => {
                            link_degraded = false;
                        }
                        _ => {}
                    }
                    update_live_state(
                        &live_state_tx,
                        &vehicle,
                        armed,
                        custom_mode,
                        last_sig,
                        mavlink1_seen,
                        foreign_seen_at,
                        link_degraded,
                        allow_blocked_arm,
                        params_loaded,
                        failsafe_danger,
                    );
                    if events.send(ConnectionEvent::Security(sec_ev)).await.is_err() {
                        return;
                    }
                }

                if let Some(v) = vehicle.as_mut().filter(|v| v.connected && options.request_streams)
                    && !v.attitude_seen
                    && v.stream_retries < options.stream_max_retries
                    && v.streams_requested_at.is_some_and(|t| t.elapsed() >= options.stream_retry_after)
                {
                    v.stream_retries += 1;
                    tracing::info!(retry = v.stream_retries, "no ATTITUDE yet, re-requesting telemetry rates");
                    request_streams(&sender, &v.identity).await;
                    v.streams_requested_at = Some(Instant::now());
                }
            }

            _ = async { if let Some(d) = lost_deadline { sleep_until(d).await } }, if lost_deadline.is_some() => {
                // End the mutable borrow before update_live_state reads `vehicle`.
                let lost = vehicle.as_mut().map(|v| {
                    v.connected = false;
                    (v.identity.system_id, v.last_heartbeat.elapsed())
                });
                if let Some((lost_sysid, silent_for)) = lost {
                    vehicles_map.remove(&lost_sysid);
                    publish_vehicles(&vehicles_tx, &vehicles_map);
                    tracing::warn!(sysid = lost_sysid, ?silent_for, "vehicle lost");
                    ftp_target_tx.send_replace(None);
                    ftp_armed_tx.send_replace(false);
                    ftp_capable_tx.send_replace(None);
                    pending_auto_pull_at = None;
                    update_live_state(
                        &live_state_tx,
                        &vehicle,
                        false,
                        custom_mode,
                        last_sig,
                        mavlink1_seen,
                        foreign_seen_at,
                        link_degraded,
                        allow_blocked_arm,
                        params_loaded,
                        failsafe_danger,
                    );
                    if events
                        .send(ConnectionEvent::VehicleLost { system_id: lost_sysid, silent_for })
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{MavHeader, decode_datagram, encode_v2};
    use mavlink::dialects::ardupilotmega::{MavParamType, PARAM_VALUE_DATA};
    use tokio::net::UdpSocket;

    fn vehicle_heartbeat() -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        })
    }

    fn fast_options() -> ConnectionOptions {
        ConnectionOptions {
            heartbeat_interval: Duration::from_millis(50),
            vehicle_timeout: Duration::from_millis(300),
            request_streams: true,
            stream_retry_after: Duration::from_secs(60),
            stream_max_retries: 0,
            monitor: crate::security::MonitorConfig::default(),
            allow_blocked_arm: false,
            auto_param_pull: false,
            tlog: None,
            ftp_capability_wait: Duration::ZERO,
        }
    }

    /// A fake autopilot on a UDP socket that talks to the GCS's listening port.
    struct FakeVehicle {
        socket: UdpSocket,
        gcs: std::net::SocketAddr,
        seq: u8,
        signer: Option<crate::security::Signer>,
        system_id: u8,
        component_id: u8,
    }

    impl FakeVehicle {
        async fn new(gcs: std::net::SocketAddr) -> Self {
            Self {
                socket: UdpSocket::bind("127.0.0.1:0").await.unwrap(),
                gcs,
                seq: 0,
                signer: None,
                system_id: 1,
                component_id: 1,
            }
        }

        async fn send(&mut self, msg: &MavMessage) {
            let header = MavHeader {
                system_id: u32::from(self.system_id),
                component_id: self.component_id,
                sequence: self.seq,
            };
            self.seq = self.seq.wrapping_add(1);
            let bytes = match &self.signer {
                Some(s) => crate::link::encode_v2_signed(header, msg, s).unwrap(),
                None => encode_v2(header, msg).unwrap(),
            };
            self.socket.send_to(&bytes, self.gcs).await.unwrap();
        }

        /// Signature check results of everything the GCS sends us for `dur`.
        async fn collect_checked(
            &self,
            dur: Duration,
        ) -> Vec<Result<crate::security::Signature, RejectReason>> {
            let mut out = Vec::new();
            let mut buf = vec![0u8; 2048];
            let deadline = Instant::now() + dur;
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for raw in crate::link::codec_raw_packets_for_tests(&buf[..n]) {
                    out.push(crate::security::check(&raw, self.signer.as_ref()));
                }
            }
            out
        }

        /// Collect everything the GCS sends us for `dur`.
        async fn collect(&self, dur: Duration) -> Vec<MavMessage> {
            let mut out = Vec::new();
            let mut buf = vec![0u8; 2048];
            let deadline = Instant::now() + dur;
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f {
                        out.push(f.message);
                    }
                }
            }
            out
        }

        async fn wait_for_msg<F>(&self, pred: F, dur: Duration) -> Option<MavMessage>
        where
            F: Fn(&MavMessage) -> bool,
        {
            let deadline = Instant::now() + dur;
            let mut buf = vec![0u8; 2048];
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f
                        && pred(&f.message)
                    {
                        return Some(f.message);
                    }
                }
            }
            None
        }
    }

    async fn next_non_message(conn: &mut Connection) -> ConnectionEvent {
        loop {
            let ev = tokio::time::timeout(Duration::from_secs(5), conn.next_event())
                .await
                .expect("timed out waiting for event")
                .expect("connection closed");
            if !matches!(ev, ConnectionEvent::Message(_)) {
                return ev;
            }
        }
    }

    async fn open_local() -> Connection {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        Connection::start(link, fast_options())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn detects_vehicle_requests_streams_and_heartbeats() {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let mut conn = Connection::start(link, fast_options());
        let mut vehicle = FakeVehicle::new(addr).await;

        vehicle.send(&vehicle_heartbeat()).await;
        match next_non_message(&mut conn).await {
            ConnectionEvent::VehicleConnected(id) => {
                assert_eq!(id.system_id, 1);
                assert_eq!(id.mav_type, MavType::MAV_TYPE_QUADROTOR);
            }
            other => panic!("expected VehicleConnected, got {other:?}"),
        }

        let received = vehicle.collect(Duration::from_millis(250)).await;
        let gcs_heartbeats = received
            .iter()
            .filter(
                |m| matches!(m, MavMessage::HEARTBEAT(hb) if hb.mavtype == MavType::MAV_TYPE_GCS),
            )
            .count();
        assert!(
            gcs_heartbeats >= 2,
            "expected periodic GCS heartbeats, got {gcs_heartbeats}"
        );

        let requested: Vec<u32> = received
            .iter()
            .filter_map(|m| match m {
                MavMessage::COMMAND_LONG(c)
                    if c.command == MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL =>
                {
                    assert_eq!(c.target_system, 1);
                    Some(c.param1 as u32)
                }
                _ => None,
            })
            .collect();
        for (id, _) in DEFAULT_STREAM_RATES {
            assert!(requested.contains(id), "missing interval request for {id}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reports_loss_and_reconnect() {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let mut conn = Connection::start(link, fast_options());
        let mut vehicle = FakeVehicle::new(addr).await;

        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        match next_non_message(&mut conn).await {
            ConnectionEvent::VehicleLost {
                system_id,
                silent_for,
            } => {
                assert_eq!(system_id, 1);
                assert!(silent_for >= Duration::from_millis(300));
            }
            other => panic!("expected VehicleLost, got {other:?}"),
        }

        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gcs_heartbeats_do_not_count_as_vehicle() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut other_gcs = FakeVehicle::new(addr).await;
        other_gcs.send(&gcs_heartbeat()).await;
        let mut saw_message = false;
        let mut saw_foreign = false;
        for _ in 0..2 {
            let ev = tokio::time::timeout(Duration::from_secs(2), conn.next_event())
                .await
                .unwrap()
                .unwrap();
            match ev {
                ConnectionEvent::Message(_) => saw_message = true,
                ConnectionEvent::Security(crate::security::SecurityEvent::ForeignGcs {
                    ..
                }) => {
                    saw_foreign = true;
                }
                other => panic!("unexpected event {other:?}"),
            }
        }
        assert!(saw_message && saw_foreign);
        let next = tokio::time::timeout(Duration::from_millis(400), conn.next_event()).await;
        assert!(next.is_err(), "unexpected event {next:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn stats_count_received_packets() {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let mut conn = Connection::start(link, fast_options());
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        vehicle.seq = vehicle.seq.wrapping_add(2);
        vehicle.send(&vehicle_heartbeat()).await;
        let _ = next_non_message(&mut conn).await;
        tokio::time::sleep(Duration::from_millis(150)).await;
        let s = conn.stats();
        assert_eq!(s.rx_packets, 2);
        assert_eq!(s.lost_packets, 2);
        assert!(s.tx_packets >= 1);
    }

    use crate::security::{Signer, SigningKey};

    async fn open_signed(passphrase: &str) -> Connection {
        let key = SigningKey::from_passphrase(passphrase).unwrap();
        Connection::open_with(
            "udp:127.0.0.1:0".parse().unwrap(),
            LinkOptions {
                signer: Some(Signer::new(&key, 0)),
                ..Default::default()
            },
            fast_options(),
        )
        .await
        .unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn signed_link_rejects_unsigned_vehicle_and_alerts() {
        let mut conn = open_signed("team").await;
        assert!(conn.is_signing());
        let mut vehicle = FakeVehicle::new(conn.local_addr().unwrap()).await;
        for _ in 0..3 {
            vehicle.send(&vehicle_heartbeat()).await;
        }
        match next_non_message(&mut conn).await {
            ConnectionEvent::SecurityAlert(a) => {
                assert_eq!(a.reason, RejectReason::Unsigned);
                assert_eq!(a.system_id, 1);
                assert_eq!(a.last_message_id, 0);
            }
            other => panic!("expected SecurityAlert, got {other:?}"),
        }
        let next = tokio::time::timeout(Duration::from_millis(400), conn.next_event()).await;
        assert!(next.is_err(), "unexpected event {next:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(conn.stats().rejected_unsigned, 3);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn signed_link_rejects_wrong_key() {
        let mut conn = open_signed("team").await;
        let mut vehicle = FakeVehicle::new(conn.local_addr().unwrap()).await;
        vehicle.signer = Some(Signer::new(
            &SigningKey::from_passphrase("attacker").unwrap(),
            0,
        ));
        vehicle.send(&vehicle_heartbeat()).await;
        match next_non_message(&mut conn).await {
            ConnectionEvent::SecurityAlert(a) => assert_eq!(a.reason, RejectReason::BadSignature),
            other => panic!("expected SecurityAlert, got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn signed_link_with_matching_key_connects_and_signs_outgoing() {
        let mut conn = open_signed("team").await;
        let mut vehicle = FakeVehicle::new(conn.local_addr().unwrap()).await;
        vehicle.signer = Some(Signer::new(
            &SigningKey::from_passphrase("team").unwrap(),
            7,
        ));
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));
        let checked = vehicle.collect_checked(Duration::from_millis(200)).await;
        assert!(!checked.is_empty());
        assert!(
            checked.iter().all(|c| *c == Ok(Signature::Verified)),
            "every GCS packet must carry a valid signature: {checked:?}"
        );
    }

    #[test]
    fn alert_throttle_counts_between_alerts() {
        let rejected = RejectedFrame {
            header: MavHeader {
                system_id: 9,
                component_id: 190,
                sequence: 0,
            },
            message_id: 76,
            version: mavlink::MavlinkVersion::V2,
            reason: RejectReason::Unsigned,
        };
        let mut t = AlertThrottle::default();
        let t0 = Instant::now();
        assert_eq!(t.on_rejected(&rejected, t0).map(|a| a.count), Some(1));
        assert!(
            t.on_rejected(&rejected, t0 + Duration::from_secs(1))
                .is_none()
        );
        assert!(
            t.on_rejected(&rejected, t0 + Duration::from_secs(2))
                .is_none()
        );
        let again = t.on_rejected(&rejected, t0 + ALERT_REPEAT).unwrap();
        assert_eq!(again.count, 3);
        assert_eq!(again.last_message_id, 76);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn foreign_gcs_heartbeat_emits_security_event() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut other_gcs = FakeVehicle::new(addr).await;
        other_gcs.system_id = 255;
        other_gcs.component_id = 190;
        other_gcs.send(&gcs_heartbeat()).await;

        match next_non_message(&mut conn).await {
            ConnectionEvent::Security(crate::security::SecurityEvent::ForeignGcs {
                system_id,
                component_id,
            }) => {
                assert_eq!(system_id, 255);
                assert_eq!(component_id, 190);
            }
            other => panic!("expected Security(ForeignGcs), got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn foreign_command_long_emits_security_event() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        let mut other_gcs = FakeVehicle::new(addr).await;
        other_gcs.system_id = 255;
        other_gcs.component_id = 190;
        let cmd = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
            target_system: 1,
            target_component: 1,
            command: MavCmd::MAV_CMD_DO_SET_MODE,
            confirmation: 0,
            param1: 4.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            param5: 0.0,
            param6: 0.0,
            param7: 0.0,
        });
        other_gcs.send(&cmd).await;

        match next_non_message(&mut conn).await {
            ConnectionEvent::Security(crate::security::SecurityEvent::ForeignCommand {
                system_id,
                component_id,
                message_id,
                command,
                count,
            }) => {
                assert_eq!(system_id, 255);
                assert_eq!(component_id, 190);
                assert_eq!(message_id, 76);
                assert_eq!(command, Some(176));
                assert_eq!(count, 1);
            }
            other => panic!("expected Security(ForeignCommand), got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn vehicle_mode_change_emits_mode_changed() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        let mut hb4 = vehicle_heartbeat();
        if let MavMessage::HEARTBEAT(ref mut d) = hb4 {
            d.custom_mode = 4;
        }
        vehicle.send(&hb4).await;

        match next_non_message(&mut conn).await {
            ConnectionEvent::Security(crate::security::SecurityEvent::ModeChanged {
                from,
                to,
                expected,
            }) => {
                assert_eq!(from, 0);
                assert_eq!(to, 4);
                assert!(!expected);
            }
            other => panic!("expected Security(ModeChanged), got {other:?}"),
        }
    }

    fn param_value_msg(
        name: &str,
        value: f32,
        index: u16,
        count: u16,
        param_type: MavParamType,
    ) -> MavMessage {
        MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
            param_value: value,
            param_count: count,
            param_index: index,
            param_id: crate::params::str_to_param_id(name).into(),
            param_type,
        })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_param_full_pull() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        let params = conn.params();
        let pull_task = tokio::spawn(async move { params.pull_all().await });

        // Vehicle waits for PARAM_REQUEST_LIST
        let req_list = vehicle
            .collect(Duration::from_millis(500))
            .await
            .into_iter()
            .any(|m| matches!(m, MavMessage::PARAM_REQUEST_LIST(_)));
        assert!(req_list, "expected PARAM_REQUEST_LIST from GCS");

        // Send 2 params
        vehicle
            .send(&param_value_msg(
                "ARMING_CHECK",
                1.0,
                0,
                2,
                MavParamType::MAV_PARAM_TYPE_UINT8,
            ))
            .await;
        vehicle
            .send(&param_value_msg(
                "RTL_ALT",
                1500.0,
                1,
                2,
                MavParamType::MAV_PARAM_TYPE_REAL32,
            ))
            .await;

        let res = pull_task.await.unwrap();
        assert!(res.is_ok(), "pull should succeed: {res:?}");

        assert_eq!(
            conn.params().status(),
            crate::params::ParamPullStatus::Complete { total: 2 }
        );

        let rtl = conn
            .params()
            .get("RTL_ALT")
            .await
            .expect("RTL_ALT should exist");
        assert_eq!(rtl.value, 1500.0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_param_pull_dropped_indices_recovered() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        let params = conn.params();
        let pull_task = tokio::spawn(async move { params.pull_all().await });

        // Wait for the initial PARAM_REQUEST_LIST so pull_task is active
        let req_list = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::PARAM_REQUEST_LIST(_)),
                Duration::from_secs(2),
            )
            .await;
        assert!(req_list.is_some(), "expected PARAM_REQUEST_LIST from GCS");

        // Send index 0, drop index 1 (count 2)
        vehicle
            .send(&param_value_msg(
                "ARMING_CHECK",
                1.0,
                0,
                2,
                MavParamType::MAV_PARAM_TYPE_UINT8,
            ))
            .await;

        // Wait for 3s silence timeout and PARAM_REQUEST_READ
        let read_msg = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::PARAM_REQUEST_READ(r) if r.param_index == 1),
                Duration::from_secs(5),
            )
            .await;
        assert!(
            read_msg.is_some(),
            "expected PARAM_REQUEST_READ for index 1"
        );

        // Supply missing param
        vehicle
            .send(&param_value_msg(
                "RTL_ALT",
                1500.0,
                1,
                2,
                MavParamType::MAV_PARAM_TYPE_REAL32,
            ))
            .await;

        let res = pull_task.await.unwrap();
        assert!(res.is_ok());
        assert_eq!(
            conn.params().status(),
            crate::params::ParamPullStatus::Complete { total: 2 }
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_param_set_ok() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        // Pre-populate param
        vehicle
            .send(&param_value_msg(
                "RTL_ALT",
                1500.0,
                0,
                1,
                MavParamType::MAV_PARAM_TYPE_REAL32,
            ))
            .await;
        tokio::time::sleep(Duration::from_millis(50)).await;

        let params = conn.params();
        let set_task = tokio::spawn(async move { params.set("RTL_ALT", 1800.0, false).await });

        // Vehicle receives PARAM_SET
        let msgs = vehicle.collect(Duration::from_millis(500)).await;
        let found_set = msgs.into_iter().any(|m| {
            if let MavMessage::PARAM_SET(s) = m {
                crate::params::param_id_to_str(&s.param_id) == "RTL_ALT" && s.param_value == 1800.0
            } else {
                false
            }
        });
        assert!(found_set, "vehicle should receive PARAM_SET with 1800.0");

        // Echo updated value
        vehicle
            .send(&param_value_msg(
                "RTL_ALT",
                1800.0,
                0,
                1,
                MavParamType::MAV_PARAM_TYPE_REAL32,
            ))
            .await;

        let res = set_task.await.unwrap();
        assert!(res.is_ok());
        assert_eq!(res.unwrap().value, 1800.0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_param_set_mismatch() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        vehicle
            .send(&param_value_msg(
                "RTL_ALT",
                1500.0,
                0,
                1,
                MavParamType::MAV_PARAM_TYPE_REAL32,
            ))
            .await;
        tokio::time::sleep(Duration::from_millis(50)).await;

        let params = conn.params();
        let set_task = tokio::spawn(async move { params.set("RTL_ALT", 1800.0, false).await });

        let _ = vehicle.collect(Duration::from_millis(200)).await;

        // Vehicle rejects by echoing old value 1500.0
        vehicle
            .send(&param_value_msg(
                "RTL_ALT",
                1500.0,
                0,
                1,
                MavParamType::MAV_PARAM_TYPE_REAL32,
            ))
            .await;

        let res = set_task.await.unwrap();
        match res {
            Err(crate::params::ParamError::Mismatch {
                requested, actual, ..
            }) => {
                assert_eq!(requested, 1800.0);
                assert_eq!(actual, 1500.0);
            }
            other => panic!("expected Mismatch error, got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_param_set_timeout() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        vehicle
            .send(&param_value_msg(
                "RTL_ALT",
                1500.0,
                0,
                1,
                MavParamType::MAV_PARAM_TYPE_REAL32,
            ))
            .await;
        tokio::time::sleep(Duration::from_millis(50)).await;

        let params = conn.params();
        let set_task = tokio::spawn(async move { params.set("RTL_ALT", 1800.0, false).await });

        // Vehicle ignores all PARAM_SET messages for 3.5s (3 tries: initial + 2 retries)
        let _ = vehicle.collect(Duration::from_millis(3500)).await;

        let res = set_task.await.unwrap();
        assert!(matches!(res, Err(crate::params::ParamError::Timeout(_))));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_param_protected_rejected_without_confirm() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        vehicle
            .send(&param_value_msg(
                "ARMING_CHECK",
                1.0,
                0,
                1,
                MavParamType::MAV_PARAM_TYPE_UINT8,
            ))
            .await;
        tokio::time::sleep(Duration::from_millis(50)).await;

        // 1. Without confirm: rejected immediately
        let err = conn
            .params()
            .set("ARMING_CHECK", 0.0, false)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            crate::params::ParamError::ProtectedWithoutConfirm(_)
        ));

        // 2. With confirm: sent
        let params = conn.params();
        let set_task = tokio::spawn(async move { params.set("ARMING_CHECK", 0.0, true).await });

        let msgs = vehicle.collect(Duration::from_millis(500)).await;
        assert!(msgs.iter().any(|m| matches!(m, MavMessage::PARAM_SET(_))));

        vehicle
            .send(&param_value_msg(
                "ARMING_CHECK",
                0.0,
                0,
                1,
                MavParamType::MAV_PARAM_TYPE_UINT8,
            ))
            .await;
        assert!(set_task.await.unwrap().is_ok());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_param_external_change_event() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        // Initial value
        vehicle
            .send(&param_value_msg(
                "ARMING_CHECK",
                1.0,
                0,
                1,
                MavParamType::MAV_PARAM_TYPE_UINT8,
            ))
            .await;
        tokio::time::sleep(Duration::from_millis(50)).await;

        // Unsolicited external change from vehicle
        vehicle
            .send(&param_value_msg(
                "ARMING_CHECK",
                0.0,
                0,
                1,
                MavParamType::MAV_PARAM_TYPE_UINT8,
            ))
            .await;

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut saw_param_changed = false;
        let mut saw_ext_change = false;

        while let Ok(Some(ev)) = tokio::time::timeout_at(deadline, conn.next_event()).await {
            if let ConnectionEvent::Param(crate::params::ParamEvent::ParamChanged {
                name,
                new,
                source,
                ..
            }) = &ev
                && name == "ARMING_CHECK"
                && *new == 0.0
                && *source == crate::params::ParamChangeSource::External
            {
                saw_param_changed = true;
            } else if let ConnectionEvent::Param(crate::params::ParamEvent::ExternalParamChange {
                name,
                is_protected,
            }) = &ev
                && name == "ARMING_CHECK"
                && *is_protected
            {
                saw_ext_change = true;
            }
            if saw_param_changed && saw_ext_change {
                break;
            }
        }

        assert!(saw_param_changed, "expected ParamChanged event");
        assert!(saw_ext_change, "expected ExternalParamChange event");
    }

    use mavlink::dialects::ardupilotmega::{
        MISSION_ACK_DATA, MISSION_COUNT_DATA, MISSION_ITEM_INT_DATA, MISSION_REQUEST_INT_DATA,
        MavFrame, MavMissionResult, MavMissionType,
    };

    async fn setup_test_conn(allow_blocked_arm: bool) -> (Connection, FakeVehicle) {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let conn = Connection::start(
            link,
            ConnectionOptions {
                allow_blocked_arm,
                ..fast_options()
            },
        );
        let vehicle = FakeVehicle::new(addr).await;
        (conn, vehicle)
    }

    async fn wait_vehicle_connected(conn: &mut Connection, vehicle: &mut FakeVehicle) {
        vehicle.send(&vehicle_heartbeat()).await;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let ev = tokio::time::timeout_at(deadline, conn.next_event())
                .await
                .expect("timeout waiting for vehicle")
                .expect("link closed");
            if matches!(ev, ConnectionEvent::VehicleConnected(_)) {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    fn mission_ack_msg(result: MavMissionResult, m_type: MavMissionType) -> MavMessage {
        MavMessage::MISSION_ACK(MISSION_ACK_DATA {
            target_system: 255,
            target_component: 0,
            mavtype: result,
            mission_type: m_type,
            opaque_id: 0,
        })
    }

    fn mission_count_msg(count: u16, m_type: MavMissionType) -> MavMessage {
        MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
            target_system: 255,
            target_component: 0,
            count,
            mission_type: m_type,
            opaque_id: 0,
        })
    }

    fn mission_request_int_msg(seq: u16, m_type: MavMissionType) -> MavMessage {
        MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
            target_system: 255,
            target_component: 0,
            seq,
            mission_type: m_type,
        })
    }

    fn mission_item_int_msg(
        seq: u16,
        cmd: MavCmd,
        lat: f64,
        lon: f64,
        alt: f32,
        m_type: MavMissionType,
    ) -> MavMessage {
        MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
            target_system: 255,
            target_component: 0,
            seq,
            frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            command: cmd,
            current: 0,
            autocontinue: 1,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat * 1e7).round() as i32,
            y: (lon * 1e7).round() as i32,
            z: alt,
            mission_type: m_type,
        })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_mission_upload_ok() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let missions = conn.missions();

        let items = vec![
            crate::mission::MissionItem::waypoint(1, 41.01, 29.01, 25.0),
            crate::mission::MissionItem::waypoint(2, 41.02, 29.02, 30.0),
        ];

        let upload_task = tokio::spawn(async move {
            missions
                .upload(
                    crate::mission::MissionType::Mission,
                    items,
                    Some((41.0, 29.0, 50.0)),
                    true,
                )
                .await
        });

        // 1. Vehicle receives MISSION_COUNT (3: home + 2 wps)
        let count_msg = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_COUNT(_)),
                Duration::from_millis(1000),
            )
            .await
            .expect("vehicle did not receive MISSION_COUNT");
        if let MavMessage::MISSION_COUNT(c) = count_msg {
            assert_eq!(c.count, 3);
            assert_eq!(c.mission_type, MavMissionType::MAV_MISSION_TYPE_MISSION);
        }

        // 2. Vehicle requests seq 0 (home)
        vehicle
            .send(&mission_request_int_msg(
                0,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;
        let item0_msg = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_ITEM_INT(it) if it.seq == 0),
                Duration::from_millis(1000),
            )
            .await
            .expect("vehicle did not receive item 0");
        if let MavMessage::MISSION_ITEM_INT(it) = item0_msg {
            assert_eq!(it.seq, 0);
            assert_eq!(it.x, 410000000);
            assert_eq!(it.y, 290000000);
        }

        // 3. Vehicle requests seq 1
        vehicle
            .send(&mission_request_int_msg(
                1,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;
        let item1_msg = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_ITEM_INT(it) if it.seq == 1),
                Duration::from_millis(1000),
            )
            .await
            .expect("vehicle did not receive item 1");
        if let MavMessage::MISSION_ITEM_INT(it) = item1_msg {
            assert_eq!(it.seq, 1);
            assert_eq!(it.x, 410100000);
        }

        // 4. Vehicle requests seq 2
        vehicle
            .send(&mission_request_int_msg(
                2,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;
        let item2_msg = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_ITEM_INT(it) if it.seq == 2),
                Duration::from_millis(1000),
            )
            .await
            .expect("vehicle did not receive item 2");
        if let MavMessage::MISSION_ITEM_INT(it) = item2_msg {
            assert_eq!(it.seq, 2);
            assert_eq!(it.x, 410200000);
        }

        // 5. Vehicle sends MISSION_ACK(ACCEPTED)
        vehicle
            .send(&mission_ack_msg(
                MavMissionResult::MAV_MISSION_ACCEPTED,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        let res = upload_task.await.unwrap();
        assert!(res.is_ok(), "upload failed: {res:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_mission_upload_retry_on_dropped_request() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let missions = conn.missions();

        let items = vec![crate::mission::MissionItem::waypoint(1, 41.01, 29.01, 25.0)];

        let upload_task = tokio::spawn(async move {
            missions
                .upload(
                    crate::mission::MissionType::Mission,
                    items,
                    Some((41.0, 29.0, 50.0)),
                    true,
                )
                .await
        });

        // Vehicle receives MISSION_COUNT (2 items)
        let _ = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_COUNT(_)),
                Duration::from_millis(1000),
            )
            .await
            .expect("MISSION_COUNT not received");

        // Request seq 0
        vehicle
            .send(&mission_request_int_msg(
                0,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        // Vehicle receives item 0, but ignores it (simulating drop)
        let _ = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_ITEM_INT(it) if it.seq == 0),
                Duration::from_millis(1000),
            )
            .await
            .expect("item 0 not received");

        // Wait for retry timeout (1.5 s)
        let retry_item = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_ITEM_INT(it) if it.seq == 0),
                Duration::from_millis(2500),
            )
            .await
            .expect("retry of item 0 not received");
        if let MavMessage::MISSION_ITEM_INT(it) = retry_item {
            assert_eq!(it.seq, 0);
        }

        // Now request seq 1
        vehicle
            .send(&mission_request_int_msg(
                1,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;
        let _ = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_ITEM_INT(it) if it.seq == 1),
                Duration::from_millis(1000),
            )
            .await
            .expect("item 1 not received");

        // Vehicle accepts
        vehicle
            .send(&mission_ack_msg(
                MavMissionResult::MAV_MISSION_ACCEPTED,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        let res = upload_task.await.unwrap();
        assert!(res.is_ok());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_mission_upload_nack_surfaces() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let missions = conn.missions();

        let items = vec![crate::mission::MissionItem::waypoint(1, 41.01, 29.01, 25.0)];

        let upload_task = tokio::spawn(async move {
            missions
                .upload(
                    crate::mission::MissionType::Mission,
                    items,
                    Some((41.0, 29.0, 50.0)),
                    true,
                )
                .await
        });

        // Vehicle receives MISSION_COUNT and responds with NO_SPACE
        let _ = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_COUNT(_)),
                Duration::from_millis(1000),
            )
            .await
            .expect("MISSION_COUNT not received");

        vehicle
            .send(&mission_ack_msg(
                MavMissionResult::MAV_MISSION_NO_SPACE,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        let res = upload_task.await.unwrap();
        assert!(res.is_err());
        let err_msg = res.unwrap_err().to_string();
        assert!(
            err_msg.contains("hafızasında yer yok"),
            "expected Turkish NO_SPACE message, got: {err_msg}"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_mission_download_ok() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let missions = conn.missions();

        let dl_task = tokio::spawn(async move {
            missions
                .download(crate::mission::MissionType::Mission)
                .await
        });

        // 1. Vehicle receives MISSION_REQUEST_LIST
        let _ = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_REQUEST_LIST(_)),
                Duration::from_millis(1000),
            )
            .await
            .expect("MISSION_REQUEST_LIST not received");

        // 2. Vehicle sends count = 2
        vehicle
            .send(&mission_count_msg(
                2,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        // 3. Vehicle receives MISSION_REQUEST_INT(0)
        let req0 = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_REQUEST_INT(r) if r.seq == 0),
                Duration::from_millis(1000),
            )
            .await
            .expect("MISSION_REQUEST_INT(0) not received");
        assert!(matches!(req0, MavMessage::MISSION_REQUEST_INT(_)));

        // 4. Vehicle sends item 0
        vehicle
            .send(&mission_item_int_msg(
                0,
                MavCmd::MAV_CMD_NAV_WAYPOINT,
                41.0,
                29.0,
                50.0,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        // 5. Vehicle receives MISSION_REQUEST_INT(1)
        let _ = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_REQUEST_INT(r) if r.seq == 1),
                Duration::from_millis(1000),
            )
            .await
            .expect("MISSION_REQUEST_INT(1) not received");

        // 6. Vehicle sends item 1
        vehicle
            .send(&mission_item_int_msg(
                1,
                MavCmd::MAV_CMD_NAV_WAYPOINT,
                41.01,
                29.01,
                30.0,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        // 7. Vehicle receives final MISSION_ACK(ACCEPTED)
        let ack_msg = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_ACK(_)),
                Duration::from_millis(1000),
            )
            .await
            .expect("MISSION_ACK not received");
        if let MavMessage::MISSION_ACK(ack) = ack_msg {
            assert_eq!(ack.mavtype, MavMissionResult::MAV_MISSION_ACCEPTED);
        }

        let res = dl_task.await.unwrap();
        assert!(res.is_ok());
        let items = res.unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].seq, 0);
        assert_eq!(items[1].seq, 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_mission_download_missing_item_retry() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let missions = conn.missions();

        let dl_task = tokio::spawn(async move {
            missions
                .download(crate::mission::MissionType::Mission)
                .await
        });

        let _ = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_REQUEST_LIST(_)),
                Duration::from_millis(1000),
            )
            .await
            .expect("MISSION_REQUEST_LIST not received");

        vehicle
            .send(&mission_count_msg(
                1,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        // First request for seq 0 received, vehicle ignores it
        let _ = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_REQUEST_INT(r) if r.seq == 0),
                Duration::from_millis(1000),
            )
            .await
            .expect("initial request for 0");

        // Wait for retry
        let _ = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_REQUEST_INT(r) if r.seq == 0),
                Duration::from_millis(2500),
            )
            .await
            .expect("retried request for 0");

        // Answer with item 0
        vehicle
            .send(&mission_item_int_msg(
                0,
                MavCmd::MAV_CMD_NAV_WAYPOINT,
                41.0,
                29.0,
                30.0,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        let res = dl_task.await.unwrap();
        assert!(res.is_ok());
        assert_eq!(res.unwrap().len(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn companion_identity_heartbeat_and_header() {
        let link = Link::open_with(
            "udp:127.0.0.1:0".parse().unwrap(),
            LinkOptions {
                source: SourceIdentity::companion(7),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let addr = link.local_addr().unwrap();
        let _conn = Connection::start(
            link,
            ConnectionOptions {
                request_streams: false,
                auto_param_pull: false,
                ..fast_options()
            },
        );
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;

        let mut buf = vec![0u8; 2048];
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        let mut matched = false;
        while let Ok(Ok((n, _))) =
            tokio::time::timeout_at(deadline, vehicle.socket.recv_from(&mut buf)).await
        {
            for (hdr, frame) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                if let Some(frame) = frame
                    && let MavMessage::HEARTBEAT(hb) = frame.message
                {
                    assert_eq!(hdr.system_id, 7);
                    assert_eq!(hdr.component_id, 191);
                    assert_eq!(hb.mavtype, MavType::MAV_TYPE_ONBOARD_CONTROLLER);
                    matched = true;
                    break;
                }
            }
            if matched {
                break;
            }
        }
        assert!(
            matched,
            "expected companion heartbeat with sysid=7, compid=191"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_mission_clear_ok() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let missions = conn.missions();

        let clear_task =
            tokio::spawn(async move { missions.clear(crate::mission::MissionType::Mission).await });

        let clear_msg = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_CLEAR_ALL(_)),
                Duration::from_millis(1000),
            )
            .await
            .expect("MISSION_CLEAR_ALL not received");
        if let MavMessage::MISSION_CLEAR_ALL(c) = clear_msg {
            assert_eq!(c.mission_type, MavMissionType::MAV_MISSION_TYPE_MISSION);
        }

        vehicle
            .send(&mission_ack_msg(
                MavMissionResult::MAV_MISSION_ACCEPTED,
                MavMissionType::MAV_MISSION_TYPE_MISSION,
            ))
            .await;

        let res = clear_task.await.unwrap();
        assert!(res.is_ok());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_mission_fence_and_rally_types() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let missions = conn.missions();

        // Fence clear
        let fence_task = tokio::spawn({
            let m = missions.clone();
            async move { m.clear(crate::mission::MissionType::Fence).await }
        });

        let msg = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_CLEAR_ALL(c) if c.mission_type == MavMissionType::MAV_MISSION_TYPE_FENCE),
                Duration::from_millis(1000),
            )
            .await
            .expect("Fence CLEAR_ALL");
        assert!(matches!(msg, MavMessage::MISSION_CLEAR_ALL(_)));

        vehicle
            .send(&mission_ack_msg(
                MavMissionResult::MAV_MISSION_ACCEPTED,
                MavMissionType::MAV_MISSION_TYPE_FENCE,
            ))
            .await;
        assert!(fence_task.await.unwrap().is_ok());

        // Rally clear
        let rally_task = tokio::spawn({
            let m = missions.clone();
            async move { m.clear(crate::mission::MissionType::Rally).await }
        });

        let msg2 = vehicle
            .wait_for_msg(
                |m| matches!(m, MavMessage::MISSION_CLEAR_ALL(c) if c.mission_type == MavMissionType::MAV_MISSION_TYPE_RALLY),
                Duration::from_millis(1000),
            )
            .await
            .expect("Rally CLEAR_ALL");
        assert!(matches!(msg2, MavMessage::MISSION_CLEAR_ALL(_)));

        vehicle
            .send(&mission_ack_msg(
                MavMissionResult::MAV_MISSION_ACCEPTED,
                MavMissionType::MAV_MISSION_TYPE_RALLY,
            ))
            .await;
        assert!(rally_task.await.unwrap().is_ok());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn multi_vehicle_switch_targets_new_sysid_and_isolates_frames() {
        let mut opts = fast_options();
        opts.request_streams = false;
        opts.auto_param_pull = false;
        opts.vehicle_timeout = Duration::from_secs(2);
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let mut conn = Connection::start(link, opts);

        let mut v1 = FakeVehicle::new(addr).await;
        v1.system_id = 1;
        let mut v2 = FakeVehicle::new(addr).await;
        v2.system_id = 2;

        // First vehicle connects as #1
        v1.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(v) if v.system_id == 1
        ));

        // Second autopilot on sysid 2 sends HEARTBEAT + SYS_STATUS + VFR_HUD
        v2.send(&vehicle_heartbeat()).await;
        v2.send(&MavMessage::SYS_STATUS(
            mavlink::dialects::ardupilotmega::SYS_STATUS_DATA {
                battery_remaining: 77,
                ..Default::default()
            },
        ))
        .await;
        v2.send(&MavMessage::VFR_HUD(
            mavlink::dialects::ardupilotmega::VFR_HUD_DATA {
                heading: 123,
                alt: 45.0,
                ..Default::default()
            },
        ))
        .await;

        // A gimbal (compid != 1) heartbeat on sysid 3 must NOT appear in vehicles()
        let mut gimbal = FakeVehicle::new(addr).await;
        gimbal.system_id = 3;
        gimbal.component_id = 154;
        gimbal.send(&vehicle_heartbeat()).await;

        // Non-active vehicle #2 sends PARAM_VALUE: must NOT reach #1's params cache!
        let mut pid = [0u8; 16];
        pid[..9].copy_from_slice(b"TEST_V2_P");
        v2.send(&MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
            param_value: 42.0,
            param_count: 1,
            param_index: 0,
            param_id: pid.into(),
            param_type: MavParamType::MAV_PARAM_TYPE_REAL32,
        }))
        .await;

        tokio::time::sleep(Duration::from_millis(80)).await;

        let vehicles = conn.vehicles();
        assert!(vehicles.contains_key(&1));
        assert!(vehicles.contains_key(&2));
        assert!(!vehicles.contains_key(&3));
        assert_eq!(vehicles[&2].battery_pct, Some(77));
        assert_eq!(vehicles[&2].heading_deg, Some(123.0));

        // Active vehicle is #1 and has NOT received #2's PARAM_VALUE or telemetry frames
        assert_eq!(conn.active_vehicle().map(|v| v.system_id), Some(1));
        assert!(conn.params().get("TEST_V2_P").await.is_none());

        // Drain any pending events from conn and assert none belong to sysid 2
        while let Ok(Some(ev)) =
            tokio::time::timeout(Duration::from_millis(30), conn.next_event()).await
        {
            if let ConnectionEvent::Message(frame) = ev {
                assert_ne!(frame.header.system_id, 2, "non-active frame leaked");
            }
        }

        // Absent sysid switch must be refused
        assert!(conn.set_active_vehicle(99).await.is_err());
        assert_eq!(conn.active_vehicle().map(|v| v.system_id), Some(1));

        // Switch to #2
        let new_id = conn.set_active_vehicle(2).await.expect("switch to #2");
        assert_eq!(new_id.system_id, 2);
        assert_eq!(conn.active_vehicle().map(|v| v.system_id), Some(2));

        // Send a command after switching: must carry target_system = 2
        let cmds = conn.commands();
        let mode_task = tokio::spawn(async move { cmds.set_mode(5).await });
        let cmd_msg = v2
            .wait_for_msg(
                |m| matches!(m, MavMessage::COMMAND_LONG(c) if c.target_system == 2 && c.command == MavCmd::MAV_CMD_DO_SET_MODE),
                Duration::from_millis(1000),
            )
            .await
            .expect("vehicle #2 should receive command with target_system=2");
        if let MavMessage::COMMAND_LONG(c) = cmd_msg {
            assert_eq!(c.target_system, 2);
            v2.send(&MavMessage::COMMAND_ACK(
                mavlink::dialects::ardupilotmega::COMMAND_ACK_DATA {
                    command: c.command,
                    result: MavResult::MAV_RESULT_ACCEPTED,
                    ..Default::default()
                },
            ))
            .await;
        }
        assert!(mode_task.await.unwrap().is_ok());

        // Vehicle #1 sends a message while #2 is active -> must not leak to Message event
        v1.send(&vehicle_heartbeat()).await;
        v1.send(&MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
            param_value: 99.0,
            param_count: 1,
            param_index: 0,
            param_id: pid.into(),
            param_type: MavParamType::MAV_PARAM_TYPE_REAL32,
        }))
        .await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(conn.params().get("TEST_V2_P").await.is_none());
        while let Ok(Some(ev)) =
            tokio::time::timeout(Duration::from_millis(30), conn.next_event()).await
        {
            if let ConnectionEvent::Message(frame) = ev {
                assert_ne!(frame.header.system_id, 1, "non-active #1 frame leaked");
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn multi_vehicle_entry_expires_after_vehicle_timeout() {
        let mut opts = fast_options();
        opts.request_streams = false;
        opts.auto_param_pull = false;
        opts.vehicle_timeout = Duration::from_millis(250);
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let mut conn = Connection::start(link, opts);

        let mut v1 = FakeVehicle::new(addr).await;
        v1.system_id = 1;
        let mut v2 = FakeVehicle::new(addr).await;
        v2.system_id = 2;

        v1.send(&vehicle_heartbeat()).await;
        let _ = next_non_message(&mut conn).await;
        v2.send(&vehicle_heartbeat()).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(conn.vehicles().contains_key(&2));

        // Keep v1 alive past v2's timeout
        tokio::time::sleep(Duration::from_millis(120)).await;
        v1.send(&vehicle_heartbeat()).await;
        tokio::time::sleep(Duration::from_millis(200)).await;

        let vehicles = conn.vehicles();
        assert!(vehicles.contains_key(&1));
        assert!(!vehicles.contains_key(&2));
    }
}
