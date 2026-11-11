//! Common types, events, and error definitions for calibration flows (SPEC 2.8).

use serde::{Deserialize, Serialize};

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
    match pos {
        ACCEL_POS_LEVEL => "Düz (Yatay)",
        ACCEL_POS_LEFT => "Sol Yan",
        ACCEL_POS_RIGHT => "Sağ Yan",
        ACCEL_POS_NOSEDOWN => "Burun Aşağı",
        ACCEL_POS_NOSEUP => "Burun Yukarı",
        ACCEL_POS_BACK => "Sırtüstü (Ters)",
        ACCEL_POS_SUCCESS => "Başarılı",
        ACCEL_POS_FAILED => "Başarısız",
        _ => "Bilinmeyen Pozisyon",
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

#[derive(Debug, thiserror::Error)]
pub enum CalibrationError {
    #[error("Araç bağlı değil")]
    NoVehicle,
    #[error("Kalibrasyon işlemi zaten devam ediyor")]
    AlreadyInProgress,
    #[error("Komut araç tarafından reddedildi: {0}")]
    Rejected(String),
    #[error("Zaman aşımı (araç yanıt vermedi)")]
    Timeout,
    #[error("Geçersiz durum: {0}")]
    InvalidState(String),
    #[error("Güvenlik engeli: {0}")]
    PreconditionFailed(String),
    #[error("Geçersiz parametre: {0}")]
    InvalidInput(String),
    #[error("Link hatası: {0}")]
    Link(#[from] crate::link::LinkError),
    #[error("Komut hatası: {0}")]
    Command(#[from] crate::command::CommandError),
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
