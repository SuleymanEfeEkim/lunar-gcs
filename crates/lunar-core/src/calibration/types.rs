//! Common types, events, and error definitions for calibration flows (SPEC 2.8).

use mavlink::dialects::ardupilotmega::{MavAutopilot, MavType};
use serde::{Deserialize, Serialize};

use crate::connection::VehicleIdentity;

/// Returns `true` if `id` is an ArduCopter multirotor/helicopter autopilot.
pub fn is_arducopter_identity(id: &VehicleIdentity) -> bool {
    id.autopilot == MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA
        && matches!(
            id.mav_type,
            MavType::MAV_TYPE_QUADROTOR
                | MavType::MAV_TYPE_COAXIAL
                | MavType::MAV_TYPE_HELICOPTER
                | MavType::MAV_TYPE_HEXAROTOR
                | MavType::MAV_TYPE_OCTOROTOR
                | MavType::MAV_TYPE_TRICOPTER
                | MavType::MAV_TYPE_DODECAROTOR
        )
}

pub const ACCEL_POS_LEVEL: u32 = 1;
pub const ACCEL_POS_LEFT: u32 = 2;
pub const ACCEL_POS_RIGHT: u32 = 3;
pub const ACCEL_POS_NOSEDOWN: u32 = 4;
pub const ACCEL_POS_NOSEUP: u32 = 5;
pub const ACCEL_POS_BACK: u32 = 6;
pub const ACCEL_POS_SUCCESS: u32 = 16777215; // 0xFFFFFF
pub const ACCEL_POS_FAILED: u32 = 16777216; // 0x1000000

pub fn accel_pos_name(pos: u32) -> &'static str {
    match pos {
        ACCEL_POS_LEVEL => "Level",
        ACCEL_POS_LEFT => "Left",
        ACCEL_POS_RIGHT => "Right",
        ACCEL_POS_NOSEDOWN => "NoseDown",
        ACCEL_POS_NOSEUP => "NoseUp",
        ACCEL_POS_BACK => "Back",
        ACCEL_POS_SUCCESS => "Success",
        ACCEL_POS_FAILED => "Failed",
        _ => "Unknown",
    }
}

pub fn accel_pos_name_tr(pos: u32) -> &'static str {
    use crate::lang::pick;
    match pos {
        ACCEL_POS_LEVEL => pick("Düz (Yatay)", "Level"),
        ACCEL_POS_LEFT => pick("Sol Yan", "Left Side"),
        ACCEL_POS_RIGHT => pick("Sağ Yan", "Right Side"),
        ACCEL_POS_NOSEDOWN => pick("Burun Aşağı", "Nose Down"),
        ACCEL_POS_NOSEUP => pick("Burun Yukarı", "Nose Up"),
        ACCEL_POS_BACK => pick("Sırtüstü (Ters)", "On Back"),
        ACCEL_POS_SUCCESS => pick("Başarılı", "Success"),
        ACCEL_POS_FAILED => pick("Başarısız", "Failed"),
        _ => pick("Bilinmeyen Pozisyon", "Unknown Position"),
    }
}

pub const MAG_CAL_NOT_STARTED: u8 = 0;
pub const MAG_CAL_WAITING_TO_START: u8 = 1;
pub const MAG_CAL_RUNNING_STEP_ONE: u8 = 2;
pub const MAG_CAL_RUNNING_STEP_TWO: u8 = 3;
pub const MAG_CAL_SUCCESS: u8 = 4;
pub const MAG_CAL_FAILED: u8 = 5;
pub const MAG_CAL_BAD_ORIENTATION: u8 = 6;
pub const MAG_CAL_BAD_RADIUS: u8 = 7;

#[derive(Debug)]
pub enum CalibrationError {
    NoVehicle,
    AlreadyInProgress,
    Rejected(String),
    Timeout,
    InvalidState(String),
    PreconditionFailed(String),
    InvalidInput(String),
    Link(crate::link::LinkError),
    Command(crate::command::CommandError),
}

impl std::fmt::Display for CalibrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::lang::pick;
        match self {
            Self::NoVehicle => f.write_str(pick("Araç bağlı değil", "No vehicle connected")),
            Self::AlreadyInProgress => f.write_str(pick(
                "Kalibrasyon işlemi zaten devam ediyor",
                "Calibration is already in progress",
            )),
            Self::Rejected(s) => write!(
                f,
                "{}: {s}",
                pick(
                    "Komut araç tarafından reddedildi",
                    "Command rejected by vehicle"
                )
            ),
            Self::Timeout => f.write_str(pick(
                "Zaman aşımı (araç yanıt vermedi)",
                "Timeout (vehicle did not respond)",
            )),
            Self::InvalidState(s) => write!(f, "{}: {s}", pick("Geçersiz durum", "Invalid state")),
            Self::PreconditionFailed(s) => {
                write!(f, "{}: {s}", pick("Güvenlik engeli", "Safety check failed"))
            }
            Self::InvalidInput(s) => {
                write!(
                    f,
                    "{}: {s}",
                    pick("Geçersiz parametre", "Invalid parameter")
                )
            }
            Self::Link(e) => write!(f, "{}: {e}", pick("Link hatası", "Link error")),
            Self::Command(e) => write!(f, "{}: {e}", pick("Komut hatası", "Command error")),
        }
    }
}

impl std::error::Error for CalibrationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Link(e) => Some(e),
            Self::Command(e) => Some(e),
            _ => None,
        }
    }
}

impl From<crate::link::LinkError> for CalibrationError {
    fn from(err: crate::link::LinkError) -> Self {
        Self::Link(err)
    }
}

impl From<crate::command::CommandError> for CalibrationError {
    fn from(err: crate::command::CommandError) -> Self {
        Self::Command(err)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RcMinMaxTrim {
    pub min: Vec<u16>,
    pub max: Vec<u16>,
    pub trim: Vec<u16>,
}

impl Default for RcMinMaxTrim {
    fn default() -> Self {
        Self {
            min: vec![1500; 16],
            max: vec![1500; 16],
            trim: vec![1500; 16],
        }
    }
}

/// Events emitted during calibrations to notify UI and subscribers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CalibrationEvent {
    AccelPosRequested {
        pos: u32,
        pos_name: String,
        pos_name_tr: String,
    },
    AccelComplete {
        success: bool,
        message: String,
    },
    CompassProgress {
        compass_id: u8,
        pct: u8,
        status: u8,
    },
    CompassReport {
        compass_id: u8,
        fitness: f32,
        status: u8,
        autosaved: bool,
    },
    CompassComplete {
        success: bool,
        reboot_required: bool,
    },
    CompassMotStatus {
        throttle_pct: f32,
        current_a: f32,
        interference_pct: u16,
        comp_x: f32,
        comp_y: f32,
        comp_z: f32,
    },
    RcChannelsRaw {
        channels: Vec<u16>,
        rssi: u8,
    },
    RcCalProgress {
        min: Vec<u16>,
        max: Vec<u16>,
        trim: Vec<u16>,
    },
    SimpleCalComplete {
        kind: String,
        success: bool,
        message: String,
    },
    MotorTestComplete {
        motor: u8,
        success: bool,
        message: String,
    },
}
