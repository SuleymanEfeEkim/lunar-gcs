//! Setup and calibration subsystem logic for Lunar GCS (N6).
//!
//! Wrappers over `lunar_core::calibration::CalibrationClient`, `CommandClient`,
//! `ParamClient`, and `lunar_firmware`, exposing state polled by the UI.

use std::collections::HashMap;
use std::time::Duration;

use lunar_core::calibration::{
    CalibrationClient, CalibrationError, CalibrationEvent, RcMinMaxTrim, is_arducopter_identity,
};
use lunar_core::command::{
    CommandClient, CommandError, RELAY_MAX_OUTPUTS, SERVO_MAX_OUTPUTS, SERVO_PWM_MAX, SERVO_PWM_MIN,
};
use lunar_core::connection::VehicleIdentity;
use lunar_core::link::usb_ids;
use lunar_core::params::{ParamClient, ParamError, ParamPullStatus};
use lunar_firmware::FirmwareProgress;
use serde::{Deserialize, Serialize};

use crate::commands::UiError;
use crate::params::UiParam;
use crate::servo_functions::is_motor_function;

/// The 12 wizard steps of vehicle setup (SPEC §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SetupStep {
    Firmware,
    Frame,
    Accel,
    Level,
    Compass,
    Rc,
    FlightModes,
    Battery,
    ServoOutputs,
    Failsafe,
    MotorTest,
    Esc,
}

impl SetupStep {
    pub const ALL: [SetupStep; 12] = [
        SetupStep::Firmware,
        SetupStep::Frame,
        SetupStep::Accel,
        SetupStep::Level,
        SetupStep::Compass,
        SetupStep::Rc,
        SetupStep::FlightModes,
        SetupStep::Battery,
        SetupStep::ServoOutputs,
        SetupStep::Failsafe,
        SetupStep::MotorTest,
        SetupStep::Esc,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Firmware => 0,
            Self::Frame => 1,
            Self::Accel => 2,
            Self::Level => 3,
            Self::Compass => 4,
            Self::Rc => 5,
            Self::FlightModes => 6,
            Self::Battery => 7,
            Self::ServoOutputs => 8,
            Self::Failsafe => 9,
            Self::MotorTest => 10,
            Self::Esc => 11,
        }
    }

    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }

    pub fn title_tr(self) -> &'static str {
        match self {
            Self::Firmware => "Firmware",
            Self::Frame => lunar_core::lang::pick("Çerçeve", "Frame"),
            Self::Accel => lunar_core::lang::pick("İvmeölçer", "Accelerometer"),
            Self::Level => lunar_core::lang::pick("Seviye & sensörler", "Level & sensors"),
            Self::Compass => lunar_core::lang::pick("Pusula", "Compass"),
            Self::Rc => lunar_core::lang::pick("Kumanda", "Radio"),
            Self::FlightModes => lunar_core::lang::pick("Uçuş modları", "Flight modes"),
            Self::Battery => lunar_core::lang::pick("Güç & batarya", "Power & battery"),
            Self::ServoOutputs => lunar_core::lang::pick("Servo çıkışları", "Servo outputs"),
            Self::Failsafe => "Failsafe",
            Self::MotorTest => lunar_core::lang::pick("Motor testi", "Motor test"),
            Self::Esc => "ESC",
        }
    }

    pub fn desc_tr(self) -> &'static str {
        match self {
            Self::Firmware => lunar_core::lang::pick(
                "Otopilot kartına ArduPilot yazılımını yükleyin",
                "Flash ArduPilot firmware to the autopilot board",
            ),
            Self::Frame => lunar_core::lang::pick(
                "Gövde sınıfı ve motor yerleşimini belirleyin",
                "Select frame class and motor layout",
            ),
            Self::Accel => lunar_core::lang::pick(
                "6 eksenli ivmeölçer oryantasyon kalibrasyonu",
                "6-axis accelerometer orientation calibration",
            ),
            Self::Level => lunar_core::lang::pick(
                "Yatay ufuk, jiroskop ve barometre sıfırlaması",
                "Level horizon, gyroscope, and barometer zeroing",
            ),
            Self::Compass => lunar_core::lang::pick(
                "Dahili ve harici pusula manyetik kalibrasyonu",
                "Internal and external compass magnetic calibration",
            ),
            Self::Rc => lunar_core::lang::pick(
                "Kumanda kanalları, sınır değerler ve yön ayarları",
                "Radio channels, endpoints, and reverse settings",
            ),
            Self::FlightModes => lunar_core::lang::pick(
                "Kanal 5/mod anahtarı uçuş modu atamaları",
                "Channel 5 / mode switch flight mode assignments",
            ),
            Self::Battery => lunar_core::lang::pick(
                "Batarya monitörü, kapasite ve voltaj çarpanı",
                "Battery monitor, capacity, and voltage multiplier",
            ),
            Self::ServoOutputs => lunar_core::lang::pick(
                "Servo çıkış işlevleri, PWM sınırları ve röle kontrolleri",
                "Servo output functions, PWM limits, and relay controls",
            ),
            Self::Failsafe => lunar_core::lang::pick(
                "Sinyal ve güç kaybı güvenlik eylemleri",
                "Signal and power loss safety actions",
            ),
            Self::MotorTest => lunar_core::lang::pick(
                "Motor yönlerini ve dönüş sırasını güvenle test edin",
                "Safely test motor directions and spin order",
            ),
            Self::Esc => lunar_core::lang::pick(
                "Elektronik hız kontrolcüsü (ESC) gaz aralığı kalibrasyonu",
                "Electronic speed controller (ESC) throttle range calibration",
            ),
        }
    }
}

/// Status for calibration operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CalibStatus {
    #[default]
    Idle,
    Running,
    Success,
    Failed,
}

/// Status for motor testing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum MotorTestUiStatus {
    #[default]
    Idle,
    Testing {
        motor: u8,
    },
    Completed {
        motor: u8,
    },
    Failed {
        motor: u8,
        reason: String,
    },
}

/// Stages of firmware flashing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FlashStage {
    #[default]
    Detecting,
    Erasing,
    Programming,
    Verifying,
    Rebooting,
    Done,
    Failed,
}

impl FlashStage {
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Detecting => lunar_core::lang::pick("Kart algılanıyor...", "Detecting board..."),
            Self::Erasing => lunar_core::lang::pick("Flaş siliniyor...", "Erasing flash..."),
            Self::Programming => lunar_core::lang::pick("Yazılıyor...", "Programming..."),
            Self::Verifying => lunar_core::lang::pick("Doğrulanıyor...", "Verifying..."),
            Self::Rebooting => lunar_core::lang::pick("Yeniden başlatılıyor...", "Rebooting..."),
            Self::Done => lunar_core::lang::pick("Tamamlandı", "Done"),
            Self::Failed => lunar_core::lang::pick("Başarısız", "Failed"),
        }
    }
}

/// Progress data for firmware flashing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FlashProgressUi {
    pub stage: FlashStage,
    pub fraction: f32,
    pub message: Option<String>,
}

/// Status for onboard compass calibration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CompassCalUiStatus {
    #[default]
    Idle,
    Running,
    WaitingAccept,
    Success,
    Failed,
}

/// Progress data for one compass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CompassProgressUi {
    pub pct: u8,
    pub status: u8,
}

/// Final report data for one compass.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CompassReportUi {
    pub fitness: f32,
    pub status: u8,
    pub autosaved: bool,
}

/// Live CompassMot status received from vehicle `COMPASSMOT_STATUS`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CompassMotStatusUi {
    pub throttle_pct: f32,
    pub current_a: f32,
    pub interference_pct: u16,
    pub comp_x: f32,
    pub comp_y: f32,
    pub comp_z: f32,
}

/// Result of checking CompassMot preconditions against vehicle state and parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompassMotPrecheck {
    pub blocker: Option<UiError>,
    pub current_sensor_warning: Option<String>,
}

/// Detected board descriptor for firmware flashing.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DetectedBoardInfo {
    pub board_id: u32,
    pub name: String,
    pub port: Option<String>,
    pub is_bootloader: bool,
}

/// Human-readable board name by ArduPilot board ID (`APJ_BOARD_ID`).
/// Source: ArduPilot `Tools/AP_Bootloader/board_types.txt`.
pub fn board_id_name(id: u32) -> &'static str {
    match id {
        9 => "Pixhawk1 / Cube Black (FMUv2/v3)",
        11 => "Pixracer (FMUv4)",
        50 => "Pixhawk4 (FMUv5)",
        52 => "Pixhawk6 (FMUv6)",
        53 => "Pixhawk6X",
        56 => "Pixhawk6C",
        120 => "CubeYellow",
        123 => "KakuteF7",
        125 => "MatekF405",
        139 => "Holybro Durandal",
        140 => "CubeOrange",
        1003 => "CubeBlack+",
        1013 => "MatekH743",
        1048 => "KakuteH7",
        1063 => "CubeOrangePlus",
        _ => lunar_core::lang::pick("ArduPilot Kartı", "ArduPilot Board"),
    }
}

/// Picks the ArduCopter `.apj` URL for `board_id` and release channel
/// (`official` / `beta` / `dev`) from the ArduPilot manifest (cached 24 h).
async fn resolve_manifest_url(channel: &str, board_id: u32) -> Result<String, String> {
    let gz = lunar_firmware::manifest::fetch_manifest_gz(
        &lunar_firmware::manifest::default_manifest_cache_path(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let items = lunar_firmware::manifest::parse_and_filter_manifest(&gz, Some(board_id))
        .map_err(|e| e.to_string())?;
    let wanted = match channel.to_ascii_lowercase().as_str() {
        "beta" => lunar_firmware::manifest::FirmwareReleaseType::Beta,
        "dev" => lunar_firmware::manifest::FirmwareReleaseType::Dev,
        _ => lunar_firmware::manifest::FirmwareReleaseType::Official,
    };
    pick_manifest_firmware(&items, wanted, board_id_name(board_id))
        .map(|f| f.url.clone())
        .ok_or_else(|| {
            if lunar_core::lang::is_english() {
                format!("No {channel} ArduCopter firmware for board {board_id} in the ArduPilot manifest")
            } else {
                format!("ArduPilot listesinde {board_id} numaralı kart için {channel} ArduCopter firmware'i yok")
            }
        })
}

/// Newest build of the wanted channel. Several platforms share one board ID (e.g.
/// `CubeOrangePlus` and `CubeOrangePlus-bdshot`): prefer the plain platform name.
fn pick_manifest_firmware<'a>(
    items: &'a [lunar_firmware::manifest::ManifestFirmware],
    wanted: lunar_firmware::manifest::FirmwareReleaseType,
    board_name: &str,
) -> Option<&'a lunar_firmware::manifest::ManifestFirmware> {
    let of_channel = || items.iter().filter(move |f| f.release_type == wanted);
    of_channel()
        .find(|f| f.platform.as_deref() == Some(board_name))
        .or_else(|| of_channel().find(|f| f.platform.as_deref().is_none_or(|p| !p.contains('-'))))
        .or_else(|| of_channel().next())
}

/// ArduPilot puts `APJ_BOARD_ID << 16` (+ subtype in the low bits) into
/// `AUTOPILOT_VERSION.board_version` (GCS_Common.cpp). Returns the board ID.
pub fn board_id_from_autopilot_version(board_version: u32) -> u32 {
    if board_version > 0xFFFF {
        board_version >> 16
    } else {
        board_version
    }
}

#[cfg(test)]
mod board_id_tests {
    use super::*;

    #[test]
    fn cube_orange_plus_from_autopilot_version() {
        // Real Cube Orange+ (ArduCopter 4.4.4) reports 1063 << 16.
        assert_eq!(board_id_from_autopilot_version(1063 << 16), 1063);
        assert_eq!(board_id_name(1063), "CubeOrangePlus");
        assert_eq!(board_id_name(140), "CubeOrange");
        assert_eq!(board_id_from_autopilot_version(140), 140);
    }

    #[test]
    fn manifest_pick_prefers_plain_platform_newest_first() {
        use lunar_firmware::manifest::{FirmwareReleaseType as R, ManifestFirmware};
        let item = |platform: &str, rt: R, ver: &str| ManifestFirmware {
            version: ver.to_string(),
            release_type: rt,
            url: format!("https://x/{platform}/{ver}.apj"),
            git_sha: None,
            board_id: 1063,
            platform: Some(platform.to_string()),
        };
        // Order as parse_and_filter_json returns it: official first, newest first.
        let items = vec![
            item("CubeOrangePlus-bdshot", R::Official, "4.7.3"),
            item("CubeOrangePlus", R::Official, "4.7.3"),
            item("CubeOrangePlus", R::Official, "4.6.2"),
            item("CubeOrangePlus", R::Beta, "4.8.0"),
        ];
        let got = pick_manifest_firmware(&items, R::Official, "CubeOrangePlus").unwrap();
        assert_eq!(got.url, "https://x/CubeOrangePlus/4.7.3.apj");
        let beta = pick_manifest_firmware(&items, R::Beta, "CubeOrangePlus").unwrap();
        assert_eq!(beta.version, "4.8.0");
        assert!(pick_manifest_firmware(&items, R::Dev, "CubeOrangePlus").is_none());
    }
}

/// Non-blocking state snapshot polled by the Setup page.
#[derive(Debug, Clone)]
pub struct SetupSnapshot {
    /// Ticks only for steps that really completed in this session.
    pub completed_steps: [bool; 12],

    // Accel 6-pos
    pub accel_pos: Option<u32>,
    pub accel_pos_name: String,
    pub accel_pos_name_tr: String,
    pub accel_status: CalibStatus,
    pub accel_message: Option<String>,

    // Simple calibrations
    pub level_status: CalibStatus,
    pub level_message: Option<String>,
    pub gyro_status: CalibStatus,
    pub gyro_message: Option<String>,
    pub baro_status: CalibStatus,
    pub baro_message: Option<String>,

    // Compass
    pub compass_status: CompassCalUiStatus,
    pub compass_progress: HashMap<u8, CompassProgressUi>,
    pub compass_reports: HashMap<u8, CompassReportUi>,
    pub compass_reboot_required: bool,

    // CompassMot
    pub compassmot_last: Option<CompassMotStatusUi>,
    pub compassmot_received_at: Option<std::time::Instant>,

    // RC
    pub rc_channels: Vec<u16>,
    pub rc_rssi: u8,
    pub rc_is_calibrating: bool,
    pub rc_min: Vec<u16>,
    pub rc_max: Vec<u16>,
    pub rc_trim: Vec<u16>,
    pub rc_stream_active: bool,

    // Motor test
    pub motor_test: MotorTestUiStatus,
    pub motor_test_status: CalibStatus,
    pub motor_test_message: Option<String>,

    // Firmware
    pub detected_board: Option<DetectedBoardInfo>,
    pub firmware_list: Vec<lunar_firmware::ManifestFirmware>,
    pub available_firmwares: Vec<lunar_firmware::ManifestFirmware>,
    pub firmware_progress: Option<FirmwareProgress>,
    pub flash_progress: Option<FlashProgressUi>,
    pub firmware_error: Option<String>,
    pub is_flashing: bool,
}

impl Default for SetupSnapshot {
    fn default() -> Self {
        Self {
            completed_steps: [false; 12],
            accel_pos: None,
            accel_pos_name: String::new(),
            accel_pos_name_tr: String::new(),
            accel_status: CalibStatus::Idle,
            accel_message: None,

            level_status: CalibStatus::Idle,
            level_message: None,
            gyro_status: CalibStatus::Idle,
            gyro_message: None,
            baro_status: CalibStatus::Idle,
            baro_message: None,

            compass_status: CompassCalUiStatus::Idle,
            compass_progress: HashMap::new(),
            compass_reports: HashMap::new(),
            compass_reboot_required: false,

            compassmot_last: None,
            compassmot_received_at: None,

            rc_channels: vec![1500; 16],
            rc_rssi: 0,
            rc_is_calibrating: false,
            rc_min: vec![1500; 16],
            rc_max: vec![1500; 16],
            rc_trim: vec![1500; 16],
            rc_stream_active: false,

            motor_test: MotorTestUiStatus::Idle,
            motor_test_status: CalibStatus::Idle,
            motor_test_message: None,

            detected_board: None,
            firmware_list: Vec::new(),
            available_firmwares: Vec::new(),
            firmware_progress: None,
            flash_progress: None,
            firmware_error: None,
            is_flashing: false,
        }
    }
}

impl SetupSnapshot {
    /// Updates state from live vehicle calibration events.
    pub fn handle_calibration_event(&mut self, ev: &CalibrationEvent) {
        match ev {
            CalibrationEvent::AccelPosRequested {
                pos,
                pos_name,
                pos_name_tr,
            } => {
                self.accel_status = CalibStatus::Running;
                self.accel_pos = Some(*pos);
                self.accel_pos_name = pos_name.clone();
                self.accel_pos_name_tr = pos_name_tr.clone();
            }
            CalibrationEvent::AccelComplete { success, message } => {
                self.accel_status = if *success {
                    CalibStatus::Success
                } else {
                    CalibStatus::Failed
                };
                self.accel_message = Some(message.clone());
                self.accel_pos = None;
                if *success {
                    self.completed_steps[SetupStep::Accel.index()] = true;
                }
            }
            CalibrationEvent::CompassProgress {
                compass_id,
                pct,
                status,
            } => {
                if self.compass_status == CompassCalUiStatus::Idle {
                    self.compass_status = CompassCalUiStatus::Running;
                }
                self.compass_progress.insert(
                    *compass_id,
                    CompassProgressUi {
                        pct: *pct,
                        status: *status,
                    },
                );
            }
            CalibrationEvent::CompassReport {
                compass_id,
                fitness,
                status,
                autosaved,
            } => {
                self.compass_reports.insert(
                    *compass_id,
                    CompassReportUi {
                        fitness: *fitness,
                        status: *status,
                        autosaved: *autosaved,
                    },
                );
                if *autosaved {
                    self.compass_status = CompassCalUiStatus::Success;
                    self.compass_reboot_required = true;
                    self.completed_steps[SetupStep::Compass.index()] = true;
                } else if self.compass_status == CompassCalUiStatus::Running {
                    self.compass_status = CompassCalUiStatus::WaitingAccept;
                }
            }
            CalibrationEvent::CompassComplete {
                success,
                reboot_required,
            } => {
                self.compass_status = if *success {
                    CompassCalUiStatus::Success
                } else {
                    CompassCalUiStatus::Failed
                };
                self.compass_reboot_required = *reboot_required;
                if *success {
                    self.completed_steps[SetupStep::Compass.index()] = true;
                }
            }
            CalibrationEvent::CompassMotStatus {
                throttle_pct,
                current_a,
                interference_pct,
                comp_x,
                comp_y,
                comp_z,
            } => {
                self.compassmot_last = Some(CompassMotStatusUi {
                    throttle_pct: *throttle_pct,
                    current_a: *current_a,
                    interference_pct: *interference_pct,
                    comp_x: *comp_x,
                    comp_y: *comp_y,
                    comp_z: *comp_z,
                });
                self.compassmot_received_at = Some(std::time::Instant::now());
            }
            CalibrationEvent::RcChannelsRaw { channels, rssi } => {
                self.rc_stream_active = true;
                if channels.len() > self.rc_channels.len() {
                    self.rc_channels.resize(channels.len(), 1500);
                }
                self.rc_channels.copy_from_slice(channels);
                self.rc_rssi = *rssi;

                if self.rc_is_calibrating {
                    if self.rc_min.len() < channels.len() {
                        self.rc_min.resize(channels.len(), 1500);
                    }
                    if self.rc_max.len() < channels.len() {
                        self.rc_max.resize(channels.len(), 1500);
                    }
                    for (i, &val) in channels.iter().enumerate() {
                        if val > 0 {
                            if val < self.rc_min[i] {
                                self.rc_min[i] = val;
                            }
                            if val > self.rc_max[i] {
                                self.rc_max[i] = val;
                            }
                        }
                    }
                }
            }
            CalibrationEvent::RcCalProgress { min, max, trim } => {
                self.rc_min = min.clone();
                self.rc_max = max.clone();
                self.rc_trim = trim.clone();
            }
            CalibrationEvent::SimpleCalComplete {
                kind,
                success,
                message,
            } => match kind.as_str() {
                "level" => {
                    self.level_status = if *success {
                        CalibStatus::Success
                    } else {
                        CalibStatus::Failed
                    };
                    self.level_message = Some(message.clone());
                    if *success {
                        self.completed_steps[SetupStep::Level.index()] = true;
                    }
                }
                "gyro" => {
                    self.gyro_status = if *success {
                        CalibStatus::Success
                    } else {
                        CalibStatus::Failed
                    };
                    self.gyro_message = Some(message.clone());
                }
                "baro" => {
                    self.baro_status = if *success {
                        CalibStatus::Success
                    } else {
                        CalibStatus::Failed
                    };
                    self.baro_message = Some(message.clone());
                }
                _ => {}
            },
            CalibrationEvent::MotorTestComplete {
                success, message, ..
            } => {
                self.motor_test_status = if *success {
                    CalibStatus::Success
                } else {
                    CalibStatus::Failed
                };
                self.motor_test_message = Some(message.clone());
                if *success {
                    self.completed_steps[SetupStep::MotorTest.index()] = true;
                }
            }
        }
    }

    /// Returns whether a wizard step was completed in this session.
    pub fn is_step_completed(&self, step: SetupStep) -> bool {
        self.completed_steps[step.index()]
    }

    /// Marks a wizard step as completed.
    pub fn mark_completed(&mut self, step: SetupStep) {
        self.completed_steps[step.index()] = true;
    }

    /// Resets transient state upon link disconnect while keeping completed steps.
    pub fn reset_transient(&mut self) {
        self.accel_pos = None;
        self.accel_status = CalibStatus::Idle;
        self.accel_message = None;

        self.level_status = CalibStatus::Idle;
        self.level_message = None;
        self.gyro_status = CalibStatus::Idle;
        self.gyro_message = None;
        self.baro_status = CalibStatus::Idle;
        self.baro_message = None;

        self.compass_status = CompassCalUiStatus::Idle;
        self.compass_progress.clear();
        self.compass_reports.clear();
        self.compass_reboot_required = false;

        self.compassmot_last = None;
        self.compassmot_received_at = None;

        self.rc_is_calibrating = false;
        self.rc_stream_active = false;

        self.motor_test = MotorTestUiStatus::Idle;
        self.motor_test_status = CalibStatus::Idle;
        self.motor_test_message = None;
    }

    /// Updates firmware flashing progress and UI stages.
    pub fn update_flash_progress(&mut self, prog: &FirmwareProgress) {
        self.firmware_progress = Some(prog.clone());
        let ui_prog = match prog {
            FirmwareProgress::Detecting => FlashProgressUi {
                stage: FlashStage::Detecting,
                fraction: 0.05,
                message: None,
            },
            FirmwareProgress::Erasing => FlashProgressUi {
                stage: FlashStage::Erasing,
                fraction: 0.15,
                message: None,
            },
            FirmwareProgress::Programming { pct } => FlashProgressUi {
                stage: FlashStage::Programming,
                fraction: (*pct as f32) / 100.0,
                message: Some(if lunar_core::lang::is_english() {
                    format!("{pct}%")
                } else {
                    format!("%{pct}")
                }),
            },
            FirmwareProgress::Verifying => FlashProgressUi {
                stage: FlashStage::Verifying,
                fraction: 0.95,
                message: None,
            },
            FirmwareProgress::Rebooting => FlashProgressUi {
                stage: FlashStage::Rebooting,
                fraction: 0.99,
                message: None,
            },
            FirmwareProgress::Done => FlashProgressUi {
                stage: FlashStage::Done,
                fraction: 1.0,
                message: None,
            },
            FirmwareProgress::Failed { reason } => FlashProgressUi {
                stage: FlashStage::Failed,
                fraction: 1.0,
                message: Some(reason.clone()),
            },
        };
        self.flash_progress = Some(ui_prog);
        match prog {
            FirmwareProgress::Done => {
                self.completed_steps[SetupStep::Firmware.index()] = true;
                self.is_flashing = false;
                self.firmware_error = None;
            }
            FirmwareProgress::Failed { reason } => {
                self.is_flashing = false;
                self.firmware_error = Some(reason.clone());
            }
            _ => {
                self.is_flashing = true;
            }
        }
    }
}

/// Translates a calibration error into user-facing UI error text.
pub fn map_calib_error(err: &CalibrationError) -> UiError {
    match err {
        CalibrationError::NoVehicle => UiError::new(
            lunar_core::lang::pick("Araç bağlı değil", "Vehicle not connected"),
            lunar_core::lang::pick(
                "Komut gönderilemedi: bağlı araç yok",
                "Could not send command: no vehicle connected",
            ),
        ),
        CalibrationError::AlreadyInProgress => UiError::new(
            lunar_core::lang::pick("İşlem devam ediyor", "Operation in progress"),
            lunar_core::lang::pick(
                "Başka bir kalibrasyon işlemi zaten devam ediyor",
                "Another calibration is already in progress",
            ),
        ),
        CalibrationError::Rejected(s) => UiError::new(
            lunar_core::lang::pick("Araç reddetti", "Vehicle rejected"),
            if lunar_core::lang::is_english() {
                format!("Vehicle rejected operation: {s}")
            } else {
                format!("Araç işlemi reddetti: {s}")
            },
        ),
        CalibrationError::Timeout => UiError::new(
            lunar_core::lang::pick("Zaman aşımı", "Timeout"),
            lunar_core::lang::pick(
                "Kalibrasyon zaman aşımına uğradı (araç yanıt vermedi)",
                "Calibration timed out (vehicle did not respond)",
            ),
        ),
        CalibrationError::InvalidState(s) => UiError::new(
            lunar_core::lang::pick("Geçersiz durum", "Invalid state"),
            if lunar_core::lang::is_english() {
                format!("Invalid calibration state: {s}")
            } else {
                format!("Geçersiz kalibrasyon durumu: {s}")
            },
        ),
        CalibrationError::PreconditionFailed(s) => UiError::new(
            lunar_core::lang::pick("Güvenlik engeli", "Safety check failed"),
            if lunar_core::lang::is_english() {
                format!("Safety check failed: {s}")
            } else {
                format!("Güvenlik engeli: {s}")
            },
        ),
        CalibrationError::InvalidInput(s) => UiError::new(
            lunar_core::lang::pick("Geçersiz parametre", "Invalid parameter"),
            if lunar_core::lang::is_english() {
                format!("Invalid parameter: {s}")
            } else {
                format!("Geçersiz parametre: {s}")
            },
        ),
        CalibrationError::Link(e) => UiError::new(
            lunar_core::lang::pick("Bağlantı hatası", "Connection error"),
            if lunar_core::lang::is_english() {
                format!("Connection error: {e}")
            } else {
                format!("Bağlantı hatası: {e}")
            },
        ),
        CalibrationError::Command(e) => match e {
            lunar_core::command::CommandError::Rejected { result, reasons } => {
                let reason_str = if reasons.is_empty() {
                    format!("{result:?}")
                } else {
                    reasons.join(", ")
                };
                UiError::new(
                    lunar_core::lang::pick("Komut reddedildi", "Command rejected"),
                    if lunar_core::lang::is_english() {
                        format!("Vehicle rejected command: {reason_str}")
                    } else {
                        format!("Araç komutu reddetti: {reason_str}")
                    },
                )
            }
            lunar_core::command::CommandError::Timeout => UiError::new(
                lunar_core::lang::pick("Zaman aşımı", "Timeout"),
                lunar_core::lang::pick(
                    "Araç komuta zamanında yanıt vermedi",
                    "Vehicle did not respond to command in time",
                ),
            ),
            lunar_core::command::CommandError::NoVehicle => UiError::new(
                lunar_core::lang::pick("Araç bağlı değil", "Vehicle not connected"),
                lunar_core::lang::pick(
                    "Komut gönderilemedi: bağlı araç yok",
                    "Could not send command: no vehicle connected",
                ),
            ),
            lunar_core::command::CommandError::Blocked(blockers) => UiError::new(
                lunar_core::lang::pick("Güvenlik engeli", "Safety check failed"),
                if lunar_core::lang::is_english() {
                    format!("Command blocked by safety checks: {blockers:?}")
                } else {
                    format!("Komut güvenlik kuralları tarafından engellendi: {blockers:?}")
                },
            ),
            lunar_core::command::CommandError::Link(le) => UiError::new(
                lunar_core::lang::pick("Bağlantı hatası", "Connection error"),
                if lunar_core::lang::is_english() {
                    format!("Connection error: {le}")
                } else {
                    format!("Bağlantı hatası: {le}")
                },
            ),
            lunar_core::command::CommandError::InvalidInput(s) => UiError::new(
                lunar_core::lang::pick("Geçersiz parametre", "Invalid parameter"),
                if lunar_core::lang::is_english() {
                    format!("Invalid parameter: {s}")
                } else {
                    format!("Geçersiz parametre: {s}")
                },
            ),
            lunar_core::command::CommandError::PreconditionFailed(s) => UiError::new(
                lunar_core::lang::pick("Ön koşul sağlanamadı", "Precondition not met"),
                if lunar_core::lang::is_english() {
                    format!("Precondition not met: {s}")
                } else {
                    format!("Ön koşul sağlanamadı: {s}")
                },
            ),
        },
    }
}

/// Active flight mode slot index (1..6) computed from channel PWM input.
pub fn compute_active_slot(pwm: u16) -> Option<u8> {
    if pwm == 0 {
        None
    } else if pwm < 1231 {
        Some(1)
    } else if pwm < 1361 {
        Some(2)
    } else if pwm < 1491 {
        Some(3)
    } else if pwm < 1621 {
        Some(4)
    } else if pwm < 1750 {
        Some(5)
    } else {
        Some(6)
    }
}

/// Helper to calculate battery voltage multiplier from actual measured voltage.
pub fn calculate_volt_mult(current_mult: f32, measured_v: f32, telemetry_v: f32) -> Option<f32> {
    if current_mult > 0.0 && measured_v > 0.0 && telemetry_v > 0.0 {
        Some((current_mult * measured_v) / telemetry_v)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Wrappers for Setup Actions
// ---------------------------------------------------------------------------

pub async fn start_accel_cal(calib: &CalibrationClient) -> Result<(), UiError> {
    calib
        .start_accel_cal()
        .await
        .map_err(|e| map_calib_error(&e))
}

pub async fn send_accel_pos(calib: &CalibrationClient, pos: u32) -> Result<(), UiError> {
    calib
        .send_accel_pos(pos)
        .await
        .map_err(|e| map_calib_error(&e))
}

pub async fn cancel_accel_cal(calib: &CalibrationClient) -> Result<(), UiError> {
    calib
        .cancel_accel_cal()
        .await
        .map_err(|e| map_calib_error(&e))
}

pub async fn calibrate_gyro(calib: &CalibrationClient) -> Result<(), UiError> {
    calib
        .calibrate_gyro()
        .await
        .map_err(|e| map_calib_error(&e))
}

pub async fn calibrate_level(calib: &CalibrationClient) -> Result<(), UiError> {
    calib
        .calibrate_level()
        .await
        .map_err(|e| map_calib_error(&e))
}

pub async fn calibrate_baro(calib: &CalibrationClient) -> Result<(), UiError> {
    calib
        .calibrate_baro()
        .await
        .map_err(|e| map_calib_error(&e))
}

pub async fn start_compass_cal(calib: &CalibrationClient) -> Result<(), UiError> {
    calib
        .start_compass_cal()
        .await
        .map_err(|e| map_calib_error(&e))
}

pub async fn accept_compass_cal(calib: &CalibrationClient) -> Result<(), UiError> {
    calib
        .accept_compass_cal()
        .await
        .map_err(|e| map_calib_error(&e))
}

pub async fn cancel_compass_cal(calib: &CalibrationClient) -> Result<(), UiError> {
    calib
        .cancel_compass_cal()
        .await
        .map_err(|e| map_calib_error(&e))
}

/// Returns `true` when `BATT_MONITOR` identifies a monitor type that reports current (A).
pub fn batt_monitor_has_current_sensor(batt_monitor: i32) -> bool {
    matches!(
        batt_monitor,
        4 | 5 | 7 | 8 | 9 | 10 | 13..=17 | 19..=23 | 25 | 26
    )
}

/// Interference severity tier per ArduPilot guidance:
/// 0 = good (< 30 %), 1 = caution (30–60 %), 2 = high (> 60 %).
pub fn compassmot_interference_tier(interference_pct: u16) -> u8 {
    if interference_pct < 30 {
        0
    } else if interference_pct <= 60 {
        1
    } else {
        2
    }
}

/// Evaluates CompassMot preconditions (connected, disarmed, ArduCopter, `BATT_MONITOR != 0`)
/// and non-blocking current sensor warning.
pub fn check_compassmot_preconditions(
    identity: Option<&VehicleIdentity>,
    is_armed: bool,
    batt_monitor: Option<i32>,
) -> CompassMotPrecheck {
    let Some(id) = identity else {
        return CompassMotPrecheck {
            blocker: Some(UiError::new(
                lunar_core::lang::pick("Araç bağlı değil", "Vehicle not connected"),
                lunar_core::lang::pick(
                    "Komut gönderilemedi: bağlı araç yok",
                    "Could not send command: no vehicle connected",
                ),
            )),
            current_sensor_warning: None,
        };
    };

    if is_armed {
        return CompassMotPrecheck {
            blocker: Some(UiError::new(
                lunar_core::lang::pick("CompassMot engellendi", "CompassMot blocked"),
                lunar_core::lang::pick(
                    "Araç arm durumundayken CompassMot başlatılamaz. Önce disarm edin.",
                    "CompassMot cannot start while the vehicle is armed. Disarm first.",
                ),
            )),
            current_sensor_warning: None,
        };
    }

    if !is_arducopter_identity(id) {
        return CompassMotPrecheck {
            blocker: Some(UiError::new(
                lunar_core::lang::pick("CompassMot desteklenmiyor", "CompassMot not supported"),
                lunar_core::lang::pick(
                    "CompassMot yalnızca ArduCopter araçlarında desteklenir.",
                    "CompassMot is only supported on ArduCopter vehicles.",
                ),
            )),
            current_sensor_warning: None,
        };
    }

    let Some(monitor) = batt_monitor else {
        return CompassMotPrecheck {
            blocker: Some(UiError::new(
                lunar_core::lang::pick(
                    "Batarya parametresi okunamadı",
                    "Battery parameter unavailable",
                ),
                lunar_core::lang::pick(
                    "BATT_MONITOR parametresi araçtan henüz okunmadı. Parametrelerin yüklenmesini bekleyin.",
                    "BATT_MONITOR has not been read from the vehicle yet. Wait for parameters to finish loading.",
                ),
            )),
            current_sensor_warning: None,
        };
    };

    if monitor == 0 {
        return CompassMotPrecheck {
            blocker: Some(UiError::new(
                lunar_core::lang::pick("Batarya monitörü kapalı", "Battery monitor disabled"),
                lunar_core::lang::pick(
                    "CompassMot için batarya monitörü etkin olmalıdır (BATT_MONITOR != 0).",
                    "Battery monitor must be enabled for CompassMot (BATT_MONITOR != 0).",
                ),
            )),
            current_sensor_warning: None,
        };
    }

    let current_sensor_warning = if batt_monitor_has_current_sensor(monitor) {
        None
    } else {
        Some(if lunar_core::lang::is_english() {
            format!(
                "No current sensor configured (BATT_MONITOR={monitor}): calibration will use throttle instead of current (COMPASS_MOTCT)."
            )
        } else {
            format!(
                "Akım sensörü yapılandırılmamış (BATT_MONITOR={monitor}): kalibrasyon akım yerine gaz yüzdesini (COMPASS_MOTCT) kullanacak."
            )
        })
    };

    CompassMotPrecheck {
        blocker: None,
        current_sensor_warning,
    }
}

/// Starts CompassMot after verifying preconditions (connected, disarmed, ArduCopter, `BATT_MONITOR != 0`).
pub async fn start_compassmot(
    calib: &CalibrationClient,
    cmd: &CommandClient,
    params: &ParamClient,
) -> Result<(), UiError> {
    let identity = cmd.identity();
    let is_armed = cmd.is_armed_or_arming();
    let batt_monitor = params
        .get("BATT_MONITOR")
        .await
        .map(|p| p.value.round() as i32);

    let precheck = check_compassmot_preconditions(identity.as_ref(), is_armed, batt_monitor);
    if let Some(err) = precheck.blocker {
        return Err(err);
    }

    match calib.start_compassmot().await {
        Ok(_) => Ok(()),
        Err(CalibrationError::Command(CommandError::Rejected { result, reasons })) => {
            let detail = if reasons.is_empty() {
                if lunar_core::lang::is_english() {
                    format!("Vehicle rejected command ({result:?})")
                } else {
                    format!("Araç komutu reddetti ({result:?})")
                }
            } else if lunar_core::lang::is_english() {
                format!(
                    "Vehicle rejected command ({result:?}): {}",
                    reasons.join(" · ")
                )
            } else {
                format!("Araç komutu reddetti ({result:?}): {}", reasons.join(" · "))
            };
            Err(UiError::new(
                lunar_core::lang::pick("CompassMot reddedildi", "CompassMot rejected"),
                detail,
            ))
        }
        Err(e) => Err(map_calib_error(&e)),
    }
}

/// Ends a running CompassMot (sends the `COMMAND_ACK` ArduCopter waits for). The vehicle then
/// stops the motors, saves the result and disarms; success is judged from what it reports.
pub async fn finish_compassmot(calib: &CalibrationClient) -> Result<(), UiError> {
    calib
        .finish_compassmot()
        .await
        .map_err(|e| map_calib_error(&e))
}

const COMPASSMOT_READBACK_PARAMS: &[&str] = &[
    "COMPASS_MOTCT",
    "COMPASS_MOT_X",
    "COMPASS_MOT_Y",
    "COMPASS_MOT_Z",
    "COMPASS_MOT2_X",
    "COMPASS_MOT2_Y",
    "COMPASS_MOT2_Z",
    "COMPASS_MOT3_X",
    "COMPASS_MOT3_Y",
    "COMPASS_MOT3_Z",
];

/// Re-reads parameters from the vehicle and returns the saved `COMPASS_MOT_*` and `COMPASS_MOTCT` values.
pub async fn read_compassmot_params(params: &ParamClient) -> Result<Vec<(String, f32)>, UiError> {
    // If an earlier pull is still running, wait for it to finish before initiating a fresh pull.
    let mut status_rx = params.status_receiver();
    if matches!(*status_rx.borrow(), ParamPullStatus::Pulling { .. }) {
        let _ = tokio::time::timeout(
            Duration::from_secs(10),
            status_rx.wait_for(|s| !matches!(s, ParamPullStatus::Pulling { .. })),
        )
        .await;
    }

    match params.pull_all().await {
        Ok(()) => {}
        Err(ParamError::PullInProgress) => {
            let _ = tokio::time::timeout(
                Duration::from_secs(10),
                status_rx.wait_for(|s| !matches!(s, ParamPullStatus::Pulling { .. })),
            )
            .await;
            params.pull_all().await.map_err(|e| {
                UiError::new(
                    lunar_core::lang::pick("Parametreler okunamadı", "Could not read parameters"),
                    crate::params::map_param_error(&e),
                )
            })?;
        }
        Err(e) => {
            return Err(UiError::new(
                lunar_core::lang::pick("Parametreler okunamadı", "Could not read parameters"),
                crate::params::map_param_error(&e),
            ));
        }
    }

    let mut out = Vec::new();
    for &name in COMPASSMOT_READBACK_PARAMS {
        if let Some(p) = params.get(name).await {
            out.push((p.name, p.raw_f32));
        }
    }
    Ok(out)
}

pub async fn reboot_autopilot(cmd: &CommandClient) -> Result<(), UiError> {
    if cmd.is_armed_or_arming() {
        return Err(UiError::new(
            lunar_core::lang::pick("Yeniden başlatma engellendi", "Reboot blocked"),
            lunar_core::lang::pick(
                "Araç arm durumundayken yeniden başlatılamaz. Önce disarm edin.",
                "Cannot reboot while the vehicle is armed. Disarm first.",
            ),
        ));
    }
    cmd.reboot_autopilot()
        .await
        .map_err(crate::commands::map_cmd_error)?;
    Ok(())
}

pub async fn set_rc_stream(calib: &CalibrationClient, enable: bool) -> Result<(), UiError> {
    calib
        .set_rc_stream(enable)
        .await
        .map_err(|e| map_calib_error(&e))
}

pub async fn start_rc_cal(calib: &CalibrationClient) -> Result<(), UiError> {
    calib.start_rc_cal().await.map_err(|e| map_calib_error(&e))
}

pub async fn save_rc_trim(calib: &CalibrationClient) -> Result<RcMinMaxTrim, UiError> {
    calib.save_rc_trim().await.map_err(|e| map_calib_error(&e))
}

pub async fn stop_rc_cal(calib: &CalibrationClient) -> Result<RcMinMaxTrim, UiError> {
    calib.stop_rc_cal().await.map_err(|e| map_calib_error(&e))
}

/// Executes motor test with strict safety guards.
/// Refuses if vehicle is armed or in the 3s arm window; throttle capped at 20 %, duration at 5 s.
pub async fn run_motor_test(
    calib: &CalibrationClient,
    cmd: &CommandClient,
    motor: u8,
    throttle_pct: f32,
    duration_s: f32,
) -> Result<(), UiError> {
    if cmd.is_armed_or_arming() {
        return Err(UiError::new(
            lunar_core::lang::pick("Motor testi engellendi", "Motor test blocked"),
            lunar_core::lang::pick(
                "Araç arm durumundayken motor testi yapılamaz. Önce disarm edin.",
                "Motor test cannot run while the vehicle is armed. Disarm first.",
            ),
        ));
    }
    let throttle_capped = throttle_pct.clamp(1.0, 20.0);
    let duration_capped = duration_s.clamp(1.0, 5.0);

    calib
        .motor_test(motor, throttle_capped, duration_capped)
        .await
        .map_err(|e| map_calib_error(&e))
}

fn map_param_err(err: lunar_core::params::ParamError) -> UiError {
    UiError::new(
        lunar_core::lang::pick("Parametre yazılamadı", "Could not write parameter"),
        crate::params::map_param_error(&err),
    )
}

/// Writes `ESC_CALIBRATION=3` to vehicle parameters with confirmed echo verification.
/// Refuses if the vehicle is currently armed or in the arm window.
pub async fn write_esc_calibration(
    cmd: &CommandClient,
    params: &ParamClient,
) -> Result<(), UiError> {
    if cmd.is_armed_or_arming() {
        let msg = lunar_core::lang::pick(
            "Araç arm durumundayken ESC kalibrasyonu ayarlanamaz",
            "ESC calibration cannot be set while the vehicle is armed",
        );
        return Err(UiError::new(msg, msg));
    }
    params
        .set("ESC_CALIBRATION", 3.0, true)
        .await
        .map_err(map_param_err)?;
    Ok(())
}

/// Writes `FRAME_CLASS` and `FRAME_TYPE` parameters with echo verification.
pub async fn write_frame(
    params: &ParamClient,
    frame_class: i32,
    frame_type: i32,
) -> Result<(), UiError> {
    params
        .set("FRAME_CLASS", frame_class as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("FRAME_TYPE", frame_type as f64, true)
        .await
        .map_err(map_param_err)?;
    Ok(())
}

/// Writes RC mapping, reverse, and min/max/trim parameters with echo verification.
#[allow(clippy::too_many_arguments)]
pub async fn write_rc_params(
    params: &ParamClient,
    roll: i32,
    pitch: i32,
    throttle: i32,
    yaw: i32,
    reversed: [bool; 8],
    min: [u16; 8],
    max: [u16; 8],
    trim: [u16; 8],
    calibrated: [bool; 8],
) -> Result<(), UiError> {
    // 1. Validation before writing:
    // RCMAP values must be 1..=16 and all four distinct
    let rcmap = [
        ("RCMAP_ROLL", roll),
        ("RCMAP_PITCH", pitch),
        ("RCMAP_THROTTLE", throttle),
        ("RCMAP_YAW", yaw),
    ];
    for (name, val) in &rcmap {
        if *val < 1 || *val > 16 {
            return Err(UiError::new(
                lunar_core::lang::pick(
                    "Geçersiz kumanda parametreleri",
                    "Invalid radio parameters",
                ),
                if lunar_core::lang::is_english() {
                    format!("{name} value must be between 1 and 16: {val}")
                } else {
                    format!("{name} değeri 1 ile 16 arasında olmalıdır: {val}")
                },
            ));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for (name, val) in &rcmap {
        if !seen.insert(*val) {
            return Err(UiError::new(
                lunar_core::lang::pick(
                    "Geçersiz kumanda parametreleri",
                    "Invalid radio parameters",
                ),
                if lunar_core::lang::is_english() {
                    format!("RCMAP channel assignments must be distinct ({name}: {val})")
                } else {
                    format!("RCMAP kanal atamaları birbirinden farklı olmalıdır ({name}: {val})")
                },
            ));
        }
    }

    // MIN < TRIM < MAX, all within 800..2200 for calibrated channels 1..=8
    for ch in 1..=8 {
        if !calibrated[ch - 1] {
            continue;
        }
        let mi = min[ch - 1];
        let tr = trim[ch - 1];
        let ma = max[ch - 1];
        if !(800..=2200).contains(&mi) || !(800..=2200).contains(&tr) || !(800..=2200).contains(&ma)
        {
            return Err(UiError::new(
                lunar_core::lang::pick(
                    "Geçersiz kumanda parametreleri",
                    "Invalid radio parameters",
                ),
                if lunar_core::lang::is_english() {
                    format!(
                        "Channel {ch} limits must be within 800..2200 (min: {mi}, trim: {tr}, max: {ma})"
                    )
                } else {
                    format!(
                        "Kanal {ch} sınırları 800..2200 aralığında olmalıdır (min: {mi}, trim: {tr}, max: {ma})"
                    )
                },
            ));
        }
        if !(mi < tr && tr < ma) {
            return Err(UiError::new(
                lunar_core::lang::pick(
                    "Geçersiz kumanda parametreleri",
                    "Invalid radio parameters",
                ),
                if lunar_core::lang::is_english() {
                    format!(
                        "Channel {ch} must satisfy MIN < TRIM < MAX (min: {mi}, trim: {tr}, max: {ma})"
                    )
                } else {
                    format!(
                        "Kanal {ch} için MIN < TRIM < MAX şartı sağlanmalıdır (min: {mi}, trim: {tr}, max: {ma})"
                    )
                },
            ));
        }
    }

    // 2. Write parameters and collect all failures
    let mut failed_params = Vec::new();

    let rcmap_writes = [
        ("RCMAP_ROLL", roll as f64),
        ("RCMAP_PITCH", pitch as f64),
        ("RCMAP_THROTTLE", throttle as f64),
        ("RCMAP_YAW", yaw as f64),
    ];
    for (name, val) in rcmap_writes {
        if let Err(e) = params.set(name, val, true).await {
            tracing::warn!(param = %name, error = %e, "Failed to write RC map parameter");
            failed_params.push(name.to_string());
        }
    }

    for ch in 1..=8 {
        let rev_val = if reversed[ch - 1] { 1.0 } else { 0.0 };
        let rev_name = format!("RC{ch}_REVERSED");
        if let Err(e) = params.set(&rev_name, rev_val, true).await {
            tracing::warn!(param = %rev_name, error = %e, "Failed to write RC reversed parameter");
            failed_params.push(rev_name);
        }

        if calibrated[ch - 1] {
            let min_val = min[ch - 1];
            let min_name = format!("RC{ch}_MIN");
            if let Err(e) = params.set(&min_name, min_val as f64, true).await {
                tracing::warn!(param = %min_name, error = %e, "Failed to write RC min parameter");
                failed_params.push(min_name);
            }

            let max_val = max[ch - 1];
            let max_name = format!("RC{ch}_MAX");
            if let Err(e) = params.set(&max_name, max_val as f64, true).await {
                tracing::warn!(param = %max_name, error = %e, "Failed to write RC max parameter");
                failed_params.push(max_name);
            }

            let trim_val = trim[ch - 1];
            let trim_name = format!("RC{ch}_TRIM");
            if let Err(e) = params.set(&trim_name, trim_val as f64, true).await {
                tracing::warn!(param = %trim_name, error = %e, "Failed to write RC trim parameter");
                failed_params.push(trim_name);
            }
        }
    }

    if !failed_params.is_empty() {
        return Err(UiError::new(
            lunar_core::lang::pick(
                "Kumanda parametrelerinin bir kısmı yazılamadı",
                "Some radio parameters could not be written",
            ),
            failed_params.join(", "),
        ));
    }

    Ok(())
}

/// Writes `FLTMODE_CH` and `FLTMODE1`..`FLTMODE6` parameters with echo verification.
pub async fn write_flight_modes(
    params: &ParamClient,
    ch: i32,
    modes: [i32; 6],
) -> Result<(), UiError> {
    params
        .set("FLTMODE_CH", ch as f64, true)
        .await
        .map_err(map_param_err)?;

    for (i, mode) in modes.iter().enumerate() {
        let name = format!("FLTMODE{}", i + 1);
        params
            .set(&name, *mode as f64, true)
            .await
            .map_err(map_param_err)?;
    }
    Ok(())
}

/// Writes battery monitoring and scaling parameters with echo verification.
pub async fn write_battery_params(
    params: &ParamClient,
    monitor: i32,
    capacity: i32,
    volt_mult: f32,
    amp_per_vlt: f32,
) -> Result<(), UiError> {
    params
        .set("BATT_MONITOR", monitor as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("BATT_CAPACITY", capacity as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("BATT_VOLT_MULT", volt_mult as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("BATT_AMP_PERVLT", amp_per_vlt as f64, true)
        .await
        .map_err(map_param_err)?;
    Ok(())
}

/// Writes failsafe and geofence parameters with echo verification.
#[allow(clippy::too_many_arguments)]
pub async fn write_failsafe_params(
    params: &ParamClient,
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
) -> Result<(), UiError> {
    params
        .set("FS_THR_ENABLE", thr_enable as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("FS_THR_VALUE", thr_val as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("FS_GCS_ENABLE", gcs_enable as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("BATT_FS_LOW_ACT", b_low_act as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("BATT_LOW_VOLT", b_low_volt as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("BATT_FS_CRT_ACT", b_crt_act as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("BATT_CRT_VOLT", b_crt_volt as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("FENCE_ENABLE", fence_enable as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("FENCE_ACTION", fence_action as f64, true)
        .await
        .map_err(map_param_err)?;
    params
        .set("FENCE_ALT_MAX", fence_alt_max as f64, true)
        .await
        .map_err(map_param_err)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Servo & Relay Outputs
// ---------------------------------------------------------------------------

/// Configuration of one `SERVO1..16` output row extracted from vehicle parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServoOutputConfig {
    pub channel: u8,
    pub function: i32,
    pub min: u16,
    pub max: u16,
    pub trim: u16,
    pub reversed: bool,
    pub has_function: bool,
    pub has_min: bool,
    pub has_max: bool,
    pub has_trim: bool,
    pub has_reversed: bool,
}

/// Single changed `SERVOx_*` parameter write instruction.
#[derive(Debug, Clone, PartialEq)]
pub struct ServoParamWrite {
    pub channel: u8,
    pub param_name: String,
    pub value: f64,
}

/// Per-row write result confirmed by real `PARAM_VALUE` echo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServoRowWriteStatus {
    Pending,
    Ok,
    Error(String),
}

/// Live progress event emitted during sequential servo parameter writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServoWriteUpdate {
    Row {
        channel: u8,
        status: ServoRowWriteStatus,
    },
    Finished,
}

/// Relay descriptor discovered from `RELAY1..6_FUNCTION`/`RELAYx_PIN` (or legacy `RELAY_PIN*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayInfo {
    /// 1-based relay number shown to the user (`1..=6`).
    pub number: u8,
    /// 0-based ArduPilot instance sent in `MAV_CMD_DO_SET_RELAY` (`0..=5`).
    pub instance: u8,
    pub uses_legacy_names: bool,
    pub function: Option<i32>,
    pub pin: Option<i32>,
}

fn find_param<'a>(params: &'a [UiParam], name: &str) -> Option<&'a UiParam> {
    params.iter().find(|p| p.name.eq_ignore_ascii_case(name))
}

/// Extracts `SERVO1..16` configurations from the parameter cache.
/// Outputs whose parameters do not exist on the vehicle are omitted.
pub fn extract_servo_outputs(params: &[UiParam]) -> Vec<ServoOutputConfig> {
    let mut out = Vec::new();
    for ch in 1..=SERVO_MAX_OUTPUTS {
        let p_fn = find_param(params, &format!("SERVO{ch}_FUNCTION"));
        let p_min = find_param(params, &format!("SERVO{ch}_MIN"));
        let p_max = find_param(params, &format!("SERVO{ch}_MAX"));
        let p_trim = find_param(params, &format!("SERVO{ch}_TRIM"));
        let p_rev = find_param(params, &format!("SERVO{ch}_REVERSED"));

        if p_fn.is_none()
            && p_min.is_none()
            && p_max.is_none()
            && p_trim.is_none()
            && p_rev.is_none()
        {
            continue;
        }

        let to_pwm = |p: Option<&UiParam>, default: u16| -> u16 {
            p.map(|v| {
                let r = v.value.round();
                if r.is_finite() && r >= 0.0 && r <= f64::from(u16::MAX) {
                    r as u16
                } else {
                    default
                }
            })
            .unwrap_or(default)
        };

        out.push(ServoOutputConfig {
            channel: ch,
            function: p_fn.map(|v| v.value.round() as i32).unwrap_or(0),
            min: to_pwm(p_min, 1100),
            max: to_pwm(p_max, 1900),
            trim: to_pwm(p_trim, 1500),
            reversed: p_rev.is_some_and(|v| v.value.round() as i32 != 0),
            has_function: p_fn.is_some(),
            has_min: p_min.is_some(),
            has_max: p_max.is_some(),
            has_trim: p_trim.is_some(),
            has_reversed: p_rev.is_some(),
        });
    }
    out
}

/// Extracts relays from `RELAY1..6_FUNCTION` / `RELAY1..6_PIN` (ArduPilot 4.5+),
/// falling back to `RELAY_PIN`, `RELAY_PIN2`..`RELAY_PIN6` if the 4.5+ names are absent.
pub fn extract_relays(params: &[UiParam]) -> Vec<RelayInfo> {
    let mut modern = Vec::new();
    for n in 1..=RELAY_MAX_OUTPUTS {
        let p_fn = find_param(params, &format!("RELAY{n}_FUNCTION"));
        let p_pin = find_param(params, &format!("RELAY{n}_PIN"));
        if p_fn.is_some() || p_pin.is_some() {
            modern.push(RelayInfo {
                number: n,
                instance: n - 1,
                uses_legacy_names: false,
                function: p_fn.map(|v| v.value.round() as i32),
                pin: p_pin.map(|v| v.value.round() as i32),
            });
        }
    }
    if !modern.is_empty() {
        return modern;
    }

    let mut legacy = Vec::new();
    for n in 1..=RELAY_MAX_OUTPUTS {
        let name = if n == 1 {
            "RELAY_PIN".to_string()
        } else {
            format!("RELAY_PIN{n}")
        };
        if let Some(p_pin) = find_param(params, &name) {
            legacy.push(RelayInfo {
                number: n,
                instance: n - 1,
                uses_legacy_names: true,
                function: None,
                pin: Some(p_pin.value.round() as i32),
            });
        }
    }
    legacy
}

/// Validates a servo output row: `min`, `trim`, `max` in `800..=2200` and `min < trim < max`.
pub fn validate_servo_output(cfg: &ServoOutputConfig) -> Result<(), UiError> {
    let ch = cfg.channel;
    let range = SERVO_PWM_MIN..=SERVO_PWM_MAX;
    if !range.contains(&cfg.min) || !range.contains(&cfg.trim) || !range.contains(&cfg.max) {
        return Err(UiError::new(
            lunar_core::lang::pick("Geçersiz servo parametreleri", "Invalid servo parameters"),
            if lunar_core::lang::is_english() {
                format!(
                    "Servo {ch} limits must be within {SERVO_PWM_MIN}..{SERVO_PWM_MAX} (min: {}, trim: {}, max: {})",
                    cfg.min, cfg.trim, cfg.max
                )
            } else {
                format!(
                    "Servo {ch} sınırları {SERVO_PWM_MIN}..{SERVO_PWM_MAX} aralığında olmalıdır (min: {}, trim: {}, maks: {})",
                    cfg.min, cfg.trim, cfg.max
                )
            },
        ));
    }
    if !(cfg.min < cfg.trim && cfg.trim < cfg.max) {
        return Err(UiError::new(
            lunar_core::lang::pick("Geçersiz servo parametreleri", "Invalid servo parameters"),
            if lunar_core::lang::is_english() {
                format!(
                    "Servo {ch} must satisfy Min < Trim < Max (min: {}, trim: {}, max: {})",
                    cfg.min, cfg.trim, cfg.max
                )
            } else {
                format!(
                    "Servo {ch} için Min < Trim < Maks şartı sağlanmalıdır (min: {}, trim: {}, maks: {})",
                    cfg.min, cfg.trim, cfg.max
                )
            },
        ));
    }
    Ok(())
}

/// Computes only the changed parameters between `baseline` (vehicle) and `draft` (UI).
pub fn diff_servo_outputs(
    baseline: &[ServoOutputConfig],
    draft: &[ServoOutputConfig],
) -> Vec<ServoParamWrite> {
    let mut writes = Vec::new();
    for cur in draft {
        let Some(orig) = baseline.iter().find(|b| b.channel == cur.channel) else {
            continue;
        };
        let ch = cur.channel;
        if orig.has_function && cur.function != orig.function {
            writes.push(ServoParamWrite {
                channel: ch,
                param_name: format!("SERVO{ch}_FUNCTION"),
                value: f64::from(cur.function),
            });
        }
        if orig.has_min && cur.min != orig.min {
            writes.push(ServoParamWrite {
                channel: ch,
                param_name: format!("SERVO{ch}_MIN"),
                value: f64::from(cur.min),
            });
        }
        if orig.has_trim && cur.trim != orig.trim {
            writes.push(ServoParamWrite {
                channel: ch,
                param_name: format!("SERVO{ch}_TRIM"),
                value: f64::from(cur.trim),
            });
        }
        if orig.has_max && cur.max != orig.max {
            writes.push(ServoParamWrite {
                channel: ch,
                param_name: format!("SERVO{ch}_MAX"),
                value: f64::from(cur.max),
            });
        }
        if orig.has_reversed && cur.reversed != orig.reversed {
            writes.push(ServoParamWrite {
                channel: ch,
                param_name: format!("SERVO{ch}_REVERSED"),
                value: if cur.reversed { 1.0 } else { 0.0 },
            });
        }
    }
    writes
}

/// Returns `true` when any change switches a function to or from a motor function,
/// or modifies min/max/trim/reversed on an output that is (or was) a motor function.
pub fn servo_changes_require_motor_confirm(
    baseline: &[ServoOutputConfig],
    draft: &[ServoOutputConfig],
) -> bool {
    for cur in draft {
        let Some(orig) = baseline.iter().find(|b| b.channel == cur.channel) else {
            continue;
        };
        let was_motor = is_motor_function(orig.function);
        let is_motor = is_motor_function(cur.function);
        if orig.has_function && cur.function != orig.function && (was_motor || is_motor) {
            return true;
        }
        let limits_or_rev_changed = (orig.has_min && cur.min != orig.min)
            || (orig.has_max && cur.max != orig.max)
            || (orig.has_trim && cur.trim != orig.trim)
            || (orig.has_reversed && cur.reversed != orig.reversed);
        if (was_motor || is_motor) && limits_or_rev_changed {
            return true;
        }
    }
    false
}

/// Writes changed servo parameters sequentially, verifying each via real `PARAM_VALUE` echo
/// and reporting per-row status updates on `tx`. Refused while armed.
pub async fn write_servo_params_with_progress(
    cmd: &CommandClient,
    params: &ParamClient,
    writes: &[ServoParamWrite],
    tx: Option<&tokio::sync::mpsc::UnboundedSender<ServoWriteUpdate>>,
) -> Result<(), UiError> {
    if cmd.is_armed_or_arming() {
        let err = UiError::new(
            lunar_core::lang::pick("Servo kaydı engellendi", "Servo save blocked"),
            lunar_core::lang::pick(
                "Araç arm durumundayken servo ayarları değiştirilemez. Önce disarm edin.",
                "Servo settings cannot be changed while the vehicle is armed. Disarm first.",
            ),
        );
        if let Some(sender) = tx {
            let mut seen_channels = Vec::new();
            for w in writes {
                if !seen_channels.contains(&w.channel) {
                    seen_channels.push(w.channel);
                    let _ = sender.send(ServoWriteUpdate::Row {
                        channel: w.channel,
                        status: ServoRowWriteStatus::Error(err.detail.clone()),
                    });
                }
            }
            let _ = sender.send(ServoWriteUpdate::Finished);
        }
        return Err(err);
    }

    if writes.is_empty() {
        if let Some(sender) = tx {
            let _ = sender.send(ServoWriteUpdate::Finished);
        }
        return Ok(());
    }

    // Group writes by channel while preserving ascending channel order.
    let mut channels: Vec<u8> = Vec::new();
    for w in writes {
        if !channels.contains(&w.channel) {
            channels.push(w.channel);
        }
    }

    if let Some(sender) = tx {
        for &ch in &channels {
            let _ = sender.send(ServoWriteUpdate::Row {
                channel: ch,
                status: ServoRowWriteStatus::Pending,
            });
        }
    }

    let mut failed_params: Vec<String> = Vec::new();
    for ch in channels {
        let mut row_error: Option<String> = None;
        for w in writes.iter().filter(|w| w.channel == ch) {
            if let Err(e) = params.set(&w.param_name, w.value, true).await {
                let msg = crate::params::map_param_error(&e);
                tracing::warn!(param = %w.param_name, error = %e, "Failed to write servo parameter");
                failed_params.push(w.param_name.clone());
                if row_error.is_none() {
                    row_error = Some(msg);
                }
            }
        }
        if let Some(sender) = tx {
            let status = match row_error {
                None => ServoRowWriteStatus::Ok,
                Some(err) => ServoRowWriteStatus::Error(err),
            };
            let _ = sender.send(ServoWriteUpdate::Row {
                channel: ch,
                status,
            });
        }
    }

    if let Some(sender) = tx {
        let _ = sender.send(ServoWriteUpdate::Finished);
    }

    if !failed_params.is_empty() {
        return Err(UiError::new(
            lunar_core::lang::pick(
                "Bazı servo parametreleri yazılamadı",
                "Some servo parameters could not be written",
            ),
            failed_params.join(", "),
        ));
    }

    Ok(())
}

/// Sends `MAV_CMD_DO_SET_SERVO(instance, pwm)` for a non-motor output while disarmed.
pub async fn test_servo_output(
    cmd: &CommandClient,
    params: &ParamClient,
    instance: u8,
    pwm: u16,
) -> Result<String, UiError> {
    if cmd.is_armed_or_arming() {
        return Err(UiError::new(
            lunar_core::lang::pick("Servo testi engellendi", "Servo test blocked"),
            lunar_core::lang::pick(
                "Araç arm durumundayken servo testi yapılamaz. Önce disarm edin.",
                "Servo test cannot run while the vehicle is armed. Disarm first.",
            ),
        ));
    }
    // Fail closed: without a known function the output could be a motor.
    let function = params
        .get(&format!("SERVO{instance}_FUNCTION"))
        .await
        .map(|pv| pv.value.round() as i32);
    let Some(function) = function else {
        return Err(UiError::new(
            lunar_core::lang::pick("Servo testi engellendi", "Servo test blocked"),
            lunar_core::lang::pick(
                "Bu çıkışın görevi bilinmiyor; önce parametreleri indirin.",
                "This output's function is unknown; download parameters first.",
            ),
        ));
    };
    if is_motor_function(function) {
        return Err(UiError::new(
            lunar_core::lang::pick("Motor çıkışı engellendi", "Motor output blocked"),
            lunar_core::lang::pick(
                "Motor çıkışları yalnızca Motor testi adımında test edilebilir.",
                "Motor outputs can only be tested in the Motor test step.",
            ),
        ));
    }

    let result = cmd
        .set_servo(instance, pwm)
        .await
        .map_err(crate::commands::map_cmd_error)?;
    Ok(lunar_core::command::format_ack_result(result))
}

/// Sends `MAV_CMD_DO_SET_RELAY(instance, 0|1)` while disarmed.
pub async fn set_relay_output(
    cmd: &CommandClient,
    instance: u8,
    on: bool,
) -> Result<String, UiError> {
    if cmd.is_armed_or_arming() {
        return Err(UiError::new(
            lunar_core::lang::pick("Röle komutu engellendi", "Relay command blocked"),
            lunar_core::lang::pick(
                "Araç arm durumundayken röle komutu gönderilemez. Önce disarm edin.",
                "Relay command cannot be sent while the vehicle is armed. Disarm first.",
            ),
        ));
    }
    let result = cmd
        .set_relay(instance, on)
        .await
        .map_err(crate::commands::map_cmd_error)?;
    Ok(lunar_core::command::format_ack_result(result))
}

/// Detects connected autopilot board on serial ports.
pub async fn detect_board(
    connected_board_id: Option<u32>,
) -> Result<Option<DetectedBoardInfo>, UiError> {
    // 1. Check if bootloader is already running on a serial port
    if let Some(bl_port) = usb_ids::find_bootloader_port() {
        if let Ok(bid) = lunar_firmware::detection::probe_bootloader_board_id(&bl_port.name).await {
            let label = format!("{} (Board {bid})", board_id_name(bid));
            return Ok(Some(DetectedBoardInfo {
                board_id: bid,
                name: label,
                port: Some(bl_port.name),
                is_bootloader: true,
            }));
        }
        return Ok(Some(DetectedBoardInfo {
            board_id: 0,
            name: "ArduPilot Bootloader".to_string(),
            port: Some(bl_port.name),
            is_bootloader: true,
        }));
    }

    // 2. Check if active vehicle reported board ID
    if let Some(bid) = connected_board_id {
        let label = format!("{} (Board {bid})", board_id_name(bid));
        return Ok(Some(DetectedBoardInfo {
            board_id: bid,
            name: label,
            port: None,
            is_bootloader: false,
        }));
    }

    // 3. Check if an autopilot port is detected on USB
    if let Some(ap_port) = usb_ids::find_autopilot_port() {
        // Cube boards keep their own USB ID in the bootloader (e.g. 2DAE:1058), so a board
        // waiting in the bootloader looks like a normal autopilot port: ask it with GET_SYNC.
        if let Ok(bid) = lunar_firmware::detection::probe_bootloader_board_id(&ap_port.name).await
            && bid != 0
        {
            return Ok(Some(DetectedBoardInfo {
                board_id: bid,
                name: format!("{} (Board {bid}, bootloader)", board_id_name(bid)),
                port: Some(ap_port.name),
                is_bootloader: true,
            }));
        }
        let label = ap_port
            .autopilot
            .unwrap_or(lunar_core::lang::pick("Otopilot", "Autopilot"));
        return Ok(Some(DetectedBoardInfo {
            board_id: 0,
            name: label.to_string(),
            port: Some(ap_port.name),
            is_bootloader: false,
        }));
    }

    Ok(None)
}

/// Fetches ArduPilot firmware releases from official manifest cache.
pub async fn fetch_firmware_manifest(
    board_id: Option<u32>,
) -> Result<Vec<lunar_firmware::ManifestFirmware>, UiError> {
    let cache = lunar_firmware::manifest::default_manifest_cache_path();
    let gz_bytes = lunar_firmware::manifest::fetch_manifest_gz(&cache)
        .await
        .map_err(|e| {
            UiError::new(
                lunar_core::lang::pick("Manifest indirilemedi", "Could not download manifest"),
                e.to_string(),
            )
        })?;
    lunar_firmware::manifest::parse_and_filter_manifest(&gz_bytes, board_id).map_err(|e| {
        UiError::new(
            lunar_core::lang::pick("Manifest ayrıştırılamadı", "Could not parse manifest"),
            e.to_string(),
        )
    })
}

/// Performs firmware flashing over USB with strict safety checks.
/// Order: armed check -> USB check -> load and parse .apj -> board-id check -> only then reboot to bootloader -> flash.
pub async fn flash_firmware(
    cmd_client: Option<&CommandClient>,
    is_usb: bool,
    source_type: &str,
    source: &str,
    target_board_id: Option<u32>,
    on_progress: impl Fn(FirmwareProgress) + Send + Sync + 'static,
) -> Result<(), UiError> {
    // 1. Armed check
    if let Some(cmd) = cmd_client {
        if cmd.is_armed_or_arming() {
            let reason = lunar_core::lang::pick(
                "Araç arm durumundayken firmware yüklenemez",
                "Firmware cannot be flashed while the vehicle is armed",
            )
            .to_string();
            on_progress(FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(UiError::new(
                lunar_core::lang::pick("Firmware yükleme engellendi", "Firmware flashing blocked"),
                reason,
            ));
        }

        // 2. USB check
        if !is_usb {
            let reason = lunar_core::lang::pick(
                "Firmware yüklemek için kartı USB kablo ile bağlayın",
                "Connect the board with a USB cable to flash firmware",
            )
            .to_string();
            on_progress(FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(UiError::new(
                lunar_core::lang::pick("Bağlantı türü uyumsuz", "Incompatible connection type"),
                reason,
            ));
        }
    }

    // Check target board ID
    let Some(target_id) = target_board_id.filter(|&id| id != 0) else {
        let reason = lunar_core::lang::pick(
            "Kart algılanmadı, firmware yüklenmedi",
            "Board not detected, firmware not flashed",
        )
        .to_string();
        on_progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        return Err(UiError::new(
            lunar_core::lang::pick("Kart algılanmadı", "Board not detected"),
            reason,
        ));
    };

    // 3. Load and parse .apj before rebooting vehicle. "manifest" sources (official / beta /
    // dev) are resolved to a download URL from firmware.ardupilot.org for this board first.
    let (st, resolved_source) = if source_type == "manifest" {
        match resolve_manifest_url(source, target_id).await {
            Ok(url) => ("url", url),
            Err(reason) => {
                on_progress(FirmwareProgress::Failed {
                    reason: reason.clone(),
                });
                return Err(UiError::new(
                    lunar_core::lang::pick("Firmware bulunamadı", "Firmware not found"),
                    reason,
                ));
            }
        }
    } else if source_type == "custom" {
        ("file", source.to_string())
    } else {
        (source_type, source.to_string())
    };
    let source = resolved_source.as_str();
    let apj = match lunar_firmware::load_apj(st, source).await {
        Ok(a) => a,
        Err(e) => {
            let reason = e.to_string();
            on_progress(FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(UiError::new(
                lunar_core::lang::pick(
                    "Firmware paketi yüklenemedi",
                    "Could not load firmware package",
                ),
                reason,
            ));
        }
    };

    // 4. Board-id check against loaded APJ
    if apj.board_id != target_id {
        let reason = if lunar_core::lang::is_english() {
            format!(
                "Firmware file ({}) does not match target board ({})",
                apj.board_id, target_id
            )
        } else {
            format!(
                "Firmware dosyası ({}) hedeflenen kart ({}) ile eşleşmiyor",
                apj.board_id, target_id
            )
        };
        on_progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        return Err(UiError::new(
            lunar_core::lang::pick("Kart uyumsuz", "Incompatible board"),
            reason,
        ));
    }

    // 5. Only then reboot to bootloader
    if let Some(cmd) = cmd_client {
        let _ = cmd.reboot_to_bootloader().await;
        tokio::time::sleep(Duration::from_millis(1000)).await;
    }

    // 6. Flash to port
    on_progress(FirmwareProgress::Detecting);
    let port_name = match lunar_firmware::detection::detect_bootloader_port(Duration::from_secs(15))
        .await
    {
        Ok(p) => p,
        Err(e) => {
            let err = match e {
                lunar_firmware::FirmwareError::NoBootloaderFound => UiError::new(
                    lunar_core::lang::pick("Bootloader bulunamadı", "Bootloader not found"),
                    lunar_core::lang::pick(
                        "Bootloader portu bulunamadı (15 sn içinde kart algılanmadı). Lütfen kartı USB kablosuyla takıp tekrar deneyin.",
                        "Bootloader port not found (board not detected within 15 s). Please connect the board via USB cable and try again.",
                    ),
                ),
                other => UiError::new(
                    lunar_core::lang::pick(
                        "Bootloader algılama hatası",
                        "Bootloader detection error",
                    ),
                    other.to_string(),
                ),
            };
            on_progress(FirmwareProgress::Failed {
                reason: err.detail.clone(),
            });
            return Err(err);
        }
    };

    lunar_firmware::flash_to_port(&port_name, &apj, on_progress)
        .await
        .map_err(|e| {
            UiError::new(
                lunar_core::lang::pick("Yükleme hatası", "Flash error"),
                e.to_string(),
            )
        })?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Unit Tests with Fake Vehicle
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::dialects::ardupilotmega::{
        COMMAND_ACK_DATA, COMMAND_LONG_DATA, HEARTBEAT_DATA, MAG_CAL_PROGRESS_DATA,
        MAG_CAL_REPORT_DATA, MagCalStatus, MavAutopilot, MavCmd, MavModeFlag, MavParamType,
        MavResult, MavSensorOrientation, MavState, MavType, PARAM_SET_DATA, PARAM_VALUE_DATA,
    };
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU8, Ordering};
    use tokio::net::UdpSocket;

    use lunar_core::calibration::{ACCEL_POS_LEVEL, ACCEL_POS_SUCCESS};
    use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
    use lunar_core::link::{Link, MavHeader, MavMessage, decode_datagram, encode_v2};

    fn test_options(allow_blocked_arm: bool) -> ConnectionOptions {
        ConnectionOptions {
            heartbeat_interval: Duration::from_millis(50),
            vehicle_timeout: Duration::from_millis(500),
            request_streams: false,
            stream_retry_after: Duration::from_secs(60),
            stream_max_retries: 0,
            monitor: lunar_core::security::MonitorConfig::default(),
            allow_blocked_arm,
            ..ConnectionOptions::default()
        }
    }

    fn vehicle_heartbeat(armed: bool) -> MavMessage {
        let mut base_mode = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
        if armed {
            base_mode = MavModeFlag::from_bits_truncate(base_mode.bits() | 0x80);
        }
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode,
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        })
    }

    fn command_ack(cmd: MavCmd, result: MavResult) -> MavMessage {
        MavMessage::COMMAND_ACK(COMMAND_ACK_DATA {
            command: cmd,
            result,
            progress: 0,
            result_param2: 0,
            target_system: 255,
            target_component: 190,
        })
    }

    struct FakeVehicle {
        socket: Arc<UdpSocket>,
        gcs: std::net::SocketAddr,
        seq: AtomicU8,
    }

    impl FakeVehicle {
        async fn new(gcs: std::net::SocketAddr) -> Self {
            let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            Self {
                socket: Arc::new(socket),
                gcs,
                seq: AtomicU8::new(0),
            }
        }

        async fn send(&self, msg: &MavMessage) {
            let seq = self.seq.fetch_add(1, Ordering::Relaxed);
            let header = MavHeader {
                system_id: 1,
                component_id: 1,
                sequence: seq,
            };
            let bytes = encode_v2(header, msg).unwrap();
            self.socket.send_to(&bytes, self.gcs).await.unwrap();
        }

        async fn wait_command_long(&self, dur: Duration) -> Option<COMMAND_LONG_DATA> {
            let deadline = tokio::time::Instant::now() + dur;
            let mut buf = vec![0u8; 2048];
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f
                        && let MavMessage::COMMAND_LONG(c) = f.message
                    {
                        return Some(c);
                    }
                }
            }
            None
        }

        async fn wait_param_set(&self, dur: Duration) -> Option<PARAM_SET_DATA> {
            let deadline = tokio::time::Instant::now() + dur;
            let mut buf = vec![0u8; 2048];
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f
                        && let MavMessage::PARAM_SET(ps) = f.message
                    {
                        return Some(ps);
                    }
                }
            }
            None
        }
    }

    async fn setup_vehicle(armed: bool) -> (Connection, FakeVehicle) {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let mut conn = Connection::start(link, test_options(false));
        let vehicle = FakeVehicle::new(addr).await;

        vehicle.send(&vehicle_heartbeat(armed)).await;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        loop {
            let ev = tokio::time::timeout_at(deadline, conn.next_event())
                .await
                .expect("timeout waiting for vehicle")
                .expect("link closed");
            if matches!(ev, ConnectionEvent::VehicleConnected(_)) {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
        (conn, vehicle)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_accel_handshake_state_machine() {
        let (conn, vehicle) = setup_vehicle(false).await;
        let calib = conn.calibrations();
        let mut events = calib.subscribe();
        let mut snapshot = SetupSnapshot::default();

        // 1. Start accel cal
        let start_handle = tokio::spawn({
            let calib = calib.clone();
            async move { start_accel_cal(&calib).await }
        });

        let cmd = vehicle
            .wait_command_long(Duration::from_secs(2))
            .await
            .expect("vehicle did not receive MAV_CMD_PREFLIGHT_CALIBRATION");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        start_handle.await.unwrap().expect("start_accel_cal failed");

        // 2. Vehicle asks for position 1 (Level)
        let pos_msg = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
            target_system: 255,
            target_component: 190,
            command: MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS,
            confirmation: 0,
            param1: ACCEL_POS_LEVEL as f32,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            param5: 0.0,
            param6: 0.0,
            param7: 0.0,
        });
        vehicle.send(&pos_msg).await;

        let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .unwrap()
            .unwrap();
        snapshot.handle_calibration_event(&ev);
        assert_eq!(snapshot.accel_pos, Some(1));
        assert_eq!(snapshot.accel_status, CalibStatus::Running);

        // 3. User sends position 1
        send_accel_pos(&calib, 1)
            .await
            .expect("send_accel_pos failed");
        let rec = vehicle
            .wait_command_long(Duration::from_secs(2))
            .await
            .expect("vehicle did not receive position response");
        assert_eq!(rec.command, MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS);
        assert_eq!(rec.param1.round() as u32, 1);

        // 4. Vehicle finishes with SUCCESS
        let success_msg = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
            target_system: 255,
            target_component: 190,
            command: MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS,
            confirmation: 0,
            param1: ACCEL_POS_SUCCESS as f32,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            param5: 0.0,
            param6: 0.0,
            param7: 0.0,
        });
        vehicle.send(&success_msg).await;

        let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .unwrap()
            .unwrap();
        snapshot.handle_calibration_event(&ev);
        assert_eq!(snapshot.accel_status, CalibStatus::Success);
        assert_eq!(snapshot.accel_pos, None);
        assert!(snapshot.completed_steps[SetupStep::Accel.index()]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_compass_progress_report_accept_flow() {
        let (conn, vehicle) = setup_vehicle(false).await;
        let calib = conn.calibrations();
        let mut events = calib.subscribe();
        let mut snapshot = SetupSnapshot::default();

        // 1. Vehicle sends progress
        let prog = MavMessage::MAG_CAL_PROGRESS(MAG_CAL_PROGRESS_DATA {
            compass_id: 0,
            cal_mask: 1,
            cal_status: MagCalStatus::MAG_CAL_RUNNING_STEP_ONE,
            attempt: 1,
            completion_pct: 75,
            completion_mask: [0; 10],
            direction_x: 0.0,
            direction_y: 0.0,
            direction_z: 0.0,
        });
        vehicle.send(&prog).await;

        let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .unwrap()
            .unwrap();
        snapshot.handle_calibration_event(&ev);
        assert_eq!(snapshot.compass_status, CompassCalUiStatus::Running);
        assert_eq!(snapshot.compass_progress.get(&0).map(|p| p.pct), Some(75));

        // 2. Vehicle sends report
        let rep = MavMessage::MAG_CAL_REPORT(MAG_CAL_REPORT_DATA {
            compass_id: 0,
            cal_mask: 1,
            cal_status: MagCalStatus::MAG_CAL_SUCCESS,
            fitness: 14.2,
            ofs_x: 0.0,
            ofs_y: 0.0,
            ofs_z: 0.0,
            diag_x: 1.0,
            diag_y: 1.0,
            diag_z: 1.0,
            offdiag_x: 0.0,
            offdiag_y: 0.0,
            offdiag_z: 0.0,
            orientation_confidence: 1.0,
            old_orientation: MavSensorOrientation::MAV_SENSOR_ROTATION_NONE,
            new_orientation: MavSensorOrientation::MAV_SENSOR_ROTATION_NONE,
            scale_factor: 1.0,
            autosaved: 0,
        });
        vehicle.send(&rep).await;

        let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .unwrap()
            .unwrap();
        snapshot.handle_calibration_event(&ev);
        assert_eq!(snapshot.compass_status, CompassCalUiStatus::WaitingAccept);
        assert!(snapshot.compass_reports.contains_key(&0));

        // 3. Accept compass cal
        let accept_task = tokio::spawn({
            let calib = calib.clone();
            async move { accept_compass_cal(&calib).await }
        });

        let cmd = vehicle
            .wait_command_long(Duration::from_secs(2))
            .await
            .expect("vehicle did not receive MAV_CMD_DO_ACCEPT_MAG_CAL");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        accept_task
            .await
            .unwrap()
            .expect("accept_compass_cal failed");

        let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .unwrap()
            .unwrap();
        snapshot.handle_calibration_event(&ev);
        assert_eq!(snapshot.compass_status, CompassCalUiStatus::Success);
        assert!(snapshot.compass_reboot_required);
        assert!(snapshot.completed_steps[SetupStep::Compass.index()]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_motor_test_refused_when_armed_in_setup() {
        let (conn, vehicle) = setup_vehicle(true).await; // armed = true
        let calib = conn.calibrations();
        let cmd = conn.commands();

        // 1. Refused while armed
        let res = run_motor_test(&calib, &cmd, 1, 15.0, 2.0).await;
        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(
            err.message_tr.contains("arm") || err.detail.contains("arm"),
            "expected error to mention armed state, got: {err:?}"
        );

        // 2. Disarm vehicle
        vehicle.send(&vehicle_heartbeat(false)).await;
        tokio::time::sleep(Duration::from_millis(60)).await;

        // 3. Now succeeds when disarmed
        let test_task = tokio::spawn({
            let calib = calib.clone();
            let cmd = cmd.clone();
            async move { run_motor_test(&calib, &cmd, 2, 10.0, 2.0).await }
        });

        let rec = vehicle
            .wait_command_long(Duration::from_secs(2))
            .await
            .expect("vehicle did not receive MAV_CMD_DO_MOTOR_TEST");
        assert_eq!(rec.command, MavCmd::MAV_CMD_DO_MOTOR_TEST);
        assert_eq!(rec.param1.round() as u8, 2);
        assert_eq!(rec.param3, 10.0);
        assert_eq!(rec.param4, 2.0);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_MOTOR_TEST,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        test_task.await.unwrap().expect("motor test failed");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_esc_calibration_armed_guard() {
        let (conn, vehicle) = setup_vehicle(true).await; // armed = true
        let cmd = conn.commands();
        let params = conn.params();

        // 1. Refused when armed, no PARAM_SET sent
        let res = write_esc_calibration(&cmd, &params).await;
        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(
            err.message_tr
                .contains("Araç arm durumundayken ESC kalibrasyonu ayarlanamaz")
                || err
                    .detail
                    .contains("Araç arm durumundayken ESC kalibrasyonu ayarlanamaz"),
            "got error: {err:?}"
        );
        let pset = vehicle.wait_param_set(Duration::from_millis(100)).await;
        assert!(pset.is_none(), "no PARAM_SET must be sent when armed");

        // 2. Disarm vehicle
        vehicle.send(&vehicle_heartbeat(false)).await;
        tokio::time::sleep(Duration::from_millis(60)).await;

        // Populate ESC_CALIBRATION in param cache
        let pv = PARAM_VALUE_DATA {
            param_id: lunar_core::params::str_to_param_id("ESC_CALIBRATION").into(),
            param_value: 0.0,
            param_type: MavParamType::MAV_PARAM_TYPE_REAL32,
            param_count: 1,
            param_index: 0,
        };
        vehicle.send(&MavMessage::PARAM_VALUE(pv.clone())).await;
        tokio::time::sleep(Duration::from_millis(40)).await;

        // When disarmed, write succeeds upon echo
        let write_task = tokio::spawn(async move { write_esc_calibration(&cmd, &params).await });

        let pset = vehicle
            .wait_param_set(Duration::from_secs(2))
            .await
            .expect("expected PARAM_SET when disarmed");
        assert_eq!(
            lunar_core::params::param_id_to_str(&pset.param_id),
            "ESC_CALIBRATION"
        );
        assert_eq!(pset.param_value, 3.0);

        let mut echo = pv;
        echo.param_value = 3.0;
        vehicle.send(&MavMessage::PARAM_VALUE(echo)).await;

        write_task
            .await
            .unwrap()
            .expect("write_esc_calibration failed");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_rc_params_validation() {
        let (conn, vehicle) = setup_vehicle(false).await;
        let params = conn.params();

        // 1. Invalid MIN >= TRIM on calibrated channel
        let res = write_rc_params(
            &params,
            1,
            2,
            3,
            4,
            [false; 8],
            [1500, 1000, 1000, 1000, 1000, 1000, 1000, 1000],
            [2000; 8],
            [1500; 8],
            [true; 8],
        )
        .await;
        assert!(res.is_err());
        assert!(res.unwrap_err().detail.contains("MIN < TRIM < MAX"));

        // 2. Out of 800..2200 range on calibrated channel
        let res = write_rc_params(
            &params,
            1,
            2,
            3,
            4,
            [false; 8],
            [700, 1000, 1000, 1000, 1000, 1000, 1000, 1000],
            [2000; 8],
            [1500; 8],
            [true; 8],
        )
        .await;
        assert!(res.is_err());
        assert!(res.unwrap_err().detail.contains("800..2200"));

        // 3. Invalid RCMAP out of range (0)
        let res = write_rc_params(
            &params, 0, 2, 3, 4, [false; 8], [1000; 8], [2000; 8], [1500; 8], [true; 8],
        )
        .await;
        assert!(res.is_err());
        assert!(res.unwrap_err().detail.contains("1 ile 16"));

        // 4. Duplicate RCMAP
        let res = write_rc_params(
            &params, 1, 1, 3, 4, [false; 8], [1000; 8], [2000; 8], [1500; 8], [true; 8],
        )
        .await;
        assert!(res.is_err());
        assert!(res.unwrap_err().detail.contains("farklı olmalıdır"));

        // 5. Uncalibrated channel with out-of-range values is skipped in validation
        let res = write_rc_params(
            &params,
            1,
            2,
            3,
            4,
            [false; 8],
            [700, 1000, 1000, 1000, 1000, 1000, 1000, 1000],
            [2000; 8],
            [1500; 8],
            [false, true, true, true, true, true, true, true],
        )
        .await;
        // Channel 1 was out-of-range (700) but calibrated[0] == false;
        // it won't fail validation (though it will fail later trying to write if no mock responder, or succeed validation)
        // Here we just test validation didn't immediately reject channel 1
        if let Err(e) = &res {
            assert!(!e.detail.contains("Kanal 1"));
        }

        // Verify no PARAM_SET was sent for the invalid cases
        let pset = vehicle.wait_param_set(Duration::from_millis(50)).await;
        assert!(pset.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_rc_params_write_echo_failure_reports_name() {
        let (conn, vehicle) = setup_vehicle(false).await;
        let params = conn.params();

        // Populate parameter cache with initial values
        let mut param_names = vec![
            "RCMAP_ROLL".to_string(),
            "RCMAP_PITCH".to_string(),
            "RCMAP_THROTTLE".to_string(),
            "RCMAP_YAW".to_string(),
        ];
        for ch in 1..=8 {
            param_names.push(format!("RC{ch}_REVERSED"));
            param_names.push(format!("RC{ch}_MIN"));
            param_names.push(format!("RC{ch}_MAX"));
            param_names.push(format!("RC{ch}_TRIM"));
        }
        for (idx, name) in param_names.iter().enumerate() {
            let val = match name.as_str() {
                "RCMAP_ROLL" => 1.0,
                "RCMAP_PITCH" => 2.0,
                "RCMAP_THROTTLE" => 3.0,
                "RCMAP_YAW" => 4.0,
                _ if name.ends_with("_REVERSED") => 0.0,
                _ if name.ends_with("_MIN") => 1000.0,
                _ if name.ends_with("_MAX") => 2000.0,
                _ if name.ends_with("_TRIM") => 1500.0,
                _ => 1500.0,
            };
            let pv = PARAM_VALUE_DATA {
                param_id: lunar_core::params::str_to_param_id(name).into(),
                param_value: val,
                param_type: MavParamType::MAV_PARAM_TYPE_REAL32,
                param_count: param_names.len() as u16,
                param_index: idx as u16,
            };
            vehicle.send(&MavMessage::PARAM_VALUE(pv.clone())).await;
        }
        tokio::time::sleep(Duration::from_millis(60)).await;

        // Responder task: echoes back all PARAM_SET except RC2_MAX
        let socket = Arc::clone(&vehicle.socket);
        let gcs = vehicle.gcs;
        let responder = tokio::spawn(async move {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
            let mut buf = vec![0u8; 2048];
            let mut seq = 100u8;
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f
                        && let MavMessage::PARAM_SET(ps) = f.message
                    {
                        let name = lunar_core::params::param_id_to_str(&ps.param_id);
                        if name != "RC2_MAX" {
                            let echo = PARAM_VALUE_DATA {
                                param_id: ps.param_id,
                                param_value: ps.param_value,
                                param_type: ps.param_type,
                                param_count: 36,
                                param_index: 0,
                            };
                            let header = MavHeader {
                                system_id: 1,
                                component_id: 1,
                                sequence: seq,
                            };
                            seq = seq.wrapping_add(1);
                            if let Ok(bytes) = encode_v2(header, &MavMessage::PARAM_VALUE(echo)) {
                                let _ = socket.send_to(&bytes, gcs).await;
                            }
                        }
                    }
                }
            }
        });

        let res = write_rc_params(
            &params, 1, 2, 3, 4, [false; 8], [1000; 8], [2000; 8], [1500; 8], [true; 8],
        )
        .await;

        let _ = responder.await;

        assert!(res.is_err());
        let err = res.unwrap_err();
        assert_eq!(
            err.message_tr,
            "Kumanda parametrelerinin bir kısmı yazılamadı"
        );
        assert!(
            err.detail.contains("RC2_MAX"),
            "detail must list RC2_MAX, got: {}",
            err.detail
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_rc_params_only_calibrated_written() {
        let (conn, vehicle) = setup_vehicle(false).await;
        let params = conn.params();

        // Populate parameter cache with initial values
        let mut param_names = vec![
            "RCMAP_ROLL".to_string(),
            "RCMAP_PITCH".to_string(),
            "RCMAP_THROTTLE".to_string(),
            "RCMAP_YAW".to_string(),
        ];
        for ch in 1..=8 {
            param_names.push(format!("RC{ch}_REVERSED"));
            param_names.push(format!("RC{ch}_MIN"));
            param_names.push(format!("RC{ch}_MAX"));
            param_names.push(format!("RC{ch}_TRIM"));
        }
        for (idx, name) in param_names.iter().enumerate() {
            let val = match name.as_str() {
                "RCMAP_ROLL" => 1.0,
                "RCMAP_PITCH" => 2.0,
                "RCMAP_THROTTLE" => 3.0,
                "RCMAP_YAW" => 4.0,
                _ if name.ends_with("_REVERSED") => 0.0,
                _ if name.ends_with("_MIN") => 1100.0,
                _ if name.ends_with("_MAX") => 1900.0,
                _ if name.ends_with("_TRIM") => 1500.0,
                _ => 1500.0,
            };
            let pv = PARAM_VALUE_DATA {
                param_id: lunar_core::params::str_to_param_id(name).into(),
                param_value: val,
                param_type: MavParamType::MAV_PARAM_TYPE_REAL32,
                param_count: param_names.len() as u16,
                param_index: idx as u16,
            };
            vehicle.send(&MavMessage::PARAM_VALUE(pv.clone())).await;
        }
        tokio::time::sleep(Duration::from_millis(60)).await;

        // Responder task: echoes back all PARAM_SET and records which parameters were set
        let socket = Arc::clone(&vehicle.socket);
        let gcs = vehicle.gcs;
        let set_names = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let set_names_clone = Arc::clone(&set_names);
        let responder = tokio::spawn(async move {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
            let mut buf = vec![0u8; 2048];
            let mut seq = 100u8;
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f
                        && let MavMessage::PARAM_SET(ps) = f.message
                    {
                        let name = lunar_core::params::param_id_to_str(&ps.param_id);
                        set_names_clone.lock().unwrap().push(name.clone());
                        let echo = PARAM_VALUE_DATA {
                            param_id: ps.param_id,
                            param_value: ps.param_value,
                            param_type: ps.param_type,
                            param_count: 36,
                            param_index: 0,
                        };
                        let header = MavHeader {
                            system_id: 1,
                            component_id: 1,
                            sequence: seq,
                        };
                        seq = seq.wrapping_add(1);
                        if let Ok(bytes) = encode_v2(header, &MavMessage::PARAM_VALUE(echo)) {
                            let _ = socket.send_to(&bytes, gcs).await;
                        }
                    }
                }
            }
        });

        // Only channel 1 and channel 3 are calibrated
        let calibrated = [true, false, true, false, false, false, false, false];
        let res = write_rc_params(
            &params, 1, 2, 3, 4, [false; 8], [1000; 8], [2000; 8], [1500; 8], calibrated,
        )
        .await;

        assert!(res.is_ok(), "write_rc_params failed: {:?}", res);

        tokio::time::sleep(Duration::from_millis(150)).await;
        let _ = responder.await;
        let written = set_names.lock().unwrap().clone();

        // RCMAP should be written
        assert!(written.contains(&"RCMAP_ROLL".to_string()));
        assert!(written.contains(&"RCMAP_PITCH".to_string()));
        assert!(written.contains(&"RCMAP_THROTTLE".to_string()));
        assert!(written.contains(&"RCMAP_YAW".to_string()));

        // All 8 channels must have REVERSED written
        for ch in 1..=8 {
            assert!(written.contains(&format!("RC{ch}_REVERSED")));
        }

        // Calibrated channels 1 and 3 must have MIN/MAX/TRIM written
        assert!(written.contains(&"RC1_MIN".to_string()));
        assert!(written.contains(&"RC1_MAX".to_string()));
        assert!(written.contains(&"RC1_TRIM".to_string()));
        assert!(written.contains(&"RC3_MIN".to_string()));
        assert!(written.contains(&"RC3_MAX".to_string()));
        assert!(written.contains(&"RC3_TRIM".to_string()));

        // Uncalibrated channels 2, 4..8 must NOT have MIN/MAX/TRIM written
        for ch in [2, 4, 5, 6, 7, 8] {
            assert!(!written.contains(&format!("RC{ch}_MIN")));
            assert!(!written.contains(&format!("RC{ch}_MAX")));
            assert!(!written.contains(&format!("RC{ch}_TRIM")));
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_flash_firmware_safety_order() {
        let (conn, vehicle) = setup_vehicle(false).await;
        let cmd = conn.commands();

        // 1. Refuses if target_board_id is None / not detected, without rebooting
        let res = flash_firmware(Some(&cmd), true, "custom", "test.apj", None, |_| {}).await;
        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(
            err.detail.contains("Kart algılanmadı, firmware yüklenmedi")
                || err.message_tr.contains("Kart algılanmadı"),
            "got: {err:?}"
        );
        assert!(
            vehicle
                .wait_command_long(Duration::from_millis(50))
                .await
                .is_none(),
            "reboot must not be sent when board is not detected"
        );

        // 2. Refuses if file cannot be loaded, without rebooting
        let res = flash_firmware(
            Some(&cmd),
            true,
            "custom",
            "nonexistent_firmware_12345.apj",
            Some(10),
            |_| {},
        )
        .await;
        assert!(res.is_err());
        assert!(
            vehicle
                .wait_command_long(Duration::from_millis(50))
                .await
                .is_none(),
            "reboot must not be sent when file load fails"
        );

        // 3. Refuses if non-USB, without rebooting
        let res = flash_firmware(Some(&cmd), false, "custom", "test.apj", Some(10), |_| {}).await;
        assert!(res.is_err());
        assert!(
            vehicle
                .wait_command_long(Duration::from_millis(50))
                .await
                .is_none(),
            "reboot must not be sent when not USB"
        );
    }

    #[test]
    fn test_compassmot_preconditions_and_tiers() {
        let copter = VehicleIdentity {
            system_id: 1,
            component_id: 1,
            mav_type: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
        };
        let plane = VehicleIdentity {
            system_id: 1,
            component_id: 1,
            mav_type: MavType::MAV_TYPE_FIXED_WING,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
        };

        // 1. Disconnected
        let p = check_compassmot_preconditions(None, false, Some(4));
        assert!(p.blocker.is_some());

        // 2. Armed
        let p = check_compassmot_preconditions(Some(&copter), true, Some(4));
        assert!(p.blocker.is_some());

        // 3. Non-copter
        let p = check_compassmot_preconditions(Some(&plane), false, Some(4));
        assert!(p.blocker.is_some());

        // 4. BATT_MONITOR missing or 0
        let p = check_compassmot_preconditions(Some(&copter), false, None);
        assert!(p.blocker.is_some());
        let p = check_compassmot_preconditions(Some(&copter), false, Some(0));
        assert!(p.blocker.is_some());

        // 5. BATT_MONITOR = 3 (voltage only) -> allowed with warning
        let p = check_compassmot_preconditions(Some(&copter), false, Some(3));
        assert!(p.blocker.is_none());
        assert!(p.current_sensor_warning.is_some());

        // 6. BATT_MONITOR = 4 (voltage + current) -> allowed without warning
        let p = check_compassmot_preconditions(Some(&copter), false, Some(4));
        assert!(p.blocker.is_none());
        assert!(p.current_sensor_warning.is_none());

        // Interference color tiers
        assert_eq!(compassmot_interference_tier(0), 0);
        assert_eq!(compassmot_interference_tier(29), 0);
        assert_eq!(compassmot_interference_tier(30), 1);
        assert_eq!(compassmot_interference_tier(60), 1);
        assert_eq!(compassmot_interference_tier(61), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_start_compassmot_app_flow_and_rejection() {
        let (conn, vehicle) = setup_vehicle(false).await;
        let calib = conn.calibrations();
        let cmd = conn.commands();
        let params = conn.params();

        // Populate BATT_MONITOR = 4
        let pv = PARAM_VALUE_DATA {
            param_id: lunar_core::params::str_to_param_id("BATT_MONITOR").into(),
            param_value: 4.0,
            param_type: MavParamType::MAV_PARAM_TYPE_INT8,
            param_count: 1,
            param_index: 0,
        };
        vehicle.send(&MavMessage::PARAM_VALUE(pv)).await;
        tokio::time::sleep(Duration::from_millis(40)).await;

        // 1. Accepted flow
        let task = tokio::spawn({
            let calib = calib.clone();
            let cmd = cmd.clone();
            let params = params.clone();
            async move { start_compassmot(&calib, &cmd, &params).await }
        });

        let rec = vehicle
            .wait_command_long(Duration::from_secs(2))
            .await
            .expect("vehicle did not receive MAV_CMD_PREFLIGHT_CALIBRATION");
        assert_eq!(rec.command, MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION);
        assert_eq!(rec.param6, 1.0);
        assert_eq!(rec.param1, 0.0);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        task.await.unwrap().expect("start_compassmot failed");

        // 2. Rejected flow includes result and STATUSTEXT
        let task = tokio::spawn({
            let calib = calib.clone();
            let cmd = cmd.clone();
            let params = params.clone();
            async move { start_compassmot(&calib, &cmd, &params).await }
        });

        let _ = vehicle
            .wait_command_long(Duration::from_secs(2))
            .await
            .expect("vehicle did not receive second command");

        let mut text_bytes = [0u8; 50];
        let msg = b"Compass not healthy";
        text_bytes[..msg.len()].copy_from_slice(msg);
        vehicle
            .send(&MavMessage::STATUSTEXT(
                mavlink::dialects::ardupilotmega::STATUSTEXT_DATA {
                    severity: mavlink::dialects::ardupilotmega::MavSeverity::MAV_SEVERITY_CRITICAL,
                    text: text_bytes.into(),
                    id: 0,
                    chunk_seq: 0,
                },
            ))
            .await;
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
                MavResult::MAV_RESULT_DENIED,
            ))
            .await;

        let err = task.await.unwrap().expect_err("expected rejection error");
        assert!(
            err.detail.contains("MAV_RESULT_DENIED") && err.detail.contains("Compass not healthy"),
            "expected ACK result and STATUSTEXT in detail, got: {err:?}"
        );
    }

    #[test]
    fn test_setup_snapshot_compassmot_event_and_reset() {
        let mut snap = SetupSnapshot::default();
        snap.handle_calibration_event(&CalibrationEvent::CompassMotStatus {
            throttle_pct: 55.0,
            current_a: 14.2,
            interference_pct: 22,
            comp_x: 0.1,
            comp_y: -0.2,
            comp_z: 0.05,
        });
        let last = snap.compassmot_last.expect("compassmot_last should be set");
        assert_eq!(last.interference_pct, 22);
        assert!((last.throttle_pct - 55.0).abs() < 0.01);
        assert!(snap.compassmot_received_at.is_some());

        snap.reset_transient();
        assert!(snap.compassmot_last.is_none());
        assert!(snap.compassmot_received_at.is_none());
    }

    fn make_ui_param(name: &str, val: f64) -> UiParam {
        UiParam {
            name: name.to_string(),
            value: val,
            raw_f32: val as f32,
            param_type: 2,
            index: 0,
            is_protected: false,
            metadata: None,
        }
    }

    #[test]
    fn test_servo_validation_diff_and_motor_confirm() {
        let base = vec![
            ServoOutputConfig {
                channel: 1,
                function: 33, // Motor1
                min: 1100,
                max: 1900,
                trim: 1500,
                reversed: false,
                has_function: true,
                has_min: true,
                has_max: true,
                has_trim: true,
                has_reversed: true,
            },
            ServoOutputConfig {
                channel: 9,
                function: 0, // Disabled
                min: 1100,
                max: 1900,
                trim: 1500,
                reversed: false,
                has_function: true,
                has_min: true,
                has_max: true,
                has_trim: true,
                has_reversed: true,
            },
        ];

        // Valid row passes
        assert!(validate_servo_output(&base[0]).is_ok());

        // Range errors (<800 or >2200)
        let mut low_min = base[0];
        low_min.min = 799;
        assert!(validate_servo_output(&low_min).is_err());

        let mut high_max = base[0];
        high_max.max = 2201;
        assert!(validate_servo_output(&high_max).is_err());

        // min < trim < max violated
        let mut eq_trim = base[0];
        eq_trim.trim = 1100;
        assert!(validate_servo_output(&eq_trim).is_err());

        let mut trim_above_max = base[0];
        trim_above_max.trim = 1950;
        assert!(validate_servo_output(&trim_above_max).is_err());

        // Non-motor edit: changing Servo 9 to CameraTrigger (10) & trim 1520 -> NO motor confirm
        let mut non_motor = base.clone();
        non_motor[1].function = 10;
        non_motor[1].trim = 1520;
        let diff = diff_servo_outputs(&base, &non_motor);
        assert_eq!(diff.len(), 2);
        assert_eq!(diff[0].param_name, "SERVO9_FUNCTION");
        assert_eq!(diff[1].param_name, "SERVO9_TRIM");
        assert!(!servo_changes_require_motor_confirm(&base, &non_motor));

        // Motor edit 1: changing TO a motor function (Servo 9: 0 -> 82 Motor9)
        let mut to_motor = base.clone();
        to_motor[1].function = 82;
        assert!(servo_changes_require_motor_confirm(&base, &to_motor));

        // Motor edit 2: changing FROM a motor function (Servo 1: 33 -> 0)
        let mut from_motor = base.clone();
        from_motor[0].function = 0;
        assert!(servo_changes_require_motor_confirm(&base, &from_motor));

        // Motor edit 3: changing min/max/trim/reversed of an existing motor output
        let mut motor_rev = base.clone();
        motor_rev[0].reversed = true;
        assert!(servo_changes_require_motor_confirm(&base, &motor_rev));

        let mut motor_trim = base.clone();
        motor_trim[0].trim = 1510;
        assert!(servo_changes_require_motor_confirm(&base, &motor_trim));
    }

    #[test]
    fn test_extract_servo_outputs_and_relays() {
        // Servo 1 and 9 present; 2..8, 10..16 absent -> only 1 and 9 returned
        let params = vec![
            make_ui_param("SERVO1_FUNCTION", 33.0),
            make_ui_param("SERVO1_MIN", 1000.0),
            make_ui_param("SERVO1_MAX", 2000.0),
            make_ui_param("SERVO1_TRIM", 1500.0),
            make_ui_param("SERVO1_REVERSED", 0.0),
            make_ui_param("SERVO9_FUNCTION", 28.0),
            make_ui_param("SERVO9_REVERSED", 1.0),
            make_ui_param("RELAY1_FUNCTION", 1.0),
            make_ui_param("RELAY1_PIN", 54.0),
            make_ui_param("RELAY2_FUNCTION", 0.0),
        ];

        let servos = extract_servo_outputs(&params);
        assert_eq!(servos.len(), 2);
        assert_eq!(servos[0].channel, 1);
        assert_eq!(servos[0].function, 33);
        assert_eq!(servos[1].channel, 9);
        assert_eq!(servos[1].function, 28);
        assert!(servos[1].reversed);
        assert!(!servos[1].has_min);

        let relays = extract_relays(&params);
        assert_eq!(relays.len(), 2);
        assert_eq!(relays[0].number, 1);
        assert_eq!(relays[0].instance, 0);
        assert!(!relays[0].uses_legacy_names);
        assert_eq!(relays[0].function, Some(1));
        assert_eq!(relays[0].pin, Some(54));
        assert_eq!(relays[1].number, 2);
        assert_eq!(relays[1].instance, 1);
        assert_eq!(relays[1].function, Some(0));
        assert_eq!(relays[1].pin, None);

        // Legacy fallback when RELAY1..6_* absent
        let legacy_params = vec![
            make_ui_param("RELAY_PIN", 50.0),
            make_ui_param("RELAY_PIN2", 51.0),
        ];
        let legacy_relays = extract_relays(&legacy_params);
        assert_eq!(legacy_relays.len(), 2);
        assert!(legacy_relays[0].uses_legacy_names);
        assert_eq!(legacy_relays[0].number, 1);
        assert_eq!(legacy_relays[0].instance, 0);
        assert_eq!(legacy_relays[0].pin, Some(50));
        assert_eq!(legacy_relays[1].number, 2);
        assert_eq!(legacy_relays[1].instance, 1);
        assert_eq!(legacy_relays[1].pin, Some(51));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_servo_write_and_test_guards_and_confirmations() {
        let (conn, vehicle) = setup_vehicle(true).await; // armed = true
        let cmd = conn.commands();
        let params = conn.params();

        // Populate SERVO1 (motor) and SERVO9 (gripper)
        for (idx, (name, val)) in [
            ("SERVO1_FUNCTION", 33.0),
            ("SERVO9_FUNCTION", 28.0),
            ("SERVO9_TRIM", 1500.0),
        ]
        .iter()
        .enumerate()
        {
            let pv = PARAM_VALUE_DATA {
                param_id: lunar_core::params::str_to_param_id(name).into(),
                param_value: *val,
                param_type: MavParamType::MAV_PARAM_TYPE_INT16,
                param_count: 3,
                param_index: idx as u16,
            };
            vehicle.send(&MavMessage::PARAM_VALUE(pv)).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;

        // 1. Armed -> servo write, servo test, relay command all refused
        let writes = vec![ServoParamWrite {
            channel: 9,
            param_name: "SERVO9_TRIM".to_string(),
            value: 1550.0,
        }];
        assert!(
            write_servo_params_with_progress(&cmd, &params, &writes, None)
                .await
                .is_err()
        );
        assert!(test_servo_output(&cmd, &params, 9, 1500).await.is_err());
        assert!(set_relay_output(&cmd, 0, true).await.is_err());
        assert!(
            vehicle
                .wait_param_set(Duration::from_millis(60))
                .await
                .is_none()
        );
        assert!(
            vehicle
                .wait_command_long(Duration::from_millis(60))
                .await
                .is_none()
        );

        // 2. Disarm -> motor output (1) still refused for servo test, non-motor (9) allowed
        vehicle.send(&vehicle_heartbeat(false)).await;
        tokio::time::sleep(Duration::from_millis(60)).await;

        let motor_err = test_servo_output(&cmd, &params, 1, 1200)
            .await
            .expect_err("motor output must be refused in servo test");
        assert!(motor_err.detail.contains("Motor"));

        // Non-motor servo test sends DO_SET_SERVO and returns ACK
        let t_servo = tokio::spawn({
            let cmd = cmd.clone();
            let params = params.clone();
            async move { test_servo_output(&cmd, &params, 9, 1750).await }
        });
        let rec = vehicle
            .wait_command_long(Duration::from_secs(2))
            .await
            .expect("expected DO_SET_SERVO");
        assert_eq!(rec.command, MavCmd::MAV_CMD_DO_SET_SERVO);
        assert_eq!(rec.param1, 9.0);
        assert_eq!(rec.param2, 1750.0);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_SERVO,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert!(t_servo.await.unwrap().is_ok());

        // Write servo param with real PARAM_VALUE echo and per-row progress update
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let socket = Arc::clone(&vehicle.socket);
        let gcs = vehicle.gcs;
        let responder = tokio::spawn(async move {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
            let mut buf = vec![0u8; 2048];
            let seq = 10u8;
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f
                        && let MavMessage::PARAM_SET(ps) = f.message
                    {
                        let echo = PARAM_VALUE_DATA {
                            param_id: ps.param_id,
                            param_value: ps.param_value,
                            param_type: ps.param_type,
                            param_count: 3,
                            param_index: 2,
                        };
                        let header = MavHeader {
                            system_id: 1,
                            component_id: 1,
                            sequence: seq,
                        };
                        if let Ok(bytes) = encode_v2(header, &MavMessage::PARAM_VALUE(echo)) {
                            let _ = socket.send_to(&bytes, gcs).await;
                        }
                        return;
                    }
                }
            }
        });

        write_servo_params_with_progress(&cmd, &params, &writes, Some(&tx))
            .await
            .expect("servo write should succeed");
        let _ = responder.await;

        let mut updates = Vec::new();
        while let Ok(u) = rx.try_recv() {
            updates.push(u);
        }
        assert!(updates.contains(&ServoWriteUpdate::Row {
            channel: 9,
            status: ServoRowWriteStatus::Ok,
        }));
        assert!(updates.contains(&ServoWriteUpdate::Finished));
    }
}
