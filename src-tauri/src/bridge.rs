//! Rust ↔ UI bridge for the live connection (SPEC 3).
//!
//! The UI calls `connect` with a [`Channel`] and receives [`UiEvent`]s. Every value in an event
//! comes from a real vehicle message; fields stay `null` until the matching message arrives.
//!
//! TS mirror: `ui/src/lib/telemetry.ts` (hand-written for now; generated with ts-rs/specta later).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use lunar_core::command::{CommandClient, CommandError};
use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
use lunar_core::link::{
    LinkConfig, LinkOptions, LinkStats, MavMessage, RejectReason, Signature, usb_ids,
};
use lunar_core::security::arm_gate::ArmBlocker;
use lunar_core::security::{KeyStore, Signer, SigningKey};
use lunar_core::vehicle::copter_mode_name;
use serde::Serialize;
use tauri::async_runtime::JoinHandle;
use tauri::ipc::Channel;

/// UI error contract (SPEC 3): Turkish message for the user + technical detail.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiError {
    pub code: &'static str,
    pub message_tr: String,
    pub detail: String,
}

impl UiError {
    fn new(code: &'static str, message_tr: impl Into<String>, detail: impl ToString) -> Self {
        Self {
            code,
            message_tr: message_tr.into(),
            detail: detail.to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Telemetry {
    pub system_id: Option<u8>,
    pub armed: Option<bool>,
    pub custom_mode: Option<u32>,
    pub mode_name: Option<&'static str>,
    pub heartbeat_signature: Option<&'static str>,
    pub roll_deg: Option<f32>,
    pub pitch_deg: Option<f32>,
    pub yaw_deg: Option<f32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt_rel_m: Option<f32>,
    pub heading_deg: Option<f32>,
    pub groundspeed_ms: Option<f32>,
    pub climb_ms: Option<f32>,
    pub gps_fix: Option<String>,
    pub satellites: Option<u8>,
    pub hdop: Option<f32>,
    pub battery_voltage_v: Option<f32>,
    pub battery_current_a: Option<f32>,
    pub battery_remaining_pct: Option<i8>,
    pub home_lat: Option<f64>,
    pub home_lon: Option<f64>,
    pub home_alt_m: Option<f32>,
    /// Worst of the EKF_STATUS_REPORT variances (velocity, pos horiz/vert, compass, terrain).
    pub ekf_variance_max: Option<f32>,
    /// Raw EKF_STATUS_REPORT flags (ESTIMATOR_STATUS_FLAGS bits).
    pub ekf_flags: Option<u16>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiLinkStats {
    pub rx_packets: u64,
    pub tx_packets: u64,
    pub lost_packets: u64,
    pub loss_percent: f32,
    pub rx_bytes_per_sec: f32,
    pub rejected_unsigned: u64,
    pub rejected_bad_signature: u64,
    pub rejected_mavlink1: u64,
}

impl From<LinkStats> for UiLinkStats {
    fn from(s: LinkStats) -> Self {
        Self {
            rx_packets: s.rx_packets,
            tx_packets: s.tx_packets,
            lost_packets: s.lost_packets,
            loss_percent: s.loss_percent,
            rx_bytes_per_sec: s.rx_bytes_per_sec,
            rejected_unsigned: s.rejected_unsigned,
            rejected_bad_signature: s.rejected_bad_signature,
            rejected_mavlink1: s.rejected_mavlink1,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UiEvent {
    LinkOpened {
        link: String,
        signing: bool,
        key_fingerprint: Option<String>,
    },
    LinkClosed {
        reason: Option<String>,
    },
    VehicleConnected {
        system_id: u8,
        vehicle_type: String,
        autopilot: String,
    },
    VehicleLost {
        system_id: u8,
        silent_for_s: f32,
    },
    Telemetry(Telemetry),
    Stats(UiLinkStats),
    SecurityAlert {
        system_id: u32,
        component_id: u8,
        /// "unsigned" | "badSignature" | "mavlink1"
        reason: &'static str,
        count: u64,
        message_id: u32,
    },
    Security {
        kind: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        system_id: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        component_id: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message_id: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        command: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        count: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        from_name: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to_name: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        expected: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        loss_percent: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        rssi: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        remrssi: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        noise: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        remnoise: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        radio_reason: Option<&'static str>,
    },
    StatusText {
        /// 0 = emergency … 7 = debug (MAV_SEVERITY)
        severity: u8,
        text: String,
    },
    ParamProgress {
        received: u16,
        total: u16,
    },
    ParamPullComplete {
        total: u16,
    },
    ParamPullIncomplete {
        missing: Vec<u16>,
    },
    ParamChanged {
        name: String,
        old: Option<f64>,
        new: f64,
        source: &'static str,
        is_protected: bool,
    },
    ExternalParamChange {
        name: String,
        is_protected: bool,
    },
    MissionProgress {
        mission_type: u8,
        is_upload: bool,
        done: u16,
        total: u16,
    },
    MissionCurrent {
        seq: u16,
    },
    MissionItemReached {
        seq: u16,
    },
    CalibAccelPosRequested {
        pos: u32,
        pos_name: String,
        pos_name_tr: String,
    },
    CalibAccelComplete {
        success: bool,
        message: String,
    },
    CalibCompassProgress {
        compass_id: u8,
        pct: u8,
        status: u8,
    },
    CalibCompassReport {
        compass_id: u8,
        fitness: f32,
        status: u8,
        autosaved: bool,
    },
    CalibCompassComplete {
        success: bool,
        reboot_required: bool,
    },
    CalibRcChannels {
        channels: Vec<u16>,
        rssi: u8,
    },
    CalibRcProgress {
        min: Vec<u16>,
        max: Vec<u16>,
        trim: Vec<u16>,
    },
    CalibSimpleComplete {
        kind: String,
        success: bool,
        message: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyInfo {
    pub name: String,
    pub fingerprint: String,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PortInfo {
    pub name: String,
    pub autopilot: Option<&'static str>,
    pub product: Option<String>,
    pub kind: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiParam {
    pub name: String,
    pub value: f64,
    pub raw_f32: f32,
    pub param_type: u8,
    pub index: u16,
    pub is_protected: bool,
    pub metadata: Option<lunar_core::params::ParamMetadata>,
}

/// The active connection state, in-flight commands, and dev settings.
pub struct BridgeState {
    task: Mutex<Option<JoinHandle<()>>>,
    commands: Mutex<Option<CommandClient>>,
    params: Mutex<Option<lunar_core::params::ParamClient>>,
    missions: Mutex<Option<lunar_core::mission::MissionClient>>,
    calibrations: Mutex<Option<lunar_core::calibration::CalibrationClient>>,
    logs: Mutex<Option<lunar_core::logs::LogClient>>,
    inspector: Mutex<Option<lunar_core::connection::InspectorClient>>,
    plugin_host: Mutex<lunar_plugin_host::PluginHost>,
    pub video: lunar_video::VideoManager,
    allow_blocked_arm: AtomicBool,
    connected_link: Mutex<Option<LinkConfig>>,
    detected_board_id: Mutex<Option<u32>>,
}

impl Default for BridgeState {
    fn default() -> Self {
        Self {
            task: Mutex::new(None),
            commands: Mutex::new(None),
            params: Mutex::new(None),
            missions: Mutex::new(None),
            calibrations: Mutex::new(None),
            logs: Mutex::new(None),
            inspector: Mutex::new(None),
            plugin_host: Mutex::new(lunar_plugin_host::PluginHost::new()),
            video: lunar_video::VideoManager::new(),
            allow_blocked_arm: AtomicBool::new(false),
            connected_link: Mutex::new(None),
            detected_board_id: Mutex::new(None),
        }
    }
}

impl BridgeState {
    pub fn is_usb_link(&self) -> bool {
        let guard = self
            .connected_link
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match guard.as_ref() {
            Some(LinkConfig::Serial { port, .. }) => {
                let ports = usb_ids::list_serial_ports();
                if let Some(desc) = ports.iter().find(|p| p.name == *port) {
                    desc.kind == usb_ids::PortClassification::Autopilot
                } else {
                    let lower = port.to_lowercase();
                    lower.contains("com") || lower.contains("ttyacm")
                }
            }
            _ => false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn replace(
        &self,
        task: Option<JoinHandle<()>>,
        commands: Option<CommandClient>,
        params: Option<lunar_core::params::ParamClient>,
        missions: Option<lunar_core::mission::MissionClient>,
        calibrations: Option<lunar_core::calibration::CalibrationClient>,
        logs: Option<lunar_core::logs::LogClient>,
        inspector: Option<lunar_core::connection::InspectorClient>,
    ) {
        let mut guard = self
            .task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(old) = guard.take() {
            old.abort();
        }
        *guard = task;

        let has_commands = commands.is_some();
        let mut cmd_guard = self
            .commands
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *cmd_guard = commands;

        let mut param_guard = self
            .params
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *param_guard = params;

        let mut mission_guard = self
            .missions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *mission_guard = missions;

        let mut calib_guard = self
            .calibrations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *calib_guard = calibrations;

        let mut log_guard = self
            .logs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *log_guard = logs;

        let mut insp_guard = self
            .inspector
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *insp_guard = inspector;

        if !has_commands {
            let mut link_guard = self
                .connected_link
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *link_guard = None;
            let mut board_guard = self
                .detected_board_id
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *board_guard = None;
        }
    }
}

fn strip_prefix(debug: String, prefix: &str) -> String {
    debug
        .strip_prefix(prefix)
        .map(str::to_owned)
        .unwrap_or(debug)
}

fn signature_name(s: Signature) -> &'static str {
    match s {
        Signature::None => "none",
        Signature::Verified => "verified",
        Signature::Unverified => "unverified",
    }
}

fn reason_name(r: RejectReason) -> &'static str {
    match r {
        RejectReason::Unsigned => "unsigned",
        RejectReason::BadSignature => "badSignature",
        RejectReason::MavlinkV1 => "mavlink1",
    }
}

fn get_client(state: &BridgeState) -> Result<CommandClient, UiError> {
    state
        .commands
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .cloned()
        .ok_or_else(|| UiError::new("noVehicle", "Bağlı araç yok", "no active connection"))
}

fn get_params(state: &BridgeState) -> Result<lunar_core::params::ParamClient, UiError> {
    state
        .params
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .cloned()
        .ok_or_else(|| UiError::new("noVehicle", "Bağlı araç yok", "no active connection"))
}

fn get_missions(state: &BridgeState) -> Result<lunar_core::mission::MissionClient, UiError> {
    state
        .missions
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .cloned()
        .ok_or_else(|| UiError::new("noVehicle", "Bağlı araç yok", "no active connection"))
}

fn get_calibrations(
    state: &BridgeState,
) -> Result<lunar_core::calibration::CalibrationClient, UiError> {
    state
        .calibrations
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .cloned()
        .ok_or_else(|| UiError::new("noVehicle", "Bağlı araç yok", "no active connection"))
}

fn map_link_error(err: &lunar_core::link::LinkError) -> UiError {
    match err {
        lunar_core::link::LinkError::Io(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            UiError::new(
                "portBusy",
                "Bu port başka bir program tarafından kullanılıyor (Mission Planner veya başka bir GCS açık olabilir). Farklı bir port seçin.",
                e.to_string(),
            )
        }
        lunar_core::link::LinkError::Io(e) => {
            UiError::new("linkIo", "Giriş/çıkış (I/O) bağlantı hatası", e.to_string())
        }
        lunar_core::link::LinkError::InvalidAddress(addr) => {
            UiError::new("invalidAddress", "Geçersiz bağlantı adresi", addr)
        }
        lunar_core::link::LinkError::ConnectTimeout(addr) => {
            UiError::new("connectTimeout", "Bağlantı zaman aşımına uğradı", addr)
        }
        lunar_core::link::LinkError::Serial(e) => {
            let lower = e.to_lowercase();
            if lower.contains("access is denied")
                || lower.contains("permission denied")
                || lower.contains("os error 5")
                || lower.contains("ebusy")
                || lower.contains("eacces")
                || lower.contains("device or resource busy")
            {
                let port = e.split(':').next().unwrap_or("Port").trim();
                UiError::new(
                    "portBusy",
                    format!(
                        "{port} başka bir program tarafından kullanılıyor (Mission Planner açık olabilir)"
                    ),
                    e,
                )
            } else {
                UiError::new("serialError", format!("Seri port hatası: {e}"), e)
            }
        }
        lunar_core::link::LinkError::Closed => {
            UiError::new("linkClosed", "Bağlantı koptu veya kapandı", "link closed")
        }
        lunar_core::link::LinkError::Encode(e) => {
            UiError::new("encodeError", "Mesaj kodlama hatası", e)
        }
    }
}

fn map_mission_error(err: lunar_core::mission::MissionError) -> UiError {
    match err {
        lunar_core::mission::MissionError::AckError(reason) => UiError::new(
            "ackError",
            format!("Araç işlemi reddetti: {reason}"),
            reason,
        ),
        lunar_core::mission::MissionError::Timeout => UiError::new(
            "timeout",
            "Araç yanıt vermedi (zaman aşımı)",
            "mission operation timed out",
        ),
        lunar_core::mission::MissionError::NoVehicle => {
            UiError::new("noVehicle", "Bağlı araç yok", "no vehicle connected")
        }
        lunar_core::mission::MissionError::LinkClosed => {
            UiError::new("linkClosed", "Bağlantı koptu veya kapandı", "link closed")
        }
        lunar_core::mission::MissionError::AlreadyInProgress(t) => UiError::new(
            "alreadyInProgress",
            format!("Görev aktarımı zaten devam ediyor ({t:?})"),
            format!("{t:?}"),
        ),
        lunar_core::mission::MissionError::InvalidItem(msg) => {
            UiError::new("invalidItem", format!("Geçersiz görev öğesi: {msg}"), msg)
        }
        lunar_core::mission::MissionError::Validation(msg) => {
            UiError::new("validationFailed", msg.clone(), msg)
        }
        lunar_core::mission::MissionError::Link(e) => map_link_error(&e),
    }
}

fn map_plan_error(err: lunar_core::mission::PlanError) -> UiError {
    UiError::new("planError", err.to_string(), err.to_string())
}

fn map_param_error(err: lunar_core::params::ParamError) -> UiError {
    match err {
        lunar_core::params::ParamError::NotFound(name) => {
            UiError::new("notFound", format!("'{name}' parametresi bulunamadı"), name)
        }
        lunar_core::params::ParamError::ProtectedWithoutConfirm(name) => UiError::new(
            "protectedWithoutConfirm",
            format!("'{name}' kritik bir parametredir, yazmak için onay kutusunu işaretleyin"),
            name,
        ),
        lunar_core::params::ParamError::InvalidValue { name, reason } => UiError::new(
            "invalidValue",
            format!("'{name}' için geçersiz değer: {reason}"),
            reason,
        ),
        lunar_core::params::ParamError::Mismatch {
            name,
            requested,
            actual,
        } => UiError::new(
            "mismatch",
            format!(
                "'{name}' için yazılan değer doğrulanamadı (istenen: {requested}, okunan: {actual})"
            ),
            format!("requested {requested}, actual {actual}"),
        ),
        lunar_core::params::ParamError::Timeout(name) => UiError::new(
            "timeout",
            format!("'{name}' parametresi için araç yanıt vermedi (zaman aşımı)"),
            name,
        ),
        lunar_core::params::ParamError::NoVehicle => {
            UiError::new("noVehicle", "Bağlı araç yok", "no vehicle connected")
        }
        lunar_core::params::ParamError::LinkClosed => {
            UiError::new("linkClosed", "Bağlantı koptu veya kapandı", "link closed")
        }
        lunar_core::params::ParamError::PullInProgress => UiError::new(
            "pullInProgress",
            "Parametre indirme işlemi zaten devam ediyor",
            "pull in progress",
        ),
        lunar_core::params::ParamError::PullTimeout => UiError::new(
            "pullTimeout",
            "Parametre indirme zaman aşımına uğradı (araç yanıt vermedi)",
            "pull timeout",
        ),
    }
}

fn map_cmd_error(err: CommandError) -> UiError {
    match err {
        CommandError::Rejected { result, reasons } => {
            let detail = if reasons.is_empty() {
                format!("{result:?}")
            } else {
                format!("{result:?}: {}", reasons.join("; "))
            };
            let message_tr = if reasons.is_empty() {
                "Araç reddetti".to_string()
            } else {
                format!("Araç reddetti: {}", reasons.join(", "))
            };
            UiError::new("rejected", message_tr, detail)
        }
        CommandError::Timeout => UiError::new(
            "timeout",
            "Araç yanıt vermedi (zaman aşımı)",
            "command timed out with no ACK",
        ),
        CommandError::NoVehicle => {
            UiError::new("noVehicle", "Bağlı araç yok", "no vehicle connected")
        }
        CommandError::Blocked(blockers) => {
            let tr_reasons: Vec<&'static str> = blockers
                .iter()
                .map(|b| match b {
                    ArmBlocker::UnsignedLink => "İmzasız bağlantı (link signing kapalı)",
                    ArmBlocker::VehicleNotSigning => "Araç imzalamıyor (doğrulanmış imza yok)",
                    ArmBlocker::Mavlink1Link => "MAVLink 1 trafiği tespit edildi",
                    ArmBlocker::ForeignGcsActive => {
                        "Son 30 sn içinde yabancı GCS veya yetkisiz komut tespit edildi"
                    }
                    ArmBlocker::LinkDegraded => "Bağlantı kalitesi bozuk (yüksek paket kaybı)",
                    ArmBlocker::ParamsNotLoaded => "Parametreler henüz yüklenmedi",
                    ArmBlocker::FailsafeMisconfigured => {
                        "Kritik failsafe ayarları hatalı veya devre dışı"
                    }
                })
                .collect();
            UiError::new(
                "blocked",
                format!("Arm engellendi: {}", tr_reasons.join(", ")),
                format!("{blockers:?}"),
            )
        }
        CommandError::InvalidInput(msg) => {
            UiError::new("invalidInput", format!("Geçersiz parametre: {msg}"), msg)
        }
        CommandError::PreconditionFailed(msg) => {
            let tr = match msg.as_str() {
                "vehicle must be armed before takeoff" => {
                    "Kalkış için araç önce arm edilmeli".to_string()
                }
                "vehicle must be in GUIDED mode for takeoff" => {
                    "Kalkış için GUIDED modunda olmalı".to_string()
                }
                "vehicle must be armed before starting mission" => {
                    "Görevi başlatmak için araç önce arm edilmeli".to_string()
                }
                "vehicle must be disarmed before reboot" => {
                    "Yeniden başlatmak için araç önce disarm edilmeli".to_string()
                }
                _ => msg.clone(),
            };
            UiError::new("preconditionFailed", tr, msg)
        }
        CommandError::Link(err) => map_link_error(&err),
    }
}

#[tauri::command]
pub fn list_signing_keys() -> Result<Vec<KeyInfo>, UiError> {
    let store = KeyStore::default_location();
    let names = store
        .list()
        .map_err(|e| UiError::new("keys", "Anahtar klasörü okunamadı", e))?;
    Ok(names
        .into_iter()
        .filter_map(|name| {
            let fingerprint = store.load(&name).ok()?.fingerprint();
            Some(KeyInfo { name, fingerprint })
        })
        .collect())
}

#[tauri::command]
pub fn create_signing_key(name: String, passphrase: Option<String>) -> Result<KeyInfo, UiError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(UiError::new(
            "invalidName",
            "Anahtar adı boş olamaz",
            "empty key name",
        ));
    }
    let key = match passphrase.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(p) => SigningKey::from_passphrase(p.trim())
            .map_err(|e| UiError::new("keyGen", "Paroladan anahtar üretilemedi", e))?,
        None => SigningKey::generate()
            .map_err(|e| UiError::new("keyGen", "Rastgele anahtar üretilemedi", e))?,
    };
    let store = KeyStore::default_location();
    store
        .save(name, &key, false)
        .map_err(|e| UiError::new("keySave", format!("'{name}' anahtarı kaydedilemedi"), e))?;
    Ok(KeyInfo {
        name: name.to_string(),
        fingerprint: key.fingerprint(),
    })
}

#[tauri::command]
pub fn delete_signing_key(name: String) -> Result<(), UiError> {
    let name = name.trim();
    let store = KeyStore::default_location();
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return Err(UiError::new("invalidName", "Geçersiz anahtar adı", name));
    }
    let path = store.dir().join(format!("{name}.key"));
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| UiError::new("keyDelete", "Anahtar dosyası silinemedi", e))?;
    }
    Ok(())
}

#[tauri::command]
pub fn list_serial_ports() -> Vec<PortInfo> {
    usb_ids::list_serial_ports()
        .into_iter()
        .map(|p| PortInfo {
            name: p.name,
            autopilot: p.autopilot,
            product: p.product,
            kind: p.kind.as_str().to_string(),
            label: p.label,
        })
        .collect()
}

#[tauri::command]
pub fn disconnect(state: tauri::State<'_, BridgeState>) {
    state.replace(None, None, None, None, None, None, None);
}

#[tauri::command]
pub async fn connect(
    link: String,
    key_name: Option<String>,
    on_event: Channel<UiEvent>,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    state.replace(None, None, None, None, None, None, None);

    let config: LinkConfig = link
        .parse()
        .map_err(|e| UiError::new("address", "Bağlantı adresi geçersiz", e))?;
    let signer = match key_name.as_deref().filter(|s| !s.is_empty()) {
        Some(name) => {
            let key = KeyStore::default_location()
                .load(name)
                .map_err(|e| UiError::new("key", format!("'{name}' anahtarı yüklenemedi"), e))?;
            Some(Signer::new(&key, 0))
        }
        None => None,
    };
    let fingerprint = signer.as_ref().map(|s| s.fingerprint().to_owned());
    let allow_blocked_arm = state.allow_blocked_arm.load(Ordering::Relaxed);
    let conn = Connection::open_with(
        config.clone(),
        LinkOptions { signer },
        ConnectionOptions {
            allow_blocked_arm,
            auto_param_pull: true,
            ..ConnectionOptions::default()
        },
    )
    .await
    .map_err(|e| map_link_error(&e))?;

    let commands = conn.commands();
    let params = conn.params();
    let missions = conn.missions();
    let calibrations = conn.calibrations();
    let logs = conn.logs();
    let inspector = conn.inspector();

    let _ = on_event.send(UiEvent::LinkOpened {
        link: config.to_string(),
        signing: conn.is_signing(),
        key_fingerprint: fingerprint,
    });
    *state
        .connected_link
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(config.clone());
    let task = tauri::async_runtime::spawn(pump(conn, on_event));
    state.replace(
        Some(task),
        Some(commands),
        Some(params),
        Some(missions),
        Some(calibrations),
        Some(logs),
        Some(inspector),
    );
    Ok(())
}

#[tauri::command]
pub async fn cmd_arm(
    force: Option<bool>,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client
        .arm(force.unwrap_or(false))
        .await
        .map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_disarm(
    force: Option<bool>,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client
        .disarm(force.unwrap_or(false))
        .await
        .map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_set_mode(mode: u32, state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.set_mode(mode).await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_takeoff(alt: f32, state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.takeoff(alt).await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_land(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.land().await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_rtl(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.rtl().await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_goto(
    lat: f64,
    lon: f64,
    alt: f32,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.goto(lat, lon, alt).await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub fn set_allow_blocked_arm(allow: bool, state: tauri::State<'_, BridgeState>) {
    state.allow_blocked_arm.store(allow, Ordering::Relaxed);
    if let Ok(client) = get_client(&state) {
        client.set_allow_blocked_arm(allow);
    }
}

#[tauri::command]
pub fn get_allow_blocked_arm(state: tauri::State<'_, BridgeState>) -> bool {
    state.allow_blocked_arm.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn get_arm_blockers(state: tauri::State<'_, BridgeState>) -> Result<Vec<String>, UiError> {
    let client = get_client(&state)?;
    let blockers = client.arm_blockers();
    let tr_blockers = blockers
        .iter()
        .map(|b| match b {
            ArmBlocker::UnsignedLink => "İmzasız bağlantı (link signing kapalı)".to_string(),
            ArmBlocker::VehicleNotSigning => "Araç imzalamıyor (doğrulanmış imza yok)".to_string(),
            ArmBlocker::Mavlink1Link => "MAVLink 1 trafiği tespit edildi".to_string(),
            ArmBlocker::ForeignGcsActive => {
                "Son 30 sn içinde yabancı GCS veya yetkisiz komut tespit edildi".to_string()
            }
            ArmBlocker::LinkDegraded => "Bağlantı kalitesi bozuk (yüksek paket kaybı)".to_string(),
            ArmBlocker::ParamsNotLoaded => "Parametreler henüz tam olarak indirilmedi".to_string(),
            ArmBlocker::FailsafeMisconfigured => {
                "Kritik failsafe ayarları hatalı veya devre dışı".to_string()
            }
        })
        .collect();
    Ok(tr_blockers)
}

/// Forward connection events to the UI; telemetry is coalesced to 10 Hz, stats to 1 Hz.
async fn pump(mut conn: Connection, ui: Channel<UiEvent>) {
    let mut telemetry = Telemetry::default();
    let mut dirty = false;
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    let mut ticks: u32 = 0;
    let mut calib_rx = conn.calibrations().subscribe();

    loop {
        tokio::select! {
            Ok(calib_ev) = calib_rx.recv() => {
                let out = match calib_ev {
                    lunar_core::calibration::CalibrationEvent::AccelPosRequested {
                        pos,
                        pos_name,
                        pos_name_tr,
                    } => Some(UiEvent::CalibAccelPosRequested {
                        pos,
                        pos_name,
                        pos_name_tr,
                    }),
                    lunar_core::calibration::CalibrationEvent::AccelComplete {
                        success,
                        message,
                    } => Some(UiEvent::CalibAccelComplete { success, message }),
                    lunar_core::calibration::CalibrationEvent::CompassProgress {
                        compass_id,
                        pct,
                        status,
                    } => Some(UiEvent::CalibCompassProgress {
                        compass_id,
                        pct,
                        status,
                    }),
                    lunar_core::calibration::CalibrationEvent::CompassReport {
                        compass_id,
                        fitness,
                        status,
                        autosaved,
                    } => Some(UiEvent::CalibCompassReport {
                        compass_id,
                        fitness,
                        status,
                        autosaved,
                    }),
                    lunar_core::calibration::CalibrationEvent::CompassComplete {
                        success,
                        reboot_required,
                    } => Some(UiEvent::CalibCompassComplete {
                        success,
                        reboot_required,
                    }),
                    lunar_core::calibration::CalibrationEvent::RcChannelsRaw {
                        channels,
                        rssi,
                    } => Some(UiEvent::CalibRcChannels { channels, rssi }),
                    lunar_core::calibration::CalibrationEvent::RcCalProgress {
                        min,
                        max,
                        trim,
                    } => Some(UiEvent::CalibRcProgress { min, max, trim }),
                    lunar_core::calibration::CalibrationEvent::SimpleCalComplete {
                        kind,
                        success,
                        message,
                    } => Some(UiEvent::CalibSimpleComplete {
                        kind,
                        success,
                        message,
                    }),
                    lunar_core::calibration::CalibrationEvent::MotorTestComplete {
                        motor,
                        success,
                        message,
                    } => Some(UiEvent::CalibSimpleComplete {
                        kind: format!("motor_{motor}"),
                        success,
                        message,
                    }),
                };
                if let Some(out) = out && ui.send(out).is_err() {
                    return;
                }
            }
            ev = conn.next_event() => {
                let Some(ev) = ev else { break };
                let out = match ev {
                    ConnectionEvent::VehicleConnected(v) => Some(UiEvent::VehicleConnected {
                        system_id: v.system_id,
                        vehicle_type: strip_prefix(format!("{:?}", v.mav_type), "MAV_TYPE_"),
                        autopilot: strip_prefix(format!("{:?}", v.autopilot), "MAV_AUTOPILOT_"),
                    }),
                    ConnectionEvent::VehicleLost { system_id, silent_for } => Some(UiEvent::VehicleLost {
                        system_id,
                        silent_for_s: silent_for.as_secs_f32(),
                    }),
                    ConnectionEvent::SecurityAlert(a) => Some(UiEvent::SecurityAlert {
                        system_id: a.system_id,
                        component_id: a.component_id,
                        reason: reason_name(a.reason),
                        count: a.count,
                        message_id: a.last_message_id,
                    }),
                    ConnectionEvent::Security(ev) => Some(match ev {
                        lunar_core::security::SecurityEvent::ForeignGcs {
                            system_id,
                            component_id,
                        } => UiEvent::Security {
                            kind: "foreignGcs",
                            system_id: Some(system_id),
                            component_id: Some(component_id),
                            message_id: None,
                            command: None,
                            count: None,
                            from: None,
                            to: None,
                            from_name: None,
                            to_name: None,
                            expected: None,
                            loss_percent: None,
                            rssi: None,
                            remrssi: None,
                            noise: None,
                            remnoise: None,
                            radio_reason: None,
                        },
                        lunar_core::security::SecurityEvent::ForeignCommand {
                            system_id,
                            component_id,
                            message_id,
                            command,
                            count,
                        } => UiEvent::Security {
                            kind: "foreignCommand",
                            system_id: Some(system_id),
                            component_id: Some(component_id),
                            message_id: Some(message_id),
                            command,
                            count: Some(count),
                            from: None,
                            to: None,
                            from_name: None,
                            to_name: None,
                            expected: None,
                            loss_percent: None,
                            rssi: None,
                            remrssi: None,
                            noise: None,
                            remnoise: None,
                            radio_reason: None,
                        },
                        lunar_core::security::SecurityEvent::ModeChanged { from, to, expected } => {
                            UiEvent::Security {
                                kind: "modeChanged",
                                system_id: None,
                                component_id: None,
                                message_id: None,
                                command: None,
                                count: None,
                                from: Some(from),
                                to: Some(to),
                                from_name: copter_mode_name(from),
                                to_name: copter_mode_name(to),
                                expected: Some(expected),
                                loss_percent: None,
                                rssi: None,
                                remrssi: None,
                                noise: None,
                                remnoise: None,
                                radio_reason: None,
                            }
                        }
                        lunar_core::security::SecurityEvent::LinkDegraded { loss_percent } => {
                            UiEvent::Security {
                                kind: "linkDegraded",
                                system_id: None,
                                component_id: None,
                                message_id: None,
                                command: None,
                                count: None,
                                from: None,
                                to: None,
                                from_name: None,
                                to_name: None,
                                expected: None,
                                loss_percent: Some(loss_percent),
                                rssi: None,
                                remrssi: None,
                                noise: None,
                                remnoise: None,
                                radio_reason: None,
                            }
                        }
                        lunar_core::security::SecurityEvent::LinkRecovered => UiEvent::Security {
                            kind: "linkRecovered",
                            system_id: None,
                            component_id: None,
                            message_id: None,
                            command: None,
                            count: None,
                            from: None,
                            to: None,
                            from_name: None,
                            to_name: None,
                            expected: None,
                            loss_percent: None,
                            rssi: None,
                            remrssi: None,
                            noise: None,
                            remnoise: None,
                            radio_reason: None,
                        },
                        lunar_core::security::SecurityEvent::RadioInterference {
                            rssi,
                            remrssi,
                            noise,
                            remnoise,
                            reason,
                        } => UiEvent::Security {
                            kind: "radioInterference",
                            system_id: None,
                            component_id: None,
                            message_id: None,
                            command: None,
                            count: None,
                            from: None,
                            to: None,
                            from_name: None,
                            to_name: None,
                            expected: None,
                            loss_percent: None,
                            rssi: Some(rssi),
                            remrssi: Some(remrssi),
                            noise: Some(noise),
                            remnoise: Some(remnoise),
                            radio_reason: Some(match reason {
                                lunar_core::security::RadioReason::LowMargin => "lowMargin",
                                lunar_core::security::RadioReason::RssiDrop => "rssiDrop",
                            }),
                        },
                    }),
                    ConnectionEvent::Param(param_ev) => match param_ev {
                        lunar_core::params::ParamEvent::Progress { received, total } => {
                            Some(UiEvent::ParamProgress { received, total })
                        }
                        lunar_core::params::ParamEvent::PullComplete { total } => {
                            Some(UiEvent::ParamPullComplete { total })
                        }
                        lunar_core::params::ParamEvent::PullIncomplete { missing } => {
                            Some(UiEvent::ParamPullIncomplete { missing })
                        }
                        lunar_core::params::ParamEvent::ParamChanged {
                            name,
                            old,
                            new,
                            source,
                        } => Some(UiEvent::ParamChanged {
                            is_protected: lunar_core::params::is_protected(&name),
                            name,
                            old,
                            new,
                            source: match source {
                                lunar_core::params::ParamChangeSource::Ours => "ours",
                                lunar_core::params::ParamChangeSource::External => "external",
                            },
                        }),
                        lunar_core::params::ParamEvent::ExternalParamChange {
                            name,
                            is_protected,
                        } => Some(UiEvent::ExternalParamChange { name, is_protected }),
                    },
                    ConnectionEvent::Mission(mission_ev) => match mission_ev {
                        lunar_core::mission::MissionEvent::Progress(p) => {
                            Some(UiEvent::MissionProgress {
                                mission_type: p.mission_type,
                                is_upload: p.is_upload,
                                done: p.done,
                                total: p.total,
                            })
                        }
                        lunar_core::mission::MissionEvent::Current { seq } => {
                            Some(UiEvent::MissionCurrent { seq })
                        }
                        lunar_core::mission::MissionEvent::ItemReached { seq } => {
                            Some(UiEvent::MissionItemReached { seq })
                        }
                    },
                    ConnectionEvent::LinkClosed => {
                        let _ = ui.send(UiEvent::LinkClosed { reason: Some("transport closed".into()) });
                        return;
                    }
                    ConnectionEvent::Message(frame) => {
                        dirty |= apply(&mut telemetry, &frame);
                        match &frame.message {
                            MavMessage::STATUSTEXT(t) => Some(UiEvent::StatusText {
                                severity: t.severity as u8,
                                text: t.text.iter().take_while(|&&b| b != 0).map(|&b| char::from(b)).collect(),
                            }),
                            _ => None,
                        }
                    }
                };
                if let Some(out) = out && ui.send(out).is_err() {
                    return;
                }
            }
            _ = tick.tick() => {
                ticks = ticks.wrapping_add(1);
                if dirty {
                    dirty = false;
                    if ui.send(UiEvent::Telemetry(telemetry.clone())).is_err() {
                        return;
                    }
                }
                if ticks.is_multiple_of(10) && ui.send(UiEvent::Stats(conn.stats().into())).is_err() {
                    return;
                }
            }
        }
    }
    let _ = ui.send(UiEvent::LinkClosed { reason: None });
}

/// Update the snapshot from one frame. Returns true if anything changed.
fn apply(t: &mut Telemetry, frame: &lunar_core::link::Frame) -> bool {
    let sysid = u8::try_from(frame.header.system_id).ok();
    if t.system_id.is_some() && t.system_id != sysid {
        return false;
    }
    match &frame.message {
        MavMessage::HEARTBEAT(hb) if hb.autopilot as u32 != 8 => {
            t.system_id = sysid;
            t.armed = Some(hb.base_mode.bits() & 0x80 != 0);
            t.custom_mode = Some(hb.custom_mode);
            t.mode_name = copter_mode_name(hb.custom_mode);
            t.heartbeat_signature = Some(signature_name(frame.signature));
        }
        MavMessage::ATTITUDE(a) => {
            t.roll_deg = Some(a.roll.to_degrees());
            t.pitch_deg = Some(a.pitch.to_degrees());
            t.yaw_deg = Some(a.yaw.to_degrees());
        }
        MavMessage::GLOBAL_POSITION_INT(p) => {
            t.lat = Some(f64::from(p.lat) / 1e7);
            t.lon = Some(f64::from(p.lon) / 1e7);
            t.alt_rel_m = Some(p.relative_alt as f32 / 1000.0);
            if p.hdg != u16::MAX {
                t.heading_deg = Some(f32::from(p.hdg) / 100.0);
            }
        }
        MavMessage::VFR_HUD(v) => {
            t.groundspeed_ms = Some(v.groundspeed);
            t.climb_ms = Some(v.climb);
        }
        MavMessage::GPS_RAW_INT(g) => {
            t.gps_fix = Some(strip_prefix(format!("{:?}", g.fix_type), "GPS_FIX_TYPE_"));
            t.satellites = (g.satellites_visible != u8::MAX).then_some(g.satellites_visible);
            t.hdop = (g.eph != u16::MAX).then(|| f32::from(g.eph) / 100.0);
        }
        MavMessage::SYS_STATUS(s) => {
            t.battery_voltage_v =
                (s.voltage_battery != u16::MAX).then(|| f32::from(s.voltage_battery) / 1000.0);
            t.battery_current_a =
                (s.current_battery >= 0).then(|| f32::from(s.current_battery) / 100.0);
            t.battery_remaining_pct = (s.battery_remaining >= 0).then_some(s.battery_remaining);
        }
        MavMessage::EKF_STATUS_REPORT(e) => {
            let worst = [
                e.velocity_variance,
                e.pos_horiz_variance,
                e.pos_vert_variance,
                e.compass_variance,
                e.terrain_alt_variance,
            ]
            .into_iter()
            .filter(|v| v.is_finite())
            .fold(0.0_f32, f32::max);
            t.ekf_variance_max = Some(worst);
            t.ekf_flags = Some(e.flags.bits());
        }
        MavMessage::HOME_POSITION(h) => {
            t.home_lat = Some(f64::from(h.latitude) / 1e7);
            t.home_lon = Some(f64::from(h.longitude) / 1e7);
            t.home_alt_m = Some(h.altitude as f32 / 1000.0);
        }
        _ => return false,
    }
    true
}

#[tauri::command]
pub async fn params_pull(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_params(&state)?;
    client.pull_all().await.map_err(map_param_error)
}

#[tauri::command]
pub async fn params_get_all(state: tauri::State<'_, BridgeState>) -> Result<Vec<UiParam>, UiError> {
    let client = get_params(&state)?;
    let all = client.get_all().await;
    let mut ui_params: Vec<UiParam> = all
        .into_values()
        .map(|p| {
            let is_protected = lunar_core::params::is_protected(&p.name);
            let metadata = lunar_core::params::metadata(&p.name).cloned();
            UiParam {
                name: p.name,
                value: p.value,
                raw_f32: p.raw_f32,
                param_type: p.param_type,
                index: p.index,
                is_protected,
                metadata,
            }
        })
        .collect();
    ui_params.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(ui_params)
}

#[tauri::command]
pub async fn params_set(
    name: String,
    value: f64,
    confirm_critical: bool,
    state: tauri::State<'_, BridgeState>,
) -> Result<UiParam, UiError> {
    let client = get_params(&state)?;
    let pv = client
        .set(&name, value, confirm_critical)
        .await
        .map_err(map_param_error)?;
    let is_protected = lunar_core::params::is_protected(&pv.name);
    let metadata = lunar_core::params::metadata(&pv.name).cloned();
    Ok(UiParam {
        name: pv.name,
        value: pv.value,
        raw_f32: pv.raw_f32,
        param_type: pv.param_type,
        index: pv.index,
        is_protected,
        metadata,
    })
}

#[tauri::command]
pub async fn params_failsafe_issues(
    state: tauri::State<'_, BridgeState>,
) -> Result<Vec<lunar_core::params::FailsafeIssue>, UiError> {
    let client = get_params(&state)?;
    Ok(client.failsafe_issues().await)
}

#[tauri::command]
pub fn params_status(
    state: tauri::State<'_, BridgeState>,
) -> Result<lunar_core::params::ParamPullStatus, UiError> {
    let client = get_params(&state)?;
    Ok(client.status())
}

#[tauri::command]
pub async fn params_diff(
    file_content: String,
    state: tauri::State<'_, BridgeState>,
) -> Result<Vec<lunar_core::params::ParamDiff>, UiError> {
    let client = get_params(&state)?;
    let file_params = lunar_core::params::parse_param_file(&file_content)
        .map_err(|e| UiError::new("parseError", "Parametre dosyası ayrıştırılamadı", e))?;
    let current = client.get_all_floats().await;
    Ok(lunar_core::params::diff_params(&current, &file_params))
}

#[tauri::command]
pub async fn params_diff_cache(
    state: tauri::State<'_, BridgeState>,
) -> Result<Vec<lunar_core::params::ParamDiff>, UiError> {
    let cmd_client = get_client(&state)?;
    let sysid = cmd_client
        .identity()
        .ok_or_else(|| UiError::new("noVehicle", "Bağlı araç yok", "no vehicle connected"))?
        .system_id;
    let cached_params = lunar_core::params::load_cache(sysid).map_err(|e| {
        UiError::new(
            "cacheError",
            "Önbellek dosyası okunamadı veya bulunamadı",
            e,
        )
    })?;
    let param_client = get_params(&state)?;
    let current = param_client.get_all_floats().await;
    Ok(lunar_core::params::diff_params(&current, &cached_params))
}

#[tauri::command]
pub async fn params_export_param_file(
    state: tauri::State<'_, BridgeState>,
) -> Result<String, UiError> {
    let client = get_params(&state)?;
    let current = client.get_all_floats().await;
    Ok(lunar_core::params::format_param_file(&current))
}

#[tauri::command]
pub async fn mission_upload(
    plan: String,
    confirm_far: Option<bool>,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_missions(&state)?;
    let plan_file = lunar_core::mission::PlanFile::from_json(&plan).map_err(map_plan_error)?;
    let (m_items, f_items, r_items) = plan_file.to_mission_items().map_err(map_plan_error)?;

    let mut fence_polys = Vec::new();
    let mut fence_circles = Vec::new();
    if let Some(fence) = &plan_file.geo_fence {
        for p in &fence.polygons {
            fence_polys.push(p.polygon.iter().map(|&[lat, lon]| (lat, lon)).collect());
        }
        for c in &fence.circles {
            fence_circles.push(((c.circle.center[0], c.circle.center[1]), c.circle.radius));
        }
    }

    let home = plan_file
        .mission
        .planned_home_position
        .map(|[lat, lon, alt]| (lat, lon, alt as f32));

    let issues = lunar_core::mission::validate_mission(
        &m_items,
        home.map(|(lat, lon, _)| (lat, lon)),
        &fence_polys,
        &fence_circles,
        false,
    );

    if let Some(danger) = issues
        .iter()
        .find(|i| i.severity == lunar_core::mission::ValidationSeverity::Danger)
    {
        return Err(UiError::new(
            "validationFailed",
            danger.message_tr.clone(),
            "danger validation issue blocks upload",
        ));
    }

    let confirm = confirm_far.unwrap_or(false);

    client
        .upload(
            lunar_core::mission::MissionType::Mission,
            m_items,
            home,
            confirm,
        )
        .await
        .map_err(map_mission_error)?;

    if !f_items.is_empty() {
        client
            .upload(
                lunar_core::mission::MissionType::Fence,
                f_items,
                home,
                confirm,
            )
            .await
            .map_err(map_mission_error)?;
    }

    if !r_items.is_empty() {
        client
            .upload(
                lunar_core::mission::MissionType::Rally,
                r_items,
                home,
                confirm,
            )
            .await
            .map_err(map_mission_error)?;
    }

    Ok(())
}

#[tauri::command]
pub async fn mission_download(state: tauri::State<'_, BridgeState>) -> Result<String, UiError> {
    let client = get_missions(&state)?;

    let m_items = client
        .download(lunar_core::mission::MissionType::Mission)
        .await
        .map_err(map_mission_error)?;
    let f_items = client
        .download(lunar_core::mission::MissionType::Fence)
        .await
        .map_err(map_mission_error)?;
    let r_items = client
        .download(lunar_core::mission::MissionType::Rally)
        .await
        .map_err(map_mission_error)?;

    let home_pos = if !m_items.is_empty() && m_items[0].seq == 0 {
        Some([m_items[0].lat(), m_items[0].lon(), m_items[0].alt() as f64])
    } else {
        None
    };

    let plan =
        lunar_core::mission::PlanFile::from_mission_items(home_pos, &m_items, &f_items, &r_items)
            .map_err(map_plan_error)?;

    plan.to_json().map_err(map_plan_error)
}

#[tauri::command]
pub async fn mission_clear(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_missions(&state)?;
    client
        .clear(lunar_core::mission::MissionType::Mission)
        .await
        .map_err(map_mission_error)?;
    client
        .clear(lunar_core::mission::MissionType::Fence)
        .await
        .map_err(map_mission_error)?;
    client
        .clear(lunar_core::mission::MissionType::Rally)
        .await
        .map_err(map_mission_error)?;
    Ok(())
}

#[tauri::command]
pub async fn mission_start(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.start_mission().await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub fn mission_validate(
    plan: String,
    on_ground: bool,
) -> Result<Vec<lunar_core::mission::ValidationIssue>, UiError> {
    let plan_file = lunar_core::mission::PlanFile::from_json(&plan).map_err(map_plan_error)?;
    let (m_items, _, _) = plan_file.to_mission_items().map_err(map_plan_error)?;

    let mut fence_polys = Vec::new();
    let mut fence_circles = Vec::new();
    if let Some(fence) = &plan_file.geo_fence {
        for p in &fence.polygons {
            fence_polys.push(p.polygon.iter().map(|&[lat, lon]| (lat, lon)).collect());
        }
        for c in &fence.circles {
            fence_circles.push(((c.circle.center[0], c.circle.center[1]), c.circle.radius));
        }
    }

    let home = plan_file
        .mission
        .planned_home_position
        .map(|[lat, lon, alt]| (lat, lon, alt as f32));

    let issues = lunar_core::mission::validate_mission(
        &m_items,
        home.map(|(lat, lon, _)| (lat, lon)),
        &fence_polys,
        &fence_circles,
        on_ground,
    );

    Ok(issues)
}

fn map_calib_error(err: &lunar_core::calibration::CalibrationError) -> UiError {
    match err {
        lunar_core::calibration::CalibrationError::NoVehicle => {
            UiError::new("noVehicle", "Bağlı araç yok", "no active vehicle")
        }
        lunar_core::calibration::CalibrationError::AlreadyInProgress => UiError::new(
            "alreadyInProgress",
            "Kalibrasyon zaten devam ediyor",
            "already running",
        ),
        lunar_core::calibration::CalibrationError::Rejected(s) => {
            UiError::new("rejected", format!("Araç işlemi reddetti: {s}"), s.clone())
        }
        lunar_core::calibration::CalibrationError::Timeout => {
            UiError::new("timeout", "Kalibrasyon zaman aşımına uğradı", "timed out")
        }
        lunar_core::calibration::CalibrationError::InvalidState(s) => {
            UiError::new("invalidState", format!("Geçersiz durum: {s}"), s.clone())
        }
        lunar_core::calibration::CalibrationError::PreconditionFailed(s) => UiError::new(
            "preconditionFailed",
            format!("Güvenlik engeli: {s}"),
            s.clone(),
        ),
        lunar_core::calibration::CalibrationError::InvalidInput(s) => UiError::new(
            "invalidInput",
            format!("Geçersiz parametre: {s}"),
            s.clone(),
        ),
        lunar_core::calibration::CalibrationError::Link(e) => map_link_error(e),
        lunar_core::calibration::CalibrationError::Command(e) => match e {
            lunar_core::command::CommandError::Rejected { result, reasons } => {
                let detail = if reasons.is_empty() {
                    format!("{result:?}")
                } else {
                    format!("{result:?}: {}", reasons.join("; "))
                };
                let message_tr = if reasons.is_empty() {
                    "Araç reddetti".to_string()
                } else {
                    format!("Araç reddetti: {}", reasons.join(", "))
                };
                UiError::new("rejected", message_tr, detail)
            }
            lunar_core::command::CommandError::Timeout => UiError::new(
                "timeout",
                "Araç yanıt vermedi (zaman aşımı)",
                "command timed out with no ACK",
            ),
            lunar_core::command::CommandError::NoVehicle => {
                UiError::new("noVehicle", "Bağlı araç yok", "no vehicle connected")
            }
            lunar_core::command::CommandError::Blocked(blockers) => {
                UiError::new("blocked", "Arm engellendi", format!("{blockers:?}"))
            }
            lunar_core::command::CommandError::InvalidInput(msg) => UiError::new(
                "invalidInput",
                format!("Geçersiz parametre: {msg}"),
                msg.clone(),
            ),
            lunar_core::command::CommandError::PreconditionFailed(msg) => {
                UiError::new("preconditionFailed", msg.clone(), msg.clone())
            }
            lunar_core::command::CommandError::Link(err) => map_link_error(err),
        },
    }
}

#[tauri::command]
pub async fn calib_start(
    kind: String,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_calibrations(&state)?;
    match kind.as_str() {
        "gyro" => client
            .calibrate_gyro()
            .await
            .map_err(|e| map_calib_error(&e)),
        "level" => client
            .calibrate_level()
            .await
            .map_err(|e| map_calib_error(&e)),
        "baro" => client
            .calibrate_baro()
            .await
            .map_err(|e| map_calib_error(&e)),
        "accel" => client
            .start_accel_cal()
            .await
            .map_err(|e| map_calib_error(&e)),
        "compass" => client
            .start_compass_cal()
            .await
            .map_err(|e| map_calib_error(&e)),
        _ => Err(UiError::new(
            "invalidCalib",
            "Geçersiz kalibrasyon türü",
            kind,
        )),
    }
}

#[tauri::command]
pub async fn calib_accel_pos(
    pos: u32,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_calibrations(&state)?;
    client
        .send_accel_pos(pos)
        .await
        .map_err(|e| map_calib_error(&e))
}

#[tauri::command]
pub async fn calib_cancel_accel(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_calibrations(&state)?;
    client
        .cancel_accel_cal()
        .await
        .map_err(|e| map_calib_error(&e))
}

#[tauri::command]
pub async fn calib_accept_compass(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_calibrations(&state)?;
    client
        .accept_compass_cal()
        .await
        .map_err(|e| map_calib_error(&e))
}

#[tauri::command]
pub async fn calib_cancel_compass(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_calibrations(&state)?;
    client
        .cancel_compass_cal()
        .await
        .map_err(|e| map_calib_error(&e))
}

#[tauri::command]
pub async fn calib_set_rc_stream(
    enable: bool,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_calibrations(&state)?;
    client
        .set_rc_stream(enable)
        .await
        .map_err(|e| map_calib_error(&e))
}

#[tauri::command]
pub async fn calib_start_rc(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_calibrations(&state)?;
    client.start_rc_cal().await.map_err(|e| map_calib_error(&e))
}

#[tauri::command]
pub async fn calib_save_rc_trim(
    state: tauri::State<'_, BridgeState>,
) -> Result<lunar_core::calibration::RcMinMaxTrim, UiError> {
    let client = get_calibrations(&state)?;
    client.save_rc_trim().await.map_err(|e| map_calib_error(&e))
}

#[tauri::command]
pub async fn calib_stop_rc(
    state: tauri::State<'_, BridgeState>,
) -> Result<lunar_core::calibration::RcMinMaxTrim, UiError> {
    let client = get_calibrations(&state)?;
    client.stop_rc_cal().await.map_err(|e| map_calib_error(&e))
}

#[tauri::command]
pub async fn cmd_motor_test(
    motor: u8,
    throttle_pct: f32,
    duration_s: f32,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_calibrations(&state)?;
    client
        .motor_test(motor, throttle_pct, duration_s)
        .await
        .map_err(|e| map_calib_error(&e))
}

#[tauri::command]
pub async fn cmd_reboot_autopilot(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.reboot_autopilot().await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub fn inspector_stats(
    state: tauri::State<'_, BridgeState>,
) -> Result<Vec<lunar_core::connection::MessageRateStat>, UiError> {
    let guard = state
        .inspector
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(insp) = guard.as_ref() {
        Ok(insp.stats())
    } else {
        Ok(Vec::new())
    }
}

#[tauri::command]
pub async fn logs_list(
    state: tauri::State<'_, BridgeState>,
) -> Result<Vec<lunar_core::logs::LogEntry>, UiError> {
    let client = {
        let guard = state
            .logs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .clone()
            .ok_or_else(|| UiError::new("noVehicle", "Araç bağlı değil", "no active connection"))?
    };
    client
        .list_logs()
        .await
        .map_err(|e| UiError::new("logList", "Log listesi alınamadı", e))
}

#[tauri::command]
pub async fn logs_download(
    id: u16,
    size: u32,
    destination_path: String,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = {
        let guard = state
            .logs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .clone()
            .ok_or_else(|| UiError::new("noVehicle", "Araç bağlı değil", "no active connection"))?
    };
    let path = std::path::PathBuf::from(destination_path);
    client
        .start_download(id, size, path)
        .await
        .map_err(|e| UiError::new("logDownload", "Log indirme başarısız", e))
}

#[tauri::command]
pub async fn logs_cancel(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = {
        let guard = state
            .logs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .clone()
            .ok_or_else(|| UiError::new("noVehicle", "Araç bağlı değil", "no active connection"))?
    };
    client.cancel_download().await;
    Ok(())
}

#[tauri::command]
pub fn logs_progress(
    state: tauri::State<'_, BridgeState>,
) -> Result<Option<lunar_core::logs::LogDownloadProgress>, UiError> {
    let guard = state
        .logs
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(client) = guard.as_ref() {
        Ok(client.progress().borrow().clone())
    } else {
        Ok(None)
    }
}

#[tauri::command]
pub fn plugins_list(
    state: tauri::State<'_, BridgeState>,
) -> Result<Vec<lunar_plugin_host::PluginDetail>, UiError> {
    let mut host = state
        .plugin_host
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    host.rescan();
    Ok(host.list_plugins())
}

#[tauri::command]
pub fn plugin_enable(
    id: String,
    enable: bool,
    state: tauri::State<'_, BridgeState>,
) -> Result<Vec<String>, UiError> {
    let mut host = state
        .plugin_host
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let affected = host.enable_plugin(&id, enable);
    Ok(affected)
}

#[tauri::command]
pub async fn video_start(
    url: String,
    on_frame: Channel<Vec<u8>>,
    state: tauri::State<'_, BridgeState>,
) -> Result<String, UiError> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(16);
    let stream_id = state
        .video
        .start_stream(&url, tx)
        .await
        .map_err(|e| UiError::new("videoError", "Video akışı başlatılamadı", e))?;

    let sid = stream_id.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if on_frame.send(frame).is_err() {
                tracing::debug!(stream_id = %sid, "video IPC channel closed by frontend");
                break;
            }
        }
    });

    Ok(stream_id)
}

#[tauri::command]
pub fn video_stop(id: String, state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    match state.video.stop_stream(&id) {
        Ok(()) | Err(lunar_video::VideoError::Stopped) => Ok(()),
        Err(e) => Err(UiError::new("videoError", "Video akışı durdurulamadı", e)),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedBoardInfo {
    pub board_id: u32,
    pub name: String,
    pub port: Option<String>,
    pub is_bootloader: bool,
}

pub fn board_id_name(id: u32) -> &'static str {
    match id {
        9 => "Pixhawk1 (FMUv2 / FMUv3)",
        10 => "Pixhawk4",
        11 => "Pixracer",
        1016 => "CubeOrange",
        1017 => "CubeYellow",
        1018 => "CubeOrangePlus",
        1020 => "CubeBlack",
        1021 => "CubePurple",
        1022 => "CubeBlue",
        1040 => "Holybro Durandal",
        1041 => "Holybro KakuteF7",
        1050 => "MatekH743",
        1051 => "MatekF405",
        _ => "ArduPilot Kartı",
    }
}

#[tauri::command]
pub async fn firmware_list(
    board_id: Option<u32>,
) -> Result<Vec<lunar_firmware::ManifestFirmware>, UiError> {
    let cache = lunar_firmware::manifest::default_manifest_cache_path();
    let gz_bytes = lunar_firmware::manifest::fetch_manifest_gz(&cache)
        .await
        .map_err(|e| UiError::new("manifestError", "Manifest indirilemedi", e))?;
    lunar_firmware::manifest::parse_and_filter_manifest(&gz_bytes, board_id)
        .map_err(|e| UiError::new("manifestError", "Manifest ayrıştırılamadı", e))
}

#[tauri::command]
pub async fn firmware_detect_board(
    state: tauri::State<'_, BridgeState>,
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

    // 2. Check if a vehicle is currently connected with AUTOPILOT_VERSION board id
    {
        let guard = state
            .detected_board_id
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(bid) = *guard {
            let label = format!("{} (Board {bid})", board_id_name(bid));
            return Ok(Some(DetectedBoardInfo {
                board_id: bid,
                name: label,
                port: None,
                is_bootloader: false,
            }));
        }
    }

    // 3. Check if an autopilot port is detected on USB
    if let Some(ap_port) = usb_ids::find_autopilot_port() {
        let label = ap_port.autopilot.unwrap_or("Otopilot");
        return Ok(Some(DetectedBoardInfo {
            board_id: 0,
            name: label.to_string(),
            port: Some(ap_port.name),
            is_bootloader: false,
        }));
    }

    Ok(None)
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareFlashRequest {
    pub source_type: String, // "url" | "file"
    pub source: String,      // URL or local path
    pub target_board_id: Option<u32>,
}

#[tauri::command]
pub async fn firmware_flash(
    req: FirmwareFlashRequest,
    on_progress: Channel<lunar_firmware::FirmwareProgress>,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    // 1. Safety checks on active connection
    let active_client = state
        .commands
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();

    if let Some(client) = active_client {
        // Never flash while armed!
        if client.is_armed_or_arming() {
            let reason = "Araç arm durumundayken firmware yüklenemez".to_string();
            let _ = on_progress.send(lunar_firmware::FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(UiError::new("armed", reason, "refused while armed"));
        }

        // Must be USB connection!
        if !state.is_usb_link() {
            let reason = "Firmware yüklemek için kartı USB kablo ile bağlayın".to_string();
            let _ = on_progress.send(lunar_firmware::FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(UiError::new("nonUsb", reason, "requires USB connection"));
        }

        // Send reboot to bootloader
        tracing::info!("sending reboot_to_bootloader to vehicle");
        let _ = client.reboot_to_bootloader().await;

        // Disconnect MAVLink connection so port is freed
        state.replace(None, None, None, None, None, None, None);
        tokio::time::sleep(Duration::from_millis(1000)).await;
    }

    // 2. Fetch or load APJ
    let apj = lunar_firmware::load_apj(&req.source_type, &req.source)
        .await
        .map_err(|e| UiError::new("loadApj", format!("Firmware paketi yüklenemedi: {e}"), e))?;

    if let Some(target_id) = req.target_board_id
        && apj.board_id != target_id
    {
        return Err(UiError::new(
            "boardMismatch",
            format!(
                "Firmware dosyası ({}) hedeflenen kart ({}) ile eşleşmiyor",
                apj.board_id, target_id
            ),
            "board id mismatch",
        ));
    }

    // 3. Bootloader detection (up to 15s)
    let _ = on_progress.send(lunar_firmware::FirmwareProgress::Detecting);
    let port_name = lunar_firmware::detection::detect_bootloader_port(Duration::from_secs(15))
        .await
        .map_err(|e| match e {
            lunar_firmware::FirmwareError::NoBootloaderFound => UiError::new(
                "noBootloader",
                "Bootloader portu bulunamadı (15 sn içinde kart algılanmadı). Lütfen kartı USB kablosuyla takıp tekrar deneyin.",
                "no bootloader detected within 15s",
            ),
            other => UiError::new("detectError", "Bootloader algılama hatası", other),
        })?;

    // 4. Connect and flash
    lunar_firmware::flash_to_port(&port_name, &apj, |p| {
        let _ = on_progress.send(p);
    })
    .await
    .map_err(|e| UiError::new("flashError", format!("Yükleme hatası: {e}"), e))?;

    Ok(())
}
