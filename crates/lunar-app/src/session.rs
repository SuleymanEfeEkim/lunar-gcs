//! Background session managing vehicle connection, telemetry updates,
//! and event logs without blocking the UI thread.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use lunar_core::command::CommandClient;
use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
use lunar_core::link::{LinkConfig, LinkError, MavMessage};

use crate::auth::{AuthError, Permission, Role, User, UserStore, allows};
use crate::commands::{CommandOutcome, UiError};
use crate::telemetry::Telemetry;

/// Status of the active GCS session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionStatus {
    #[default]
    Idle,
    Connecting,
    Waiting,
    Connected,
    Lost,
}

/// Period between outgoing `MANUAL_CONTROL` frames (20 Hz).
pub const MANUAL_CONTROL_PERIOD: Duration = Duration::from_millis(50);
/// Stop sending `MANUAL_CONTROL` if no axes update arrives from the UI within this window.
pub const MANUAL_CONTROL_STALE_TIMEOUT: Duration = Duration::from_millis(500);

/// Reason manual joystick control stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualControlStopReason {
    UserDisabled,
    DeviceDisconnected,
    LinkLost,
    Disconnected,
    VehicleChanged,
    AxesStale,
    SendFailed,
}

#[derive(Debug, Clone, Copy)]
struct ManualAxesState {
    roll: f32,
    pitch: f32,
    thr: f32,
    yaw: f32,
    updated_at: Instant,
}

#[derive(Clone)]
struct ManualControlCoordinator {
    active: Arc<AtomicBool>,
    axes: Arc<std::sync::Mutex<ManualAxesState>>,
    task: Arc<std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>>,
    stop_tx: tokio::sync::mpsc::UnboundedSender<ManualControlStopReason>,
    shared: Arc<std::sync::RwLock<SessionSnapshot>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
}

impl ManualControlCoordinator {
    fn is_active(&self) -> bool {
        self.active.load(Ordering::SeqCst)
    }

    fn set_axes(&self, roll: f32, pitch: f32, thr: f32, yaw: f32) {
        let mut guard = self
            .axes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.roll = roll;
        guard.pitch = pitch;
        guard.thr = thr;
        guard.yaw = yaw;
        guard.updated_at = Instant::now();
    }

    fn abort_task(&self) {
        let handle = self
            .task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(h) = handle {
            h.abort();
        }
    }

    fn stop_with_reason(&self, reason: ManualControlStopReason) {
        let was_active = self.active.swap(false, Ordering::SeqCst);
        self.abort_task();
        {
            let mut lock = self
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.manual_control_active = false;
            if was_active {
                let (sev, msg) = match reason {
                    ManualControlStopReason::UserDisabled => (
                        EventSeverity::Info,
                        lunar_core::lang::pick(
                            "Joystick kontrolü kapatıldı",
                            "Joystick control disabled",
                        ),
                    ),
                    ManualControlStopReason::DeviceDisconnected => (
                        EventSeverity::Warning,
                        lunar_core::lang::pick(
                            "Joystick bağlantısı kesildi — kontrol durduruldu",
                            "Joystick disconnected — control stopped",
                        ),
                    ),
                    ManualControlStopReason::LinkLost => (
                        EventSeverity::Warning,
                        lunar_core::lang::pick(
                            "Araç bağlantısı koptu — joystick kontrolü durduruldu",
                            "Vehicle link lost — joystick control stopped",
                        ),
                    ),
                    ManualControlStopReason::Disconnected => (
                        EventSeverity::Warning,
                        lunar_core::lang::pick(
                            "Araç bağlantısı kesildi — joystick kontrolü durduruldu",
                            "Vehicle disconnected — joystick control stopped",
                        ),
                    ),
                    ManualControlStopReason::VehicleChanged => (
                        EventSeverity::Warning,
                        lunar_core::lang::pick(
                            "Araç değişti — joystick kontrolü durduruldu",
                            "Vehicle changed — joystick control stopped",
                        ),
                    ),
                    ManualControlStopReason::AxesStale => (
                        EventSeverity::Warning,
                        lunar_core::lang::pick(
                            "Joystick veri akışı durdu — kontrol durduruldu",
                            "Joystick input stalled — control stopped",
                        ),
                    ),
                    ManualControlStopReason::SendFailed => (
                        EventSeverity::Warning,
                        lunar_core::lang::pick(
                            "Joystick komutu gönderilemedi — kontrol durduruldu",
                            "Failed to send joystick command — control stopped",
                        ),
                    ),
                };
                lock.push_event(sev, msg.to_string(), EventSource::Gcs);
            }
        }
        if was_active {
            let _ = self.stop_tx.send(reason);
            (self.repaint)();
        }
    }

    fn start_with(
        &self,
        cmd_client: CommandClient,
        rt: &tokio::runtime::Handle,
        period: Duration,
        stale_timeout: Duration,
    ) {
        self.abort_task();
        {
            let mut guard = self
                .axes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // Never replay axes left over from an earlier session: start from neutral
            // (centre sticks, mid throttle) until the UI feeds the live values.
            guard.roll = 0.0;
            guard.pitch = 0.0;
            guard.thr = 0.0;
            guard.yaw = 0.0;
            guard.updated_at = Instant::now();
        }
        self.active.store(true, Ordering::SeqCst);
        {
            let mut lock = self
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.manual_control_active = true;
            lock.push_event(
                EventSeverity::Info,
                lunar_core::lang::pick("Joystick kontrolü açıldı", "Joystick control enabled")
                    .to_string(),
                EventSource::Gcs,
            );
        }
        (self.repaint)();

        let coord = self.clone();
        let handle = rt.spawn(async move {
            let mut ticker = tokio::time::interval(period);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                if !coord.is_active() {
                    break;
                }
                let (roll, pitch, thr, yaw, updated_at) = {
                    let guard = coord
                        .axes
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    (
                        guard.roll,
                        guard.pitch,
                        guard.thr,
                        guard.yaw,
                        guard.updated_at,
                    )
                };
                if updated_at.elapsed() >= stale_timeout {
                    tracing::warn!(
                        elapsed_ms = updated_at.elapsed().as_millis(),
                        "manual control axes stale; stopping 20 Hz sender"
                    );
                    coord.stop_with_reason(ManualControlStopReason::AxesStale);
                    break;
                }
                if let Err(err) = cmd_client.send_manual_control(roll, pitch, thr, yaw).await {
                    tracing::warn!(%err, "failed to send MANUAL_CONTROL; stopping sender");
                    // The vehicle vanished before the VehicleLost event was handled: report it
                    // as a lost link, which is what the pilot needs to know.
                    let reason = if matches!(err, lunar_core::command::CommandError::NoVehicle) {
                        ManualControlStopReason::LinkLost
                    } else {
                        ManualControlStopReason::SendFailed
                    };
                    coord.stop_with_reason(reason);
                    break;
                }
            }
        });
        *self
            .task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handle);
    }
}

/// Severity level for event log entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSeverity {
    Emergency,
    Alert,
    Critical,
    Error,
    Warning,
    Notice,
    Info,
    Debug,
}

/// Converts MAVLink severity integer (0–7) to [`EventSeverity`].
pub fn from_mav_severity(sev: u8) -> EventSeverity {
    match sev {
        0 => EventSeverity::Emergency,
        1 => EventSeverity::Alert,
        2 => EventSeverity::Critical,
        3 => EventSeverity::Error,
        4 => EventSeverity::Warning,
        5 => EventSeverity::Notice,
        6 => EventSeverity::Info,
        _ => EventSeverity::Debug,
    }
}

/// Source of an event log entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSource {
    Vehicle,
    Gcs,
}

/// A single bounded event log entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventItem {
    pub time: SystemTime,
    pub severity: EventSeverity,
    pub text: String,
    pub source: EventSource,
}

/// Snapshot of link layer statistics.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinkStatsSnapshot {
    pub rx_packets: u64,
    pub tx_packets: u64,
    pub lost_packets: u64,
    pub loss_percent: f32,
    pub rx_bytes_per_sec: f32,
}

impl From<lunar_core::link::LinkStats> for LinkStatsSnapshot {
    fn from(s: lunar_core::link::LinkStats) -> Self {
        Self {
            rx_packets: s.rx_packets,
            tx_packets: s.tx_packets,
            lost_packets: s.lost_packets,
            loss_percent: s.loss_percent,
            rx_bytes_per_sec: s.rx_bytes_per_sec,
        }
    }
}

/// Shared state snapshot readable by the UI thread without blocking.
#[derive(Debug, Clone)]
pub struct SessionSnapshot {
    pub status: SessionStatus,
    pub telemetry: Telemetry,
    pub telemetry_at: Option<Instant>,
    pub link_stats: Option<LinkStatsSnapshot>,
    pub is_signing: bool,
    pub lost_silent_for_s: Option<f32>,
    pub last_error: Option<String>,
    pub events: VecDeque<EventItem>,
    pub params: Vec<crate::params::UiParam>,
    pub param_pull_status: lunar_core::params::ParamPullStatus,
    pub param_pull_info: Option<lunar_core::params::ParamPullInfo>,
    pub failsafe_issues: Vec<lunar_core::params::FailsafeIssue>,
    pub alerts: Vec<crate::alerts::SecurityAlertItem>,
    pub danger_alerts_count: usize,
    pub newest_danger_alert: Option<crate::alerts::SecurityAlertItem>,
    pub mission_draft: crate::mission::MissionDraft,
    pub mission_on_vehicle: Option<Vec<lunar_core::mission::MissionItem>>,
    pub mission_is_reading: bool,
    pub mission_read_error: Option<String>,
    pub mission_progress: Option<lunar_core::mission::MissionProgress>,
    pub mission_current_seq: Option<u16>,
    pub mission_reached_seq: Option<u16>,
    pub setup: crate::setup::SetupSnapshot,
    pub is_usb_link: bool,
    pub recording_tlog: Option<PathBuf>,
    pub reboot_required: Option<String>,
    pub manual_control_active: bool,
    pub rtk_active: bool,
    pub rtk_status: lunar_core::rtk::RtkStatus,
    pub vehicles: Vec<lunar_core::connection::VehicleSummary>,
    pub active_vehicle_id: Option<u8>,
    pub share: crate::share::ShareSnapshot,
    pub gnss_suspicion: lunar_core::security::GnssSuspicion,
    pub gnss_reasons: Vec<lunar_core::security::GnssReason>,
}

impl Default for SessionSnapshot {
    fn default() -> Self {
        Self {
            status: SessionStatus::Idle,
            telemetry: Telemetry::default(),
            telemetry_at: None,
            link_stats: None,
            is_signing: false,
            lost_silent_for_s: None,
            last_error: None,
            events: VecDeque::new(),
            params: Vec::new(),
            param_pull_status: lunar_core::params::ParamPullStatus::Idle,
            param_pull_info: None,
            failsafe_issues: Vec::new(),
            alerts: Vec::new(),
            danger_alerts_count: 0,
            newest_danger_alert: None,
            mission_draft: crate::mission::MissionDraft::default(),
            mission_on_vehicle: None,
            mission_is_reading: false,
            mission_read_error: None,
            mission_progress: None,
            mission_current_seq: None,
            mission_reached_seq: None,
            setup: crate::setup::SetupSnapshot::default(),
            is_usb_link: false,
            recording_tlog: None,
            reboot_required: None,
            manual_control_active: false,
            rtk_active: false,
            rtk_status: lunar_core::rtk::RtkStatus::default(),
            vehicles: Vec::new(),
            active_vehicle_id: None,
            share: crate::share::ShareSnapshot::default(),
            gnss_suspicion: lunar_core::security::GnssSuspicion::Normal,
            gnss_reasons: Vec::new(),
        }
    }
}

impl SessionSnapshot {
    pub fn push_event(&mut self, severity: EventSeverity, text: String, source: EventSource) {
        if self.events.len() >= 200 {
            self.events.pop_front();
        }
        self.events.push_back(EventItem {
            time: SystemTime::now(),
            severity,
            text,
            source,
        });
    }
}

/// Maps transport and link errors to a one-line user message in the current language.
pub fn map_link_error(err: &LinkError) -> String {
    let ui = crate::commands::map_link_error(err);
    match err {
        // These messages are already complete sentences; the detail would only repeat them.
        LinkError::Io(e) if e.kind() == std::io::ErrorKind::AddrInUse => ui.message_tr,
        LinkError::Serial(_) | LinkError::Closed => ui.message_tr,
        _ => format!("{}: {}", ui.message_tr, ui.detail),
    }
}

/// A command received from a remote client to be executed on behalf of a remote user.
#[derive(Debug, Clone, PartialEq)]
pub enum RemoteCommand {
    Arm,
    Disarm,
    SetMode(u32),
    Takeoff(f32),
    Land,
    Rtl,
    Pause,
    Goto { lat: f64, lon: f64, alt: f32 },
    StartMission,
}

impl RemoteCommand {
    /// Returns the permission required for this command.
    pub fn permission(&self) -> Permission {
        match self {
            Self::Arm | Self::Disarm | Self::SetMode(_) | Self::Takeoff(_) | Self::Goto { .. } => {
                Permission::FlightControl
            }
            Self::Land | Self::Rtl | Self::Pause => Permission::SafetyCommand,
            Self::StartMission => Permission::StartMission,
        }
    }

    /// Returns the localized label for this command (matching the local GCS action names).
    pub fn label(&self) -> String {
        match self {
            Self::Arm => "Arm".to_string(),
            Self::Disarm => "Disarm".to_string(),
            Self::SetMode(mode) => {
                let fallback = lunar_core::lang::pick("Mod", "Mode");
                let mode_name = lunar_core::vehicle::copter_mode_name(*mode).unwrap_or(fallback);
                format!("{fallback} ({mode_name})")
            }
            Self::Takeoff(_) => lunar_core::lang::pick("Kalkış", "Takeoff").to_string(),
            Self::Land => lunar_core::lang::pick("İniş", "Land").to_string(),
            Self::Rtl => "RTL".to_string(),
            Self::Pause => lunar_core::lang::pick("Duraklat", "Pause").to_string(),
            Self::Goto { .. } => lunar_core::lang::pick("Buraya git", "Fly to here").to_string(),
            Self::StartMission => {
                lunar_core::lang::pick("Görev başlat", "Start mission").to_string()
            }
        }
    }
}

enum SessionCmd {
    Connect {
        link: String,
        options: Option<Box<ConnectionOptions>>,
        key_name: Option<String>,
    },
    Disconnect,
    Shutdown,
    DismissAlert(u64),
    ClearAlerts,
    SelectVehicle {
        sysid: u8,
        reply: std::sync::mpsc::SyncSender<Result<(), String>>,
    },
    UpdateShareConfig(crate::share::ShareConfig),
    KickShareClient(std::net::SocketAddr),
}

struct AuthState {
    required: bool,
    user: Option<crate::auth::User>,
    audit_path: Option<std::path::PathBuf>,
}

/// Cloneable read-only view of the session snapshot for background threads.
#[derive(Clone)]
pub struct SnapshotSource(Arc<std::sync::RwLock<SessionSnapshot>>);

impl SnapshotSource {
    /// Returns a copy of the current snapshot.
    pub fn snapshot(&self) -> SessionSnapshot {
        self.0
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

/// The main application session. Owns a background worker thread with a tokio runtime.
pub struct Session {
    cmd_tx: tokio::sync::mpsc::UnboundedSender<SessionCmd>,
    shared: Arc<std::sync::RwLock<SessionSnapshot>>,
    commands: Arc<std::sync::RwLock<Option<CommandClient>>>,
    params: Arc<std::sync::RwLock<Option<lunar_core::params::ParamClient>>>,
    missions: Arc<std::sync::RwLock<Option<lunar_core::mission::MissionClient>>>,
    mission_lock: Arc<tokio::sync::Mutex<()>>,
    calibrations: Arc<std::sync::RwLock<Option<lunar_core::calibration::CalibrationClient>>>,
    logs: Arc<std::sync::RwLock<Option<lunar_core::logs::LogClient>>>,
    inspector: Arc<std::sync::RwLock<Option<lunar_core::connection::InspectorClient>>>,
    ftp: Arc<std::sync::RwLock<Option<lunar_core::ftp::FtpClient>>>,
    ftp_capable: Arc<std::sync::RwLock<Option<bool>>>,
    ftp_progress: Arc<std::sync::RwLock<Option<crate::ftp::FtpTransferProgress>>>,
    sound: crate::sound::SoundManager,
    outcome_tx: tokio::sync::mpsc::UnboundedSender<CommandOutcome>,
    outcome_rx: Arc<std::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<CommandOutcome>>>,
    auth: Arc<std::sync::RwLock<AuthState>>,
    tlog_enabled: Arc<AtomicBool>,
    manual: ManualControlCoordinator,
    manual_stop_rx:
        Arc<std::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<ManualControlStopReason>>>,
    rtk_target: Arc<
        std::sync::RwLock<
            Option<(
                lunar_core::link::LinkSender,
                lunar_core::connection::VehicleIdentity,
            )>,
        >,
    >,
    rtk_handle: Arc<std::sync::Mutex<Option<lunar_core::rtk::RtkHandle>>>,
    rtk_pos_rx: tokio::sync::watch::Receiver<Option<lunar_core::rtk::RtkPosition>>,
    share_config: Arc<std::sync::RwLock<crate::share::ShareConfig>>,
    rt_handle: Option<tokio::runtime::Handle>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    _bg_thread: Option<std::thread::JoinHandle<()>>,
}

impl Session {
    /// Creates a new session with default connection options.
    pub fn new(repaint: impl Fn() + Send + Sync + 'static) -> Self {
        Self::with_default_options(repaint, None)
    }

    /// Creates a new session with custom default connection options (useful for testing).
    pub fn with_default_options(
        repaint: impl Fn() + Send + Sync + 'static,
        custom_opts: Option<ConnectionOptions>,
    ) -> Self {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<SessionCmd>();
        let shared = Arc::new(std::sync::RwLock::new(SessionSnapshot::default()));
        let shared_clone = Arc::clone(&shared);
        let commands = Arc::new(std::sync::RwLock::new(None));
        let commands_clone = Arc::clone(&commands);
        let params = Arc::new(std::sync::RwLock::new(None));
        let params_clone = Arc::clone(&params);
        let missions = Arc::new(std::sync::RwLock::new(None));
        let missions_clone = Arc::clone(&missions);
        let mission_lock = Arc::new(tokio::sync::Mutex::new(()));
        crate::mission::register_active_mission_lock(&mission_lock);
        let mission_lock_clone = Arc::clone(&mission_lock);
        let calibrations = Arc::new(std::sync::RwLock::new(None));
        let calibrations_clone = Arc::clone(&calibrations);
        let logs = Arc::new(std::sync::RwLock::new(None));
        let logs_clone = Arc::clone(&logs);
        let inspector = Arc::new(std::sync::RwLock::new(None));
        let inspector_clone = Arc::clone(&inspector);
        let ftp = Arc::new(std::sync::RwLock::new(None));
        let ftp_clone = Arc::clone(&ftp);
        let ftp_capable = Arc::new(std::sync::RwLock::new(None));
        let ftp_capable_clone = Arc::clone(&ftp_capable);
        let ftp_progress = Arc::new(std::sync::RwLock::new(None));
        let sound = crate::sound::SoundManager::new();
        let sound_clone = sound.clone();
        let (outcome_tx, outcome_rx) = tokio::sync::mpsc::unbounded_channel::<CommandOutcome>();
        let outcome_rx = Arc::new(std::sync::Mutex::new(outcome_rx));
        let auth = Arc::new(std::sync::RwLock::new(AuthState {
            required: false,
            user: None,
            audit_path: None,
        }));
        let tlog_enabled = Arc::new(AtomicBool::new(false));
        let tlog_enabled_clone = Arc::clone(&tlog_enabled);
        let repaint_box: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        let repaint_for_thread = Arc::clone(&repaint_box);
        let (manual_stop_tx, manual_stop_rx) =
            tokio::sync::mpsc::unbounded_channel::<ManualControlStopReason>();
        let manual = ManualControlCoordinator {
            active: Arc::new(AtomicBool::new(false)),
            axes: Arc::new(std::sync::Mutex::new(ManualAxesState {
                roll: 0.0,
                pitch: 0.0,
                thr: 0.0,
                yaw: 0.0,
                updated_at: Instant::now(),
            })),
            task: Arc::new(std::sync::Mutex::new(None)),
            stop_tx: manual_stop_tx,
            shared: Arc::clone(&shared),
            repaint: Arc::clone(&repaint_box),
        };
        let manual_for_thread = manual.clone();
        let manual_stop_rx = Arc::new(std::sync::Mutex::new(manual_stop_rx));
        let rtk_target = Arc::new(std::sync::RwLock::new(None));
        let rtk_target_clone = Arc::clone(&rtk_target);
        let rtk_handle = Arc::new(std::sync::Mutex::new(None));
        let rtk_handle_clone = Arc::clone(&rtk_handle);
        let (rtk_pos_tx, rtk_pos_rx) = tokio::sync::watch::channel(None);
        let share_config = Arc::new(std::sync::RwLock::new(crate::share::ShareConfig::default()));
        let share_config_clone = Arc::clone(&share_config);

        let (handle_tx, handle_rx) = std::sync::mpsc::sync_channel::<tokio::runtime::Handle>(1);

        let bg_thread = std::thread::Builder::new()
            .name("lunar-session-worker".to_string())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(r) => r,
                    Err(e) => {
                        tracing::error!("Failed to create tokio runtime for session: {e}");
                        return;
                    }
                };

                let _ = handle_tx.send(rt.handle().clone());

                rt.block_on(async move {
                    run_session_worker(
                        &mut cmd_rx,
                        &shared_clone,
                        &commands_clone,
                        &params_clone,
                        &missions_clone,
                        &mission_lock_clone,
                        &calibrations_clone,
                        &logs_clone,
                        &inspector_clone,
                        &ftp_clone,
                        &ftp_capable_clone,
                        repaint_for_thread,
                        custom_opts,
                        sound_clone,
                        tlog_enabled_clone,
                        manual_for_thread,
                        rtk_target_clone,
                        rtk_handle_clone,
                        rtk_pos_tx,
                        share_config_clone,
                    )
                    .await;
                });
            })
            .ok();

        let rt_handle = handle_rx.recv().ok();

        Self {
            cmd_tx,
            shared,
            commands,
            params,
            missions,
            mission_lock,
            calibrations,
            logs,
            inspector,
            ftp,
            ftp_capable,
            ftp_progress,
            sound,
            outcome_tx,
            outcome_rx,
            auth,
            tlog_enabled,
            manual,
            manual_stop_rx,
            rtk_target,
            rtk_handle,
            rtk_pos_rx,
            share_config,
            rt_handle,
            repaint: repaint_box,
            _bg_thread: bg_thread,
        }
    }

    /// Returns the currently active `CommandClient`, if any (raw access).
    pub(crate) fn raw_command_client(&self) -> Option<CommandClient> {
        self.commands
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns the currently active `ParamClient`, if any (raw access).
    pub(crate) fn raw_param_client(&self) -> Option<lunar_core::params::ParamClient> {
        self.params
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Records an audit line and pushes a GCS event for an action performed by a plugin.
    pub(crate) fn audit_plugin(&self, plugin_id: &str, action: &str, allowed: bool) {
        let user = format!("eklenti:{plugin_id}");
        self.record_audit(Some(&user), None, action, allowed);
        let severity = if allowed {
            EventSeverity::Info
        } else {
            EventSeverity::Warning
        };
        let text = if lunar_core::lang::is_english() {
            format!("Plugin {plugin_id}: {action}")
        } else {
            format!("{plugin_id} eklentisi: {action}")
        };
        self.shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_event(severity, text, EventSource::Gcs);
        (self.repaint)();
    }

    /// Pushes a plugin notification event to the session event log (`EventSource::Gcs`),
    /// stripping control characters and truncating `text` to 200 characters (char-safe).
    pub(crate) fn push_plugin_event(&self, plugin_name: &str, severity: EventSeverity, text: &str) {
        let clean_name: String = plugin_name.chars().filter(|c| !c.is_control()).collect();
        let clean_text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
        let event_text = format!("{clean_name}: {clean_text}");
        self.shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_event(severity, event_text, EventSource::Gcs);
        (self.repaint)();
    }

    /// Returns the currently active `MissionClient`, if any (raw access).
    fn raw_mission_client(&self) -> Option<lunar_core::mission::MissionClient> {
        self.missions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns the session's mission operation serialization lock.
    pub fn mission_lock(&self) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(&self.mission_lock)
    }

    /// Returns the currently active `CalibrationClient`, if any (raw access).
    fn raw_calibration_client(&self) -> Option<lunar_core::calibration::CalibrationClient> {
        self.calibrations
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns the currently active `LogClient`, if any.
    pub fn log_client(&self) -> Option<lunar_core::logs::LogClient> {
        self.logs
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns the currently active `InspectorClient`, if any.
    pub fn inspector_client(&self) -> Option<lunar_core::connection::InspectorClient> {
        self.inspector
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns the currently active `CommandClient`, if any, and if authorized.
    pub fn command_client(&self) -> Option<CommandClient> {
        if self
            .actor()
            .is_some_and(|(_, role)| allows(role, Permission::VehicleConfig))
        {
            self.raw_command_client()
        } else {
            None
        }
    }

    /// Returns the currently active `ParamClient`, if any, and if authorized.
    pub fn param_client(&self) -> Option<lunar_core::params::ParamClient> {
        if self
            .actor()
            .is_some_and(|(_, role)| allows(role, Permission::VehicleConfig))
        {
            self.raw_param_client()
        } else {
            None
        }
    }

    /// Returns the currently active `MissionClient`, if any, and if authorized.
    pub fn mission_client(&self) -> Option<lunar_core::mission::MissionClient> {
        if self
            .actor()
            .is_some_and(|(_, role)| allows(role, Permission::VehicleConfig))
        {
            self.raw_mission_client()
        } else {
            None
        }
    }

    /// Mission client for the start-mission guard (read-only download + compare).
    /// Allowed for roles with StartMission (Admin, Moderator).
    pub fn mission_client_for_start(&self) -> Option<lunar_core::mission::MissionClient> {
        if self
            .actor()
            .is_some_and(|(_, role)| allows(role, Permission::StartMission))
        {
            self.raw_mission_client()
        } else {
            None
        }
    }

    /// Returns the currently active `CalibrationClient`, if any, and if authorized.
    pub fn calibration_client(&self) -> Option<lunar_core::calibration::CalibrationClient> {
        if self
            .actor()
            .is_some_and(|(_, role)| allows(role, Permission::VehicleConfig))
        {
            self.raw_calibration_client()
        } else {
            None
        }
    }

    /// Returns whether user authentication is currently required.
    pub fn auth_required(&self) -> bool {
        self.auth
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .required
    }

    /// Returns the currently logged in user, if any.
    pub fn current_user(&self) -> Option<User> {
        self.auth
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .user
            .clone()
    }

    /// Returns the current actor (username, role).
    /// If authentication is not required, returns `Some(("yerel", Role::Admin))`.
    pub fn actor(&self) -> Option<(String, Role)> {
        let auth = self
            .auth
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !auth.required {
            Some(("yerel".to_string(), Role::Admin))
        } else {
            auth.user.as_ref().map(|u| (u.username.clone(), u.role))
        }
    }

    /// Sets the destination path for audit log entries. Default is `None`.
    pub fn set_audit_path(&self, path: Option<PathBuf>) {
        let mut auth = self
            .auth
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        auth.audit_path = path;
    }

    /// Appends an audit entry to the audit log file if a path is configured.
    fn record_audit(&self, user: Option<&str>, role: Option<&str>, action: &str, allowed: bool) {
        let audit_path = self
            .auth
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .audit_path
            .clone();
        let Some(path) = audit_path else {
            return;
        };
        let time = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let record = serde_json::json!({
            "time": time,
            "user": user,
            "role": role,
            "action": action,
            "allowed": allowed,
        });
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            Ok(mut f) => {
                use std::io::Write;
                if let Err(e) = writeln!(f, "{}", record) {
                    tracing::warn!("Failed to write audit log: {e}");
                }
            }
            Err(e) => {
                tracing::warn!("Failed to open audit log {:?}: {e}", path);
            }
        }
    }

    /// Attempts to log in with the provided credentials.
    pub fn login(
        &self,
        store: &mut UserStore,
        username: &str,
        password: &str,
    ) -> Result<User, AuthError> {
        match store.verify(username, password) {
            Ok(user) => {
                {
                    let mut auth = self
                        .auth
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    auth.user = Some(user.clone());
                }
                let event_text = if lunar_core::lang::is_english() {
                    format!("{} ({}) logged in", user.username, user.role.label())
                } else {
                    format!("{} ({}) giriş yaptı", user.username, user.role.label())
                };
                self.shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push_event(EventSeverity::Info, event_text, EventSource::Gcs);
                (self.repaint)();
                self.record_audit(Some(&user.username), Some(user.role.label()), "login", true);
                Ok(user)
            }
            Err(err) => {
                let event_text = if lunar_core::lang::is_english() {
                    format!("Failed login attempt: {username}")
                } else {
                    format!("Hatalı giriş denemesi: {username}")
                };
                self.shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push_event(EventSeverity::Warning, event_text, EventSource::Gcs);
                (self.repaint)();
                self.record_audit(Some(username), None, "login", false);
                Err(err)
            }
        }
    }

    /// Logs out the currently authenticated user.
    pub fn logout(&self) {
        self.manual
            .stop_with_reason(ManualControlStopReason::UserDisabled);
        let prev_user = {
            let mut auth = self
                .auth
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            auth.user.take()
        };
        let (event_text, u_str, r_str) = match &prev_user {
            Some(u) => (
                if lunar_core::lang::is_english() {
                    format!("{} ({}) logged out", u.username, u.role.label())
                } else {
                    format!("{} ({}) çıkış yaptı", u.username, u.role.label())
                },
                Some(u.username.as_str()),
                Some(u.role.label()),
            ),
            None => (
                lunar_core::lang::pick("Çıkış yapıldı", "Logged out").to_string(),
                None,
                None,
            ),
        };
        self.shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_event(EventSeverity::Info, event_text, EventSource::Gcs);
        (self.repaint)();
        self.record_audit(u_str, r_str, "logout", true);
    }

    /// Enables or disables mandatory authentication.
    pub fn set_auth_required(&self, required: bool, store: &UserStore) -> Result<(), String> {
        if required && !store.has_admin() {
            return Err(lunar_core::lang::pick(
                "Önce bir yönetici hesabı oluşturun",
                "Create an administrator account first",
            )
            .to_string());
        }

        let (current_required, current_actor) = {
            let auth = self
                .auth
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let actor = if !auth.required {
                Some(("yerel".to_string(), Role::Admin))
            } else {
                auth.user.as_ref().map(|u| (u.username.clone(), u.role))
            };
            (auth.required, actor)
        };

        if !required && current_required {
            match current_actor.as_ref() {
                Some((_, Role::Admin)) => {}
                _ => {
                    return Err(lunar_core::lang::pick(
                        "Bu işlem için yetkiniz yok",
                        "You do not have permission for this action",
                    )
                    .to_string());
                }
            }
        }

        {
            let mut auth = self
                .auth
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            auth.required = required;
            if required {
                auth.user = None;
            }
        }
        if required {
            self.manual
                .stop_with_reason(ManualControlStopReason::UserDisabled);
        }

        let (u_str, r_str) = match &current_actor {
            Some((u, r)) => (Some(u.as_str()), Some(r.label())),
            None => (None, None),
        };

        let event_text = if required {
            lunar_core::lang::pick("Kullanıcı doğrulama açıldı", "User authentication enabled")
                .to_string()
        } else {
            lunar_core::lang::pick(
                "Kullanıcı doğrulama kapatıldı",
                "User authentication disabled",
            )
            .to_string()
        };
        self.shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_event(EventSeverity::Info, event_text, EventSource::Gcs);
        (self.repaint)();

        let action = if required {
            "enable_auth"
        } else {
            "disable_auth"
        };
        self.record_audit(u_str, r_str, action, true);

        Ok(())
    }

    /// Authorizes an action against a permission, recording an audit line,
    /// pushing GCS events when auth is required, and returning whether permitted.
    #[allow(dead_code)]
    pub(crate) fn authorize(&self, perm: Permission, action: &str) -> bool {
        let actor = self.actor();
        let allowed = actor
            .as_ref()
            .map(|(_, r)| allows(*r, perm))
            .unwrap_or(false);

        let (u_str, r_str) = match &actor {
            Some((u, r)) => (Some(u.as_str()), Some(r.label())),
            None => (None, None),
        };
        self.record_audit(u_str, r_str, action, allowed);

        let required = self.auth_required();
        if required {
            let user_display = match &actor {
                Some((u, r)) => format!("{u} ({})", r.label()),
                None => lunar_core::lang::pick("Giriş yapılmadı", "Not logged in").to_string(),
            };
            if allowed {
                let text = format!("{user_display}: {action}");
                self.shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push_event(EventSeverity::Info, text, EventSource::Gcs);
                (self.repaint)();
            } else {
                let denied = lunar_core::lang::pick("yetki yok", "permission denied");
                let text = format!("{user_display}: {action} — {denied}");
                self.shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push_event(EventSeverity::Warning, text, EventSource::Gcs);
                (self.repaint)();
            }
        }

        if !allowed {
            let label = match &actor {
                Some((_, r)) => r.label(),
                None => lunar_core::lang::pick("giriş yok", "not logged in"),
            };
            let err_msg = if lunar_core::lang::is_english() {
                format!("You do not have permission for this action ({label})")
            } else {
                format!("Bu işlem için yetkiniz yok ({label})")
            };
            let outcome = CommandOutcome {
                name: action.to_string(),
                result: Err(UiError::new(err_msg, "permission denied")),
            };
            let _ = self.outcome_tx.send(outcome);
            (self.repaint)();
        }

        allowed
    }

    /// Authorizes an action against a permission for an explicit remote user,
    /// recording an audit line and pushing GCS events.
    pub(crate) fn authorize_as(&self, actor: &User, perm: Permission, action: &str) -> bool {
        let allowed = allows(actor.role, perm);

        let audit_user = format!("uzak:{}", actor.username);
        let role_label = actor.role.label();
        self.record_audit(Some(&audit_user), Some(role_label), action, allowed);

        let user_display = if lunar_core::lang::is_english() {
            format!("remote:{} ({role_label})", actor.username)
        } else {
            format!("{audit_user} ({role_label})")
        };
        let (severity, text) = if allowed {
            (EventSeverity::Info, format!("{user_display}: {action}"))
        } else {
            let denied = lunar_core::lang::pick("yetki yok", "permission denied");
            (
                EventSeverity::Warning,
                format!("{user_display}: {action} — {denied}"),
            )
        };
        self.shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_event(severity, text, EventSource::Gcs);
        (self.repaint)();

        allowed
    }

    /// Creates a new user in the store if authorized as AppAdmin.
    pub fn admin_create_user(
        &self,
        store: &mut UserStore,
        username: &str,
        role: Role,
        password: &str,
    ) -> Result<(), String> {
        if !self.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Kullanıcı ekle", "Add user"),
        ) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }
        store
            .create_user(username, role, password)
            .map_err(|e| e.to_string())
    }

    /// Deletes a user from the store if authorized as AppAdmin.
    /// If the deleted user is the currently logged-in user, logs them out.
    pub fn admin_delete_user(&self, store: &mut UserStore, username: &str) -> Result<(), String> {
        if !self.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Kullanıcı sil", "Delete user"),
        ) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }
        store.delete_user(username).map_err(|e| e.to_string())?;
        if self
            .current_user()
            .as_ref()
            .is_some_and(|u| u.username == username)
        {
            self.logout();
        }
        Ok(())
    }

    /// Changes a user's role in the store if authorized as AppAdmin.
    /// If the changed user is the currently logged-in user, refreshes their role in the session.
    pub fn admin_change_role(
        &self,
        store: &mut UserStore,
        username: &str,
        role: Role,
    ) -> Result<(), String> {
        if !self.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Rol değiştir", "Change role"),
        ) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }
        store
            .change_role(username, role)
            .map_err(|e| e.to_string())?;
        if self
            .current_user()
            .as_ref()
            .is_some_and(|u| u.username == username)
        {
            if let Some(user) = store
                .users()
                .iter()
                .find(|u| u.username == username)
                .cloned()
            {
                let mut auth = self
                    .auth
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                auth.user = Some(user);
            }
            (self.repaint)();
        }
        Ok(())
    }

    /// Resets a user's password in the store if authorized as AppAdmin.
    pub fn admin_reset_password(
        &self,
        store: &mut UserStore,
        username: &str,
        new_password: &str,
    ) -> Result<(), String> {
        if !self.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Şifre sıfırla", "Reset password"),
        ) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }
        store
            .change_password(username, new_password)
            .map_err(|e| e.to_string())?;
        if self
            .current_user()
            .as_ref()
            .is_some_and(|u| u.username == username)
        {
            if let Some(user) = store
                .users()
                .iter()
                .find(|u| u.username == username)
                .cloned()
            {
                let mut auth = self
                    .auth
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                auth.user = Some(user);
            }
            (self.repaint)();
        }
        Ok(())
    }

    /// Changes the current user's own password. No AppAdmin permission needed,
    /// but requires a logged-in user. When authentication is disabled, returns an error.
    pub fn change_own_password(
        &self,
        store: &mut UserStore,
        new_password: &str,
    ) -> Result<(), String> {
        if !self.auth_required() {
            return Err(lunar_core::lang::pick(
                "Kullanıcı girişi kapalıyken şifre yok",
                "Passwords are disabled when user authentication is off",
            )
            .to_string());
        }
        let Some(user) = self.current_user() else {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        };
        let action_label = lunar_core::lang::pick("Şifremi değiştir", "Change my password");
        match store.change_password(&user.username, new_password) {
            Ok(()) => {
                if let Some(updated) = store
                    .users()
                    .iter()
                    .find(|u| u.username == user.username)
                    .cloned()
                {
                    let mut auth = self
                        .auth
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    auth.user = Some(updated);
                }
                self.record_audit(
                    Some(&user.username),
                    Some(user.role.label()),
                    action_label,
                    true,
                );
                let text = format!("{}: {action_label}", user.username);
                self.shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push_event(EventSeverity::Info, text, EventSource::Gcs);
                (self.repaint)();
                Ok(())
            }
            Err(err) => {
                self.record_audit(
                    Some(&user.username),
                    Some(user.role.label()),
                    action_label,
                    false,
                );
                Err(err.to_string())
            }
        }
    }

    /// Triggers 6-axis accelerometer calibration start.
    pub fn setup_start_accel(&self) {
        let action = lunar_core::lang::pick(
            "İvmeölçer Kalibrasyonu Başlat",
            "Start Accelerometer Calibration",
        );
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::start_accel_cal(&c).await
        });
    }

    /// Confirms current accelerometer orientation position (1..6).
    pub fn setup_send_accel_pos(&self, pos: u32) {
        let action_name = if lunar_core::lang::is_english() {
            format!("Accelerometer Position {pos}")
        } else {
            format!("İvmeölçer Pozisyon {pos}")
        };
        if !self.authorize(Permission::VehicleConfig, &action_name) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action_name, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::send_accel_pos(&c, pos).await
        });
    }

    /// Cancels active accelerometer calibration.
    pub fn setup_cancel_accel(&self) {
        let action = lunar_core::lang::pick("İvmeölçer İptal", "Cancel Accelerometer Calibration");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::cancel_accel_cal(&c).await
        });
    }

    /// Starts gyroscope calibration.
    pub fn setup_calibrate_gyro(&self) {
        let action = lunar_core::lang::pick("Jiroskop Kalibrasyonu", "Gyroscope Calibration");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::calibrate_gyro(&c).await
        });
    }

    /// Starts level horizon calibration.
    pub fn setup_calibrate_level(&self) {
        let action = lunar_core::lang::pick("Seviye Kalibrasyonu", "Level Calibration");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::calibrate_level(&c).await
        });
    }

    /// Starts barometer calibration.
    pub fn setup_calibrate_baro(&self) {
        let action = lunar_core::lang::pick("Barometre Kalibrasyonu", "Barometer Calibration");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::calibrate_baro(&c).await
        });
    }

    /// Starts onboard compass calibration.
    pub fn setup_start_compass(&self) {
        let action =
            lunar_core::lang::pick("Pusula Kalibrasyonu Başlat", "Start Compass Calibration");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::start_compass_cal(&c).await
        });
    }

    /// Accepts onboard compass calibration results.
    pub fn setup_accept_compass(&self) {
        let action = lunar_core::lang::pick(
            "Pusula Kalibrasyonunu Kabul Et",
            "Accept Compass Calibration",
        );
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::accept_compass_cal(&c).await
        });
    }

    /// Cancels onboard compass calibration.
    pub fn setup_cancel_compass(&self) {
        let action = lunar_core::lang::pick(
            "Pusula Kalibrasyonunu İptal Et",
            "Cancel Compass Calibration",
        );
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            let res = crate::setup::cancel_compass_cal(&c).await;
            if res.is_ok() {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let mut lock = shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                lock.setup.compass_status = crate::setup::CompassCalUiStatus::Idle;
                lock.setup.compass_progress.clear();
            }
            repaint();
            res
        });
    }

    /// Reboots autopilot board (refused while armed).
    pub fn setup_reboot_autopilot(&self) {
        let action = lunar_core::lang::pick("Otopilot Yeniden Başlat", "Reboot Autopilot");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let is_armed_snap = self.snapshot().telemetry.armed == Some(true);
        let cmd = self.raw_command_client();
        self.execute_command(action, async move {
            if is_armed_snap {
                return Err(UiError::new(
                    lunar_core::lang::pick("Yeniden başlatma engellendi", "Reboot blocked"),
                    lunar_core::lang::pick(
                        "Araç arm durumundayken yeniden başlatılamaz. Önce disarm edin.",
                        "Cannot reboot while the vehicle is armed. Disarm first.",
                    ),
                ));
            }
            let Some(c) = cmd else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::reboot_autopilot(&c).await
        });
    }

    /// Toggles RC channels stream on/off.
    pub fn setup_set_rc_stream(&self, enable: bool) {
        if !self.authorize(
            Permission::ViewTelemetry,
            lunar_core::lang::pick("RC akışı", "RC stream"),
        ) {
            return;
        }
        let calib = self.raw_calibration_client();
        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                if let Some(c) = calib {
                    let _ = crate::setup::set_rc_stream(&c, enable).await;
                }
            });
        }
    }

    /// Starts RC min/max recording calibration.
    pub fn setup_start_rc_cal(&self) {
        let action =
            lunar_core::lang::pick("Kumanda Kalibrasyonu Başlat", "Start Radio Calibration");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::start_rc_cal(&c).await
        });
    }

    /// Saves RC trim positions.
    pub fn setup_save_rc_trim(&self) {
        let action = lunar_core::lang::pick("Kumanda Trim Kaydet", "Save Radio Trim");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            let _ = crate::setup::save_rc_trim(&c).await?;
            Ok(())
        });
    }

    /// Stops RC calibration and commits min/max/trim.
    pub fn setup_stop_rc_cal(&self) {
        let action =
            lunar_core::lang::pick("Kumanda Kalibrasyonu Tamamla", "Complete Radio Calibration");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let calib = self.raw_calibration_client();
        self.execute_command(action, async move {
            let Some(c) = calib else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            let _ = crate::setup::stop_rc_cal(&c).await?;
            Ok(())
        });
    }

    /// Runs motor test with safety limits (throttle <= 20%, duration <= 5s, armed check).
    pub fn setup_motor_test(&self, motor: u8, throttle_pct: f32, duration_s: f32) {
        let action_name = if lunar_core::lang::is_english() {
            format!("Motor Test {motor}")
        } else {
            format!("Motor Testi {motor}")
        };
        if !self.authorize(Permission::VehicleConfig, &action_name) {
            return;
        }
        let calib = self.raw_calibration_client();
        let cmd = self.raw_command_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        self.execute_command(action_name, async move {
            let (Some(cal), Some(cmd_c)) = (calib, cmd) else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            {
                let mut lock = shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                lock.setup.motor_test = crate::setup::MotorTestUiStatus::Testing { motor };
            }
            repaint();
            let res =
                crate::setup::run_motor_test(&cal, &cmd_c, motor, throttle_pct, duration_s).await;
            {
                let mut lock = shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                lock.setup.motor_test = match &res {
                    Ok(()) => crate::setup::MotorTestUiStatus::Completed { motor },
                    Err(e) => crate::setup::MotorTestUiStatus::Failed {
                        motor,
                        reason: e.message_tr.clone(),
                    },
                };
            }
            res
        });
    }

    /// Writes ESC calibration flag (`ESC_CALIBRATION=3`).
    pub fn setup_write_esc_calibration(&self) {
        let action =
            lunar_core::lang::pick("ESC Kalibrasyon Parametresi", "ESC Calibration Parameter");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let cmd = self.raw_command_client();
        let params = self.raw_param_client();
        self.execute_command(action, async move {
            let (Some(c), Some(p)) = (cmd, params) else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::write_esc_calibration(&c, &p).await
        });
    }

    /// Writes Frame class and type.
    pub fn setup_write_frame(&self, frame_class: i32, frame_type: i32) {
        let action = lunar_core::lang::pick("Çerçeve Parametreleri", "Frame Parameters");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let params = self.raw_param_client();
        self.execute_command(action, async move {
            let Some(p) = params else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::write_frame(&p, frame_class, frame_type).await
        });
    }

    /// Writes RC mapping, reverse, min/max/trim.
    #[allow(clippy::too_many_arguments)]
    pub fn setup_write_rc_params(
        &self,
        roll: i32,
        pitch: i32,
        throttle: i32,
        yaw: i32,
        reversed: [bool; 8],
        min: [u16; 8],
        max: [u16; 8],
        trim: [u16; 8],
        calibrated: [bool; 8],
    ) {
        let action =
            lunar_core::lang::pick("Kumanda Parametreleri Kaydet", "Save Radio Parameters");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let params = self.raw_param_client();
        self.execute_command(action, async move {
            let Some(p) = params else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::write_rc_params(
                &p, roll, pitch, throttle, yaw, reversed, min, max, trim, calibrated,
            )
            .await
        });
    }

    /// Writes Flight modes channel and 6 modes.
    pub fn setup_write_flight_modes(&self, ch: i32, modes: [i32; 6]) {
        let action = lunar_core::lang::pick("Uçuş Modları Kaydet", "Save Flight Modes");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let params = self.raw_param_client();
        self.execute_command(action, async move {
            let Some(p) = params else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::write_flight_modes(&p, ch, modes).await
        });
    }

    /// Writes battery configuration parameters.
    pub fn setup_write_battery(
        &self,
        monitor: i32,
        capacity: i32,
        volt_mult: f32,
        amp_per_vlt: f32,
    ) {
        let action =
            lunar_core::lang::pick("Batarya Parametreleri Kaydet", "Save Battery Parameters");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let params = self.raw_param_client();
        self.execute_command(action, async move {
            let Some(p) = params else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::write_battery_params(&p, monitor, capacity, volt_mult, amp_per_vlt).await
        });
    }

    /// Writes failsafe parameters.
    #[allow(clippy::too_many_arguments)]
    pub fn setup_write_failsafe(
        &self,
        thr_enable: i32,
        thr_val: i32,
        gcs_enable: i32,
        b_low_act: i32,
        b_low_volt: f32,
        b_crt_act: i32,
        b_crt_volt: f32,
        fence_enable: i32,
        fence_action: i32,
        fence_alt_max: i32,
    ) {
        let action =
            lunar_core::lang::pick("Failsafe Parametreleri Kaydet", "Save Failsafe Parameters");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let params = self.raw_param_client();
        self.execute_command(action, async move {
            let Some(p) = params else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                ));
            };
            crate::setup::write_failsafe_params(
                &p,
                thr_enable,
                thr_val,
                gcs_enable,
                b_low_act,
                b_low_volt,
                b_crt_act,
                b_crt_volt,
                fence_enable,
                fence_action,
                fence_alt_max,
            )
            .await
        });
    }

    /// Requests `SERVO_OUTPUT_RAW` (msg 36) at 5 Hz while the Servo Outputs step is visible,
    /// or resets the interval back to 0 (autopilot default) when leaving.
    pub fn setup_set_servo_stream(&self, enable: bool) {
        if !self.authorize(
            Permission::ViewTelemetry,
            lunar_core::lang::pick("Servo akışı", "Servo stream"),
        ) {
            return;
        }
        let cmd = self.raw_command_client();
        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                if let Some(c) = cmd {
                    let interval_us = if enable { 1_000_000.0 / 5.0 } else { 0.0 };
                    let _ = c.set_message_interval_us(36, interval_us).await;
                }
            });
        }
    }

    /// Writes only the changed `SERVO1..16` parameters (`Permission::VehicleConfig`),
    /// sending per-row real `PARAM_VALUE` status updates over `tx`.
    pub fn setup_write_servo_params(
        &self,
        writes: Vec<crate::setup::ServoParamWrite>,
        tx: tokio::sync::mpsc::UnboundedSender<crate::setup::ServoWriteUpdate>,
    ) {
        let action = lunar_core::lang::pick("Servo Çıkışlarını Kaydet", "Save Servo Outputs");
        if !self.authorize(Permission::VehicleConfig, action) {
            let _ = tx.send(crate::setup::ServoWriteUpdate::Finished);
            return;
        }
        let cmd = self.raw_command_client();
        let params = self.raw_param_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        self.execute_command(action, async move {
            let (Some(c), Some(p)) = (cmd, params) else {
                let err = UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                );
                let _ = tx.send(crate::setup::ServoWriteUpdate::Finished);
                repaint();
                return Err(err);
            };
            let res =
                crate::setup::write_servo_params_with_progress(&c, &p, &writes, Some(&tx)).await;
            if res.is_ok() {
                let mut lock = shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                lock.setup
                    .mark_completed(crate::setup::SetupStep::ServoOutputs);
            }
            repaint();
            res
        });
    }

    /// Tests a single non-motor servo output via `MAV_CMD_DO_SET_SERVO(instance, pwm)`.
    pub fn setup_test_servo(
        &self,
        instance: u8,
        pwm: u16,
        tx: tokio::sync::mpsc::UnboundedSender<(u8, Result<String, UiError>)>,
    ) {
        let action = if lunar_core::lang::is_english() {
            format!("Servo {instance} Test ({pwm} µs)")
        } else {
            format!("Servo {instance} Testi ({pwm} µs)")
        };
        if !self.authorize(Permission::VehicleConfig, &action) {
            let _ = tx.send((
                instance,
                Err(UiError::new(
                    lunar_core::lang::pick(
                        "Bu işlem için yetkiniz yok",
                        "You do not have permission for this action",
                    ),
                    "permission denied",
                )),
            ));
            return;
        }
        let cmd = self.raw_command_client();
        let params = self.raw_param_client();
        let repaint = Arc::clone(&self.repaint);
        self.execute_command(action, async move {
            let (Some(c), Some(p)) = (cmd, params) else {
                let err = UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                );
                let _ = tx.send((instance, Err(err.clone())));
                repaint();
                return Err(err);
            };
            let res = crate::setup::test_servo_output(&c, &p, instance, pwm).await;
            let _ = tx.send((instance, res.clone()));
            repaint();
            res.map(|_| ())
        });
    }

    /// Sends `MAV_CMD_DO_SET_RELAY(instance, 0|1)` and delivers the ACK result on `tx`.
    pub fn setup_set_relay(
        &self,
        instance: u8,
        on: bool,
        tx: tokio::sync::mpsc::UnboundedSender<(u8, Result<String, UiError>)>,
    ) {
        let relay_num = instance.saturating_add(1);
        let action = if lunar_core::lang::is_english() {
            format!("Relay {relay_num} {}", if on { "On" } else { "Off" })
        } else {
            format!("Röle {relay_num} {}", if on { "Aç" } else { "Kapat" })
        };
        if !self.authorize(Permission::VehicleConfig, &action) {
            let _ = tx.send((
                instance,
                Err(UiError::new(
                    lunar_core::lang::pick(
                        "Bu işlem için yetkiniz yok",
                        "You do not have permission for this action",
                    ),
                    "permission denied",
                )),
            ));
            return;
        }
        let cmd = self.raw_command_client();
        let repaint = Arc::clone(&self.repaint);
        self.execute_command(action, async move {
            let Some(c) = cmd else {
                let err = UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "no vehicle",
                );
                let _ = tx.send((instance, Err(err.clone())));
                repaint();
                return Err(err);
            };
            let res = crate::setup::set_relay_output(&c, instance, on).await;
            let _ = tx.send((instance, res.clone()));
            repaint();
            res.map(|_| ())
        });
    }

    /// Triggers board detection.
    pub fn setup_detect_board(&self) {
        if !self.authorize(
            Permission::VehicleConfig,
            lunar_core::lang::pick("Kart algıla", "Detect board"),
        ) {
            return;
        }
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        let current_board_id = {
            let lock = self
                .shared
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.setup
                .detected_board
                .as_ref()
                .map(|b| b.board_id)
                .filter(|&id| id != 0)
        };
        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                let detected = crate::setup::detect_board(current_board_id)
                    .await
                    .unwrap_or(None);
                {
                    let mut lock = shared
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Some(det) = detected {
                        lock.setup.detected_board = Some(det);
                    }
                }
                repaint();
            });
        }
    }

    /// Fetches firmware manifest for detected board.
    pub fn setup_fetch_manifest(&self, board_id: Option<u32>) {
        if !self.authorize(
            Permission::VehicleConfig,
            lunar_core::lang::pick("Firmware listesi", "Firmware list"),
        ) {
            return;
        }
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                let res = crate::setup::fetch_firmware_manifest(board_id).await;
                if let Ok(firmwares) = res {
                    let mut lock = shared
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.setup.available_firmwares = firmwares;
                }
                repaint();
            });
        }
    }

    /// Flashes firmware file or release to autopilot.
    pub fn setup_flash_firmware(
        &self,
        source_type: String,
        source: String,
        target_board_id: Option<u32>,
    ) {
        let action = lunar_core::lang::pick("Firmware Yükle", "Flash Firmware");
        if !self.authorize(Permission::VehicleConfig, action) {
            return;
        }
        let cmd = self.raw_command_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        let is_usb = {
            let lock = shared
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.is_usb_link
        };

        self.execute_command(action, async move {
            let shared_p = Arc::clone(&shared);
            let repaint_p = Arc::clone(&repaint);
            let on_progress = move |prog: lunar_firmware::FirmwareProgress| {
                let mut lock = shared_p
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                lock.setup.update_flash_progress(&prog);
                drop(lock);
                repaint_p();
            };

            crate::setup::flash_firmware(
                cmd.as_ref(),
                is_usb,
                &source_type,
                &source,
                target_board_id,
                on_progress,
            )
            .await
        });
    }

    /// Access the tokio runtime handle for spawning asynchronous tasks.
    pub fn runtime_handle(&self) -> Option<tokio::runtime::Handle> {
        self.rt_handle.clone()
    }

    /// Replaces the current mission draft in shared state.
    pub fn set_mission_draft(&self, draft: crate::mission::MissionDraft) {
        let mut lock = self
            .shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.mission_draft = draft;
        (self.repaint)();
    }

    /// Mutates the current mission draft with a closure.
    pub fn update_draft(&self, f: impl FnOnce(&mut crate::mission::MissionDraft)) {
        let mut lock = self
            .shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut lock.mission_draft);
        (self.repaint)();
    }

    /// Updates the confirmed on-vehicle mission items in shared state.
    pub fn set_vehicle_mission(&self, items: Vec<lunar_core::mission::MissionItem>) {
        let mut lock = self
            .shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.mission_on_vehicle = Some(items);
        (self.repaint)();
    }

    /// Copies vehicle mission items into draft (excluding seq 0 home item).
    pub fn copy_vehicle_to_draft(&self) {
        let mut lock = self
            .shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(on_vehicle) = &lock.mission_on_vehicle {
            let valid_items: Vec<lunar_core::mission::MissionItem> = on_vehicle
                .iter()
                .filter(|it| it.seq != 0)
                .cloned()
                .enumerate()
                .map(|(idx, mut it)| {
                    it.seq = (idx + 1) as u16;
                    it
                })
                .collect();
            lock.mission_draft.items = valid_items;
        }
        (self.repaint)();
    }

    /// Triggers reading the vehicle mission once.
    pub fn read_vehicle_mission(&self) {
        if !self.authorize(
            Permission::ViewTelemetry,
            lunar_core::lang::pick("Görev oku", "Read mission"),
        ) {
            return;
        }
        let client = self.raw_mission_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        let mission_lock = Arc::clone(&self.mission_lock);
        {
            let mut lock = self
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.mission_is_reading = true;
            lock.mission_read_error = None;
        }
        (self.repaint)();

        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                let _guard = match tokio::time::timeout(
                    Duration::from_secs(20),
                    mission_lock.lock(),
                )
                .await
                {
                    Ok(g) => g,
                    Err(_) => {
                        let mut lock = shared
                            .write()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        lock.mission_is_reading = false;
                        lock.mission_read_error = Some(
                            lunar_core::lang::pick(
                                "Görev aktarımı meşgul, tekrar deneyin",
                                "Mission transfer busy, try again",
                            )
                            .to_string(),
                        );
                        drop(lock);
                        repaint();
                        return;
                    }
                };
                if let Some(mc) = client {
                    match mc.download(lunar_core::mission::MissionType::Mission).await {
                        Ok(items) => {
                            let mut lock = shared
                                .write()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.mission_on_vehicle = Some(items);
                            lock.mission_is_reading = false;
                            lock.mission_read_error = None;
                        }
                        Err(e) => {
                            let mut lock = shared
                                .write()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.mission_on_vehicle = None;
                            lock.mission_is_reading = false;
                            lock.mission_read_error = Some(crate::mission::map_mission_error(&e));
                        }
                    }
                } else {
                    let mut lock = shared
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.mission_is_reading = false;
                    lock.mission_read_error = Some(
                        lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected")
                            .to_string(),
                    );
                }
                drop(_guard);
                repaint();
            });
        }
    }

    /// Uploads draft to vehicle with validation.
    pub fn upload_mission(&self, confirm_far: bool) {
        let action_label = lunar_core::lang::pick("Görev Yükle", "Upload Mission");
        if !self.authorize(Permission::MissionEdit, action_label) {
            return;
        }
        let client = self.raw_mission_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        let outcome_tx = self.outcome_tx.clone();
        let mission_lock = Arc::clone(&self.mission_lock);
        let draft = self.snapshot().mission_draft;
        let on_ground = self.snapshot().telemetry.armed != Some(true);

        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                let res = match tokio::time::timeout(Duration::from_secs(20), mission_lock.lock())
                    .await
                {
                    Ok(_guard) => {
                        let upload_res = if let Some(mc) = client {
                            match crate::mission::upload_draft(&mc, &draft, confirm_far, on_ground)
                                .await
                            {
                                Ok(_uploaded_items) => {
                                    match mc
                                        .download(lunar_core::mission::MissionType::Mission)
                                        .await
                                    {
                                        Ok(downloaded_items) => {
                                            let mut lock = shared
                                                .write()
                                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                                            lock.mission_on_vehicle = Some(downloaded_items);
                                            Ok(())
                                        }
                                        Err(e) => {
                                            let mut lock = shared
                                                .write()
                                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                                            lock.mission_on_vehicle = None;
                                            Err(crate::commands::UiError::new(
                                                lunar_core::lang::pick(
                                                    "Yükleme sonrası görev okunamadı",
                                                    "Could not read mission after upload",
                                                ),
                                                crate::mission::map_mission_error(&e),
                                            ))
                                        }
                                    }
                                }
                                Err(crate::mission::UploadError::Danger(d)) => {
                                    Err(crate::commands::UiError::new(
                                        lunar_core::lang::pick(
                                            "Doğrulama hatası",
                                            "Validation error",
                                        ),
                                        d.join("; "),
                                    ))
                                }
                                Err(crate::mission::UploadError::NeedConfirmation(w)) => {
                                    Err(crate::commands::UiError::new(
                                        lunar_core::lang::pick(
                                            "Onay gerekli",
                                            "Confirmation required",
                                        ),
                                        w.join("; "),
                                    ))
                                }
                                Err(crate::mission::UploadError::Failed(f)) => {
                                    Err(crate::commands::UiError::new(
                                        lunar_core::lang::pick(
                                            "Yükleme başarısız",
                                            "Upload failed",
                                        ),
                                        f,
                                    ))
                                }
                            }
                        } else {
                            Err(crate::commands::UiError::new(
                                lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                                "no vehicle",
                            ))
                        };
                        drop(_guard);
                        upload_res
                    }
                    Err(_) => {
                        let msg = lunar_core::lang::pick(
                            "Görev aktarımı meşgul, tekrar deneyin",
                            "Mission transfer busy, try again",
                        );
                        Err(crate::commands::UiError::new(msg, msg))
                    }
                };
                let _ = outcome_tx.send(crate::commands::CommandOutcome {
                    name: action_label.to_string(),
                    result: res,
                });
                repaint();
            });
        }
    }

    /// Uploads draft, and upon successful MISSION_ACK, starts the mission.
    pub fn upload_and_start_mission(&self) {
        let action_label = lunar_core::lang::pick("Görev Başlat", "Start Mission");
        if !self.authorize(Permission::MissionEdit, action_label) {
            return;
        }
        let client = self.raw_mission_client();
        let cmd_client = self.raw_command_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        let outcome_tx = self.outcome_tx.clone();
        let mission_lock = Arc::clone(&self.mission_lock);
        let draft = self.snapshot().mission_draft;
        let on_ground = self.snapshot().telemetry.armed != Some(true);

        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                let res = match tokio::time::timeout(Duration::from_secs(20), mission_lock.lock())
                    .await
                {
                    Ok(_guard) => {
                        let r = if let (Some(mc), Some(cc)) = (client, cmd_client) {
                            match crate::mission::upload_draft(&mc, &draft, false, on_ground).await
                            {
                                Ok(_uploaded_items) => {
                                    match mc
                                        .download(lunar_core::mission::MissionType::Mission)
                                        .await
                                    {
                                        Ok(downloaded_items) => {
                                            let matches = crate::mission::missions_equal(
                                                Some(&draft.items),
                                                Some(&downloaded_items),
                                            );
                                            {
                                                let mut lock = shared.write().unwrap_or_else(
                                                    std::sync::PoisonError::into_inner,
                                                );
                                                lock.mission_on_vehicle = Some(downloaded_items);
                                            }
                                            if matches {
                                                crate::commands::start_mission(Some(&cc)).await
                                            } else {
                                                Err(crate::commands::UiError::new(
                                                    lunar_core::lang::pick(
                                                        "Görev eşleşmiyor",
                                                        "Mission mismatch",
                                                    ),
                                                    lunar_core::lang::pick(
                                                        "Araçtan okunan görev taslak ile uyuşmuyor",
                                                        "Mission read from vehicle does not match draft",
                                                    ),
                                                ))
                                            }
                                        }
                                        Err(e) => {
                                            let mut lock = shared
                                                .write()
                                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                                            lock.mission_on_vehicle = None;
                                            Err(crate::commands::UiError::new(
                                                lunar_core::lang::pick(
                                                    "Yükleme sonrası görev okunamadı",
                                                    "Could not read mission after upload",
                                                ),
                                                crate::mission::map_mission_error(&e),
                                            ))
                                        }
                                    }
                                }
                                Err(crate::mission::UploadError::Danger(d)) => {
                                    Err(crate::commands::UiError::new(
                                        lunar_core::lang::pick(
                                            "Doğrulama hatası",
                                            "Validation error",
                                        ),
                                        d.join("; "),
                                    ))
                                }
                                Err(crate::mission::UploadError::NeedConfirmation(w)) => {
                                    Err(crate::commands::UiError::new(
                                        lunar_core::lang::pick(
                                            "Onay gerekli",
                                            "Confirmation required",
                                        ),
                                        w.join("; "),
                                    ))
                                }
                                Err(crate::mission::UploadError::Failed(f)) => {
                                    Err(crate::commands::UiError::new(
                                        lunar_core::lang::pick(
                                            "Yükleme başarısız",
                                            "Upload failed",
                                        ),
                                        f,
                                    ))
                                }
                            }
                        } else {
                            Err(crate::commands::UiError::new(
                                lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                                "no vehicle",
                            ))
                        };
                        drop(_guard);
                        r
                    }
                    Err(_) => {
                        let msg = lunar_core::lang::pick(
                            "Görev aktarımı meşgul, tekrar deneyin",
                            "Mission transfer busy, try again",
                        );
                        Err(crate::commands::UiError::new(msg, msg))
                    }
                };
                let _ = outcome_tx.send(crate::commands::CommandOutcome {
                    name: action_label.to_string(),
                    result: res,
                });
                repaint();
            });
        }
    }

    /// Clears the vehicle mission.
    pub fn clear_mission(&self) {
        let action_label = lunar_core::lang::pick("Görev Temizle", "Clear Mission");
        if !self.authorize(Permission::MissionEdit, action_label) {
            return;
        }
        let client = self.raw_mission_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        let outcome_tx = self.outcome_tx.clone();
        let mission_lock = Arc::clone(&self.mission_lock);

        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                let res = match tokio::time::timeout(Duration::from_secs(20), mission_lock.lock())
                    .await
                {
                    Ok(_guard) => {
                        let r = if let Some(mc) = client {
                            match mc.clear(lunar_core::mission::MissionType::Mission).await {
                                Ok(()) => {
                                    let mut lock = shared
                                        .write()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                                    lock.mission_on_vehicle = Some(Vec::new());
                                    Ok(())
                                }
                                Err(e) => Err(crate::commands::UiError::new(
                                    lunar_core::lang::pick(
                                        "Görev silinemedi",
                                        "Could not clear mission",
                                    ),
                                    crate::mission::map_mission_error(&e),
                                )),
                            }
                        } else {
                            Err(crate::commands::UiError::new(
                                lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                                "no vehicle",
                            ))
                        };
                        drop(_guard);
                        r
                    }
                    Err(_) => {
                        let msg = lunar_core::lang::pick(
                            "Görev aktarımı meşgul, tekrar deneyin",
                            "Mission transfer busy, try again",
                        );
                        Err(crate::commands::UiError::new(msg, msg))
                    }
                };
                let _ = outcome_tx.send(crate::commands::CommandOutcome {
                    name: action_label.to_string(),
                    result: res,
                });
                repaint();
            });
        }
    }

    /// Runs start mission guard on the connected vehicle, serialized with other mission operations.
    pub async fn start_mission_guard(
        &self,
        draft_items: &[lunar_core::mission::MissionItem],
    ) -> Result<
        (
            crate::mission::StartMissionGuard,
            Vec<lunar_core::mission::MissionItem>,
        ),
        String,
    > {
        if !self.authorize(
            Permission::StartMission,
            lunar_core::lang::pick("Görev başlat kontrolü", "Start mission check"),
        ) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }
        let client = self.raw_mission_client();
        let Some(mc) = client else {
            return Err(
                lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string(),
            );
        };
        crate::mission::start_mission_guard(&mc, draft_items).await
    }

    /// Triggers pulling all parameters from the vehicle.
    pub fn pull_params(&self) {
        if !self.authorize(
            Permission::ViewTelemetry,
            lunar_core::lang::pick("Parametreleri çek", "Fetch parameters"),
        ) {
            return;
        }
        let client = self.raw_param_client();
        let repaint = Arc::clone(&self.repaint);
        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                if let Some(pc) = client {
                    let _ = pc.pull_all().await;
                    repaint();
                }
            });
        }
    }

    /// Access to the sound manager.
    pub fn sound(&self) -> &crate::sound::SoundManager {
        &self.sound
    }

    /// Dismiss an alert by its ID.
    pub fn dismiss_alert(&self, id: u64) {
        let _ = self.cmd_tx.send(SessionCmd::DismissAlert(id));
    }

    /// Clear all active alerts.
    pub fn clear_alerts(&self) {
        let _ = self.cmd_tx.send(SessionCmd::ClearAlerts);
    }

    /// Polls a single pending command outcome.
    pub fn poll_outcome(&self) -> Option<CommandOutcome> {
        self.outcome_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .try_recv()
            .ok()
    }

    /// Drains and returns all pending command outcomes.
    pub fn poll_outcomes(&self) -> Vec<CommandOutcome> {
        let mut list = Vec::new();
        if let Ok(mut rx) = self.outcome_rx.lock() {
            while let Ok(outcome) = rx.try_recv() {
                list.push(outcome);
            }
        }
        list
    }

    /// Asynchronously executes a command future on the session runtime and posts the outcome.
    pub(crate) fn execute_command(
        &self,
        name: impl Into<String>,
        fut: impl std::future::Future<Output = Result<(), UiError>> + Send + 'static,
    ) {
        let name = name.into();
        let outcome_tx = self.outcome_tx.clone();
        let repaint = Arc::clone(&self.repaint);
        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                let result = fut.await;
                let _ = outcome_tx.send(CommandOutcome { name, result });
                repaint();
            });
        } else {
            let _ = outcome_tx.send(CommandOutcome {
                name,
                result: Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "runtime not available",
                )),
            });
            repaint();
        }
    }

    /// Returns `true` if the current user's role allows flight control commands (including joystick).
    pub fn can_flight_control(&self) -> bool {
        self.actor()
            .is_some_and(|(_, role)| allows(role, Permission::FlightControl))
    }

    /// Returns `true` if the current user's role allows vehicle/sharing configuration.
    pub fn can_vehicle_config(&self) -> bool {
        self.actor()
            .is_some_and(|(_, role)| allows(role, Permission::VehicleConfig))
    }

    /// Initializes the sharing configuration at startup without triggering auth error toasts.
    pub fn init_share_config(&self, config: crate::share::ShareConfig) {
        *self
            .share_config
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = config.clone();
        let _ = self.cmd_tx.send(SessionCmd::UpdateShareConfig(config));
    }

    /// Updates the MAVLink network sharing configuration, enforcing permissions and armed safety.
    pub fn set_share_config(&self, config: crate::share::ShareConfig) -> Result<(), String> {
        let action = lunar_core::lang::pick("Ağ paylaşımı ayarları", "Network sharing settings");
        if !self.authorize(Permission::VehicleConfig, action) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }

        let prev = self
            .share_config
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();

        let enabling_full_control = config.mode == crate::share::ShareMode::FullControl
            && (prev.mode != crate::share::ShareMode::FullControl
                || (!prev.enabled && config.enabled));
        if enabling_full_control {
            if !self.authorize(
                Permission::FlightControl,
                lunar_core::lang::pick("Paylaşım tam kontrol modu", "Sharing full control mode"),
            ) {
                return Err(lunar_core::lang::pick(
                    "Tam kontrol modu için Uçuş Kontrolü yetkisi gerekir",
                    "Flight Control permission is required for Full Control mode",
                )
                .to_string());
            }
            let snap = self.snapshot();
            let is_armed = snap.telemetry.armed == Some(true)
                || self
                    .raw_command_client()
                    .is_some_and(|c| c.is_armed_or_arming());
            if is_armed {
                return Err(lunar_core::lang::pick(
                    "Araç arm durumundayken Tam Kontrol açılamaz. Önce disarm edin.",
                    "Cannot enable Full Control while the vehicle is armed. Disarm first.",
                )
                .to_string());
            }
        }

        *self
            .share_config
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = config.clone();
        let _ = self.cmd_tx.send(SessionCmd::UpdateShareConfig(config));
        Ok(())
    }

    /// Kicks a connected sharing peer and ignores its packets for 60 seconds.
    pub fn kick_share_client(&self, addr: std::net::SocketAddr) {
        if !self.authorize(
            Permission::VehicleConfig,
            lunar_core::lang::pick("Paylaşım istemcisini çıkar", "Kick sharing client"),
        ) {
            return;
        }
        let _ = self.cmd_tx.send(SessionCmd::KickShareClient(addr));
    }

    /// Returns `true` while the 20 Hz `MANUAL_CONTROL` sender task is active.
    pub fn is_manual_control_active(&self) -> bool {
        self.manual.is_active()
    }

    /// Updates the latest normalized joystick axes (`-1.0..=1.0`, centre `0.0`) and refreshes
    /// the watchdog timestamp used by the 20 Hz sender task.
    pub fn set_manual_axes(&self, roll: f32, pitch: f32, thr: f32, yaw: f32) {
        self.manual.set_axes(roll, pitch, thr, yaw);
    }

    /// Starts sending `MANUAL_CONTROL` at 20 Hz if permitted and a vehicle is connected.
    pub fn start_manual_control(&self) -> bool {
        self.start_manual_control_with(MANUAL_CONTROL_PERIOD, MANUAL_CONTROL_STALE_TIMEOUT)
    }

    /// Starts sending `MANUAL_CONTROL` with explicit send period and stale-axes timeout.
    pub fn start_manual_control_with(&self, period: Duration, stale_timeout: Duration) -> bool {
        let action = lunar_core::lang::pick("Joystick kontrolü", "Joystick control");
        if !self.authorize(Permission::FlightControl, action) {
            return false;
        }
        if self.snapshot().status != SessionStatus::Connected {
            return false;
        }
        let Some(cmd_client) = self.raw_command_client() else {
            return false;
        };
        let Some(rt) = &self.rt_handle else {
            return false;
        };
        self.manual
            .start_with(cmd_client, rt, period, stale_timeout);
        true
    }

    /// Stops the 20 Hz `MANUAL_CONTROL` sender (user disabled).
    pub fn stop_manual_control(&self) {
        self.manual
            .stop_with_reason(ManualControlStopReason::UserDisabled);
    }

    /// Stops the 20 Hz `MANUAL_CONTROL` sender with an explicit reason (e.g. device disconnect).
    pub fn stop_manual_control_reason(&self, reason: ManualControlStopReason) {
        self.manual.stop_with_reason(reason);
    }

    /// Drains pending manual-control stop notifications for UI toasts.
    pub fn poll_manual_control_stops(&self) -> Vec<ManualControlStopReason> {
        let mut out = Vec::new();
        if let Ok(mut rx) = self.manual_stop_rx.lock() {
            while let Ok(reason) = rx.try_recv() {
                out.push(reason);
            }
        }
        out
    }

    /// Starts RTK correction injection from `source` to the connected vehicle.
    ///
    /// Requires a connected vehicle and [`Permission::FlightControl`].
    pub fn start_rtk(&self, source: lunar_core::rtk::RtkSource) -> Result<(), String> {
        let action = lunar_core::lang::pick("RTK düzeltme başlat", "Start RTK corrections");
        if !self.authorize(Permission::FlightControl, action) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }
        if self.snapshot().status != SessionStatus::Connected {
            return Err(
                lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string(),
            );
        }
        let target = self
            .rtk_target
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some((sender, identity)) = target else {
            return Err(
                lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string(),
            );
        };
        let Some(rt) = &self.rt_handle else {
            return Err(lunar_core::lang::pick(
                "Arka plan çalışma zamanı kullanılamıyor",
                "Background runtime unavailable",
            )
            .to_string());
        };

        // Stop any previously active injector before starting a new one.
        if let Some(prev) = self
            .rtk_handle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            prev.stop();
        }

        let _guard = rt.enter();
        let handle =
            lunar_core::rtk::RtkInjector::start(source, sender, identity, self.rtk_pos_rx.clone());
        let initial_status = handle.status();
        *self
            .rtk_handle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handle);
        {
            let mut lock = self
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.rtk_active = true;
            lock.rtk_status = initial_status;
            lock.push_event(
                EventSeverity::Info,
                lunar_core::lang::pick("RTK enjeksiyonu başlatıldı", "RTK injection started")
                    .to_string(),
                EventSource::Gcs,
            );
        }
        (self.repaint)();
        Ok(())
    }

    /// Stops any active RTK correction injection.
    pub fn stop_rtk(&self) {
        let prev = self
            .rtk_handle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let had_active = prev.is_some();
        if let Some(handle) = prev {
            handle.stop();
        }
        {
            let mut lock = self
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.rtk_active = false;
            lock.rtk_status.state = lunar_core::rtk::RtkState::Stopped;
            lock.rtk_status.bytes_per_s = 0.0;
            if had_active {
                lock.push_event(
                    EventSeverity::Info,
                    lunar_core::lang::pick("RTK enjeksiyonu durduruldu", "RTK injection stopped")
                        .to_string(),
                    EventSource::Gcs,
                );
            }
        }
        (self.repaint)();
    }

    /// Returns the latest RTK injector status.
    pub fn rtk_status(&self) -> lunar_core::rtk::RtkStatus {
        let guard = self
            .rtk_handle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(handle) = guard.as_ref() {
            handle.status()
        } else {
            self.shared
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .rtk_status
                .clone()
        }
    }

    /// Dispatches an Arm command.
    pub fn send_arm(&self, force: bool) {
        if !self.authorize(Permission::FlightControl, "Arm") {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command("Arm", async move {
            crate::commands::arm(client.as_ref(), force).await
        });
    }

    /// Dispatches a Disarm command.
    pub fn send_disarm(&self, force: bool) {
        if !self.authorize(Permission::FlightControl, "Disarm") {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command("Disarm", async move {
            crate::commands::disarm(client.as_ref(), force).await
        });
    }

    /// Dispatches a mode change command.
    pub fn send_set_mode(&self, mode: u32) {
        let fallback = lunar_core::lang::pick("Mod", "Mode");
        let mode_name = lunar_core::vehicle::copter_mode_name(mode).unwrap_or(fallback);
        let action_name = format!("{fallback} ({mode_name})");
        if !self.authorize(Permission::FlightControl, &action_name) {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command(action_name, async move {
            crate::commands::set_mode(client.as_ref(), mode).await
        });
    }

    /// Dispatches a Takeoff command.
    pub fn send_takeoff(&self, alt_m: f32) {
        let action = lunar_core::lang::pick("Kalkış", "Takeoff");
        if !self.authorize(Permission::FlightControl, action) {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command(action, async move {
            crate::commands::takeoff(client.as_ref(), alt_m).await
        });
    }

    /// Dispatches a Land command.
    pub fn send_land(&self) {
        let action = lunar_core::lang::pick("İniş", "Land");
        if !self.authorize(Permission::SafetyCommand, action) {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command(action, async move {
            crate::commands::land(client.as_ref()).await
        });
    }

    /// Dispatches an RTL command.
    pub fn send_rtl(&self) {
        if !self.authorize(Permission::SafetyCommand, "RTL") {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command(
            "RTL",
            async move { crate::commands::rtl(client.as_ref()).await },
        );
    }

    /// Dispatches a start mission command.
    pub fn send_start_mission(&self) {
        let action = lunar_core::lang::pick("Görev başlat", "Start mission");
        if !self.authorize(Permission::StartMission, action) {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command(action, async move {
            crate::commands::start_mission(client.as_ref()).await
        });
    }

    /// Dispatches a Pause command (sets BRAKE mode 17).
    pub fn send_pause(&self) {
        let action = lunar_core::lang::pick("Duraklat", "Pause");
        if !self.authorize(Permission::SafetyCommand, action) {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command(action, async move {
            crate::commands::set_mode(client.as_ref(), 17).await
        });
    }

    /// Dispatches a Goto command.
    pub fn send_goto(&self, lat: f64, lon: f64, alt: f32) {
        let action = lunar_core::lang::pick("Buraya git", "Fly to here");
        if !self.authorize(Permission::FlightControl, action) {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command(action, async move {
            crate::commands::goto(client.as_ref(), lat, lon, alt).await
        });
    }

    /// Shared dispatch helper for camera, gimbal, and ROI commands (`Permission::FlightControl`).
    fn dispatch_flight_cmd<F, Fut, R>(&self, action: &str, op: F)
    where
        F: FnOnce(lunar_core::command::CommandClient) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<R, lunar_core::command::CommandError>>
            + Send
            + 'static,
    {
        if !self.authorize(Permission::FlightControl, action) {
            return;
        }
        let client = self.raw_command_client();
        self.execute_command(action, async move {
            let Some(client) = client else {
                return Err(UiError::new(
                    lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
                    "not connected",
                ));
            };
            op(client)
                .await
                .map(|_| ())
                .map_err(crate::commands::map_cmd_error)
        });
    }

    /// Triggers a single still photo capture via `MAV_CMD_DO_DIGICAM_CONTROL`.
    pub fn send_take_photo(&self) {
        let action = lunar_core::lang::pick("Fotoğraf çek", "Take photo");
        self.dispatch_flight_cmd(action, |c| async move { c.take_photo().await });
    }

    /// Configures distance-based camera triggering (`0.0` disables triggering).
    pub fn send_camera_trigger_distance(&self, distance_m: f32) {
        let action = if distance_m <= 0.0 {
            lunar_core::lang::pick("Mesafe tetiklemeyi kapat", "Disable distance trigger")
        } else {
            lunar_core::lang::pick("Mesafe tetiklemeyi aç", "Enable distance trigger")
        };
        self.dispatch_flight_cmd(action, move |c| async move {
            c.set_camera_trigger_distance(distance_m).await
        });
    }

    /// Points the gimbal using MAVLink targeting (`MAV_CMD_DO_MOUNT_CONTROL`).
    pub fn send_gimbal_angles(&self, pitch_deg: f32, yaw_deg: f32) {
        let action = lunar_core::lang::pick("Gimbal açısı", "Set gimbal angle");
        self.dispatch_flight_cmd(action, move |c| async move {
            c.set_gimbal_angles(pitch_deg, yaw_deg).await
        });
    }

    /// Commands the gimbal mount to its neutral stow position.
    pub fn send_gimbal_neutral(&self) {
        let action = lunar_core::lang::pick("Gimbal nötr", "Gimbal neutral");
        self.dispatch_flight_cmd(action, |c| async move { c.set_gimbal_neutral().await });
    }

    /// Switches gimbal control to RC transmitter channels.
    pub fn send_gimbal_rc(&self) {
        let action = lunar_core::lang::pick("Gimbal RC modu", "Gimbal RC mode");
        self.dispatch_flight_cmd(action, |c| async move { c.set_gimbal_rc_targeting().await });
    }

    /// Points camera / gimbal ROI toward `(lat, lon, alt_m)` via `MAV_CMD_DO_SET_ROI_LOCATION`.
    pub fn send_set_roi(&self, lat: f64, lon: f64, alt_m: f32) {
        let action = lunar_core::lang::pick("Buraya bak (ROI)", "Look here (ROI)");
        self.dispatch_flight_cmd(action, move |c| async move {
            c.set_roi_location(lat, lon, alt_m).await
        });
    }

    /// Clears the active region of interest via `MAV_CMD_DO_SET_ROI_NONE`.
    pub fn send_clear_roi(&self) {
        let action = lunar_core::lang::pick("ROI'yi kaldır", "Clear ROI");
        self.dispatch_flight_cmd(action, |c| async move { c.set_roi_none().await });
    }

    /// Executes a command on behalf of an authenticated remote user.
    pub async fn remote_command(&self, actor: &User, cmd: RemoteCommand) -> Result<(), String> {
        let label = cmd.label();
        if !self.authorize_as(actor, cmd.permission(), &label) {
            return Err(if lunar_core::lang::is_english() {
                format!(
                    "You do not have permission for this action ({})",
                    actor.role.label()
                )
            } else {
                format!("Bu işlem için yetkiniz yok ({})", actor.role.label())
            });
        }

        let client = self.raw_command_client();
        let res = match cmd {
            RemoteCommand::Arm => crate::commands::arm(client.as_ref(), false).await,
            RemoteCommand::Disarm => crate::commands::disarm(client.as_ref(), false).await,
            RemoteCommand::SetMode(mode) => crate::commands::set_mode(client.as_ref(), mode).await,
            RemoteCommand::Takeoff(alt) => crate::commands::takeoff(client.as_ref(), alt).await,
            RemoteCommand::Land => crate::commands::land(client.as_ref()).await,
            RemoteCommand::Rtl => crate::commands::rtl(client.as_ref()).await,
            RemoteCommand::Pause => crate::commands::set_mode(client.as_ref(), 17).await,
            RemoteCommand::Goto { lat, lon, alt } => {
                crate::commands::goto(client.as_ref(), lat, lon, alt).await
            }
            RemoteCommand::StartMission => crate::commands::start_mission(client.as_ref()).await,
        };

        res.map_err(|e| e.message_tr)
    }

    /// Returns active arm blockers if connected.
    pub fn arm_blockers(&self) -> Result<Vec<String>, UiError> {
        let client = self.raw_command_client();
        crate::commands::arm_blockers(client.as_ref())
    }

    /// Sets whether automatic `.tlog` telemetry recording is enabled on connections.
    pub fn set_tlog_enabled(&self, enabled: bool) {
        self.tlog_enabled.store(enabled, Ordering::Relaxed);
    }

    /// Returns whether automatic `.tlog` telemetry recording is enabled on connections.
    pub fn tlog_enabled(&self) -> bool {
        self.tlog_enabled.load(Ordering::Relaxed)
    }

    /// Asynchronously initiates a connection to the specified link target with an optional signing key.
    pub fn connect(&self, link: &str, key_name: Option<&str>) {
        if !self.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Bağlan", "Connect"),
        ) {
            return;
        }
        let _ = self.cmd_tx.send(SessionCmd::Connect {
            link: link.to_string(),
            options: None,
            key_name: key_name.map(str::to_string),
        });
    }

    /// Asynchronously initiates a connection with custom options and an optional signing key.
    pub fn connect_with_options(
        &self,
        link: &str,
        options: ConnectionOptions,
        key_name: Option<&str>,
    ) {
        if !self.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Bağlan", "Connect"),
        ) {
            return;
        }
        let _ = self.cmd_tx.send(SessionCmd::Connect {
            link: link.to_string(),
            options: Some(Box::new(options)),
            key_name: key_name.map(str::to_string),
        });
    }

    /// Returns the latest MAVLink inspector statistics.
    pub fn inspector_stats(&self) -> Vec<lunar_core::connection::MessageRateStat> {
        let guard = self
            .inspector
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(insp) = guard.as_ref() {
            insp.stats()
        } else {
            Vec::new()
        }
    }

    /// Requests the list of DataFlash logs from the connected vehicle.
    pub async fn logs_list(
        &self,
    ) -> Result<Vec<lunar_core::logs::LogEntry>, lunar_core::logs::LogError> {
        let client = self
            .logs
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(c) = client else {
            return Err(lunar_core::logs::LogError::NoVehicle);
        };
        c.list_logs().await
    }

    /// Starts downloading a DataFlash log file.
    pub async fn logs_start_download(
        &self,
        id: u16,
        size: u32,
        destination_path: std::path::PathBuf,
    ) -> Result<(), lunar_core::logs::LogError> {
        let client = self
            .logs
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(c) = client else {
            return Err(lunar_core::logs::LogError::NoVehicle);
        };
        c.start_download(id, size, destination_path).await
    }

    /// Cancels active DataFlash log download if any.
    pub async fn logs_cancel(&self) {
        let client = self
            .logs
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(c) = client {
            c.cancel_download().await;
        }
    }

    /// Returns current DataFlash download progress snapshot.
    pub fn logs_progress(&self) -> Option<lunar_core::logs::LogDownloadProgress> {
        let client = self
            .logs
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        client.and_then(|c| (*c.progress().borrow()).clone())
    }

    /// Returns current active MAVFTP transfer progress, if any.
    pub fn ftp_progress(&self) -> Option<crate::ftp::FtpTransferProgress> {
        self.ftp_progress
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns `true` only when an active FTP client exists and the connected vehicle
    /// advertised `MAV_PROTOCOL_CAPABILITY_FTP` in `AUTOPILOT_VERSION`.
    pub fn ftp_available(&self) -> bool {
        let has_client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some();
        let capable = *self
            .ftp_capable
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            == Some(true);
        has_client && capable
    }

    /// Downloads DataFlash log `id` over MAVFTP into `dest` (via a `.part` staging file),
    /// verifying that the downloaded size matches the FTP listing and (when > 0) `expected_size`.
    pub fn spawn_log_download_ftp(
        &self,
        id: u16,
        expected_size: u32,
        dest: PathBuf,
        cancel: crate::ftp::FtpCancelToken,
    ) -> tokio::sync::mpsc::UnboundedReceiver<
        Result<crate::log_ftp::LogFtpOutcome, crate::log_ftp::LogFtpError>,
    > {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let action = lunar_core::lang::pick("FTP Log İndir", "FTP Download Log");
        let has_perm = self.authorize(Permission::ViewTelemetry, action);
        if !has_perm {
            let _ = tx.send(Err(crate::log_ftp::LogFtpError::Transfer(
                lunar_core::lang::pick(
                    "Bu işlem için yetkiniz yok",
                    "You do not have permission for this action",
                )
                .to_string(),
            )));
            (self.repaint)();
            return rx;
        }
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let capable = *self
            .ftp_capable
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            == Some(true);
        if client.is_none() || !capable {
            let _ = tx.send(Err(crate::log_ftp::LogFtpError::NotSupported));
            (self.repaint)();
            return rx;
        }
        let progress_slot = Arc::clone(&self.ftp_progress);
        let repaint = Arc::clone(&self.repaint);
        if let Some(rt) = self.rt_handle() {
            rt.spawn(async move {
                let res = run_log_download_ftp(
                    client,
                    has_perm,
                    progress_slot,
                    Arc::clone(&repaint),
                    id,
                    expected_size,
                    dest,
                    cancel,
                )
                .await;
                let _ = tx.send(res);
                repaint();
            });
        } else {
            let _ = tx.send(Err(crate::log_ftp::LogFtpError::Transfer(
                lunar_core::lang::pick(
                    "Arka plan çalışma zamanı başlatılamadı",
                    "Background runtime unavailable",
                )
                .to_string(),
            )));
            repaint();
        }
        rx
    }

    fn is_ftp_armed(&self) -> bool {
        let snap_armed = self
            .shared
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .telemetry
            .armed
            == Some(true);
        let client_armed = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(lunar_core::ftp::FtpClient::is_armed);
        snap_armed || client_armed
    }

    fn has_ftp_perm(&self, perm: Permission) -> bool {
        self.actor()
            .map(|(_, role)| allows(role, perm))
            .unwrap_or(false)
    }

    /// Returns true if the current user can perform mutating MAVFTP operations now.
    pub fn can_ftp_write(&self) -> bool {
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some();
        let armed = self.is_ftp_armed();
        crate::ftp::check_ftp_write_allowed(
            client,
            armed,
            self.has_ftp_perm(Permission::VehicleConfig),
        )
        .is_ok()
    }

    /// Lists entries in a directory on the vehicle via MAVFTP (folders first).
    pub async fn ftp_list(&self, path: &str) -> Result<Vec<crate::ftp::Entry>, String> {
        let action = lunar_core::lang::pick("FTP Dizin Listele", "FTP List Directory");
        let has_perm = self.authorize(Permission::ViewTelemetry, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        run_ftp_list(client, has_perm, path).await
    }

    /// Spawns [`Self::ftp_list`] on the session runtime and returns a one-shot receiver.
    pub fn spawn_ftp_list(
        &self,
        path: String,
    ) -> tokio::sync::mpsc::UnboundedReceiver<Result<Vec<crate::ftp::Entry>, String>> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let action = lunar_core::lang::pick("FTP Dizin Listele", "FTP List Directory");
        let has_perm = self.authorize(Permission::ViewTelemetry, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let repaint = Arc::clone(&self.repaint);
        if let Some(rt) = self.rt_handle() {
            rt.spawn(async move {
                let res = run_ftp_list(client, has_perm, &path).await;
                let _ = tx.send(res);
                repaint();
            });
        } else {
            let _ = tx.send(Err(lunar_core::lang::pick(
                "Arka plan çalışma zamanı başlatılamadı",
                "Background runtime unavailable",
            )
            .to_string()));
        }
        rx
    }

    /// Downloads a remote file via MAVFTP to `dest`. Returns byte count written.
    pub async fn ftp_download(
        &self,
        remote_path: &str,
        dest: std::path::PathBuf,
        cancel: crate::ftp::FtpCancelToken,
    ) -> Result<usize, String> {
        let action = lunar_core::lang::pick("FTP Dosya İndir", "FTP Download File");
        let has_perm = self.authorize(Permission::ViewTelemetry, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let progress_slot = Arc::clone(&self.ftp_progress);
        let repaint = Arc::clone(&self.repaint);
        run_ftp_download(
            client,
            has_perm,
            progress_slot,
            repaint,
            remote_path,
            dest,
            cancel,
        )
        .await
    }

    /// Spawns [`Self::ftp_download`] on the session runtime and returns a one-shot receiver.
    pub fn spawn_ftp_download(
        &self,
        remote_path: String,
        dest: std::path::PathBuf,
        cancel: crate::ftp::FtpCancelToken,
    ) -> tokio::sync::mpsc::UnboundedReceiver<Result<usize, String>> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let action = lunar_core::lang::pick("FTP Dosya İndir", "FTP Download File");
        let has_perm = self.authorize(Permission::ViewTelemetry, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let progress_slot = Arc::clone(&self.ftp_progress);
        let repaint = Arc::clone(&self.repaint);
        if let Some(rt) = self.rt_handle() {
            rt.spawn(async move {
                let res = run_ftp_download(
                    client,
                    has_perm,
                    progress_slot,
                    Arc::clone(&repaint),
                    &remote_path,
                    dest,
                    cancel,
                )
                .await;
                let _ = tx.send(res);
                repaint();
            });
        } else {
            let _ = tx.send(Err(lunar_core::lang::pick(
                "Arka plan çalışma zamanı başlatılamadı",
                "Background runtime unavailable",
            )
            .to_string()));
        }
        rx
    }

    /// Uploads a local file via MAVFTP to `remote_path` and verifies CRC32.
    /// Refused while armed or without `Permission::VehicleConfig`.
    pub async fn ftp_upload(
        &self,
        src: std::path::PathBuf,
        remote_path: &str,
        cancel: crate::ftp::FtpCancelToken,
    ) -> Result<crate::ftp::FtpUploadResult, String> {
        let action = lunar_core::lang::pick("FTP Dosya Yükle", "FTP Upload File");
        let has_perm = self.authorize(Permission::VehicleConfig, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let armed = self.is_ftp_armed();
        let progress_slot = Arc::clone(&self.ftp_progress);
        let repaint = Arc::clone(&self.repaint);
        run_ftp_upload(
            client,
            armed,
            has_perm,
            progress_slot,
            repaint,
            src,
            remote_path,
            cancel,
        )
        .await
    }

    /// Spawns [`Self::ftp_upload`] on the session runtime and returns a one-shot receiver.
    pub fn spawn_ftp_upload(
        &self,
        src: std::path::PathBuf,
        remote_path: String,
        cancel: crate::ftp::FtpCancelToken,
    ) -> tokio::sync::mpsc::UnboundedReceiver<Result<crate::ftp::FtpUploadResult, String>> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let action = lunar_core::lang::pick("FTP Dosya Yükle", "FTP Upload File");
        let has_perm = self.authorize(Permission::VehicleConfig, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let armed = self.is_ftp_armed();
        let progress_slot = Arc::clone(&self.ftp_progress);
        let repaint = Arc::clone(&self.repaint);
        if let Some(rt) = self.rt_handle() {
            rt.spawn(async move {
                let res = run_ftp_upload(
                    client,
                    armed,
                    has_perm,
                    progress_slot,
                    Arc::clone(&repaint),
                    src,
                    &remote_path,
                    cancel,
                )
                .await;
                let _ = tx.send(res);
                repaint();
            });
        } else {
            let _ = tx.send(Err(lunar_core::lang::pick(
                "Arka plan çalışma zamanı başlatılamadı",
                "Background runtime unavailable",
            )
            .to_string()));
        }
        rx
    }

    /// Deletes a remote file or empty directory via MAVFTP.
    /// Refused while armed or without `Permission::VehicleConfig`.
    pub async fn ftp_delete(&self, remote_path: &str, is_dir: bool) -> Result<(), String> {
        let action = lunar_core::lang::pick("FTP Dosya Sil", "FTP Delete");
        let has_perm = self.authorize(Permission::VehicleConfig, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let armed = self.is_ftp_armed();
        run_ftp_delete(client, armed, has_perm, remote_path, is_dir).await
    }

    /// Spawns [`Self::ftp_delete`] on the session runtime and returns a one-shot receiver.
    pub fn spawn_ftp_delete(
        &self,
        remote_path: String,
        is_dir: bool,
    ) -> tokio::sync::mpsc::UnboundedReceiver<Result<(), String>> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let action = lunar_core::lang::pick("FTP Dosya Sil", "FTP Delete");
        let has_perm = self.authorize(Permission::VehicleConfig, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let armed = self.is_ftp_armed();
        let repaint = Arc::clone(&self.repaint);
        if let Some(rt) = self.rt_handle() {
            rt.spawn(async move {
                let res = run_ftp_delete(client, armed, has_perm, &remote_path, is_dir).await;
                let _ = tx.send(res);
                repaint();
            });
        } else {
            let _ = tx.send(Err(lunar_core::lang::pick(
                "Arka plan çalışma zamanı başlatılamadı",
                "Background runtime unavailable",
            )
            .to_string()));
        }
        rx
    }

    /// Creates a remote directory via MAVFTP.
    /// Refused while armed or without `Permission::VehicleConfig`.
    pub async fn ftp_mkdir(&self, remote_path: &str) -> Result<(), String> {
        let action = lunar_core::lang::pick("FTP Klasör Oluştur", "FTP Create Folder");
        let has_perm = self.authorize(Permission::VehicleConfig, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let armed = self.is_ftp_armed();
        run_ftp_mkdir(client, armed, has_perm, remote_path).await
    }

    /// Spawns [`Self::ftp_mkdir`] on the session runtime and returns a one-shot receiver.
    pub fn spawn_ftp_mkdir(
        &self,
        remote_path: String,
    ) -> tokio::sync::mpsc::UnboundedReceiver<Result<(), String>> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let action = lunar_core::lang::pick("FTP Klasör Oluştur", "FTP Create Folder");
        let has_perm = self.authorize(Permission::VehicleConfig, action);
        let client = self
            .ftp
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let armed = self.is_ftp_armed();
        let repaint = Arc::clone(&self.repaint);
        if let Some(rt) = self.rt_handle() {
            rt.spawn(async move {
                let res = run_ftp_mkdir(client, armed, has_perm, &remote_path).await;
                let _ = tx.send(res);
                repaint();
            });
        } else {
            let _ = tx.send(Err(lunar_core::lang::pick(
                "Arka plan çalışma zamanı başlatılamadı",
                "Background runtime unavailable",
            )
            .to_string()));
        }
        rx
    }

    /// Returns a handle to the background Tokio runtime if available.
    pub fn rt_handle(&self) -> Option<tokio::runtime::Handle> {
        self.rt_handle.clone()
    }

    /// Disconnects from the current vehicle.
    pub fn disconnect(&self) {
        if !self.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Bağlantıyı kes", "Disconnect"),
        ) {
            return;
        }
        let _ = self.cmd_tx.send(SessionCmd::Disconnect);
    }

    /// Returns a non-blocking clone of the latest shared state.
    pub fn snapshot(&self) -> SessionSnapshot {
        self.shared
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Read-only handle to the live snapshot, usable from other threads (plugin telemetry pump).
    pub fn snapshot_source(&self) -> SnapshotSource {
        SnapshotSource(Arc::clone(&self.shared))
    }

    /// Returns the list of all tracked autopilots seen on the active link.
    pub fn vehicles(&self) -> Vec<lunar_core::connection::VehicleSummary> {
        self.snapshot().vehicles
    }

    /// Switches the active target vehicle to `sysid`.
    ///
    /// Requires [`Permission::FlightControl`]. Switching while armed is allowed (swarm
    /// monitoring), except when the active vehicle is armed and a mission upload,
    /// parameter write, or calibration is currently in progress.
    pub fn select_vehicle(&self, sysid: u8) -> Result<(), String> {
        let action = if lunar_core::lang::is_english() {
            format!("Select vehicle #{sysid}")
        } else {
            format!("Araç #{sysid} seç")
        };
        if !self.authorize(Permission::FlightControl, &action) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }

        let snap = self.snapshot();
        if snap.status != SessionStatus::Connected && snap.status != SessionStatus::Waiting {
            return Err(
                lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string(),
            );
        }
        if snap.active_vehicle_id == Some(sysid) {
            return Ok(());
        }
        if !snap.vehicles.iter().any(|v| v.system_id == sysid) {
            return Err(if lunar_core::lang::is_english() {
                format!("Vehicle #{sysid} is not available on this link")
            } else {
                format!("Araç #{sysid} bu bağlantıda bulunmuyor")
            });
        }

        let is_armed = snap.telemetry.armed == Some(true)
            || self
                .raw_command_client()
                .is_some_and(|c| c.is_armed_or_arming());
        if is_armed {
            let mission_uploading = snap
                .mission_progress
                .as_ref()
                .is_some_and(|p| p.is_upload && p.done < p.total);
            if mission_uploading {
                return Err(lunar_core::lang::pick(
                    "Araç arm durumundayken görev yükleme devam ettiği için araç değiştirilemez",
                    "Cannot switch vehicle while armed during a mission upload",
                )
                .to_string());
            }

            let param_writing = self.raw_param_client().is_some_and(|p| p.is_writing());
            if param_writing {
                return Err(lunar_core::lang::pick(
                    "Araç arm durumundayken parametre yazma devam ettiği için araç değiştirilemez",
                    "Cannot switch vehicle while armed during a parameter write",
                )
                .to_string());
            }

            let calibrating = snap.setup.accel_status == crate::setup::CalibStatus::Running
                || snap.setup.level_status == crate::setup::CalibStatus::Running
                || snap.setup.gyro_status == crate::setup::CalibStatus::Running
                || snap.setup.baro_status == crate::setup::CalibStatus::Running
                || matches!(
                    snap.setup.compass_status,
                    crate::setup::CompassCalUiStatus::Running
                        | crate::setup::CompassCalUiStatus::WaitingAccept
                )
                || snap.setup.rc_is_calibrating;
            if calibrating {
                return Err(lunar_core::lang::pick(
                    "Araç arm durumundayken kalibrasyon devam ettiği için araç değiştirilemez",
                    "Cannot switch vehicle while armed during calibration",
                )
                .to_string());
            }
        }

        let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(1);
        if self
            .cmd_tx
            .send(SessionCmd::SelectVehicle {
                sysid,
                reply: reply_tx,
            })
            .is_err()
        {
            return Err(lunar_core::lang::pick("Oturum kapalı", "Session is closed").to_string());
        }
        match reply_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(res) => res,
            Err(_) => Err(lunar_core::lang::pick(
                "Araç değiştirme zaman aşımına uğradı",
                "Vehicle switch timed out",
            )
            .to_string()),
        }
    }

    /// Clears the last recorded error.
    pub fn clear_error(&self) {
        let mut lock = self
            .shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.last_error = None;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.manual.active.store(false, Ordering::SeqCst);
        self.manual.abort_task();
        if let Some(h) = self
            .rtk_handle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            h.stop();
        }
        let _ = self.cmd_tx.send(SessionCmd::Shutdown);
    }
}

fn stop_active_rtk(
    rtk_target: &Arc<
        std::sync::RwLock<
            Option<(
                lunar_core::link::LinkSender,
                lunar_core::connection::VehicleIdentity,
            )>,
        >,
    >,
    rtk_handle: &Arc<std::sync::Mutex<Option<lunar_core::rtk::RtkHandle>>>,
    rtk_pos_tx: &tokio::sync::watch::Sender<Option<lunar_core::rtk::RtkPosition>>,
    shared: &Arc<std::sync::RwLock<SessionSnapshot>>,
) {
    *rtk_target
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    rtk_pos_tx.send_replace(None);
    if let Some(h) = rtk_handle
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
    {
        h.stop();
    }
    let mut lock = shared
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    lock.rtk_active = false;
    lock.rtk_status.state = lunar_core::rtk::RtkState::Stopped;
    lock.rtk_status.bytes_per_s = 0.0;
}

fn sync_alerts_to_snapshot(alert_mgr: &crate::alerts::AlertManager, lock: &mut SessionSnapshot) {
    lock.alerts = alert_mgr.alerts().iter().cloned().collect();
    lock.danger_alerts_count = alert_mgr.danger_count();
    lock.newest_danger_alert = alert_mgr.newest_danger_alert().cloned();
}

/// `MAV_PROTOCOL_CAPABILITY_FTP` bit (1 << 5 = 32) in `AUTOPILOT_VERSION.capabilities`.
const MAV_PROTOCOL_CAPABILITY_FTP_BIT: u64 = 1 << 5;

fn has_ftp_capability(capabilities_bits: u64) -> bool {
    (capabilities_bits & MAV_PROTOCOL_CAPABILITY_FTP_BIT) != 0
}

#[allow(clippy::too_many_arguments)]
async fn run_session_worker(
    cmd_rx: &mut tokio::sync::mpsc::UnboundedReceiver<SessionCmd>,
    shared: &Arc<std::sync::RwLock<SessionSnapshot>>,
    commands: &Arc<std::sync::RwLock<Option<CommandClient>>>,
    params: &Arc<std::sync::RwLock<Option<lunar_core::params::ParamClient>>>,
    missions: &Arc<std::sync::RwLock<Option<lunar_core::mission::MissionClient>>>,
    mission_lock: &Arc<tokio::sync::Mutex<()>>,
    calibrations: &Arc<std::sync::RwLock<Option<lunar_core::calibration::CalibrationClient>>>,
    logs: &Arc<std::sync::RwLock<Option<lunar_core::logs::LogClient>>>,
    inspector: &Arc<std::sync::RwLock<Option<lunar_core::connection::InspectorClient>>>,
    ftp: &Arc<std::sync::RwLock<Option<lunar_core::ftp::FtpClient>>>,
    ftp_capable: &Arc<std::sync::RwLock<Option<bool>>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    default_custom_opts: Option<ConnectionOptions>,
    sound_mgr: crate::sound::SoundManager,
    tlog_enabled: Arc<AtomicBool>,
    manual: ManualControlCoordinator,
    rtk_target: Arc<
        std::sync::RwLock<
            Option<(
                lunar_core::link::LinkSender,
                lunar_core::connection::VehicleIdentity,
            )>,
        >,
    >,
    rtk_handle: Arc<std::sync::Mutex<Option<lunar_core::rtk::RtkHandle>>>,
    rtk_pos_tx: tokio::sync::watch::Sender<Option<lunar_core::rtk::RtkPosition>>,
    share_config_slot: Arc<std::sync::RwLock<crate::share::ShareConfig>>,
) {
    let mut current_conn: Option<Connection> = None;
    let mut vehicles_rx: Option<
        tokio::sync::watch::Receiver<
            std::collections::BTreeMap<u8, lunar_core::connection::VehicleSummary>,
        >,
    > = None;
    let mut calib_rx: Option<
        tokio::sync::broadcast::Receiver<lunar_core::calibration::CalibrationEvent>,
    > = None;
    let (raw_tap_tx, _) = tokio::sync::broadcast::channel::<Arc<[u8]>>(512);
    let mut share_config = share_config_slot
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let mut share_server: Option<crate::share::ShareServer> = None;
    let mut last_repaint = Instant::now();
    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    let mut alert_mgr = crate::alerts::AlertManager::new();
    let mut health_monitor = crate::health::HealthMonitorState::new();
    let mut boot_tracker = BootTimeTracker::default();
    let mut active_vehicle_sysid: Option<u8> = None;

    sync_share_server(
        None,
        &share_config,
        active_vehicle_sysid,
        &raw_tap_tx,
        &mut share_server,
        shared,
        &repaint,
    )
    .await;

    loop {
        if let Some(conn) = current_conn.as_mut() {
            tokio::select! {
                cmd = cmd_rx.recv() => {
                    let Some(cmd) = cmd else { break };
                    match cmd {
                        SessionCmd::Connect { link, options, key_name } => {
                            manual.stop_with_reason(ManualControlStopReason::Disconnected);
                            stop_active_rtk(&rtk_target, &rtk_handle, &rtk_pos_tx, shared);
                            active_vehicle_sysid = None;
                            current_conn = None;
                            calib_rx = None;
                            boot_tracker.reset();
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *params.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *missions.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *calibrations.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *logs.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *inspector.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *ftp.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *ftp_capable.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            {
                                let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                lock.setup.reset_transient();
                                lock.reboot_required = None;
                                lock.is_usb_link = false;
                                lock.recording_tlog = None;
                                lock.vehicles.clear();
                                lock.active_vehicle_id = None;
                                lock.telemetry.gimbal_pitch_deg = None;
                                lock.telemetry.gimbal_yaw_deg = None;
                                lock.telemetry.camera_photo_count = 0;
                                lock.telemetry.servo_outputs = [None; 16];
                                lock.telemetry.traffic.clear();
                                lock.gnss_suspicion = lunar_core::security::GnssSuspicion::Normal;
                                lock.gnss_reasons.clear();
                                alert_mgr.clear_adsb_alerts();
                                sync_alerts_to_snapshot(&alert_mgr, &mut lock);
                            }
                            handle_connect(&link, key_name, options.map(|o| *o).or(default_custom_opts.clone()), shared, commands, params, missions, calibrations, logs, inspector, ftp, ftp_capable, &repaint, &mut current_conn, &mut calib_rx, &tlog_enabled, &raw_tap_tx, share_config.gcs_system_id).await;
                            vehicles_rx = current_conn.as_ref().map(|c| c.vehicles_receiver());
                            sync_share_server(current_conn.as_ref(), &share_config, active_vehicle_sysid, &raw_tap_tx, &mut share_server, shared, &repaint).await;
                        }
                        SessionCmd::Disconnect => {
                            manual.stop_with_reason(ManualControlStopReason::Disconnected);
                            stop_active_rtk(&rtk_target, &rtk_handle, &rtk_pos_tx, shared);
                            active_vehicle_sysid = None;
                            current_conn = None;
                            sync_share_server(None, &share_config, None, &raw_tap_tx, &mut share_server, shared, &repaint).await;
                            vehicles_rx = None;
                            calib_rx = None;
                            boot_tracker.reset();
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *params.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *missions.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *calibrations.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *logs.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *inspector.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *ftp.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *ftp_capable.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Idle;
                            lock.vehicles.clear();
                            lock.active_vehicle_id = None;
                            lock.param_pull_info = None;
                            lock.mission_on_vehicle = None;
                            lock.mission_is_reading = false;
                            lock.mission_read_error = None;
                            lock.setup.reset_transient();
                            lock.reboot_required = None;
                            lock.is_usb_link = false;
                            lock.recording_tlog = None;
                            lock.telemetry.gimbal_pitch_deg = None;
                            lock.telemetry.gimbal_yaw_deg = None;
                            lock.telemetry.camera_photo_count = 0;
                            lock.telemetry.servo_outputs = [None; 16];
                            lock.telemetry.traffic.clear();
                            lock.gnss_suspicion = lunar_core::security::GnssSuspicion::Normal;
                            lock.gnss_reasons.clear();
                            alert_mgr.clear_adsb_alerts();
                            sync_alerts_to_snapshot(&alert_mgr, &mut lock);
                            lock.push_event(
                                EventSeverity::Info,
                                lunar_core::lang::pick("Bağlantı kesildi", "Disconnected")
                                    .to_string(),
                                EventSource::Gcs,
                            );
                            drop(lock);
                            repaint();
                        }
                        SessionCmd::Shutdown => {
                            if let Some(s) = share_server.take() {
                                s.stop();
                            }
                            manual.stop_with_reason(ManualControlStopReason::Disconnected);
                            stop_active_rtk(&rtk_target, &rtk_handle, &rtk_pos_tx, shared);
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *params.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *missions.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *calibrations.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *logs.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *inspector.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *ftp.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *ftp_capable.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            break;
                        }
                        SessionCmd::DismissAlert(id) => {
                            alert_mgr.dismiss(id);
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.alerts = alert_mgr.alerts().iter().cloned().collect();
                            lock.danger_alerts_count = alert_mgr.danger_count();
                            lock.newest_danger_alert = alert_mgr.newest_danger_alert().cloned();
                            drop(lock);
                            repaint();
                        }
                        SessionCmd::ClearAlerts => {
                            alert_mgr.clear();
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.alerts.clear();
                            lock.danger_alerts_count = 0;
                            lock.newest_danger_alert = None;
                            drop(lock);
                            repaint();
                        }
                        SessionCmd::SelectVehicle { sysid, reply } => {
                            match conn.set_active_vehicle(sysid).await {
                                Ok(v) => {
                                    manual.stop_with_reason(ManualControlStopReason::VehicleChanged);
                                    stop_active_rtk(&rtk_target, &rtk_handle, &rtk_pos_tx, shared);
                                    active_vehicle_sysid = Some(v.system_id);
                                    *ftp_capable
                                        .write()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                                    boot_tracker.reset();
                                    alert_mgr.clear_adsb_alerts();
                                    let vehicles_list: Vec<_> =
                                        conn.vehicles().into_values().collect();
                                    {
                                        let mut lock = shared.write().unwrap_or_else(
                                            std::sync::PoisonError::into_inner,
                                        );
                                        lock.active_vehicle_id = Some(v.system_id);
                                        lock.vehicles = vehicles_list;
                                        lock.telemetry = Telemetry::default();
                                        lock.telemetry_at = None;
                                        lock.params.clear();
                                        lock.param_pull_status =
                                            lunar_core::params::ParamPullStatus::Idle;
                                        lock.param_pull_info = None;
                                        lock.failsafe_issues.clear();
                                        lock.mission_on_vehicle = None;
                                        lock.mission_is_reading = false;
                                        lock.mission_read_error = None;
                                        lock.mission_progress = None;
                                        lock.mission_current_seq = None;
                                        lock.mission_reached_seq = None;
                                        lock.reboot_required = None;
                                        lock.setup.reset_transient();
                                        lock.gnss_suspicion =
                                            lunar_core::security::GnssSuspicion::Normal;
                                        lock.gnss_reasons.clear();
                                        sync_alerts_to_snapshot(&alert_mgr, &mut lock);
                                        let msg = if lunar_core::lang::is_english() {
                                            format!("Active vehicle: #{}", v.system_id)
                                        } else {
                                            format!("Aktif araç: #{}", v.system_id)
                                        };
                                        lock.push_event(
                                            EventSeverity::Info,
                                            msg,
                                            EventSource::Gcs,
                                        );
                                    }
                                    repaint();
                                    let _ = reply.send(Ok(()));
                                    sync_share_server(
                                        Some(conn),
                                        &share_config,
                                        active_vehicle_sysid,
                                        &raw_tap_tx,
                                        &mut share_server,
                                        shared,
                                        &repaint,
                                    )
                                    .await;
                                }
                                Err(err) => {
                                    let ui_err = crate::commands::map_cmd_error(err);
                                    let _ = reply.send(Err(ui_err.message_tr));
                                }
                            }
                        }
                        SessionCmd::UpdateShareConfig(cfg) => {
                            share_config = cfg;
                            sync_share_server(
                                Some(conn),
                                &share_config,
                                active_vehicle_sysid,
                                &raw_tap_tx,
                                &mut share_server,
                                shared,
                                &repaint,
                            )
                            .await;
                        }
                        SessionCmd::KickShareClient(addr) => {
                            if let Some(srv) = share_server.as_ref() {
                                srv.kick(addr);
                            }
                        }
                    }
                }
                ev = conn.next_event() => {
                    let mut dirty = false;
                    match ev {
                        Some(ConnectionEvent::VehicleConnected(v)) => {
                            if active_vehicle_sysid.is_some_and(|prev| prev != v.system_id)
                                || manual.is_active()
                            {
                                manual.stop_with_reason(ManualControlStopReason::VehicleChanged);
                            }
                            active_vehicle_sysid = Some(v.system_id);
                            *ftp_capable
                                .write()
                                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *rtk_target
                                .write()
                                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                                Some((conn.sender(), v.clone()));
                            let vehicles_list: Vec<_> = conn.vehicles().into_values().collect();
                            {
                                let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                if lock.status == SessionStatus::Lost {
                                    lock.reboot_required = None;
                                    lock.setup.compass_reboot_required = false;
                                    boot_tracker.reset();
                                }
                                lock.status = SessionStatus::Connected;
                                lock.active_vehicle_id = Some(v.system_id);
                                lock.vehicles = vehicles_list;
                                lock.lost_silent_for_s = None;
                                lock.mission_is_reading = true;
                                lock.mission_read_error = None;
                                let text = if lunar_core::lang::is_english() {
                                    format!("Vehicle connected (System ID: {})", v.system_id)
                                } else {
                                    format!("Araç bağlandı (Sistem ID: {})", v.system_id)
                                };
                                lock.push_event(EventSeverity::Info, text, EventSource::Gcs);
                            }
                            dirty = true;

                            sync_share_server(
                                Some(conn),
                                &share_config,
                                active_vehicle_sysid,
                                &raw_tap_tx,
                                &mut share_server,
                                shared,
                                &repaint,
                            )
                            .await;

                            let mc = conn.missions();
                            let shared_download = Arc::clone(shared);
                            let repaint_download = Arc::clone(&repaint);
                            let mission_lock = Arc::clone(mission_lock);
                            tokio::spawn(async move {
                                let _guard = match tokio::time::timeout(Duration::from_secs(20), mission_lock.lock()).await {
                                    Ok(g) => g,
                                    Err(_) => {
                                        let mut lock = shared_download.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                        lock.mission_on_vehicle = None;
                                        lock.mission_is_reading = false;
                                        lock.mission_read_error = Some(
                                            lunar_core::lang::pick(
                                                "Görev aktarımı meşgul, tekrar deneyin",
                                                "Mission transfer busy, try again",
                                            )
                                            .to_string(),
                                        );
                                        drop(lock);
                                        repaint_download();
                                        return;
                                    }
                                };
                                match mc.download(lunar_core::mission::MissionType::Mission).await {
                                    Ok(items) => {
                                        let mut lock = shared_download.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                        lock.mission_on_vehicle = Some(items);
                                        lock.mission_is_reading = false;
                                        lock.mission_read_error = None;
                                    }
                                    Err(err) => {
                                        let mut lock = shared_download.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                        lock.mission_on_vehicle = None;
                                        lock.mission_is_reading = false;
                                        lock.mission_read_error = Some(crate::mission::map_mission_error(&err));
                                    }
                                }
                                drop(_guard);
                                repaint_download();
                            });
                        }
                        Some(ConnectionEvent::VehicleLost { system_id: _, silent_for }) => {
                            manual.stop_with_reason(ManualControlStopReason::LinkLost);
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Lost;
                            lock.lost_silent_for_s = Some(silent_for.as_secs_f32());
                            lock.mission_on_vehicle = None;
                            lock.mission_is_reading = false;
                            lock.mission_read_error = None;
                            let text = if lunar_core::lang::is_english() {
                                format!("Connection lost ({:.0} s silent)", silent_for.as_secs_f32())
                            } else {
                                format!("Bağlantı koptu ({:.0} sn sessiz)", silent_for.as_secs_f32())
                            };
                            lock.push_event(EventSeverity::Warning, text, EventSource::Vehicle);
                            dirty = true;
                        }
                        Some(ConnectionEvent::Message(frame)) => {
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            if crate::telemetry::apply(&mut lock.telemetry, &frame) {
                                lock.telemetry_at = Some(Instant::now());
                                if matches!(
                                    &frame.message,
                                    MavMessage::ADSB_VEHICLE(_) | MavMessage::GLOBAL_POSITION_INT(_)
                                ) {
                                    alert_mgr.sync_adsb_alerts(&lock.telemetry);
                                    sync_alerts_to_snapshot(&alert_mgr, &mut lock);
                                }
                                if matches!(
                                    &frame.message,
                                    MavMessage::GLOBAL_POSITION_INT(_) | MavMessage::GPS_RAW_INT(_)
                                ) {
                                    rtk_pos_tx.send_replace(lock.telemetry.to_rtk_position());
                                }
                                dirty = true;
                            }
                            if apply_reboot_message(&mut lock, &mut boot_tracker, &frame) {
                                dirty = true;
                            }
                            if let MavMessage::MISSION_CURRENT(mc) = &frame.message {
                                lock.mission_current_seq = Some(mc.seq);
                                dirty = true;
                            }
                            if let MavMessage::AUTOPILOT_VERSION(av) = &frame.message {
                                if active_vehicle_sysid
                                    .is_none_or(|id| u32::from(id) == frame.header.system_id)
                                {
                                    let capable = has_ftp_capability(av.capabilities.bits());
                                    *ftp_capable
                                        .write()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner) =
                                        Some(capable);
                                    dirty = true;
                                }
                                if av.board_version > 0 {
                                let bid = crate::setup::board_id_from_autopilot_version(av.board_version);
                                let label = format!("{} (Board {bid})", crate::setup::board_id_name(bid));
                                let mut cur = lock.setup.detected_board.clone().unwrap_or(crate::setup::DetectedBoardInfo {
                                    board_id: bid,
                                    name: label.clone(),
                                    port: None,
                                    is_bootloader: false,
                                });
                                cur.board_id = bid;
                                if cur.name.is_empty()
                                    || cur.name == "ArduPilot Kartı"
                                    || cur.name == "ArduPilot Board"
                                    || cur.name == "Otopilot"
                                    || cur.name == "Autopilot"
                                {
                                    cur.name = label;
                                }
                                lock.setup.detected_board = Some(cur);
                                dirty = true;
                                }
                            }
                            if let MavMessage::STATUSTEXT(t) = &frame.message {
                                let raw_bytes: Vec<u8> = t.text.iter().copied().take_while(|&b| b != 0).collect();
                                let text = String::from_utf8_lossy(&raw_bytes).trim().to_string();
                                let sev = from_mav_severity(t.severity as u8);
                                lock.push_event(sev, text, EventSource::Vehicle);
                                dirty = true;
                            }
                        }
                        Some(ConnectionEvent::Param(param_ev)) => {
                            match param_ev {
                                lunar_core::params::ParamEvent::Progress { received, total } => {
                                    let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                    lock.param_pull_status = lunar_core::params::ParamPullStatus::Pulling { received, total };
                                    lock.param_pull_info = None;
                                    dirty = true;
                                }
                                lunar_core::params::ParamEvent::PullComplete { total } => {
                                    let pc = params.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
                                    if let Some(pc) = pc {
                                        let all = pc.get_all().await;
                                        let issues = pc.failsafe_issues().await;
                                        let pull_info = pc.last_pull_info();
                                        let mut ui_params: Vec<crate::params::UiParam> = all
                                            .values()
                                            .map(crate::params::UiParam::from_param_value)
                                            .collect();
                                        ui_params.sort_by(|a, b| a.name.cmp(&b.name));

                                        let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                        lock.param_pull_status = lunar_core::params::ParamPullStatus::Complete { total };
                                        lock.param_pull_info = pull_info;
                                        lock.params = ui_params;
                                        lock.failsafe_issues = issues;
                                        dirty = true;
                                    }
                                }
                                lunar_core::params::ParamEvent::PullIncomplete { missing } => {
                                    let pc = params.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
                                    if let Some(pc) = pc {
                                        let all = pc.get_all().await;
                                        let issues = pc.failsafe_issues().await;
                                        let pull_info = pc.last_pull_info();
                                        let mut ui_params: Vec<crate::params::UiParam> = all
                                            .values()
                                            .map(crate::params::UiParam::from_param_value)
                                            .collect();
                                        ui_params.sort_by(|a, b| a.name.cmp(&b.name));

                                        let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                        let rec = ui_params.len() as u16;
                                        lock.param_pull_status = lunar_core::params::ParamPullStatus::Incomplete {
                                            received: rec,
                                            total: rec + missing.len() as u16,
                                            missing,
                                        };
                                        lock.param_pull_info = pull_info;
                                        lock.params = ui_params;
                                        lock.failsafe_issues = issues;
                                        dirty = true;
                                    }
                                }
                                lunar_core::params::ParamEvent::ParamChanged { name, old: _, new, source: _ } => {
                                    let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                    if let Some(p) = lock.params.iter_mut().find(|p| p.name == name) {
                                        p.value = new;
                                        p.raw_f32 = new as f32;
                                    } else {
                                        let pv = lunar_core::params::ParamValue {
                                            name: name.clone(),
                                            value: new,
                                            raw_f32: new as f32,
                                            param_type: 9,
                                            index: lock.params.len() as u16,
                                        };
                                        lock.params.push(crate::params::UiParam::from_param_value(&pv));
                                        lock.params.sort_by(|a, b| a.name.cmp(&b.name));
                                    }
                                    dirty = true;
                                }
                                lunar_core::params::ParamEvent::ExternalParamChange { .. } => {}
                            }
                        }
                        Some(ConnectionEvent::Security(sec_ev)) => {
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            match &sec_ev {
                                lunar_core::security::SecurityEvent::GnssAnomaly {
                                    level,
                                    reasons,
                                } => {
                                    lock.gnss_suspicion = *level;
                                    lock.gnss_reasons = reasons.clone();
                                }
                                lunar_core::security::SecurityEvent::GnssRecovered => {
                                    lock.gnss_suspicion =
                                        lunar_core::security::GnssSuspicion::Normal;
                                    lock.gnss_reasons.clear();
                                }
                                _ => {}
                            }
                            if let Some(log_item) = alert_mgr.handle_security_event(&sec_ev) {
                                if lock.events.len() >= 200 {
                                    lock.events.pop_front();
                                }
                                lock.events.push_back(log_item);
                            }
                            lock.alerts = alert_mgr.alerts().iter().cloned().collect();
                            lock.danger_alerts_count = alert_mgr.danger_count();
                            lock.newest_danger_alert = alert_mgr.newest_danger_alert().cloned();
                            dirty = true;
                        }
                        Some(ConnectionEvent::SecurityAlert(sec_alert)) => {
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            alert_mgr.handle_signing_reject(
                                sec_alert.system_id,
                                sec_alert.component_id,
                                sec_alert.reason,
                                sec_alert.count,
                                sec_alert.last_message_id,
                            );
                            lock.alerts = alert_mgr.alerts().iter().cloned().collect();
                            lock.danger_alerts_count = alert_mgr.danger_count();
                            lock.newest_danger_alert = alert_mgr.newest_danger_alert().cloned();
                            dirty = true;
                        }
                        Some(ConnectionEvent::Mission(mission_ev)) => {
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            match mission_ev {
                                lunar_core::mission::MissionEvent::Progress(prog) => {
                                    lock.mission_progress = Some(prog);
                                    dirty = true;
                                }
                                lunar_core::mission::MissionEvent::Current { seq } => {
                                    lock.mission_current_seq = Some(seq);
                                    dirty = true;
                                }
                                lunar_core::mission::MissionEvent::ItemReached { seq } => {
                                    lock.mission_reached_seq = Some(seq);
                                    dirty = true;
                                }
                            }
                        }
                        Some(ConnectionEvent::LinkClosed) | None => {
                            manual.stop_with_reason(ManualControlStopReason::Disconnected);
                            stop_active_rtk(&rtk_target, &rtk_handle, &rtk_pos_tx, shared);
                            active_vehicle_sysid = None;
                            current_conn = None;
                            vehicles_rx = None;
                            calib_rx = None;
                            sync_share_server(
                                None,
                                &share_config,
                                None,
                                &raw_tap_tx,
                                &mut share_server,
                                shared,
                                &repaint,
                            )
                            .await;
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *params.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *missions.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *calibrations.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *logs.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *inspector.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *ftp.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *ftp_capable.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Idle;
                            lock.vehicles.clear();
                            lock.active_vehicle_id = None;
                            lock.param_pull_info = None;
                            lock.mission_on_vehicle = None;
                            lock.mission_is_reading = false;
                            lock.mission_read_error = None;
                            lock.recording_tlog = None;
                            lock.telemetry.servo_outputs = [None; 16];
                            lock.telemetry.traffic.clear();
                            lock.gnss_suspicion = lunar_core::security::GnssSuspicion::Normal;
                            lock.gnss_reasons.clear();
                            alert_mgr.clear_adsb_alerts();
                            sync_alerts_to_snapshot(&alert_mgr, &mut lock);
                            lock.push_event(
                                EventSeverity::Warning,
                                lunar_core::lang::pick("Bağlantı kapandı", "Connection closed")
                                    .to_string(),
                                EventSource::Gcs,
                            );
                            dirty = true;
                        }
                    }
                    if dirty && last_repaint.elapsed() >= Duration::from_millis(33) {
                        last_repaint = Instant::now();
                        repaint();
                    }
                }
                changed_res = async {
                    match vehicles_rx.as_mut() {
                        Some(rx) => rx.changed().await,
                        None => std::future::pending().await,
                    }
                } => {
                    if changed_res.is_ok()
                        && let Some(rx) = vehicles_rx.as_ref()
                    {
                        let list: Vec<_> = rx.borrow().values().cloned().collect();
                        let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                        lock.vehicles = list;
                        drop(lock);
                        if last_repaint.elapsed() >= Duration::from_millis(33) {
                            last_repaint = Instant::now();
                            repaint();
                        }
                    }
                }
                calib_ev = async {
                    match calib_rx.as_mut() {
                        Some(rx) => rx.recv().await.ok(),
                        None => std::future::pending().await,
                    }
                } => {
                    if let Some(event) = calib_ev {
                        let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                        lock.setup.handle_calibration_event(&event);
                        apply_compass_reboot_flag(&mut lock);
                        drop(lock);
                        repaint();
                    }
                }
                _ = ticker.tick() => {
                    let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.link_stats = Some(conn.stats().into());
                    lock.vehicles = conn.vehicles().into_values().collect();
                    let traffic_pruned =
                        crate::telemetry::prune_traffic_at(&mut lock.telemetry, Instant::now());

                    // Evaluate health transitions and trigger sounds/alerts
                    if lock.status == SessionStatus::Connected {
                        let age_ms = lock.telemetry_at.map(|t| t.elapsed().as_millis() as u64);
                        let bp = crate::health::BatteryParams::default();
                        let b_lvl = crate::health::fresh(
                            crate::health::battery_level(
                                lock.telemetry.battery_voltage_v,
                                lock.telemetry.battery_remaining_pct,
                                &bp,
                            ),
                            age_ms,
                        );
                        let l_loss = lock.link_stats.as_ref().map(|s| s.loss_percent);
                        let l_lvl = crate::health::link_level(lock.status, l_loss, age_ms);
                        let g_lvl = crate::health::fresh(
                            crate::health::gps_level(
                                lock.telemetry.gps_fix.as_deref(),
                                lock.telemetry.satellites,
                                lock.telemetry.hdop,
                            ),
                            age_ms,
                        );
                        let e_lvl = crate::health::fresh(
                            crate::health::ekf_level(
                                lock.telemetry.ekf_variance_max,
                                lock.telemetry.ekf_flags,
                            ),
                            age_ms,
                        );

                        let (new_crits, action) = health_monitor.update(b_lvl, l_lvl, g_lvl, e_lvl, Instant::now());
                        for crit in new_crits {
                            alert_mgr.handle_health_critical(crit);
                        }
                        alert_mgr.sync_adsb_alerts(&lock.telemetry);
                        sync_alerts_to_snapshot(&alert_mgr, &mut lock);

                        match action {
                            crate::health::HealthAudioAction::SpeakAndChime(phrase) => {
                                sound_mgr.speak(phrase);
                                sound_mgr.play_critical();
                            }
                            crate::health::HealthAudioAction::ChimeRepeat => {
                                sound_mgr.play_critical();
                            }
                            crate::health::HealthAudioAction::CautionBeep => {
                                sound_mgr.play_caution();
                            }
                            crate::health::HealthAudioAction::None => {}
                        }
                    } else if traffic_pruned {
                        alert_mgr.sync_adsb_alerts(&lock.telemetry);
                        sync_alerts_to_snapshot(&alert_mgr, &mut lock);
                    }

                    let rtk_snapshot = {
                        let mut guard = rtk_handle
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if let Some(h) = guard.as_ref() {
                            let st = h.status();
                            if st.state == lunar_core::rtk::RtkState::Stopped {
                                *guard = None;
                                Some((false, st))
                            } else {
                                Some((true, st))
                            }
                        } else {
                            None
                        }
                    };
                    if let Some((active, st)) = rtk_snapshot {
                        lock.rtk_active = active;
                        lock.rtk_status = st;
                    } else if lock.rtk_active {
                        lock.rtk_active = false;
                        lock.rtk_status.state = lunar_core::rtk::RtkState::Stopped;
                        lock.rtk_status.bytes_per_s = 0.0;
                    }

                    drop(lock);
                    if last_repaint.elapsed() >= Duration::from_millis(33) {
                        last_repaint = Instant::now();
                        repaint();
                    }
                }
            }
        } else {
            let Some(cmd) = cmd_rx.recv().await else {
                break;
            };
            match cmd {
                SessionCmd::Connect {
                    link,
                    options,
                    key_name,
                } => {
                    boot_tracker.reset();
                    handle_connect(
                        &link,
                        key_name,
                        options.map(|o| *o).or(default_custom_opts.clone()),
                        shared,
                        commands,
                        params,
                        missions,
                        calibrations,
                        logs,
                        inspector,
                        ftp,
                        ftp_capable,
                        &repaint,
                        &mut current_conn,
                        &mut calib_rx,
                        &tlog_enabled,
                        &raw_tap_tx,
                        share_config.gcs_system_id,
                    )
                    .await;
                    vehicles_rx = current_conn.as_ref().map(|c| c.vehicles_receiver());
                    sync_share_server(
                        current_conn.as_ref(),
                        &share_config,
                        active_vehicle_sysid,
                        &raw_tap_tx,
                        &mut share_server,
                        shared,
                        &repaint,
                    )
                    .await;
                }
                SessionCmd::Disconnect => {
                    stop_active_rtk(&rtk_target, &rtk_handle, &rtk_pos_tx, shared);
                    sync_share_server(
                        None,
                        &share_config,
                        None,
                        &raw_tap_tx,
                        &mut share_server,
                        shared,
                        &repaint,
                    )
                    .await;
                    *commands
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *params
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *missions
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *calibrations
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *logs
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *inspector
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *ftp.write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *ftp_capable
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    calib_rx = None;
                    boot_tracker.reset();
                    let mut lock = shared
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.status = SessionStatus::Idle;
                    lock.param_pull_info = None;
                    lock.mission_on_vehicle = None;
                    lock.mission_is_reading = false;
                    lock.mission_read_error = None;
                    lock.setup.reset_transient();
                    lock.reboot_required = None;
                    lock.is_usb_link = false;
                    lock.recording_tlog = None;
                    lock.telemetry.gimbal_pitch_deg = None;
                    lock.telemetry.gimbal_yaw_deg = None;
                    lock.telemetry.camera_photo_count = 0;
                    lock.telemetry.servo_outputs = [None; 16];
                    lock.telemetry.traffic.clear();
                    alert_mgr.clear_adsb_alerts();
                    sync_alerts_to_snapshot(&alert_mgr, &mut lock);
                    drop(lock);
                    repaint();
                }
                SessionCmd::Shutdown => {
                    if let Some(s) = share_server.take() {
                        s.stop();
                    }
                    stop_active_rtk(&rtk_target, &rtk_handle, &rtk_pos_tx, shared);
                    *commands
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *params
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *missions
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *calibrations
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *logs
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *inspector
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *ftp.write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    *ftp_capable
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    break;
                }
                SessionCmd::DismissAlert(id) => {
                    alert_mgr.dismiss(id);
                    let mut lock = shared
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.alerts = alert_mgr.alerts().iter().cloned().collect();
                    lock.danger_alerts_count = alert_mgr.danger_count();
                    lock.newest_danger_alert = alert_mgr.newest_danger_alert().cloned();
                    drop(lock);
                    repaint();
                }
                SessionCmd::ClearAlerts => {
                    alert_mgr.clear();
                    let mut lock = shared
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.alerts.clear();
                    lock.danger_alerts_count = 0;
                    lock.newest_danger_alert = None;
                    drop(lock);
                    repaint();
                }
                SessionCmd::SelectVehicle { sysid: _, reply } => {
                    let _ = reply.send(Err(lunar_core::lang::pick(
                        "Bağlı araç yok",
                        "No vehicle connected",
                    )
                    .to_string()));
                }
                SessionCmd::UpdateShareConfig(cfg) => {
                    share_config = cfg;
                    sync_share_server(
                        None,
                        &share_config,
                        None,
                        &raw_tap_tx,
                        &mut share_server,
                        shared,
                        &repaint,
                    )
                    .await;
                }
                SessionCmd::KickShareClient(_) => {}
            }
        }
    }
}

async fn sync_share_server(
    conn: Option<&Connection>,
    share_config: &crate::share::ShareConfig,
    vehicle_sysid: Option<u8>,
    raw_tap_tx: &tokio::sync::broadcast::Sender<Arc<[u8]>>,
    share_server: &mut Option<crate::share::ShareServer>,
    shared: &Arc<std::sync::RwLock<SessionSnapshot>>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
) {
    let Some(conn) = conn else {
        if let Some(s) = share_server.take() {
            s.stop();
        }
        {
            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.share = crate::share::ShareSnapshot {
                enabled: share_config.enabled,
                running: false,
                bound_port: None,
                mode: share_config.mode,
                link_is_signing: false,
                error: None,
                clients: Vec::new(),
            };
        }
        repaint();
        return;
    };

    if !share_config.enabled {
        if let Some(s) = share_server.take() {
            s.stop();
        }
        {
            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.share = crate::share::ShareSnapshot {
                enabled: false,
                running: false,
                bound_port: None,
                mode: share_config.mode,
                link_is_signing: conn.is_signing(),
                error: None,
                clients: Vec::new(),
            };
        }
        repaint();
        return;
    }

    let own_udp_listen_port = match conn.config() {
        LinkConfig::Udp { bind } => Some(bind.port()),
        _ => None,
    };
    let live = crate::share::ShareLiveParams {
        mode: share_config.mode,
        targets: crate::share::parse_targets(&share_config.targets),
        vehicle_sysid,
        own_gcs_sysid: conn.sender().source().system_id,
    };

    if let Some(srv) = share_server.as_ref()
        && srv.port() == share_config.port
        && own_udp_listen_port != Some(share_config.port)
    {
        srv.update_live(live);
        return;
    }

    if let Some(s) = share_server.take() {
        s.stop();
    }

    let shared_cb = Arc::clone(shared);
    let repaint_cb = Arc::clone(repaint);
    let on_snapshot: Arc<dyn Fn(crate::share::ShareSnapshot) + Send + Sync> =
        Arc::new(move |snap| {
            {
                let mut lock = shared_cb
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                lock.share = snap;
            }
            repaint_cb();
        });

    match crate::share::ShareServer::start(
        share_config.port,
        own_udp_listen_port,
        live,
        raw_tap_tx.subscribe(),
        conn.sender(),
        on_snapshot,
    )
    .await
    {
        Ok(srv) => {
            *share_server = Some(srv);
        }
        Err(err) => {
            {
                let mut lock = shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                lock.share = crate::share::ShareSnapshot {
                    enabled: true,
                    running: false,
                    bound_port: None,
                    mode: share_config.mode,
                    link_is_signing: conn.is_signing(),
                    error: Some(err.clone()),
                    clients: Vec::new(),
                };
                lock.push_event(EventSeverity::Warning, err, EventSource::Gcs);
            }
            repaint();
        }
    }
}

/// Canonical directory for recorded `.tlog` files (`~/.lunaruav/tlogs`).
pub fn tlogs_dir() -> PathBuf {
    lunar_core::paths::lunaruav_home().join("tlogs")
}

/// Converts Unix seconds (UTC) into `(year, month, day, hour, minute, second)`.
pub fn utc_ymdhms_from_unix_secs(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = (rem / 3_600) as u32;
    let min = ((rem % 3_600) / 60) as u32;
    let sec = (rem % 60) as u32;

    // Howard Hinnant's civil_from_days algorithm (Unix epoch 1970-01-01).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32, hour, min, sec)
}

/// Formats `YYYY-MM-DD_HH-MM-SS.tlog` from a `SystemTime` (UTC).
pub fn format_tlog_filename(now: SystemTime) -> String {
    let secs = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (year, month, day, hour, min, sec) = utc_ymdhms_from_unix_secs(secs);
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{min:02}-{sec:02}.tlog")
}

/// Returns `true` when a vehicle `STATUSTEXT` indicates the autopilot must be rebooted.
pub fn is_reboot_required_statustext(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("requires reboot")
        || lower.contains("reboot required")
        || lower.contains("reboot to take effect")
}

/// Tracks vehicle boot timestamps per message stream to detect an autopilot reboot
/// (when `time_boot_ms` goes backwards) even if the link didn't time out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BootTimeTracker {
    system_time_ms: Option<u32>,
    attitude_ms: Option<u32>,
    global_pos_ms: Option<u32>,
}

impl BootTimeTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Updates boot time from a MAVLink message; returns `true` if a reboot
    /// (boot time went backwards) is detected.
    pub fn observe(&mut self, msg: &MavMessage) -> bool {
        let (slot, boot_ms) = match msg {
            MavMessage::SYSTEM_TIME(m) => (&mut self.system_time_ms, m.time_boot_ms),
            MavMessage::ATTITUDE(m) => (&mut self.attitude_ms, m.time_boot_ms),
            MavMessage::GLOBAL_POSITION_INT(m) => (&mut self.global_pos_ms, m.time_boot_ms),
            _ => return false,
        };
        let rebooted = slot.is_some_and(|prev| boot_ms < prev);
        *slot = Some(boot_ms);
        rebooted
    }
}

/// Updates `reboot_required` (and `setup.compass_reboot_required` on reboot) from one MAVLink frame.
pub fn apply_reboot_message(
    snap: &mut SessionSnapshot,
    boot_tracker: &mut BootTimeTracker,
    frame: &lunar_core::link::Frame,
) -> bool {
    if let Some(expected) = snap.telemetry.system_id
        && frame.header.system_id != u32::from(expected)
    {
        return false;
    }
    let mut changed = false;
    if boot_tracker.observe(&frame.message) {
        if snap.reboot_required.take().is_some() {
            changed = true;
        }
        if snap.setup.compass_reboot_required {
            snap.setup.compass_reboot_required = false;
            changed = true;
        }
    }
    if let MavMessage::STATUSTEXT(t) = &frame.message {
        let raw_bytes: Vec<u8> = t.text.iter().copied().take_while(|&b| b != 0).collect();
        let text = String::from_utf8_lossy(&raw_bytes).trim().to_string();
        if is_reboot_required_statustext(&text) {
            snap.reboot_required = Some(text);
            changed = true;
        }
    }
    changed
}

/// Mirrors `setup.compass_reboot_required` into `SessionSnapshot::reboot_required` when no
/// vehicle STATUSTEXT reason is already present.
pub fn apply_compass_reboot_flag(snap: &mut SessionSnapshot) {
    if snap.setup.compass_reboot_required && snap.reboot_required.is_none() {
        snap.reboot_required = Some(
            lunar_core::lang::pick(
                "Pusula kalibrasyonu yeniden başlatma gerektiriyor",
                "Compass calibration requires reboot",
            )
            .to_string(),
        );
    }
}

/// Resolves `serial:auto[:BAUD]` using `find_port`, returning a concrete `serial:<port>:<baud>` string.
/// Non-`serial:auto` strings are returned unchanged.
pub fn resolve_auto_serial_link_with(
    link_str: &str,
    find_port: impl FnOnce() -> Option<String>,
) -> Result<String, String> {
    let trimmed = link_str.trim();
    let Some((scheme, addr)) = trimmed.split_once(':') else {
        return Ok(trimmed.to_string());
    };
    if !scheme.eq_ignore_ascii_case("serial") {
        return Ok(trimmed.to_string());
    }
    let baud = if addr.eq_ignore_ascii_case("auto") {
        lunar_core::link::usb_ids::USB_DEFAULT_BAUD
    } else if let Some((port_part, baud_part)) = addr.split_once(':')
        && port_part.eq_ignore_ascii_case("auto")
    {
        baud_part
            .parse::<u32>()
            .ok()
            .filter(|&b| b > 0)
            .ok_or_else(|| map_link_error(&LinkError::InvalidAddress(trimmed.to_string())))?
    } else {
        return Ok(trimmed.to_string());
    };

    let port_name = find_port().ok_or_else(|| {
        lunar_core::lang::pick(
            "USB'de uçuş kontrolcüsü bulunamadı",
            "No flight controller found on USB",
        )
        .to_string()
    })?;
    Ok(format!("serial:{port_name}:{baud}"))
}

/// Resolves `serial:auto[:BAUD]` via [`lunar_core::link::usb_ids::find_autopilot_port`].
pub fn resolve_auto_serial_link(link_str: &str) -> Result<String, String> {
    resolve_auto_serial_link_with(link_str, || {
        lunar_core::link::usb_ids::find_autopilot_port().map(|p| p.name)
    })
}

/// Parses a connection link string into [`LinkConfig`], resolving `serial:auto[:BAUD]`.
pub fn parse_connect_link(link_str: &str) -> Result<LinkConfig, String> {
    let resolved = resolve_auto_serial_link(link_str)?;
    resolved
        .parse::<LinkConfig>()
        .map_err(|e| map_link_error(&e))
}

fn is_usb_serial_port(port: &str) -> bool {
    let lower = port.to_lowercase();
    lower.contains("com")
        || lower.contains("ttyacm")
        || lower.contains("ttyusb")
        // macOS: /dev/cu.usbmodem* (CDC ACM), /dev/cu.usbserial* (FTDI etc.)
        || lower.contains("usbmodem")
        || lower.contains("usbserial")
        // Android UsbDevice.getDeviceName(): /dev/bus/usb/<bus>/<dev>
        || lower.starts_with("/dev/bus/usb/")
}

#[allow(clippy::too_many_arguments)]
async fn handle_connect(
    link_str: &str,
    key_name: Option<String>,
    options: Option<ConnectionOptions>,
    shared: &Arc<std::sync::RwLock<SessionSnapshot>>,
    commands: &Arc<std::sync::RwLock<Option<CommandClient>>>,
    params: &Arc<std::sync::RwLock<Option<lunar_core::params::ParamClient>>>,
    missions: &Arc<std::sync::RwLock<Option<lunar_core::mission::MissionClient>>>,
    calibrations: &Arc<std::sync::RwLock<Option<lunar_core::calibration::CalibrationClient>>>,
    logs: &Arc<std::sync::RwLock<Option<lunar_core::logs::LogClient>>>,
    inspector: &Arc<std::sync::RwLock<Option<lunar_core::connection::InspectorClient>>>,
    ftp: &Arc<std::sync::RwLock<Option<lunar_core::ftp::FtpClient>>>,
    ftp_capable: &Arc<std::sync::RwLock<Option<bool>>>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
    conn_out: &mut Option<Connection>,
    calib_rx_out: &mut Option<
        tokio::sync::broadcast::Receiver<lunar_core::calibration::CalibrationEvent>,
    >,
    tlog_enabled: &Arc<AtomicBool>,
    raw_tap_tx: &tokio::sync::broadcast::Sender<Arc<[u8]>>,
    gcs_system_id: u8,
) {
    *ftp_capable
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    {
        let mut lock = shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.status = SessionStatus::Connecting;
        lock.last_error = None;
        lock.push_event(
            EventSeverity::Info,
            if lunar_core::lang::is_english() {
                format!("Connecting: {link_str}")
            } else {
                format!("Bağlanılıyor: {link_str}")
            },
            EventSource::Gcs,
        );
    }
    repaint();

    let config: LinkConfig = match parse_connect_link(link_str) {
        Ok(c) => c,
        Err(err_msg) => {
            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.status = SessionStatus::Idle;
            lock.last_error = Some(err_msg.clone());
            lock.push_event(EventSeverity::Error, err_msg, EventSource::Gcs);
            drop(lock);
            repaint();
            return;
        }
    };

    let mut recording_tlog_path = None;
    let opts = match options {
        Some(o) => o,
        None => {
            let tlog = if tlog_enabled.load(Ordering::Relaxed) {
                let path = tlogs_dir().join(format_tlog_filename(SystemTime::now()));
                match lunar_core::logs::tlog::TlogSink::create(&path) {
                    Ok(sink) => {
                        recording_tlog_path = Some(path);
                        Some(sink)
                    }
                    Err(err) => {
                        tracing::warn!(%err, path = %path.display(), "Failed to create telemetry .tlog file");
                        let msg = if lunar_core::lang::is_english() {
                            format!("Telemetry recording could not start ({err})")
                        } else {
                            format!("Telemetri kaydı başlatılamadı ({err})")
                        };
                        let mut lock = shared
                            .write()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        lock.push_event(EventSeverity::Warning, msg, EventSource::Gcs);
                        None
                    }
                }
            } else {
                None
            };
            ConnectionOptions {
                request_streams: true,
                auto_param_pull: true,
                tlog,
                ..Default::default()
            }
        }
    };

    let signer = match key_name.as_deref().filter(|s| !s.is_empty()) {
        Some(name) => {
            let store = lunar_core::security::KeyStore::default_location();
            match store.load(name) {
                Ok(k) => Some(lunar_core::security::Signer::new(&k, 0)),
                Err(e) => {
                    let err_msg = if lunar_core::lang::is_english() {
                        format!("Could not load signing key '{name}': {e}")
                    } else {
                        format!("'{name}' imza anahtarı yüklenemedi: {e}")
                    };
                    let mut lock = shared
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.status = SessionStatus::Idle;
                    lock.last_error = Some(err_msg.clone());
                    lock.push_event(EventSeverity::Error, err_msg, EventSource::Gcs);
                    drop(lock);
                    repaint();
                    return;
                }
            }
        }
        None => None,
    };

    let link_opts = lunar_core::link::LinkOptions {
        signer,
        raw_tap: Some(raw_tap_tx.clone()),
        source: lunar_core::identity::SourceIdentity {
            system_id: if gcs_system_id == 0 {
                lunar_core::link::GCS_SYSTEM_ID
            } else {
                gcs_system_id
            },
            ..lunar_core::identity::SourceIdentity::gcs()
        },
    };

    match Connection::open_with(config.clone(), link_opts, opts).await {
        Ok(c) => {
            let is_signing = c.is_signing();
            let cmd_client = c.commands();
            let param_client = c.params();
            let mission_client = c.missions();
            let calib_client = c.calibrations();
            let log_client = c.logs();
            let insp_client = c.inspector();
            let ftp_client = c.ftp();
            *calib_rx_out = Some(calib_client.subscribe());
            *conn_out = Some(c);
            *commands
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(cmd_client);
            *params
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(param_client);
            *missions
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(mission_client);
            *calibrations
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(calib_client);
            *logs
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(log_client);
            *inspector
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(insp_client);
            *ftp.write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ftp_client);

            let is_usb = match &config {
                LinkConfig::Serial { port, .. } => is_usb_serial_port(port),
                _ => false,
            };

            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.status = SessionStatus::Waiting;
            lock.is_signing = is_signing;
            lock.is_usb_link = is_usb;
            lock.recording_tlog = recording_tlog_path;
            lock.reboot_required = None;
            lock.setup.compass_reboot_required = false;
            lock.last_error = None;
            lock.push_event(
                EventSeverity::Info,
                lunar_core::lang::pick(
                    "Bağlantı açıldı, araç bekleniyor…",
                    "Connection opened, waiting for vehicle…",
                )
                .to_string(),
                EventSource::Gcs,
            );
            drop(lock);
            repaint();
        }
        Err(e) => {
            let err_msg = map_link_error(&e);
            *commands
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            *params
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            *missions
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            *calibrations
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            *logs
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            *inspector
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            *ftp.write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            *ftp_capable
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            *calib_rx_out = None;
            if let Some(p) = recording_tlog_path
                && std::fs::metadata(&p).is_ok_and(|m| m.len() == 0)
            {
                let _ = std::fs::remove_file(&p);
            }
            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.status = SessionStatus::Idle;
            lock.recording_tlog = None;
            lock.last_error = Some(err_msg.clone());
            lock.push_event(EventSeverity::Error, err_msg, EventSource::Gcs);
            drop(lock);
            repaint();
        }
    }
}

async fn run_ftp_list(
    client: Option<lunar_core::ftp::FtpClient>,
    has_perm: bool,
    path: &str,
) -> Result<Vec<crate::ftp::Entry>, String> {
    crate::ftp::check_ftp_read_allowed(client.is_some(), has_perm)?;
    let Some(c) = client else {
        return Err(lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string());
    };
    let norm = crate::ftp::normalize_ftp_path(path);
    let cancel = crate::ftp::FtpCancelToken::new();
    c.list(&norm, &cancel)
        .await
        .map(crate::ftp::sort_ftp_entries)
        .map_err(|e| crate::ftp::map_ftp_error(&e))
}

enum FtpDownloadErr {
    Cancelled,
    Message(String),
}

async fn run_ftp_download_inner(
    client: Option<lunar_core::ftp::FtpClient>,
    has_perm: bool,
    progress_slot: Arc<std::sync::RwLock<Option<crate::ftp::FtpTransferProgress>>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    remote_path: &str,
    dest: std::path::PathBuf,
    cancel: crate::ftp::FtpCancelToken,
) -> Result<usize, FtpDownloadErr> {
    crate::ftp::check_ftp_read_allowed(client.is_some(), has_perm)
        .map_err(FtpDownloadErr::Message)?;
    let Some(c) = client else {
        return Err(FtpDownloadErr::Message(
            lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string(),
        ));
    };

    {
        let mut lock = progress_slot
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *lock = Some(crate::ftp::FtpTransferProgress {
            kind: crate::ftp::FtpTransferKind::Download,
            remote_path: remote_path.to_string(),
            done_bytes: 0,
            total_bytes: None,
        });
    }
    repaint();

    let slot_clone = Arc::clone(&progress_slot);
    let repaint_clone = Arc::clone(&repaint);
    let path_for_task = remote_path.to_string();
    let read_res = c
        .read(remote_path, &cancel, |p| {
            {
                let mut lock = slot_clone
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                *lock = Some(crate::ftp::FtpTransferProgress {
                    kind: crate::ftp::FtpTransferKind::Download,
                    remote_path: path_for_task.clone(),
                    done_bytes: p.done_bytes,
                    total_bytes: p.total_bytes,
                });
            }
            repaint_clone();
        })
        .await;

    {
        let mut lock = progress_slot
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *lock = None;
    }
    repaint();

    let bytes = match read_res {
        Ok(b) => b,
        Err(lunar_core::ftp::FtpError::Cancelled) => return Err(FtpDownloadErr::Cancelled),
        Err(e) => return Err(FtpDownloadErr::Message(crate::ftp::map_ftp_error(&e))),
    };
    let len = bytes.len();
    tokio::fs::write(&dest, &bytes).await.map_err(|e| {
        FtpDownloadErr::Message(if lunar_core::lang::is_english() {
            format!("Could not save file: {e}")
        } else {
            format!("Dosya kaydedilemedi: {e}")
        })
    })?;
    Ok(len)
}

async fn run_ftp_download(
    client: Option<lunar_core::ftp::FtpClient>,
    has_perm: bool,
    progress_slot: Arc<std::sync::RwLock<Option<crate::ftp::FtpTransferProgress>>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    remote_path: &str,
    dest: std::path::PathBuf,
    cancel: crate::ftp::FtpCancelToken,
) -> Result<usize, String> {
    let norm = crate::ftp::normalize_ftp_path(remote_path);
    run_ftp_download_inner(
        client,
        has_perm,
        progress_slot,
        repaint,
        &norm,
        dest,
        cancel,
    )
    .await
    .map_err(|e| match e {
        FtpDownloadErr::Cancelled => {
            crate::ftp::map_ftp_error(&lunar_core::ftp::FtpError::Cancelled)
        }
        FtpDownloadErr::Message(msg) => msg,
    })
}

#[derive(Default)]
struct LogListTracker {
    any_ok: bool,
    cancelled: bool,
    last_err: Option<lunar_core::ftp::FtpError>,
}

#[allow(clippy::too_many_arguments)]
async fn run_log_download_ftp(
    client: Option<lunar_core::ftp::FtpClient>,
    has_perm: bool,
    progress_slot: Arc<std::sync::RwLock<Option<crate::ftp::FtpTransferProgress>>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    id: u16,
    expected_size: u32,
    dest: std::path::PathBuf,
    cancel: crate::ftp::FtpCancelToken,
) -> Result<crate::log_ftp::LogFtpOutcome, crate::log_ftp::LogFtpError> {
    use crate::log_ftp::{LogFtpError, LogFtpOutcome, find_log_path, verify_and_finalize_part};

    if cancel.is_cancelled() {
        return Err(LogFtpError::Cancelled);
    }
    let Some(c) = client.clone() else {
        return Err(LogFtpError::NotSupported);
    };

    let started = Instant::now();
    let tracker = Arc::new(std::sync::Mutex::new(LogListTracker::default()));

    let found = find_log_path(
        |dir| {
            let c = c.clone();
            let cancel = cancel.clone();
            let tracker = Arc::clone(&tracker);
            let dir_owned = dir.to_string();
            async move {
                if cancel.is_cancelled() {
                    let mut g = tracker
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    g.cancelled = true;
                    return Err(());
                }
                match c.list(&dir_owned, &cancel).await {
                    Ok(entries) => {
                        let mut g = tracker
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        g.any_ok = true;
                        Ok(entries)
                    }
                    Err(err) => {
                        let mut g = tracker
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if matches!(err, lunar_core::ftp::FtpError::Cancelled) {
                            g.cancelled = true;
                        }
                        g.last_err = Some(err);
                        Err(())
                    }
                }
            }
        },
        id,
    )
    .await;

    let (remote_path, listed_size) = match found {
        Some(pair) => pair,
        None => {
            let (cancelled, any_ok, last_err) = {
                let mut g = tracker
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                (g.cancelled, g.any_ok, g.last_err.take())
            };
            if cancelled || cancel.is_cancelled() {
                return Err(LogFtpError::Cancelled);
            }
            if any_ok {
                return Err(LogFtpError::NotFound);
            }
            return Err(match last_err {
                Some(lunar_core::ftp::FtpError::Nak(
                    lunar_core::ftp::FtpErrorCode::UnknownCommand,
                    _,
                )) => LogFtpError::NotSupported,
                Some(lunar_core::ftp::FtpError::Nak(
                    lunar_core::ftp::FtpErrorCode::FileNotFound,
                    _,
                )) => LogFtpError::NotFound,
                Some(e) => LogFtpError::Transfer(crate::ftp::map_ftp_error(&e)),
                None => LogFtpError::NotFound,
            });
        }
    };

    if cancel.is_cancelled() {
        return Err(LogFtpError::Cancelled);
    }

    let part_path = dest.with_extension("part");
    if let Some(parent) = part_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = tokio::fs::create_dir_all(parent).await
    {
        let msg = if lunar_core::lang::is_english() {
            format!("Could not create log folder: {err}")
        } else {
            format!("Log klasörü oluşturulamadı: {err}")
        };
        return Err(LogFtpError::Transfer(msg));
    }

    let downloaded_bytes = match run_ftp_download_inner(
        client,
        has_perm,
        progress_slot,
        repaint,
        &remote_path,
        part_path.clone(),
        cancel,
    )
    .await
    {
        Ok(len) => len as u64,
        Err(FtpDownloadErr::Cancelled) => {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(LogFtpError::Cancelled);
        }
        Err(FtpDownloadErr::Message(msg)) => {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(LogFtpError::Transfer(msg));
        }
    };

    let bytes = verify_and_finalize_part(
        &part_path,
        &dest,
        downloaded_bytes,
        listed_size,
        expected_size,
    )
    .await?;

    Ok(LogFtpOutcome {
        remote_path,
        bytes,
        elapsed: started.elapsed(),
    })
}

#[allow(clippy::too_many_arguments)]
async fn run_ftp_upload(
    client: Option<lunar_core::ftp::FtpClient>,
    armed: bool,
    has_perm: bool,
    progress_slot: Arc<std::sync::RwLock<Option<crate::ftp::FtpTransferProgress>>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    src: std::path::PathBuf,
    remote_path: &str,
    cancel: crate::ftp::FtpCancelToken,
) -> Result<crate::ftp::FtpUploadResult, String> {
    crate::ftp::check_ftp_write_allowed(client.is_some(), armed, has_perm)?;
    let Some(c) = client else {
        return Err(lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string());
    };

    let data = tokio::fs::read(&src).await.map_err(|e| {
        if lunar_core::lang::is_english() {
            format!("Could not read local file: {e}")
        } else {
            format!("Yerel dosya okunamadı: {e}")
        }
    })?;
    let local_crc32 = crate::ftp::crc32(&data);
    let norm = crate::ftp::normalize_ftp_path(remote_path);
    let total = Some(data.len() as u64);

    {
        let mut lock = progress_slot
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *lock = Some(crate::ftp::FtpTransferProgress {
            kind: crate::ftp::FtpTransferKind::Upload,
            remote_path: norm.clone(),
            done_bytes: 0,
            total_bytes: total,
        });
    }
    repaint();

    let slot_clone = Arc::clone(&progress_slot);
    let repaint_clone = Arc::clone(&repaint);
    let path_for_task = norm.clone();
    let write_res = c
        .write(&norm, &data, &cancel, |p| {
            {
                let mut lock = slot_clone
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                *lock = Some(crate::ftp::FtpTransferProgress {
                    kind: crate::ftp::FtpTransferKind::Upload,
                    remote_path: path_for_task.clone(),
                    done_bytes: p.done_bytes,
                    total_bytes: p.total_bytes,
                });
            }
            repaint_clone();
        })
        .await;

    {
        let mut lock = progress_slot
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *lock = None;
    }
    repaint();

    write_res.map_err(|e| crate::ftp::map_ftp_error(&e))?;

    let (remote_crc32, crc_verified) = match c.crc32(&norm, &cancel).await {
        Ok(rcrc) => (Some(rcrc), rcrc == local_crc32),
        Err(e) => {
            tracing::warn!(path = %norm, error = %e, "Post-upload FTP CRC32 check failed");
            (None, false)
        }
    };

    Ok(crate::ftp::FtpUploadResult {
        remote_path: norm,
        bytes_written: data.len(),
        local_crc32,
        remote_crc32,
        crc_verified,
    })
}

async fn run_ftp_delete(
    client: Option<lunar_core::ftp::FtpClient>,
    armed: bool,
    has_perm: bool,
    remote_path: &str,
    is_dir: bool,
) -> Result<(), String> {
    crate::ftp::check_ftp_write_allowed(client.is_some(), armed, has_perm)?;
    let Some(c) = client else {
        return Err(lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string());
    };
    let norm = crate::ftp::normalize_ftp_path(remote_path);
    let cancel = crate::ftp::FtpCancelToken::new();
    let res = if is_dir {
        c.rmdir(&norm, &cancel).await
    } else {
        c.remove(&norm, &cancel).await
    };
    res.map_err(|e| crate::ftp::map_ftp_error(&e))
}

async fn run_ftp_mkdir(
    client: Option<lunar_core::ftp::FtpClient>,
    armed: bool,
    has_perm: bool,
    remote_path: &str,
) -> Result<(), String> {
    crate::ftp::check_ftp_write_allowed(client.is_some(), armed, has_perm)?;
    let Some(c) = client else {
        return Err(lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string());
    };
    let norm = crate::ftp::normalize_ftp_path(remote_path);
    let cancel = crate::ftp::FtpCancelToken::new();
    c.mkdir(&norm, &cancel)
        .await
        .map_err(|e| crate::ftp::map_ftp_error(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::MavHeader;
    use mavlink::dialects::ardupilotmega::{
        HEARTBEAT_DATA, MavAutopilot, MavMessage, MavModeFlag, MavState, MavType,
    };
    use tokio::net::UdpSocket;

    fn vehicle_heartbeat(custom_mode: u32, armed: bool) -> MavMessage {
        let mut base_mode = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
        if armed {
            base_mode |= MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED;
        }
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    struct FakeVehicle {
        socket: UdpSocket,
        gcs_addr: std::net::SocketAddr,
        seq: u8,
    }

    impl FakeVehicle {
        async fn new(gcs_addr: std::net::SocketAddr) -> Self {
            let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            Self {
                socket,
                gcs_addr,
                seq: 0,
            }
        }

        async fn send(&mut self, msg: &MavMessage) {
            let header = MavHeader {
                system_id: 1,
                component_id: 1,
                sequence: self.seq,
            };
            self.seq = self.seq.wrapping_add(1);
            let bytes = lunar_core::link::encode_v2(header, msg).unwrap();
            self.socket.send_to(&bytes, self.gcs_addr).await.unwrap();
        }

        async fn recv_msg(&self) -> Option<MavMessage> {
            let mut buf = [0u8; 1024];
            let res =
                tokio::time::timeout(Duration::from_millis(1500), self.socket.recv_from(&mut buf))
                    .await
                    .ok()?
                    .ok()?;
            let (len, _) = res;
            let frames = lunar_core::link::decode_datagram(&buf[..len], Instant::now());
            frames
                .into_iter()
                .find_map(|(_, f)| f.map(|frame| frame.message))
        }

        async fn handle_mission_upload(&mut self, items: &[lunar_core::mission::MissionItem]) {
            let deadline = Instant::now() + Duration::from_secs(4);
            while Instant::now() < deadline {
                if let Some(MavMessage::MISSION_COUNT(mc)) = self.recv_msg().await {
                    assert_eq!(mc.count as usize, items.len());
                    for seq in 0..items.len() {
                        self.send(&MavMessage::MISSION_REQUEST_INT(
                            mavlink::dialects::ardupilotmega::MISSION_REQUEST_INT_DATA {
                                target_system: 255,
                                target_component: 190,
                                seq: seq as u16,
                                mission_type:
                                    mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_MISSION,
                            },
                        ))
                        .await;
                        let mut got_item = false;
                        while let Some(imsg) = self.recv_msg().await {
                            if let MavMessage::MISSION_ITEM_INT(mi) = imsg {
                                assert_eq!(mi.seq, seq as u16);
                                got_item = true;
                                break;
                            }
                        }
                        assert!(got_item);
                    }
                    self.send(&MavMessage::MISSION_ACK(
                        mavlink::dialects::ardupilotmega::MISSION_ACK_DATA {
                            target_system: 255,
                            target_component: 190,
                            mavtype:
                                mavlink::dialects::ardupilotmega::MavMissionResult::MAV_MISSION_ACCEPTED,
                            mission_type:
                                mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_MISSION,
                            opaque_id: 0,
                        },
                    ))
                    .await;
                    return;
                }
            }
            panic!("upload handling timed out");
        }

        async fn handle_mission_download(&mut self, items: &[lunar_core::mission::MissionItem]) {
            let deadline = Instant::now() + Duration::from_secs(4);
            while Instant::now() < deadline {
                if let Some(MavMessage::MISSION_REQUEST_LIST(_)) = self.recv_msg().await {
                    self.send(&MavMessage::MISSION_COUNT(
                        mavlink::dialects::ardupilotmega::MISSION_COUNT_DATA {
                            target_system: 255,
                            target_component: 190,
                            count: items.len() as u16,
                            mission_type:
                                mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_MISSION,
                            opaque_id: 0,
                        },
                    ))
                    .await;
                    for _ in 0..items.len() {
                        while let Some(imsg) = self.recv_msg().await {
                            if let MavMessage::MISSION_REQUEST_INT(req) = imsg {
                                let item = &items[req.seq as usize];
                                let raw = item.to_mavlink_item_int(255, 190).unwrap();
                                self.send(&MavMessage::MISSION_ITEM_INT(raw)).await;
                                break;
                            }
                        }
                    }
                    while let Some(imsg) = self.recv_msg().await {
                        if let MavMessage::MISSION_ACK(_) = imsg {
                            return;
                        }
                    }
                    return;
                }
            }
            panic!("download handling timed out");
        }

        async fn handle_mission_download_failure(&mut self) {
            let deadline = Instant::now() + Duration::from_secs(4);
            while Instant::now() < deadline {
                if let Some(MavMessage::MISSION_REQUEST_LIST(_)) = self.recv_msg().await {
                    self.send(&MavMessage::MISSION_ACK(
                        mavlink::dialects::ardupilotmega::MISSION_ACK_DATA {
                            target_system: 255,
                            target_component: 190,
                            mavtype:
                                mavlink::dialects::ardupilotmega::MavMissionResult::MAV_MISSION_ERROR,
                            mission_type:
                                mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_MISSION,
                            opaque_id: 0,
                        },
                    ))
                    .await;
                    return;
                }
            }
            panic!("download failure handling timed out");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_connect_and_heartbeat_to_connected() {
        // Ephemeral GCS bind port
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Session::new(|| ());
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        // Wait until Waiting or Connecting
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            let st = session.snapshot().status;
            if st == SessionStatus::Waiting {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        // Send heartbeats from vehicle
        for _ in 0..5 {
            vehicle.send(&vehicle_heartbeat(0, true)).await;
            tokio::time::sleep(Duration::from_millis(30)).await;
        }

        // Verify connected and mode set
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut connected = false;
        while Instant::now() < deadline {
            let snap = session.snapshot();
            if snap.status == SessionStatus::Connected {
                assert_eq!(snap.telemetry.armed, Some(true));
                assert_eq!(snap.telemetry.mode_name, Some("STABILIZE"));
                connected = true;
                break;
            }
            vehicle.send(&vehicle_heartbeat(0, true)).await;
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert!(connected, "session did not transition to Connected");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_silence_leads_to_lost() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let fast_opts = ConnectionOptions {
            vehicle_timeout: Duration::from_millis(250),
            ..Default::default()
        };
        let session = Session::with_default_options(|| (), Some(fast_opts));
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        // Wait until connected
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, true)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Stop sending heartbeats; after >250ms silence it must transition to Lost
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut lost = false;
        while Instant::now() < deadline {
            if session.snapshot().status == SessionStatus::Lost {
                lost = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert!(lost, "session did not transition to Lost after silence");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_invalid_address_error() {
        let session = Session::new(|| ());
        session.connect("invalid_address_string", None);

        let deadline = Instant::now() + Duration::from_secs(1);
        let mut got_err = false;
        while Instant::now() < deadline {
            let snap = session.snapshot();
            if let Some(err) = snap.last_error {
                assert!(err.contains("Geçersiz bağlantı adresi"));
                assert_eq!(snap.status, SessionStatus::Idle);
                got_err = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(got_err, "expected invalid address error");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_disconnect() {
        let session = Session::new(|| ());
        session.disconnect();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(session.snapshot().status, SessionStatus::Idle);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_connect_nonexistent_key_error() {
        let session = Session::new(|| ());
        session.connect("udp:127.0.0.1:14550", Some("nonexistent_test_key_xyz"));

        let deadline = Instant::now() + Duration::from_secs(1);
        let mut got_err = false;
        while Instant::now() < deadline {
            let snap = session.snapshot();
            if let Some(err) = snap.last_error {
                assert!(err.contains("imza anahtarı yüklenemedi"));
                assert_eq!(snap.status, SessionStatus::Idle);
                got_err = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(got_err, "expected key load error");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_upload_mission_downloads_truth() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Arc::new(Session::new(|| ()));
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        // Connect vehicle
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, true)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Handle initial automatic download on connect
        vehicle.handle_mission_download(&[]).await;

        let items = vec![lunar_core::mission::MissionItem::waypoint(
            0, 41.0, 29.0, 50.0,
        )];
        let draft = crate::mission::MissionDraft {
            items: items.clone(),
            ..Default::default()
        };
        session.set_mission_draft(draft);
        session.upload_mission(false);

        vehicle.handle_mission_upload(&items).await;
        vehicle.handle_mission_download(&items).await;

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut verified = false;
        while Instant::now() < deadline {
            if session.snapshot().mission_on_vehicle == Some(items.clone()) {
                verified = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert!(
            verified,
            "mission_on_vehicle was not updated with downloaded truth"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_upload_mission_readback_failure() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Arc::new(Session::new(|| ()));
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        // Connect vehicle
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, true)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Handle initial automatic download on connect
        vehicle.handle_mission_download(&[]).await;

        let items = vec![lunar_core::mission::MissionItem::waypoint(
            0, 41.0, 29.0, 50.0,
        )];
        let draft = crate::mission::MissionDraft {
            items: items.clone(),
            ..Default::default()
        };
        session.set_mission_draft(draft);
        session.upload_mission(false);

        vehicle.handle_mission_upload(&items).await;
        vehicle.handle_mission_download_failure().await;

        // Vehicle download failed -> session must reset mission_on_vehicle to None
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut readback_failed = false;
        while Instant::now() < deadline {
            if session.snapshot().mission_on_vehicle.is_none() {
                readback_failed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert!(readback_failed);
        assert_eq!(session.snapshot().mission_on_vehicle, None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_slow_download_queues_upload() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Arc::new(Session::new(|| ()));
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        // Connect vehicle
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, true)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Connect automatically initiates a mission download held behind mission_lock.
        // Immediately start an upload before answering the download.
        let items = vec![lunar_core::mission::MissionItem::waypoint(
            0, 41.0, 29.0, 50.0,
        )];
        let draft = crate::mission::MissionDraft {
            items: items.clone(),
            ..Default::default()
        };
        session.set_mission_draft(draft);
        session.upload_mission(false);

        // Wait slightly so upload is queued waiting for mission_lock
        tokio::time::sleep(Duration::from_millis(150)).await;

        // Vehicle answers the download slowly
        vehicle.handle_mission_download(&[]).await;

        // Now vehicle handles the queued upload, followed by its readback download
        vehicle.handle_mission_upload(&items).await;
        vehicle.handle_mission_download(&items).await;

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut upload_done = false;
        while Instant::now() < deadline {
            if let Some(outcome) = session.poll_outcome()
                && outcome.name == "Görev Yükle"
            {
                assert!(
                    outcome.result.is_ok(),
                    "Upload failed: {:?}",
                    outcome.result
                );
                upload_done = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert!(upload_done, "Upload outcome was not received");
        assert_eq!(session.snapshot().mission_on_vehicle, Some(items));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_manual_control_20hz_and_stale_axes_auto_stops() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Session::new(|| ());
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, false)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Axes set before enabling are discarded: the sender starts from neutral.
        session.set_manual_axes(1.0, 1.0, 1.0, 1.0);
        assert!(
            session.start_manual_control_with(Duration::from_millis(15), Duration::from_millis(90))
        );
        session.set_manual_axes(0.25, -0.5, 0.0, 0.5);
        assert!(session.is_manual_control_active());
        assert!(session.snapshot().manual_control_active);

        // Expect at least one MANUAL_CONTROL packet with mapped values and buttons == 0.
        let mut got_manual = None;
        let rx_deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < rx_deadline {
            if let Some(MavMessage::MANUAL_CONTROL(mc)) = vehicle.recv_msg().await {
                // A first neutral packet may precede the live axes; never the pre-enable ones.
                assert!(mc.x != 1000 && mc.y != 1000, "pre-enable axes were sent");
                if mc.x == 0 && mc.y == 0 {
                    continue;
                }
                got_manual = Some(mc);
                break;
            }
        }
        let mc = got_manual.expect("expected MANUAL_CONTROL packet");
        assert_eq!(mc.target, 1);
        assert_eq!(mc.x, -500);
        assert_eq!(mc.y, 250);
        assert_eq!(mc.z, 500);
        assert_eq!(mc.r, 500);
        assert_eq!(mc.buttons, 0);

        // Stop updating axes: stale-axes watchdog (> 90 ms) must stop sending automatically.
        let stop_deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < stop_deadline {
            // The snapshot flag is published a moment after the coordinator stops.
            if !session.is_manual_control_active() && !session.snapshot().manual_control_active {
                break;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        assert!(!session.is_manual_control_active());
        assert!(!session.snapshot().manual_control_active);
        let stops = session.poll_manual_control_stops();
        assert_eq!(stops, vec![ManualControlStopReason::AxesStale]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_manual_control_auto_disables_on_link_lost_and_disconnect() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let fast_opts = ConnectionOptions {
            vehicle_timeout: Duration::from_millis(200),
            request_streams: false,
            ..Default::default()
        };
        let session = Session::with_default_options(|| (), Some(fast_opts));
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, false)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        session.set_manual_axes(0.0, 0.0, 0.0, 0.0);
        assert!(session.start_manual_control());
        assert!(session.is_manual_control_active());

        // Keep axes fresh while heartbeats stop so LinkLost triggers (not AxesStale).
        let lost_deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < lost_deadline {
            session.set_manual_axes(0.0, 0.0, 0.0, 0.0);
            if session.snapshot().status == SessionStatus::Lost {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Lost);
        // The stop is applied just after the Lost status is published.
        let stop_deadline = Instant::now() + Duration::from_secs(1);
        while session.is_manual_control_active() && Instant::now() < stop_deadline {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        assert!(!session.is_manual_control_active());
        assert_eq!(
            session.poll_manual_control_stops(),
            vec![ManualControlStopReason::LinkLost]
        );

        // Reconnect and test Disconnect auto-stop.
        let rec_deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < rec_deadline {
            vehicle.send(&vehicle_heartbeat(0, false)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        session.set_manual_axes(0.0, 0.0, 0.0, 0.0);
        assert!(session.start_manual_control());
        session.disconnect();
        let disc_deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < disc_deadline {
            if !session.is_manual_control_active() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        assert!(!session.is_manual_control_active());
        assert_eq!(
            session.poll_manual_control_stops(),
            vec![ManualControlStopReason::Disconnected]
        );
    }

    #[test]
    fn test_manual_control_requires_flight_control_permission() {
        let session = Session::new(|| ());
        let dir = std::env::temp_dir().join(format!(
            "lunar_manual_perm_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("users.json");
        let mut store = UserStore::load(path.clone()).unwrap();
        store
            .create_user("admin1", Role::Admin, "adminpass123")
            .unwrap();
        store
            .create_user("mod1", Role::Moderator, "modpass12345")
            .unwrap();
        store
            .create_user("view1", Role::Viewer, "viewpass1234")
            .unwrap();

        session.set_auth_required(true, &store).unwrap();
        assert!(!session.can_flight_control());

        session.login(&mut store, "view1", "viewpass1234").unwrap();
        assert!(!session.can_flight_control());
        assert!(!session.start_manual_control());

        session.login(&mut store, "mod1", "modpass12345").unwrap();
        assert!(!session.can_flight_control());
        assert!(!session.start_manual_control());

        session.login(&mut store, "admin1", "adminpass123").unwrap();
        assert!(session.can_flight_control());

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_camera_permission_denied_for_viewer() {
        let session = Session::new(|| ());
        let dir = std::env::temp_dir().join(format!(
            "lunar_cam_perm_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("users.json");
        let mut store = UserStore::empty(path.clone());
        store
            .create_user("admin", Role::Admin, "secret1234")
            .unwrap();
        store
            .create_user("view", Role::Viewer, "secret1234")
            .unwrap();
        session.set_auth_required(true, &store).unwrap();
        session.login(&mut store, "view", "secret1234").unwrap();
        assert!(!session.can_flight_control());

        session.send_take_photo();
        session.send_camera_trigger_distance(15.0);
        session.send_gimbal_angles(-20.0, 10.0);
        session.send_gimbal_neutral();
        session.send_gimbal_rc();
        session.send_set_roi(41.0, 29.0, 20.0);
        session.send_clear_roi();

        let outcomes = session.poll_outcomes();
        assert_eq!(outcomes.len(), 7);
        for out in outcomes {
            let err = out.result.expect_err("expected permission denied error");
            assert_eq!(err.detail, "permission denied");
        }
        let denied_count = session
            .snapshot()
            .events
            .iter()
            .filter(|e| e.text.contains("yetki yok") || e.text.contains("permission denied"))
            .count();
        assert_eq!(denied_count, 7);

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_camera_gimbal_roi_command_ack_and_telemetry() {
        use mavlink::dialects::ardupilotmega::{
            CAMERA_FEEDBACK_DATA, COMMAND_ACK_DATA, GIMBAL_DEVICE_ATTITUDE_STATUS_DATA, MavCmd,
            MavResult,
        };

        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Session::new(|| ());
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, false)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Send CAMERA_FEEDBACK and GIMBAL_DEVICE_ATTITUDE_STATUS from fake vehicle.
        // -30 deg pitch around Y -> q = [cos(-15deg), 0, sin(-15deg), 0]
        let half_pitch = (-30.0_f32 / 2.0).to_radians();
        vehicle
            .send(&MavMessage::GIMBAL_DEVICE_ATTITUDE_STATUS(
                GIMBAL_DEVICE_ATTITUDE_STATUS_DATA {
                    time_boot_ms: 1000,
                    q: [half_pitch.cos(), 0.0, half_pitch.sin(), 0.0],
                    angular_velocity_x: 0.0,
                    angular_velocity_y: 0.0,
                    angular_velocity_z: 0.0,
                    failure_flags: Default::default(),
                    flags: Default::default(),
                    target_system: 1,
                    target_component: 1,
                    gimbal_device_id: 1,
                    delta_yaw: 0.0,
                    delta_yaw_velocity: 0.0,
                },
            ))
            .await;
        vehicle
            .send(&MavMessage::CAMERA_FEEDBACK(CAMERA_FEEDBACK_DATA {
                time_usec: 1000,
                lat: 410_000_000,
                lng: 290_000_000,
                alt_msl: 100.0,
                alt_rel: 20.0,
                roll: 0.0,
                pitch: 0.0,
                yaw: 0.0,
                foc_len: 35.0,
                img_idx: 1,
                target_system: 1,
                cam_idx: 0,
                flags: Default::default(),
                completed_captures: 1,
            }))
            .await;

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut got_telemetry = false;
        while Instant::now() < deadline {
            let snap = session.snapshot();
            if snap.telemetry.camera_photo_count == 1 && snap.telemetry.gimbal_pitch_deg.is_some() {
                assert!((snap.telemetry.gimbal_pitch_deg.unwrap() - (-30.0)).abs() < 0.1);
                got_telemetry = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            got_telemetry,
            "telemetry did not record gimbal attitude or photo feedback"
        );

        // Send a photo trigger command and respond with real COMMAND_ACK from FakeVehicle.
        session.send_take_photo();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut acked_cmd = None;
        while Instant::now() < deadline {
            if let Some(MavMessage::COMMAND_LONG(cmd)) = vehicle.recv_msg().await
                && cmd.command == MavCmd::MAV_CMD_DO_DIGICAM_CONTROL
            {
                acked_cmd = Some(cmd);
                vehicle
                    .send(&MavMessage::COMMAND_ACK(COMMAND_ACK_DATA {
                        command: MavCmd::MAV_CMD_DO_DIGICAM_CONTROL,
                        result: MavResult::MAV_RESULT_ACCEPTED,
                        progress: 0,
                        result_param2: 0,
                        target_system: 255,
                        target_component: 190,
                    }))
                    .await;
                break;
            }
        }
        assert!(
            acked_cmd.is_some(),
            "FakeVehicle did not receive DO_DIGICAM_CONTROL"
        );

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut ok_outcome = false;
        while Instant::now() < deadline {
            if let Some(out) = session
                .poll_outcomes()
                .into_iter()
                .find(|o| o.name.contains("Fotoğraf") || o.name.contains("photo"))
            {
                assert!(out.result.is_ok(), "unexpected error: {:?}", out.result);
                ok_outcome = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(ok_outcome, "expected CommandOutcome for take photo");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_servo_stream_interval_and_permissions() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let fast_opts = ConnectionOptions {
            request_streams: false,
            auto_param_pull: false,
            ..Default::default()
        };
        let session = Session::with_default_options(|| (), Some(fast_opts));
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, false)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Enable -> SET_MESSAGE_INTERVAL(36, 200_000 us = 5 Hz)
        session.setup_set_servo_stream(true);
        let mut saw_enable = false;
        for _ in 0..10 {
            if let Some(MavMessage::COMMAND_LONG(c)) = vehicle.recv_msg().await
                && c.command
                    == mavlink::dialects::ardupilotmega::MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL
                && (c.param1 - 36.0).abs() < 0.1
                && (c.param2 - 200_000.0).abs() < 1.0
            {
                saw_enable = true;
                break;
            }
        }
        assert!(saw_enable, "expected SET_MESSAGE_INTERVAL 5 Hz for msg 36");

        // Disable / leave -> SET_MESSAGE_INTERVAL(36, 0 = default)
        session.setup_set_servo_stream(false);
        let mut saw_reset = false;
        for _ in 0..10 {
            if let Some(MavMessage::COMMAND_LONG(c)) = vehicle.recv_msg().await
                && c.command
                    == mavlink::dialects::ardupilotmega::MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL
                && (c.param1 - 36.0).abs() < 0.1
                && c.param2.abs() < 0.1
            {
                saw_reset = true;
                break;
            }
        }
        assert!(
            saw_reset,
            "expected SET_MESSAGE_INTERVAL 0 (default) on leave"
        );

        // Viewer lacks Permission::VehicleConfig for servo write / servo test / relay
        let dir = std::env::temp_dir().join(format!(
            "lunar_servo_perm_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("users.json");
        let mut store = UserStore::empty(path.clone());
        store
            .create_user("admin", Role::Admin, "secret1234")
            .unwrap();
        store
            .create_user("view", Role::Viewer, "secret1234")
            .unwrap();
        session.set_auth_required(true, &store).unwrap();
        session.login(&mut store, "view", "secret1234").unwrap();

        let (tx_w, mut rx_w) = tokio::sync::mpsc::unbounded_channel();
        session.setup_write_servo_params(
            vec![crate::setup::ServoParamWrite {
                channel: 9,
                param_name: "SERVO9_TRIM".to_string(),
                value: 1500.0,
            }],
            tx_w,
        );
        assert_eq!(
            rx_w.try_recv().ok(),
            Some(crate::setup::ServoWriteUpdate::Finished)
        );

        let (tx_t, mut rx_t) = tokio::sync::mpsc::unbounded_channel();
        session.setup_test_servo(9, 1500, tx_t);
        let (_, res_t) = rx_t.try_recv().expect("expected permission error");
        assert!(res_t.is_err());

        let (tx_r, mut rx_r) = tokio::sync::mpsc::unbounded_channel();
        session.setup_set_relay(0, true, tx_r);
        let (_, res_r) = rx_r.try_recv().expect("expected permission error");
        assert!(res_r.is_err());

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[tokio::test]
    async fn test_session_multi_vehicle_select_and_armed_guards() {
        let port = {
            let probe = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            probe.local_addr().unwrap().port()
        };
        let opts = ConnectionOptions {
            heartbeat_interval: Duration::from_millis(50),
            vehicle_timeout: Duration::from_secs(3),
            request_streams: false,
            stream_retry_after: Duration::from_secs(60),
            stream_max_retries: 0,
            monitor: lunar_core::security::MonitorConfig::default(),
            allow_blocked_arm: false,
            auto_param_pull: false,
            tlog: None,
            ftp_capability_wait: Duration::ZERO,
        };
        let session = Session::with_default_options(|| (), Some(opts));
        let link = format!("udp:127.0.0.1:{port}");
        session.connect(&link, None);

        // Wait until link opens
        let gcs_addr: std::net::SocketAddr = link.strip_prefix("udp:").unwrap().parse().unwrap();
        tokio::time::sleep(Duration::from_millis(80)).await;

        let sock1 = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let sock2 = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let hb1 = lunar_core::link::encode_v2(
            MavHeader {
                system_id: 1,
                component_id: 1,
                sequence: 0,
            },
            &vehicle_heartbeat(0, true),
        )
        .unwrap();
        let hb2 = lunar_core::link::encode_v2(
            MavHeader {
                system_id: 2,
                component_id: 1,
                sequence: 0,
            },
            &vehicle_heartbeat(4, false),
        )
        .unwrap();
        sock1.send_to(&hb1, gcs_addr).await.unwrap();
        tokio::time::sleep(Duration::from_millis(40)).await;
        sock2.send_to(&hb2, gcs_addr).await.unwrap();

        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let snap = session.snapshot();
            if snap.status == SessionStatus::Connected
                && snap.vehicles.len() == 2
                && snap.telemetry.armed == Some(true)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "timeout waiting for 2 vehicles: {:?}",
                snap.vehicles
            );
            sock1.send_to(&hb1, gcs_addr).await.unwrap();
            sock2.send_to(&hb2, gcs_addr).await.unwrap();
            tokio::time::sleep(Duration::from_millis(40)).await;
        }

        assert_eq!(session.snapshot().active_vehicle_id, Some(1));
        assert_eq!(session.vehicles().len(), 2);

        // 1. Refused while armed + mission upload in progress
        {
            let mut lock = session.shared.write().unwrap();
            lock.mission_progress = Some(lunar_core::mission::MissionProgress {
                mission_type: 0,
                is_upload: true,
                done: 1,
                total: 3,
            });
        }
        assert!(session.select_vehicle(2).is_err());

        // 2. Refused while armed + calibration running
        {
            let mut lock = session.shared.write().unwrap();
            lock.mission_progress = None;
            lock.setup.accel_status = crate::setup::CalibStatus::Running;
        }
        assert!(session.select_vehicle(2).is_err());

        // 3. Allowed while armed when neither upload/param-write/calibration is running
        {
            let mut lock = session.shared.write().unwrap();
            lock.setup.accel_status = crate::setup::CalibStatus::Idle;
        }
        session
            .select_vehicle(2)
            .expect("switching while armed should be allowed for swarm monitoring");
        assert_eq!(session.snapshot().active_vehicle_id, Some(2));
        // Previous vehicle's telemetry was cleared upon switch
        assert_eq!(session.snapshot().telemetry.system_id, None);

        sock2.send_to(&hb2, gcs_addr).await.unwrap();
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert_eq!(session.snapshot().telemetry.system_id, Some(2));
    }

    #[test]
    fn test_ftp_capability_bit_matches_mavlink_dialect() {
        assert_eq!(
            MAV_PROTOCOL_CAPABILITY_FTP_BIT,
            mavlink::dialects::ardupilotmega::MavProtocolCapability::MAV_PROTOCOL_CAPABILITY_FTP
                .bits()
        );
    }

    fn make_autopilot_version(ftp_capable: bool) -> MavMessage {
        use mavlink::dialects::ardupilotmega::{AUTOPILOT_VERSION_DATA, MavProtocolCapability};
        let capabilities = if ftp_capable {
            MavProtocolCapability::MAV_PROTOCOL_CAPABILITY_FTP
        } else {
            MavProtocolCapability::empty()
        };
        MavMessage::AUTOPILOT_VERSION(AUTOPILOT_VERSION_DATA {
            capabilities,
            uid: 0,
            flight_sw_version: 0,
            middleware_sw_version: 0,
            os_sw_version: 0,
            board_version: 0,
            vendor_id: 0,
            product_id: 0,
            flight_custom_version: [0; 8],
            middleware_custom_version: [0; 8],
            os_custom_version: [0; 8],
            uid2: [0; 18],
        })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_ftp_available_and_log_download_ftp() {
        use lunar_core::ftp::{FTP_DATA_MAX, FtpErrorCode, FtpOpcode, FtpPacket};
        use mavlink::dialects::ardupilotmega::FILE_TRANSFER_PROTOCOL_DATA;

        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);
        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let opts = ConnectionOptions {
            request_streams: false,
            auto_param_pull: false,
            ..Default::default()
        };
        let session = Session::with_default_options(|| (), Some(opts));
        assert!(!session.ftp_available());

        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        // Wait until the UDP socket is bound (Waiting) before sending, so Windows
        // does not queue ICMP Port Unreachable (WSAECONNRESET) on `vehicle.socket`.
        let wait_deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < wait_deadline {
            if session.snapshot().status == SessionStatus::Waiting {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Waiting);

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, false)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);
        // Before AUTOPILOT_VERSION arrives, ftp_available must remain false (do not guess).
        assert!(!session.ftp_available());

        // Advertising capabilities without FTP keeps ftp_available() == false.
        vehicle.send(&make_autopilot_version(false)).await;
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(!session.ftp_available());

        // Advertising MAV_PROTOCOL_CAPABILITY_FTP turns ftp_available() == true.
        vehicle.send(&make_autopilot_version(true)).await;
        let cap_deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < cap_deadline {
            if session.ftp_available() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(session.ftp_available());

        // Serve a synthetic DataFlash log over MAVFTP under SITL `logs/00000005.BIN`.
        let mut log_bytes = vec![0xA3, 0x95, 128];
        log_bytes.extend((0..600).map(|i| (i % 251) as u8));
        let listed_len = log_bytes.len() as u32;

        let dir = std::env::temp_dir().join(format!(
            "lunar_session_log_ftp_{}",
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("log_5.bin");

        let mut rx = session.spawn_log_download_ftp(
            5,
            listed_len,
            dest.clone(),
            crate::ftp::FtpCancelToken::new(),
        );

        let log_payload = log_bytes.clone();
        let server_task = tokio::spawn(async move {
            let open_size = listed_len;
            loop {
                let Some(msg) = vehicle.recv_msg().await else {
                    break;
                };
                let MavMessage::FILE_TRANSFER_PROTOCOL(ftp) = msg else {
                    continue;
                };
                let req = FtpPacket::decode(&ftp.payload);
                let Some(op) = FtpOpcode::from_u8(req.opcode) else {
                    continue;
                };
                let send_pkt = |pkt: FtpPacket| {
                    MavMessage::FILE_TRANSFER_PROTOCOL(FILE_TRANSFER_PROTOCOL_DATA {
                        target_network: 0,
                        target_system: 255,
                        target_component: 190,
                        payload: pkt.encode(),
                    })
                };
                match op {
                    FtpOpcode::ListDirectory => {
                        let path = String::from_utf8_lossy(req.payload_data()).to_string();
                        if path == "logs" && req.offset == 0 {
                            let entry = format!("F00000005.BIN\t{listed_len}\0");
                            let mut data = [0u8; FTP_DATA_MAX];
                            data[..entry.len()].copy_from_slice(entry.as_bytes());
                            let ack = FtpPacket {
                                seq: req.seq.wrapping_add(1),
                                session: 0,
                                opcode: FtpOpcode::Ack as u8,
                                size: entry.len() as u8,
                                req_opcode: req.opcode,
                                burst_complete: 0,
                                padding: 0,
                                offset: 0,
                                data,
                            };
                            vehicle.send(&send_pkt(ack)).await;
                        } else {
                            let code = if path == "logs" {
                                FtpErrorCode::Eof
                            } else {
                                FtpErrorCode::FileNotFound
                            };
                            let mut data = [0u8; FTP_DATA_MAX];
                            data[0] = code.to_u8();
                            let nak = FtpPacket {
                                seq: req.seq.wrapping_add(1),
                                session: 0,
                                opcode: FtpOpcode::Nak as u8,
                                size: 1,
                                req_opcode: req.opcode,
                                burst_complete: 0,
                                padding: 0,
                                offset: req.offset,
                                data,
                            };
                            vehicle.send(&send_pkt(nak)).await;
                        }
                    }
                    FtpOpcode::OpenFileRO => {
                        let mut data = [0u8; FTP_DATA_MAX];
                        data[..4].copy_from_slice(&open_size.to_le_bytes());
                        let ack = FtpPacket {
                            seq: req.seq.wrapping_add(1),
                            session: 1,
                            opcode: FtpOpcode::Ack as u8,
                            size: 4,
                            req_opcode: req.opcode,
                            burst_complete: 0,
                            padding: 0,
                            offset: 0,
                            data,
                        };
                        vehicle.send(&send_pkt(ack)).await;
                    }
                    FtpOpcode::BurstReadFile => {
                        let mut ofs = req.offset as usize;
                        let mut seq = req.seq.wrapping_add(1);
                        while ofs < log_payload.len() {
                            let end = (ofs + FTP_DATA_MAX).min(log_payload.len());
                            let mut data = [0u8; FTP_DATA_MAX];
                            let len = end - ofs;
                            data[..len].copy_from_slice(&log_payload[ofs..end]);
                            let ack = FtpPacket {
                                seq,
                                session: req.session,
                                opcode: FtpOpcode::Ack as u8,
                                size: len as u8,
                                req_opcode: req.opcode,
                                burst_complete: u8::from(end == log_payload.len()),
                                padding: 0,
                                offset: ofs as u32,
                                data,
                            };
                            vehicle.send(&send_pkt(ack)).await;
                            seq = seq.wrapping_add(1);
                            ofs = end;
                        }
                    }
                    FtpOpcode::TerminateSession => {
                        let ack = FtpPacket {
                            seq: req.seq.wrapping_add(1),
                            session: req.session,
                            opcode: FtpOpcode::Ack as u8,
                            size: 0,
                            req_opcode: req.opcode,
                            burst_complete: 0,
                            padding: 0,
                            offset: 0,
                            data: [0u8; FTP_DATA_MAX],
                        };
                        vehicle.send(&send_pkt(ack)).await;
                    }
                    _ => {}
                }
            }
        });

        let outcome = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("FTP log download timed out")
            .expect("channel closed")
            .expect("FTP log download failed");
        assert_eq!(outcome.remote_path, "logs/00000005.BIN");
        assert_eq!(outcome.bytes, u64::from(listed_len));
        assert!(!dest.with_extension("part").exists());
        let saved = std::fs::read(&dest).unwrap();
        assert_eq!(saved, log_bytes);
        assert_eq!(&saved[..2], &[0xA3, 0x95]);

        // Mismatch against LOG_ENTRY expected_size must delete `.part` and return SizeMismatch.
        let dest_bad = dir.join("log_5_bad.bin");
        let mut rx_bad = session.spawn_log_download_ftp(
            5,
            listed_len + 100,
            dest_bad.clone(),
            crate::ftp::FtpCancelToken::new(),
        );
        let err = tokio::time::timeout(Duration::from_secs(5), rx_bad.recv())
            .await
            .expect("FTP log mismatch test timed out")
            .expect("channel closed")
            .unwrap_err();
        assert_eq!(
            err,
            crate::log_ftp::LogFtpError::SizeMismatch {
                got: u64::from(listed_len),
                want: u64::from(listed_len + 100),
            }
        );
        assert!(!dest_bad.with_extension("part").exists());
        assert!(!dest_bad.exists());

        server_task.abort();
        session.disconnect();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!session.ftp_available());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod session_auth_tests {
    use super::*;

    #[test]
    fn test_session_auth_default() {
        let session = Session::new(|| {});
        assert!(!session.auth_required());
        assert_eq!(session.actor(), Some(("yerel".to_string(), Role::Admin)));
        assert!(session.authorize(Permission::FlightControl, "Arm"));
    }

    #[test]
    fn test_session_auth_with_store_flow() {
        let nanos = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!("lunar_session_test_{nanos}"));
        let _ = std::fs::create_dir_all(&temp_dir);
        let store_path = temp_dir.join("users.json");

        let mut store = UserStore::load(store_path.clone()).unwrap();
        store
            .create_user("alice", Role::Viewer, "password123")
            .unwrap();
        store
            .create_user("bob", Role::Admin, "password123")
            .unwrap();

        let session = Session::new(|| {});

        // 1. set_auth_required(true, &store) ok
        assert!(session.set_auth_required(true, &store).is_ok());
        assert!(session.auth_required());

        // 2. actor() == None
        assert_eq!(session.actor(), None);

        // 3. authorize(..) == false and poll_outcomes() contains the refusal
        assert!(!session.authorize(Permission::FlightControl, "Arm"));
        let outcomes = session.poll_outcomes();
        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].name, "Arm");
        assert!(outcomes[0].result.is_err());
        let err = outcomes[0].result.as_ref().unwrap_err();
        assert!(err.message_tr.contains("yetkiniz yok"));

        // 4. login Viewer
        let viewer = session.login(&mut store, "alice", "password123").unwrap();
        assert_eq!(viewer.username, "alice");
        assert_eq!(viewer.role, Role::Viewer);

        // authorize(ViewTelemetry) true, authorize(SafetyCommand) false
        assert!(session.authorize(Permission::ViewTelemetry, "ViewTelemetry"));
        assert!(!session.authorize(Permission::SafetyCommand, "RTL"));

        // command_client() is None for Viewer (even if disconnected that is None anyway — just assert no panic)
        assert!(session.command_client().is_none());

        // Viewer set_auth_required(false, ..) -> Err
        assert!(session.set_auth_required(false, &store).is_err());

        // 5. login Admin -> set_auth_required(false, ..) -> Ok
        let admin = session.login(&mut store, "bob", "password123").unwrap();
        assert_eq!(admin.username, "bob");
        assert_eq!(admin.role, Role::Admin);

        assert!(session.set_auth_required(false, &store).is_ok());
        assert!(!session.auth_required());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_viewer_send_arm_and_disconnect_refused() {
        let temp_dir = std::env::temp_dir().join(format!(
            "lunar_session_viewer_arm_{}",
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&temp_dir);
        let mut store = UserStore::load(temp_dir.join("users.json")).unwrap();
        store
            .create_user("admin", Role::Admin, "password123")
            .unwrap();
        store
            .create_user("izleyici", Role::Viewer, "password123")
            .unwrap();

        let session = Session::new(|| {});
        session.set_auth_required(true, &store).unwrap();
        session
            .login(&mut store, "izleyici", "password123")
            .unwrap();

        session.send_arm(false);
        session.disconnect();
        let outcomes = session.poll_outcomes();
        let arm = outcomes
            .iter()
            .find(|o| o.name == "Arm")
            .expect("Arm outcome");
        assert!(
            arm.result
                .as_ref()
                .unwrap_err()
                .message_tr
                .contains("yetkiniz yok")
        );
        let disc = outcomes
            .iter()
            .find(|o| o.name == "Bağlantıyı kes")
            .expect("disconnect outcome");
        assert!(disc.result.is_err());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_session_set_auth_required_empty_store() {
        let nanos = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!("lunar_session_empty_test_{nanos}"));
        let _ = std::fs::create_dir_all(&temp_dir);
        let store_path = temp_dir.join("users.json");

        let empty_store = UserStore::load(store_path.clone()).unwrap();
        let session = Session::new(|| {});

        let res = session.set_auth_required(true, &empty_store);
        assert!(res.is_err());
        assert_eq!(res.unwrap_err(), "Önce bir yönetici hesabı oluşturun");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_session_audit_file() {
        let nanos = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_file = std::env::temp_dir().join(format!("lunar_audit_test_{nanos}.log"));

        let session = Session::new(|| {});
        session.set_audit_path(Some(temp_file.clone()));

        assert!(session.authorize(Permission::FlightControl, "Arm"));
        assert!(session.authorize(Permission::FlightControl, "Disarm"));

        let content = std::fs::read_to_string(&temp_file).unwrap();
        let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 2);
        assert!(content.contains("allowed"));

        let _ = std::fs::remove_file(&temp_file);
    }

    #[test]
    fn test_session_user_admin_permissions_and_lifecycle() {
        let nanos = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!("lunar_session_user_admin_{nanos}"));
        let _ = std::fs::create_dir_all(&temp_dir);
        let store_path = temp_dir.join("users.json");

        let mut store = UserStore::load(store_path.clone()).unwrap();
        store
            .create_user("admin1", Role::Admin, "admin_pass_123")
            .unwrap();
        store
            .create_user("admin2", Role::Admin, "admin_pass_123")
            .unwrap();
        store
            .create_user("admin3", Role::Admin, "admin_pass_123")
            .unwrap();
        store
            .create_user("viewer1", Role::Viewer, "viewer_pass_123")
            .unwrap();

        // 0. When auth not required, change_own_password returns error
        let session_no_auth = Session::new(|| {});
        assert_eq!(
            session_no_auth
                .change_own_password(&mut store, "some_pass_123")
                .unwrap_err(),
            "Kullanıcı girişi kapalıyken şifre yok"
        );

        let session = Session::new(|| {});
        session.set_auth_required(true, &store).unwrap();

        // 1. Viewer logged in
        session
            .login(&mut store, "viewer1", "viewer_pass_123")
            .unwrap();

        // Viewer -> admin_create_user Err and store unchanged
        let users_count_before = store.users().len();
        let res_create =
            session.admin_create_user(&mut store, "unauthorized_user", Role::Viewer, "pass12345");
        assert!(res_create.is_err());
        assert_eq!(store.users().len(), users_count_before);
        assert!(
            !store
                .users()
                .iter()
                .any(|u| u.username == "unauthorized_user")
        );

        // change_own_password works for a Viewer
        let res_own_pw = session.change_own_password(&mut store, "new_viewer_pass_123");
        assert!(res_own_pw.is_ok());
        assert!(store.verify("viewer1", "new_viewer_pass_123").is_ok());

        // 2. Admin logged in
        session
            .login(&mut store, "admin1", "admin_pass_123")
            .unwrap();

        // Admin -> admin_create_user Ok
        let res_create_admin =
            session.admin_create_user(&mut store, "new_pilot", Role::Moderator, "new_pilot_123");
        assert!(res_create_admin.is_ok());
        assert!(store.users().iter().any(|u| u.username == "new_pilot"));

        // Admin demotes self while another admin exists -> actor() role becomes the new role immediately
        assert_eq!(session.actor().map(|(_, r)| r), Some(Role::Admin));
        let res_demote = session.admin_change_role(&mut store, "admin1", Role::Moderator);
        assert!(res_demote.is_ok());
        assert_eq!(session.actor().map(|(_, r)| r), Some(Role::Moderator));

        // Now that admin1 is Moderator, admin actions fail
        assert!(
            session
                .admin_create_user(&mut store, "another_user", Role::Viewer, "pass12345")
                .is_err()
        );

        // 3. Admin deletes self (another admin exists) -> logged out
        session
            .login(&mut store, "admin2", "admin_pass_123")
            .unwrap();
        assert_eq!(session.actor().map(|(u, _)| u), Some("admin2".to_string()));

        let res_delete = session.admin_delete_user(&mut store, "admin2");
        assert!(res_delete.is_ok());
        assert!(!store.users().iter().any(|u| u.username == "admin2"));
        // Logged out
        assert!(session.current_user().is_none());
        assert!(session.actor().is_none());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_remote_command_authorization_and_audit() {
        let nanos = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!("lunar_session_remote_cmd_{nanos}"));
        let _ = std::fs::create_dir_all(&temp_dir);
        let audit_file = temp_dir.join("audit.log");

        let session = Session::new(|| {});
        session.set_audit_path(Some(audit_file.clone()));

        let viewer = User {
            username: "seyirci_user".to_string(),
            role: Role::Viewer,
            password_hash: "hash".to_string(),
            created_at: 0,
        };

        let moderator = User {
            username: "mod_user".to_string(),
            role: Role::Moderator,
            password_hash: "hash".to_string(),
            created_at: 0,
        };

        let admin = User {
            username: "admin_user".to_string(),
            role: Role::Admin,
            password_hash: "hash".to_string(),
            created_at: 0,
        };

        // Permission and label unit checks
        assert_eq!(RemoteCommand::Arm.permission(), Permission::FlightControl);
        assert_eq!(
            RemoteCommand::Disarm.permission(),
            Permission::FlightControl
        );
        assert_eq!(
            RemoteCommand::SetMode(0).permission(),
            Permission::FlightControl
        );
        assert_eq!(
            RemoteCommand::Takeoff(5.0).permission(),
            Permission::FlightControl
        );
        assert_eq!(
            RemoteCommand::Goto {
                lat: 0.0,
                lon: 0.0,
                alt: 0.0
            }
            .permission(),
            Permission::FlightControl
        );
        assert_eq!(RemoteCommand::Land.permission(), Permission::SafetyCommand);
        assert_eq!(RemoteCommand::Rtl.permission(), Permission::SafetyCommand);
        assert_eq!(RemoteCommand::Pause.permission(), Permission::SafetyCommand);
        assert_eq!(
            RemoteCommand::StartMission.permission(),
            Permission::StartMission
        );

        assert_eq!(RemoteCommand::Arm.label(), "Arm");
        assert_eq!(RemoteCommand::Disarm.label(), "Disarm");
        assert_eq!(RemoteCommand::SetMode(0).label(), "Mod (STABILIZE)");
        assert_eq!(RemoteCommand::Takeoff(5.0).label(), "Kalkış");
        assert_eq!(RemoteCommand::Land.label(), "İniş");
        assert_eq!(RemoteCommand::Rtl.label(), "RTL");
        assert_eq!(RemoteCommand::Pause.label(), "Duraklat");
        assert_eq!(
            RemoteCommand::Goto {
                lat: 0.0,
                lon: 0.0,
                alt: 0.0
            }
            .label(),
            "Buraya git"
        );
        assert_eq!(RemoteCommand::StartMission.label(), "Görev başlat");

        // 1. Viewer -> every RemoteCommand refused
        let all_commands = vec![
            RemoteCommand::Arm,
            RemoteCommand::Disarm,
            RemoteCommand::SetMode(0),
            RemoteCommand::Takeoff(10.0),
            RemoteCommand::Land,
            RemoteCommand::Rtl,
            RemoteCommand::Pause,
            RemoteCommand::Goto {
                lat: 41.0,
                lon: 29.0,
                alt: 50.0,
            },
            RemoteCommand::StartMission,
        ];

        for cmd in all_commands {
            let res = session.remote_command(&viewer, cmd).await;
            assert_eq!(
                res.unwrap_err(),
                "Bu işlem için yetkiniz yok (Seyirci)",
                "Viewer should be refused for this command"
            );
        }

        // 2. Moderator -> Rtl/Pause/Land/StartMission pass authorization (then fail with "Bağlı araç yok"), Arm refused
        let res_rtl = session.remote_command(&moderator, RemoteCommand::Rtl).await;
        assert_eq!(res_rtl.unwrap_err(), "Bağlı araç yok");

        let res_pause = session
            .remote_command(&moderator, RemoteCommand::Pause)
            .await;
        assert_eq!(res_pause.unwrap_err(), "Bağlı araç yok");

        let res_land = session
            .remote_command(&moderator, RemoteCommand::Land)
            .await;
        assert_eq!(res_land.unwrap_err(), "Bağlı araç yok");

        let res_start = session
            .remote_command(&moderator, RemoteCommand::StartMission)
            .await;
        assert_eq!(res_start.unwrap_err(), "Bağlı araç yok");

        let res_arm_mod = session.remote_command(&moderator, RemoteCommand::Arm).await;
        assert_eq!(
            res_arm_mod.unwrap_err(),
            "Bu işlem için yetkiniz yok (Moderatör)"
        );

        // 3. Admin -> Arm passes authorization (fails with "Bağlı araç yok" because no vehicle)
        let res_arm_admin = session.remote_command(&admin, RemoteCommand::Arm).await;
        assert_eq!(res_arm_admin.unwrap_err(), "Bağlı araç yok");

        // 4. Audit file lines contain "uzak:"
        let content = std::fs::read_to_string(&audit_file).unwrap();
        assert!(content.contains("\"user\":\"uzak:"));
        assert!(content.contains("uzak:seyirci_user"));
        assert!(content.contains("uzak:mod_user"));
        assert!(content.contains("uzak:admin_user"));

        // Refusal must not send CommandOutcome
        assert!(session.poll_outcomes().is_empty());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_format_tlog_filename() {
        assert_eq!(
            format_tlog_filename(SystemTime::UNIX_EPOCH),
            "1970-01-01_00-00-00.tlog"
        );
        // 2026-12-16 14:08:56 UTC = 1797430136 s
        let ts = SystemTime::UNIX_EPOCH + Duration::from_secs(1_797_430_136);
        assert_eq!(format_tlog_filename(ts), "2026-12-16_14-08-56.tlog");
    }

    fn make_session_frame(msg: MavMessage, sysid: u8) -> lunar_core::link::Frame {
        lunar_core::link::Frame {
            header: lunar_core::link::MavHeader {
                system_id: u32::from(sysid),
                component_id: 1,
                sequence: 0,
            },
            message: msg,
            version: lunar_core::link::MavlinkVersion::V2,
            signature: lunar_core::link::Signature::None,
            received_at: Instant::now(),
        }
    }

    fn make_statustext(text: &str) -> MavMessage {
        let mut bytes = [0u8; 50];
        let src = text.as_bytes();
        let n = src.len().min(50);
        bytes[..n].copy_from_slice(&src[..n]);
        MavMessage::STATUSTEXT(mavlink::dialects::ardupilotmega::STATUSTEXT_DATA {
            severity: mavlink::dialects::ardupilotmega::MavSeverity::MAV_SEVERITY_CRITICAL,
            text: bytes.into(),
            id: 0,
            chunk_seq: 0,
        })
    }

    fn make_system_time(time_boot_ms: u32) -> MavMessage {
        MavMessage::SYSTEM_TIME(mavlink::dialects::ardupilotmega::SYSTEM_TIME_DATA {
            time_unix_usec: 0,
            time_boot_ms,
        })
    }

    #[test]
    fn test_reboot_statustext_matching() {
        assert!(is_reboot_required_statustext(
            "PreArm: Accels calibrated requires reboot"
        ));
        assert!(is_reboot_required_statustext("REQUIRES REBOOT"));
        assert!(is_reboot_required_statustext(
            "PreArm: Compass calibration Reboot Required"
        ));
        assert!(is_reboot_required_statustext(
            "Parameters saved, please Reboot To Take Effect"
        ));
        assert!(!is_reboot_required_statustext(
            "PreArm: Gyros not calibrated"
        ));
        assert!(!is_reboot_required_statustext(""));
    }

    #[test]
    fn test_reboot_cleared_by_boot_time_reset_and_not_without() {
        let mut snap = SessionSnapshot::default();
        snap.telemetry.system_id = Some(1);
        let mut tracker = BootTimeTracker::default();

        // Initial boot time observed before warning
        assert!(!apply_reboot_message(
            &mut snap,
            &mut tracker,
            &make_session_frame(make_system_time(10_000), 1)
        ));
        assert_eq!(snap.reboot_required, None);

        // Vehicle reports reboot required
        assert!(apply_reboot_message(
            &mut snap,
            &mut tracker,
            &make_session_frame(
                make_statustext("PreArm: Accels calibrated requires reboot"),
                1
            )
        ));
        assert_eq!(
            snap.reboot_required.as_deref(),
            Some("PreArm: Accels calibrated requires reboot")
        );

        // Monotonically increasing boot time or unrelated STATUSTEXT must NOT clear it
        assert!(!apply_reboot_message(
            &mut snap,
            &mut tracker,
            &make_session_frame(make_system_time(15_000), 1)
        ));
        assert!(!apply_reboot_message(
            &mut snap,
            &mut tracker,
            &make_session_frame(make_system_time(15_000), 1)
        ));
        assert!(!apply_reboot_message(
            &mut snap,
            &mut tracker,
            &make_session_frame(make_statustext("EKF3 IMU0 is using GPS"), 1)
        ));
        assert_eq!(
            snap.reboot_required.as_deref(),
            Some("PreArm: Accels calibrated requires reboot")
        );

        // Boot time going backwards indicates an actual reboot -> clears flag
        assert!(apply_reboot_message(
            &mut snap,
            &mut tracker,
            &make_session_frame(make_system_time(500), 1)
        ));
        assert_eq!(snap.reboot_required, None);
    }

    #[test]
    fn test_compass_reboot_flag_sets_reboot_required() {
        let mut snap = SessionSnapshot::default();
        snap.setup.handle_calibration_event(
            &lunar_core::calibration::CalibrationEvent::CompassComplete {
                success: true,
                reboot_required: true,
            },
        );
        apply_compass_reboot_flag(&mut snap);
        assert!(snap.setup.compass_reboot_required);
        assert!(snap.reboot_required.is_some());

        // Boot-time reset clears both flags
        let mut tracker = BootTimeTracker::default();
        apply_reboot_message(
            &mut snap,
            &mut tracker,
            &make_session_frame(make_system_time(20_000), 1),
        );
        apply_reboot_message(
            &mut snap,
            &mut tracker,
            &make_session_frame(make_system_time(300), 1),
        );
        assert!(!snap.setup.compass_reboot_required);
        assert_eq!(snap.reboot_required, None);
    }

    #[test]
    fn test_resolve_auto_serial_link() {
        let found = || Some("COM9".to_string());
        assert_eq!(
            resolve_auto_serial_link_with("serial:auto", found).unwrap(),
            "serial:COM9:115200"
        );
        assert_eq!(
            resolve_auto_serial_link_with("serial:auto:57600", found).unwrap(),
            "serial:COM9:57600"
        );
        assert_eq!(
            resolve_auto_serial_link_with("udp:0.0.0.0:14550", found).unwrap(),
            "udp:0.0.0.0:14550"
        );
        assert_eq!(
            resolve_auto_serial_link_with("serial:COM5:115200", found).unwrap(),
            "serial:COM5:115200"
        );
        assert!(resolve_auto_serial_link_with("serial:auto:0", found).is_err());
        assert!(resolve_auto_serial_link_with("serial:auto:abc", found).is_err());

        let err = resolve_auto_serial_link_with("serial:auto", || None).unwrap_err();
        assert!(err.contains("USB'de uçuş kontrolcüsü bulunamadı"), "{err}");
    }

    #[test]
    fn test_rtk_refused_without_vehicle_and_without_permission() {
        let dir = std::env::temp_dir().join(format!(
            "lunar_rtk_perm_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("users.json");
        let mut store = UserStore::empty(path.clone());
        store
            .create_user("admin", Role::Admin, "adminpass123")
            .unwrap();
        store
            .create_user("mod1", Role::Moderator, "modpass12345")
            .unwrap();
        store
            .create_user("view1", Role::Viewer, "viewpass1234")
            .unwrap();

        let session = Session::new(|| ());
        let src = lunar_core::rtk::RtkSource::Ntrip {
            host: "127.0.0.1".to_string(),
            port: 2101,
            mountpoint: "MOUNT".to_string(),
            username: String::new(),
            password: String::new(),
            send_gga: false,
        };

        // 1. No vehicle connected -> refused even without auth
        let err_no_vehicle = session.start_rtk(src.clone()).unwrap_err();
        assert!(
            err_no_vehicle.contains("Bağlı araç yok") || err_no_vehicle.contains("No vehicle"),
            "{err_no_vehicle}"
        );
        assert!(!session.snapshot().rtk_active);
        assert_eq!(
            session.rtk_status().state,
            lunar_core::rtk::RtkState::Stopped
        );

        // 2. Auth enabled: Viewer and Moderator lack FlightControl -> refused
        session.set_auth_required(true, &store).unwrap();
        session.login(&mut store, "view1", "viewpass1234").unwrap();
        let err_viewer = session.start_rtk(src.clone()).unwrap_err();
        assert!(
            err_viewer.contains("yetkiniz yok") || err_viewer.contains("permission"),
            "{err_viewer}"
        );

        session.login(&mut store, "mod1", "modpass12345").unwrap();
        let err_mod = session.start_rtk(src).unwrap_err();
        assert!(
            err_mod.contains("yetkiniz yok") || err_mod.contains("permission"),
            "{err_mod}"
        );

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[tokio::test]
    async fn test_ftp_permissions_and_armed_refusal() {
        let dir = std::env::temp_dir().join(format!(
            "lunar_ftp_perm_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("users.json");
        let mut store = UserStore::empty(path.clone());
        store
            .create_user("admin", Role::Admin, "adminpass123")
            .unwrap();
        store
            .create_user("mod1", Role::Moderator, "modpass12345")
            .unwrap();
        store
            .create_user("view1", Role::Viewer, "viewpass1234")
            .unwrap();

        let session = Session::new(|| ());
        let dummy_src = dir.join("test.lua");
        let dummy_dest = dir.join("out.bin");

        // Armed refusal even without auth
        {
            let mut lock = session
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.telemetry.armed = Some(true);
        }
        assert!(!session.can_ftp_write());

        // Auth checks: Viewer has ViewTelemetry (gets "no vehicle" on list/download)
        // but lacks VehicleConfig on upload/delete/mkdir.
        session.set_auth_required(true, &store).unwrap();
        session.login(&mut store, "view1", "viewpass1234").unwrap();

        let list_err = session.ftp_list("/").await.unwrap_err();
        assert!(
            list_err.contains("Bağlı araç yok") || list_err.contains("No vehicle"),
            "{list_err}"
        );
        let dl_err = session
            .ftp_download("/a.txt", dummy_dest, crate::ftp::FtpCancelToken::new())
            .await
            .unwrap_err();
        assert!(
            dl_err.contains("Bağlı araç yok") || dl_err.contains("No vehicle"),
            "{dl_err}"
        );

        let ul_err = session
            .ftp_upload(
                dummy_src.clone(),
                "/APM/scripts/a.lua",
                crate::ftp::FtpCancelToken::new(),
            )
            .await
            .unwrap_err();
        assert!(
            ul_err.contains("yetkiniz yok") || ul_err.contains("permission"),
            "{ul_err}"
        );

        // Moderator also lacks VehicleConfig
        session.login(&mut store, "mod1", "modpass12345").unwrap();
        let del_err = session.ftp_delete("/a.txt", false).await.unwrap_err();
        assert!(
            del_err.contains("yetkiniz yok") || del_err.contains("permission"),
            "{del_err}"
        );
        let mkdir_err = session.ftp_mkdir("/APM/scripts").await.unwrap_err();
        assert!(
            mkdir_err.contains("yetkiniz yok") || mkdir_err.contains("permission"),
            "{mkdir_err}"
        );

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[tokio::test]
    async fn test_share_permissions_armed_guard_and_udp_port_collision() {
        let dir = std::env::temp_dir().join(format!(
            "lunar_share_perm_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("users.json");
        let mut store = UserStore::empty(path.clone());
        store
            .create_user("admin", Role::Admin, "adminpass123")
            .unwrap();
        store
            .create_user("mod1", Role::Moderator, "modpass12345")
            .unwrap();
        store
            .create_user("view1", Role::Viewer, "viewpass1234")
            .unwrap();

        let session = Session::new(|| ());

        // 1. Auth off (local Admin): cannot enable FullControl while armed.
        {
            let mut lock = session
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.telemetry.armed = Some(true);
        }
        let err_armed = session
            .set_share_config(crate::share::ShareConfig {
                enabled: true,
                port: 14551,
                targets: Vec::new(),
                mode: crate::share::ShareMode::FullControl,
                gcs_system_id: 255,
            })
            .unwrap_err();
        assert!(
            err_armed.contains("arm") || err_armed.contains("Disarm"),
            "{err_armed}"
        );

        // Disarmed: FullControl allowed, and switching back to ReadOnly while armed is always allowed.
        {
            let mut lock = session
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.telemetry.armed = Some(false);
        }
        session
            .set_share_config(crate::share::ShareConfig {
                enabled: true,
                port: 14551,
                targets: Vec::new(),
                mode: crate::share::ShareMode::FullControl,
                gcs_system_id: 255,
            })
            .unwrap();
        {
            let mut lock = session
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.telemetry.armed = Some(true);
        }
        session
            .set_share_config(crate::share::ShareConfig {
                enabled: true,
                port: 14551,
                targets: Vec::new(),
                mode: crate::share::ShareMode::ReadOnly,
                gcs_system_id: 255,
            })
            .unwrap();

        // 2. Auth enabled: Viewer and Moderator lack VehicleConfig.
        {
            let mut lock = session
                .shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.telemetry.armed = Some(false);
        }
        session.set_auth_required(true, &store).unwrap();
        for (user, pass) in [("view1", "viewpass1234"), ("mod1", "modpass12345")] {
            session.login(&mut store, user, pass).unwrap();
            let err = session
                .set_share_config(crate::share::ShareConfig {
                    enabled: true,
                    port: 14551,
                    targets: Vec::new(),
                    mode: crate::share::ShareMode::ReadOnly,
                    gcs_system_id: 255,
                })
                .unwrap_err();
            assert!(
                err.contains("yetkiniz yok") || err.contains("permission"),
                "{err}"
            );
        }

        // 3. Same UDP listen port as session's own UDP link must be refused cleanly.
        session.login(&mut store, "admin", "adminpass123").unwrap();
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let listen_port = probe.local_addr().unwrap().port();
        drop(probe);
        session
            .set_share_config(crate::share::ShareConfig {
                enabled: true,
                port: listen_port,
                targets: Vec::new(),
                mode: crate::share::ShareMode::ReadOnly,
                gcs_system_id: 255,
            })
            .unwrap();
        session.connect(&format!("udp:127.0.0.1:{listen_port}"), None);

        let mut got_err = None;
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let snap = session.snapshot();
            if let Some(e) = snap.share.error {
                got_err = Some(e);
                assert!(!snap.share.running);
                break;
            }
        }
        assert!(
            got_err.is_some(),
            "sharing on session's own UDP listen port must produce an error"
        );

        session.disconnect();
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn usb_serial_port_detection_includes_android_usb_bus_paths() {
        assert!(is_usb_serial_port("/dev/bus/usb/001/002"));
        assert!(is_usb_serial_port("COM5"));
        assert!(is_usb_serial_port("/dev/ttyACM0"));
        assert!(is_usb_serial_port("/dev/ttyUSB0"));
        assert!(is_usb_serial_port("/dev/cu.usbmodem101"));
        assert!(is_usb_serial_port("/dev/cu.usbserial-A1"));
        assert!(!is_usb_serial_port("/dev/ttyS0"));
    }
}
