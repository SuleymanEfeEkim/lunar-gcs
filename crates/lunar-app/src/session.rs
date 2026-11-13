//! Background session managing vehicle connection, telemetry updates,
//! and event logs without blocking the UI thread.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use lunar_core::command::CommandClient;
use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
use lunar_core::link::{LinkConfig, LinkError, MavMessage};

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

/// Maps transport and link errors to friendly Turkish user explanations.
pub fn map_link_error(err: &LinkError) -> String {
    match err {
        LinkError::Io(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            "Bu port başka bir program tarafından kullanılıyor (Mission Planner veya başka bir GCS açık olabilir). Farklı bir port seçin.".to_string()
        }
        LinkError::Io(e) => {
            format!("Giriş/çıkış (I/O) bağlantı hatası: {e}")
        }
        LinkError::InvalidAddress(addr) => {
            format!("Geçersiz bağlantı adresi: {addr}")
        }
        LinkError::ConnectTimeout(addr) => {
            format!("Bağlantı zaman aşımına uğradı: {addr}")
        }
        LinkError::Serial(e) => {
            let lower = e.to_lowercase();
            if lower.contains("access is denied")
                || lower.contains("permission denied")
                || lower.contains("os error 5")
                || lower.contains("ebusy")
                || lower.contains("eacces")
                || lower.contains("device or resource busy")
            {
                let port = e.split(':').next().unwrap_or("Port").trim();
                format!("{port} başka bir program tarafından kullanılıyor (Mission Planner açık olabilir)")
            } else {
                format!("Seri port hatası: {e}")
            }
        }
        LinkError::Closed => "Bağlantı koptu veya kapandı".to_string(),
        LinkError::Encode(e) => format!("Mesaj kodlama hatası: {e}"),
    }
}

enum SessionCmd {
    Connect {
        link: String,
        options: Option<ConnectionOptions>,
        key_name: Option<String>,
    },
    Disconnect,
    Shutdown,
    DismissAlert(u64),
    ClearAlerts,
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
    sound: crate::sound::SoundManager,
    outcome_tx: tokio::sync::mpsc::UnboundedSender<CommandOutcome>,
    outcome_rx: Arc<std::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<CommandOutcome>>>,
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
        let sound = crate::sound::SoundManager::new();
        let sound_clone = sound.clone();
        let (outcome_tx, outcome_rx) = tokio::sync::mpsc::unbounded_channel::<CommandOutcome>();
        let outcome_rx = Arc::new(std::sync::Mutex::new(outcome_rx));
        let repaint_box: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        let repaint_for_thread = Arc::clone(&repaint_box);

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
                        repaint_for_thread,
                        custom_opts,
                        sound_clone,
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
            sound,
            outcome_tx,
            outcome_rx,
            rt_handle,
            repaint: repaint_box,
            _bg_thread: bg_thread,
        }
    }

    /// Returns the currently active `CommandClient`, if any.
    pub fn command_client(&self) -> Option<CommandClient> {
        self.commands
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns the currently active `ParamClient`, if any.
    pub fn param_client(&self) -> Option<lunar_core::params::ParamClient> {
        self.params
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns the currently active `MissionClient`, if any.
    pub fn mission_client(&self) -> Option<lunar_core::mission::MissionClient> {
        self.missions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns the session's mission operation serialization lock.
    pub fn mission_lock(&self) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(&self.mission_lock)
    }

    /// Returns the currently active `CalibrationClient`, if any.
    pub fn calibration_client(&self) -> Option<lunar_core::calibration::CalibrationClient> {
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

    /// Triggers 6-axis accelerometer calibration start.
    pub fn setup_start_accel(&self) {
        let calib = self.calibration_client();
        self.execute_command("İvmeölçer Kalibrasyonu Başlat", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::start_accel_cal(&c).await
        });
    }

    /// Confirms current accelerometer orientation position (1..6).
    pub fn setup_send_accel_pos(&self, pos: u32) {
        let calib = self.calibration_client();
        self.execute_command(format!("İvmeölçer Pozisyon {pos}"), async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::send_accel_pos(&c, pos).await
        });
    }

    /// Cancels active accelerometer calibration.
    pub fn setup_cancel_accel(&self) {
        let calib = self.calibration_client();
        self.execute_command("İvmeölçer İptal", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::cancel_accel_cal(&c).await
        });
    }

    /// Starts gyroscope calibration.
    pub fn setup_calibrate_gyro(&self) {
        let calib = self.calibration_client();
        self.execute_command("Jiroskop Kalibrasyonu", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::calibrate_gyro(&c).await
        });
    }

    /// Starts level horizon calibration.
    pub fn setup_calibrate_level(&self) {
        let calib = self.calibration_client();
        self.execute_command("Seviye Kalibrasyonu", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::calibrate_level(&c).await
        });
    }

    /// Starts barometer calibration.
    pub fn setup_calibrate_baro(&self) {
        let calib = self.calibration_client();
        self.execute_command("Barometre Kalibrasyonu", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::calibrate_baro(&c).await
        });
    }

    /// Starts onboard compass calibration.
    pub fn setup_start_compass(&self) {
        let calib = self.calibration_client();
        self.execute_command("Pusula Kalibrasyonu Başlat", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::start_compass_cal(&c).await
        });
    }

    /// Accepts onboard compass calibration results.
    pub fn setup_accept_compass(&self) {
        let calib = self.calibration_client();
        self.execute_command("Pusula Kalibrasyonunu Kabul Et", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::accept_compass_cal(&c).await
        });
    }

    /// Cancels onboard compass calibration.
    pub fn setup_cancel_compass(&self) {
        let calib = self.calibration_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        self.execute_command("Pusula Kalibrasyonunu İptal Et", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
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

    /// Reboots autopilot board.
    pub fn setup_reboot_autopilot(&self) {
        let cmd = self.command_client();
        self.execute_command("Otopilot Yeniden Başlat", async move {
            let Some(c) = cmd else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::reboot_autopilot(&c).await
        });
    }

    /// Toggles RC channels stream on/off.
    pub fn setup_set_rc_stream(&self, enable: bool) {
        let calib = self.calibration_client();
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
        let calib = self.calibration_client();
        self.execute_command("Kumanda Kalibrasyonu Başlat", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::start_rc_cal(&c).await
        });
    }

    /// Saves RC trim positions.
    pub fn setup_save_rc_trim(&self) {
        let calib = self.calibration_client();
        self.execute_command("Kumanda Trim Kaydet", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            let _ = crate::setup::save_rc_trim(&c).await?;
            Ok(())
        });
    }

    /// Stops RC calibration and commits min/max/trim.
    pub fn setup_stop_rc_cal(&self) {
        let calib = self.calibration_client();
        self.execute_command("Kumanda Kalibrasyonu Tamamla", async move {
            let Some(c) = calib else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            let _ = crate::setup::stop_rc_cal(&c).await?;
            Ok(())
        });
    }

    /// Runs motor test with safety limits (throttle <= 20%, duration <= 5s, armed check).
    pub fn setup_motor_test(&self, motor: u8, throttle_pct: f32, duration_s: f32) {
        let calib = self.calibration_client();
        let cmd = self.command_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        self.execute_command(format!("Motor Testi {motor}"), async move {
            let (Some(cal), Some(cmd_c)) = (calib, cmd) else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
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
        let cmd = self.command_client();
        let params = self.param_client();
        self.execute_command("ESC Kalibrasyon Parametresi", async move {
            let (Some(c), Some(p)) = (cmd, params) else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::write_esc_calibration(&c, &p).await
        });
    }

    /// Writes Frame class and type.
    pub fn setup_write_frame(&self, frame_class: i32, frame_type: i32) {
        let params = self.param_client();
        self.execute_command("Çerçeve Parametreleri", async move {
            let Some(p) = params else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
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
        let params = self.param_client();
        self.execute_command("Kumanda Parametreleri Kaydet", async move {
            let Some(p) = params else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
            };
            crate::setup::write_rc_params(
                &p, roll, pitch, throttle, yaw, reversed, min, max, trim, calibrated,
            )
            .await
        });
    }

    /// Writes Flight modes channel and 6 modes.
    pub fn setup_write_flight_modes(&self, ch: i32, modes: [i32; 6]) {
        let params = self.param_client();
        self.execute_command("Uçuş Modları Kaydet", async move {
            let Some(p) = params else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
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
        let params = self.param_client();
        self.execute_command("Batarya Parametreleri Kaydet", async move {
            let Some(p) = params else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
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
        let params = self.param_client();
        self.execute_command("Failsafe Parametreleri Kaydet", async move {
            let Some(p) = params else {
                return Err(UiError::new("Bağlı araç yok", "no vehicle"));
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

    /// Triggers board detection.
    pub fn setup_detect_board(&self) {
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
        let cmd = self.command_client();
        let shared = Arc::clone(&self.shared);
        let repaint = Arc::clone(&self.repaint);
        let is_usb = {
            let lock = shared
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.is_usb_link
        };

        self.execute_command("Firmware Yükle", async move {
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
        let client = self.mission_client();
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
                        lock.mission_read_error =
                            Some("Görev aktarımı meşgul, tekrar deneyin".to_string());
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
                    lock.mission_read_error = Some("Bağlı araç yok".to_string());
                }
                drop(_guard);
                repaint();
            });
        }
    }

    /// Uploads draft to vehicle with validation.
    pub fn upload_mission(&self, confirm_far: bool) {
        let client = self.mission_client();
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
                                                "Yükleme sonrası görev okunamadı",
                                                crate::mission::map_mission_error(&e),
                                            ))
                                        }
                                    }
                                }
                                Err(crate::mission::UploadError::Danger(d)) => Err(
                                    crate::commands::UiError::new("Doğrulama hatası", d.join("; ")),
                                ),
                                Err(crate::mission::UploadError::NeedConfirmation(w)) => {
                                    Err(crate::commands::UiError::new("Onay gerekli", w.join("; ")))
                                }
                                Err(crate::mission::UploadError::Failed(f)) => {
                                    Err(crate::commands::UiError::new("Yükleme başarısız", f))
                                }
                            }
                        } else {
                            Err(crate::commands::UiError::new(
                                "Bağlı araç yok",
                                "no vehicle",
                            ))
                        };
                        drop(_guard);
                        upload_res
                    }
                    Err(_) => Err(crate::commands::UiError::new(
                        "Görev aktarımı meşgul, tekrar deneyin",
                        "Görev aktarımı meşgul, tekrar deneyin",
                    )),
                };
                let _ = outcome_tx.send(crate::commands::CommandOutcome {
                    name: "Görev Yükle".to_string(),
                    result: res,
                });
                repaint();
            });
        }
    }

    /// Uploads draft, and upon successful MISSION_ACK, starts the mission.
    pub fn upload_and_start_mission(&self) {
        let client = self.mission_client();
        let cmd_client = self.command_client();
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
                                                    "Görev eşleşmiyor",
                                                    "Araçtan okunan görev taslak ile uyuşmuyor",
                                                ))
                                            }
                                        }
                                        Err(e) => {
                                            let mut lock = shared
                                                .write()
                                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                                            lock.mission_on_vehicle = None;
                                            Err(crate::commands::UiError::new(
                                                "Yükleme sonrası görev okunamadı",
                                                crate::mission::map_mission_error(&e),
                                            ))
                                        }
                                    }
                                }
                                Err(crate::mission::UploadError::Danger(d)) => Err(
                                    crate::commands::UiError::new("Doğrulama hatası", d.join("; ")),
                                ),
                                Err(crate::mission::UploadError::NeedConfirmation(w)) => {
                                    Err(crate::commands::UiError::new("Onay gerekli", w.join("; ")))
                                }
                                Err(crate::mission::UploadError::Failed(f)) => {
                                    Err(crate::commands::UiError::new("Yükleme başarısız", f))
                                }
                            }
                        } else {
                            Err(crate::commands::UiError::new(
                                "Bağlı araç yok",
                                "no vehicle",
                            ))
                        };
                        drop(_guard);
                        r
                    }
                    Err(_) => Err(crate::commands::UiError::new(
                        "Görev aktarımı meşgul, tekrar deneyin",
                        "Görev aktarımı meşgul, tekrar deneyin",
                    )),
                };
                let _ = outcome_tx.send(crate::commands::CommandOutcome {
                    name: "Görev Başlat".to_string(),
                    result: res,
                });
                repaint();
            });
        }
    }

    /// Clears the vehicle mission.
    pub fn clear_mission(&self) {
        let client = self.mission_client();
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
                                    "Görev silinemedi",
                                    crate::mission::map_mission_error(&e),
                                )),
                            }
                        } else {
                            Err(crate::commands::UiError::new(
                                "Bağlı araç yok",
                                "no vehicle",
                            ))
                        };
                        drop(_guard);
                        r
                    }
                    Err(_) => Err(crate::commands::UiError::new(
                        "Görev aktarımı meşgul, tekrar deneyin",
                        "Görev aktarımı meşgul, tekrar deneyin",
                    )),
                };
                let _ = outcome_tx.send(crate::commands::CommandOutcome {
                    name: "Görev Temizle".to_string(),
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
        let client = self.mission_client();
        let Some(mc) = client else {
            return Err("Bağlı araç yok".to_string());
        };
        crate::mission::start_mission_guard(&mc, draft_items).await
    }

    /// Triggers pulling all parameters from the vehicle.
    pub fn pull_params(&self) {
        let client = self.param_client();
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
    pub fn execute_command(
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
                result: Err(UiError::new("Bağlı araç yok", "runtime not available")),
            });
            repaint();
        }
    }

    /// Dispatches an Arm command.
    pub fn send_arm(&self, force: bool) {
        let client = self.command_client();
        self.execute_command("Arm", async move {
            crate::commands::arm(client.as_ref(), force).await
        });
    }

    /// Dispatches a Disarm command.
    pub fn send_disarm(&self, force: bool) {
        let client = self.command_client();
        self.execute_command("Disarm", async move {
            crate::commands::disarm(client.as_ref(), force).await
        });
    }

    /// Dispatches a mode change command.
    pub fn send_set_mode(&self, mode: u32) {
        let client = self.command_client();
        let mode_name = lunar_core::vehicle::copter_mode_name(mode).unwrap_or("Mod");
        self.execute_command(format!("Mod ({mode_name})"), async move {
            crate::commands::set_mode(client.as_ref(), mode).await
        });
    }

    /// Dispatches a Takeoff command.
    pub fn send_takeoff(&self, alt_m: f32) {
        let client = self.command_client();
        self.execute_command("Kalkış", async move {
            crate::commands::takeoff(client.as_ref(), alt_m).await
        });
    }

    /// Dispatches a Land command.
    pub fn send_land(&self) {
        let client = self.command_client();
        self.execute_command("İniş", async move {
            crate::commands::land(client.as_ref()).await
        });
    }

    /// Dispatches an RTL command.
    pub fn send_rtl(&self) {
        let client = self.command_client();
        self.execute_command(
            "RTL",
            async move { crate::commands::rtl(client.as_ref()).await },
        );
    }

    /// Dispatches a start mission command.
    pub fn send_start_mission(&self) {
        let client = self.command_client();
        self.execute_command("Görev başlat", async move {
            crate::commands::start_mission(client.as_ref()).await
        });
    }

    /// Dispatches a Pause command (sets BRAKE mode 17).
    pub fn send_pause(&self) {
        let client = self.command_client();
        self.execute_command("Duraklat", async move {
            crate::commands::set_mode(client.as_ref(), 17).await
        });
    }

    /// Dispatches a Goto command.
    pub fn send_goto(&self, lat: f64, lon: f64, alt: f32) {
        let client = self.command_client();
        self.execute_command("Buraya git", async move {
            crate::commands::goto(client.as_ref(), lat, lon, alt).await
        });
    }

    /// Returns active arm blockers if connected.
    pub fn arm_blockers(&self) -> Result<Vec<String>, UiError> {
        let client = self.command_client();
        crate::commands::arm_blockers(client.as_ref())
    }

    /// Asynchronously initiates a connection to the specified link target with an optional signing key.
    pub fn connect(&self, link: &str, key_name: Option<&str>) {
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
        let _ = self.cmd_tx.send(SessionCmd::Connect {
            link: link.to_string(),
            options: Some(options),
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

    /// Returns a handle to the background Tokio runtime if available.
    pub fn rt_handle(&self) -> Option<tokio::runtime::Handle> {
        self.rt_handle.clone()
    }

    /// Disconnects from the current vehicle.
    pub fn disconnect(&self) {
        let _ = self.cmd_tx.send(SessionCmd::Disconnect);
    }

    /// Returns a non-blocking clone of the latest shared state.
    pub fn snapshot(&self) -> SessionSnapshot {
        self.shared
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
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
        let _ = self.cmd_tx.send(SessionCmd::Shutdown);
    }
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
    repaint: Arc<dyn Fn() + Send + Sync>,
    default_custom_opts: Option<ConnectionOptions>,
    sound_mgr: crate::sound::SoundManager,
) {
    let mut current_conn: Option<Connection> = None;
    let mut calib_rx: Option<
        tokio::sync::broadcast::Receiver<lunar_core::calibration::CalibrationEvent>,
    > = None;
    let mut last_repaint = Instant::now();
    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    let mut alert_mgr = crate::alerts::AlertManager::new();
    let mut health_monitor = crate::health::HealthMonitorState::new();

    loop {
        if let Some(conn) = current_conn.as_mut() {
            tokio::select! {
                cmd = cmd_rx.recv() => {
                    let Some(cmd) = cmd else { break };
                    match cmd {
                        SessionCmd::Connect { link, options, key_name } => {
                            current_conn = None;
                            calib_rx = None;
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *params.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *missions.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *calibrations.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *logs.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *inspector.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            {
                                let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                lock.setup.reset_transient();
                                lock.is_usb_link = false;
                            }
                            handle_connect(&link, key_name, options.or(default_custom_opts.clone()), shared, commands, params, missions, calibrations, logs, inspector, &repaint, &mut current_conn, &mut calib_rx).await;
                        }
                        SessionCmd::Disconnect => {
                            current_conn = None;
                            calib_rx = None;
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *params.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *missions.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *calibrations.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *logs.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *inspector.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Idle;
                            lock.mission_on_vehicle = None;
                            lock.mission_is_reading = false;
                            lock.mission_read_error = None;
                            lock.setup.reset_transient();
                            lock.is_usb_link = false;
                            lock.push_event(EventSeverity::Info, "Bağlantı kesildi".to_string(), EventSource::Gcs);
                            drop(lock);
                            repaint();
                        }
                        SessionCmd::Shutdown => {
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *params.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *missions.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *calibrations.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *logs.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *inspector.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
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
                    }
                }
                ev = conn.next_event() => {
                    let mut dirty = false;
                    match ev {
                        Some(ConnectionEvent::VehicleConnected(v)) => {
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Connected;
                            lock.lost_silent_for_s = None;
                            lock.mission_is_reading = true;
                            lock.mission_read_error = None;
                            let text = format!("Araç bağlandı (Sistem ID: {})", v.system_id);
                            lock.push_event(EventSeverity::Info, text, EventSource::Gcs);
                            dirty = true;
                            drop(lock);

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
                                        lock.mission_read_error = Some("Görev aktarımı meşgul, tekrar deneyin".to_string());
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
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Lost;
                            lock.lost_silent_for_s = Some(silent_for.as_secs_f32());
                            lock.mission_on_vehicle = None;
                            lock.mission_is_reading = false;
                            lock.mission_read_error = None;
                            let text = format!("Bağlantı koptu ({:.0} sn sessiz)", silent_for.as_secs_f32());
                            lock.push_event(EventSeverity::Warning, text, EventSource::Vehicle);
                            dirty = true;
                        }
                        Some(ConnectionEvent::Message(frame)) => {
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            if crate::telemetry::apply(&mut lock.telemetry, &frame) {
                                lock.telemetry_at = Some(Instant::now());
                                dirty = true;
                            }
                            if let MavMessage::MISSION_CURRENT(mc) = &frame.message {
                                lock.mission_current_seq = Some(mc.seq);
                                dirty = true;
                            }
                            if let MavMessage::AUTOPILOT_VERSION(av) = &frame.message
                                && av.board_version > 0
                            {
                                let bid = av.board_version;
                                let label = format!("{} (Board {bid})", crate::setup::board_id_name(bid));
                                let mut cur = lock.setup.detected_board.clone().unwrap_or(crate::setup::DetectedBoardInfo {
                                    board_id: bid,
                                    name: label.clone(),
                                    port: None,
                                    is_bootloader: false,
                                });
                                cur.board_id = bid;
                                if cur.name.is_empty() || cur.name == "ArduPilot Kartı" || cur.name == "Otopilot" {
                                    cur.name = label;
                                }
                                lock.setup.detected_board = Some(cur);
                                dirty = true;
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
                                    dirty = true;
                                }
                                lunar_core::params::ParamEvent::PullComplete { total } => {
                                    let pc = params.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
                                    if let Some(pc) = pc {
                                        let all = pc.get_all().await;
                                        let issues = pc.failsafe_issues().await;
                                        let mut ui_params: Vec<crate::params::UiParam> = all
                                            .values()
                                            .map(crate::params::UiParam::from_param_value)
                                            .collect();
                                        ui_params.sort_by(|a, b| a.name.cmp(&b.name));

                                        let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                                        lock.param_pull_status = lunar_core::params::ParamPullStatus::Complete { total };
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
                            if let Some(log_item) = alert_mgr.handle_security_event(&sec_ev) {
                                if lock.events.len() >= 200 {
                                    lock.events.pop_front();
                                }
                                lock.events.push_back(log_item);
                            } else {
                                lock.alerts = alert_mgr.alerts().iter().cloned().collect();
                                lock.danger_alerts_count = alert_mgr.danger_count();
                                lock.newest_danger_alert = alert_mgr.newest_danger_alert().cloned();
                            }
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
                            current_conn = None;
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *params.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *missions.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *calibrations.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *logs.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            *inspector.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Idle;
                            lock.mission_on_vehicle = None;
                            lock.mission_is_reading = false;
                            lock.mission_read_error = None;
                            lock.push_event(EventSeverity::Warning, "Bağlantı kapandı".to_string(), EventSource::Gcs);
                            dirty = true;
                        }
                    }
                    if dirty && last_repaint.elapsed() >= Duration::from_millis(33) {
                        last_repaint = Instant::now();
                        repaint();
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
                        drop(lock);
                        repaint();
                    }
                }
                _ = ticker.tick() => {
                    let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.link_stats = Some(conn.stats().into());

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
                        lock.alerts = alert_mgr.alerts().iter().cloned().collect();
                        lock.danger_alerts_count = alert_mgr.danger_count();
                        lock.newest_danger_alert = alert_mgr.newest_danger_alert().cloned();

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
                    handle_connect(
                        &link,
                        key_name,
                        options.or(default_custom_opts.clone()),
                        shared,
                        commands,
                        params,
                        missions,
                        calibrations,
                        logs,
                        inspector,
                        &repaint,
                        &mut current_conn,
                        &mut calib_rx,
                    )
                    .await;
                }
                SessionCmd::Disconnect => {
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
                    calib_rx = None;
                    let mut lock = shared
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.status = SessionStatus::Idle;
                    lock.mission_on_vehicle = None;
                    lock.mission_is_reading = false;
                    lock.mission_read_error = None;
                    lock.setup.reset_transient();
                    lock.is_usb_link = false;
                    drop(lock);
                    repaint();
                }
                SessionCmd::Shutdown => {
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
            }
        }
    }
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
    repaint: &Arc<dyn Fn() + Send + Sync>,
    conn_out: &mut Option<Connection>,
    calib_rx_out: &mut Option<
        tokio::sync::broadcast::Receiver<lunar_core::calibration::CalibrationEvent>,
    >,
) {
    {
        let mut lock = shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.status = SessionStatus::Connecting;
        lock.last_error = None;
        lock.push_event(
            EventSeverity::Info,
            format!("Bağlanılıyor: {link_str}"),
            EventSource::Gcs,
        );
    }
    repaint();

    let config: LinkConfig = match link_str.parse() {
        Ok(c) => c,
        Err(e) => {
            let err_msg = map_link_error(&e);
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

    let opts = options.unwrap_or_else(|| ConnectionOptions {
        request_streams: true,
        auto_param_pull: true,
        ..Default::default()
    });

    let signer = match key_name.as_deref().filter(|s| !s.is_empty()) {
        Some(name) => {
            let store = lunar_core::security::KeyStore::default_location();
            match store.load(name) {
                Ok(k) => Some(lunar_core::security::Signer::new(&k, 0)),
                Err(e) => {
                    let err_msg = format!("'{name}' imza anahtarı yüklenemedi: {e}");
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

    let link_opts = lunar_core::link::LinkOptions { signer };

    match Connection::open_with(config.clone(), link_opts, opts).await {
        Ok(c) => {
            let is_signing = c.is_signing();
            let cmd_client = c.commands();
            let param_client = c.params();
            let mission_client = c.missions();
            let calib_client = c.calibrations();
            let log_client = c.logs();
            let insp_client = c.inspector();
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

            let is_usb = match &config {
                LinkConfig::Serial { port, .. } => {
                    port.to_lowercase().contains("com")
                        || port.to_lowercase().contains("ttyacm")
                        || port.to_lowercase().contains("ttyusb")
                }
                _ => false,
            };

            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.status = SessionStatus::Waiting;
            lock.is_signing = is_signing;
            lock.is_usb_link = is_usb;
            lock.last_error = None;
            lock.push_event(
                EventSeverity::Info,
                "Bağlantı açıldı, araç bekleniyor…".to_string(),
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
            *calib_rx_out = None;
            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.status = SessionStatus::Idle;
            lock.last_error = Some(err_msg.clone());
            lock.push_event(EventSeverity::Error, err_msg, EventSource::Gcs);
            drop(lock);
            repaint();
        }
    }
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
}
