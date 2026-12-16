//! MAVLink parameter protocol engine (SPEC 2.6).
//!
//! Handles `PARAM_REQUEST_LIST`, `PARAM_REQUEST_READ`, `PARAM_SET`,
//! missing index recovery, validation, float encoding, protected parameters,
//! and unsolicited parameter changes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use mavlink::dialects::ardupilotmega::{
    MavMessage, MavParamType, PARAM_REQUEST_LIST_DATA, PARAM_REQUEST_READ_DATA, PARAM_SET_DATA,
    PARAM_VALUE_DATA,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;

use crate::connection::VehicleIdentity;
use crate::link::LinkSender;
use crate::params::file::save_cache;
use crate::params::metadata::metadata;

/// Relative float tolerance for equality checks (1e-6 relative).
pub fn floats_equal(a: f64, b: f64) -> bool {
    let diff = (a - b).abs();
    let mag = a.abs().max(b.abs());
    diff <= 1e-6 || (mag > 0.0 && (diff / mag) <= 1e-6)
}

/// Protected parameter prefixes requiring `confirm_critical: true` for writes.
pub const PROTECTED_PREFIXES: &[&str] = &[
    "FS_", "FENCE_", "ARMING_", "BATT_FS_", "BATT_LOW", "BATT_CRT", "INS_", "COMPASS_", "AHRS_",
    "EK3_", "SYSID_", "SERIAL", "BRD_", "SR", "MOT_", "ESC_", "RC", "FLTMODE",
];

/// Whether a parameter name falls into the protected prefix list.
pub fn is_protected(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    PROTECTED_PREFIXES.iter().any(|p| upper.starts_with(p))
}

/// Severity of a failsafe configuration issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FailsafeSeverity {
    Danger,
    Warn,
    Info,
}

/// A misconfiguration detected during the pre-arm failsafe check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailsafeIssue {
    pub param: String,
    pub current_value: f64,
    pub severity: FailsafeSeverity,
    pub message_tr: String,
}

fn format_param_val(val: f64) -> String {
    if val == -1.0 || (val as i64) == -1 || (val as u32) == u32::MAX {
        "-1".to_string()
    } else if val.fract() == 0.0 && val >= (i64::MIN as f64) && val <= (i64::MAX as f64) {
        format!("{}", val as i64)
    } else {
        format!("{val}")
    }
}

fn all_known_skip_bits() -> u32 {
    if let Some(meta) = metadata("ARMING_SKIPCHK") {
        let mask = meta.bitmask.iter().fold(0u32, |acc, (bit, _)| {
            acc | (1u32.checked_shl(*bit).unwrap_or(0))
        });
        if mask != 0 {
            return mask;
        }
    }
    // Fallback: bits 1..8, 10..19 from AP_Arming bitmask definitions
    0x000F_FDFE
}

/// Evaluates ArduCopter failsafe parameters and returns detected issues (ROADMAP 8.3.6).
pub fn failsafe_issues(params: &HashMap<String, f64>) -> Vec<FailsafeIssue> {
    let mut issues = Vec::new();

    // 1. FS_THR_ENABLE = 0 (RC loss off)
    if let Some(&val) = params.get("FS_THR_ENABLE")
        && val == 0.0
    {
        issues.push(FailsafeIssue {
            param: "FS_THR_ENABLE".into(),
            current_value: val,
            severity: FailsafeSeverity::Danger,
            message_tr: crate::lang::pick(
                "Gaz (RC) failsafe devre dışı (FS_THR_ENABLE = 0)",
                "Throttle (RC) failsafe is disabled (FS_THR_ENABLE = 0)",
            )
            .into(),
        });
    }

    // 2. FS_GCS_ENABLE = 0 (GCS loss off)
    if let Some(&val) = params.get("FS_GCS_ENABLE")
        && val == 0.0
    {
        issues.push(FailsafeIssue {
            param: "FS_GCS_ENABLE".into(),
            current_value: val,
            severity: FailsafeSeverity::Danger,
            message_tr: crate::lang::pick(
                "GCS bağlantı kaybı failsafe devre dışı (FS_GCS_ENABLE = 0)",
                "GCS connection loss failsafe is disabled (FS_GCS_ENABLE = 0)",
            )
            .into(),
        });
    }

    // 3. BATT_FS_LOW_ACT = 0 and BATT_FS_CRT_ACT = 0 (battery failsafe off)
    let low_act = params.get("BATT_FS_LOW_ACT").copied();
    let crt_act = params.get("BATT_FS_CRT_ACT").copied();
    if let (Some(low), Some(crt)) = (low_act, crt_act) {
        if low == 0.0 && crt == 0.0 {
            issues.push(FailsafeIssue {
                param: "BATT_FS_LOW_ACT".into(),
                current_value: low,
                severity: FailsafeSeverity::Danger,
                message_tr: crate::lang::pick(
                    "Batarya failsafe devre dışı (BATT_FS_LOW_ACT = 0 ve BATT_FS_CRT_ACT = 0)",
                    "Battery failsafe is disabled (BATT_FS_LOW_ACT = 0 and BATT_FS_CRT_ACT = 0)",
                )
                .into(),
            });
        }
    } else if let Some(low) = low_act
        && low == 0.0
    {
        issues.push(FailsafeIssue {
            param: "BATT_FS_LOW_ACT".into(),
            current_value: low,
            severity: FailsafeSeverity::Danger,
            message_tr: crate::lang::pick(
                "Düşük batarya failsafe devre dışı (BATT_FS_LOW_ACT = 0)",
                "Low battery failsafe is disabled (BATT_FS_LOW_ACT = 0)",
            )
            .into(),
        });
    }

    // 4. FS_EKF_ACTION = 0
    if let Some(&val) = params.get("FS_EKF_ACTION")
        && val == 0.0
    {
        issues.push(FailsafeIssue {
            param: "FS_EKF_ACTION".into(),
            current_value: val,
            severity: FailsafeSeverity::Danger,
            message_tr: crate::lang::pick(
                "EKF failsafe eylemi devre dışı (FS_EKF_ACTION = 0)",
                "EKF failsafe action is disabled (FS_EKF_ACTION = 0)",
            )
            .into(),
        });
    }

    // 5. FENCE_ENABLE = 0 (warn only)
    if let Some(&val) = params.get("FENCE_ENABLE")
        && val == 0.0
    {
        issues.push(FailsafeIssue {
            param: "FENCE_ENABLE".into(),
            current_value: val,
            severity: FailsafeSeverity::Warn,
            message_tr: crate::lang::pick(
                "Geofence devre dışı (FENCE_ENABLE = 0)",
                "Geofence is disabled (FENCE_ENABLE = 0)",
            )
            .into(),
        });
    }

    // 6. Arm check verification (ARMING_CHECK on <=4.6, ARMING_SKIPCHK on >=4.8)
    if let Some(&val) = params.get("ARMING_CHECK") {
        if val == 0.0 {
            issues.push(FailsafeIssue {
                param: "ARMING_CHECK".into(),
                current_value: val,
                severity: FailsafeSeverity::Danger,
                message_tr: crate::lang::pick(
                    "Tüm pre-arm kontrolleri kapalı (ARMING_CHECK=0)",
                    "All pre-arm checks are disabled (ARMING_CHECK=0)",
                )
                .into(),
            });
        }
    } else if let Some(&val) = params.get("ARMING_SKIPCHK") {
        if val != 0.0 {
            let is_danger = val == -1.0 || (val as i64) == -1 || (val as u32) == u32::MAX || {
                let known_bits = all_known_skip_bits();
                known_bits != 0 && (val as u32 & known_bits) == known_bits
            };
            let val_str = format_param_val(val);
            if is_danger {
                issues.push(FailsafeIssue {
                    param: "ARMING_SKIPCHK".into(),
                    current_value: val,
                    severity: FailsafeSeverity::Danger,
                    message_tr: if crate::lang::is_english() {
                        format!("All pre-arm checks are disabled (ARMING_SKIPCHK={val_str})")
                    } else {
                        format!("Tüm pre-arm kontrolleri kapalı (ARMING_SKIPCHK={val_str})")
                    },
                });
            } else {
                issues.push(FailsafeIssue {
                    param: "ARMING_SKIPCHK".into(),
                    current_value: val,
                    severity: FailsafeSeverity::Warn,
                    message_tr: if crate::lang::is_english() {
                        format!("Some pre-arm checks are skipped (ARMING_SKIPCHK={val_str})")
                    } else {
                        format!("Bazı pre-arm kontrolleri atlanıyor (ARMING_SKIPCHK={val_str})")
                    },
                });
            }
        }
    } else {
        issues.push(FailsafeIssue {
            param: "ARMING_CHECK".into(),
            current_value: 0.0,
            severity: FailsafeSeverity::Warn,
            message_tr: crate::lang::pick(
                "Arm kontrol parametresi bulunamadı",
                "Arm check parameter not found",
            )
            .into(),
        });
    }

    // 7. Info note for other failsafe parameters missing on this firmware
    const OTHER_FAILSAFE_PARAMS: &[&str] = &[
        "FS_THR_ENABLE",
        "FS_GCS_ENABLE",
        "BATT_FS_LOW_ACT",
        "FS_EKF_ACTION",
        "FENCE_ENABLE",
    ];
    let missing: Vec<&str> = OTHER_FAILSAFE_PARAMS
        .iter()
        .copied()
        .filter(|p| !params.contains_key(*p))
        .collect();

    if !missing.is_empty() {
        issues.push(FailsafeIssue {
            param: missing.join(", "),
            current_value: 0.0,
            severity: FailsafeSeverity::Info,
            message_tr: if crate::lang::is_english() {
                format!(
                    "Failsafe parameters not present on this firmware: {}",
                    missing.join(", ")
                )
            } else {
                format!(
                    "Bu aygıt yazılımında bulunmayan failsafe parametreleri: {}",
                    missing.join(", ")
                )
            },
        });
    }

    issues
}

/// A decoded parameter value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamValue {
    pub name: String,
    pub value: f64,
    pub raw_f32: f32,
    pub param_type: u8,
    pub index: u16,
}

/// Convert a string name into a 16-byte MAVLink param_id.
pub fn str_to_param_id(name: &str) -> [u8; 16] {
    let mut id = [0u8; 16];
    let bytes = name.as_bytes();
    let len = bytes.len().min(16);
    id[..len].copy_from_slice(&bytes[..len]);
    id
}

/// Convert a 16-byte MAVLink param_id into a string, trimming trailing NULs.
pub fn param_id_to_str(id: &[u8; 16]) -> String {
    id.iter()
        .take_while(|&&b| b != 0)
        .map(|&b| char::from(b))
        .collect::<String>()
        .trim()
        .to_string()
}

/// Convert a u8 parameter type into the corresponding MAVLink enum variant.
pub fn u8_to_mav_param_type(t: u8) -> MavParamType {
    match t {
        1 => MavParamType::MAV_PARAM_TYPE_UINT8,
        2 => MavParamType::MAV_PARAM_TYPE_INT8,
        3 => MavParamType::MAV_PARAM_TYPE_UINT16,
        4 => MavParamType::MAV_PARAM_TYPE_INT16,
        5 => MavParamType::MAV_PARAM_TYPE_UINT32,
        6 => MavParamType::MAV_PARAM_TYPE_INT32,
        7 => MavParamType::MAV_PARAM_TYPE_UINT64,
        8 => MavParamType::MAV_PARAM_TYPE_INT64,
        9 => MavParamType::MAV_PARAM_TYPE_REAL32,
        10 => MavParamType::MAV_PARAM_TYPE_REAL64,
        _ => MavParamType::MAV_PARAM_TYPE_REAL32,
    }
}

/// Source of a parameter value modification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamChangeSource {
    Ours,
    External,
}

/// Method used to download the parameter list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamPullMethod {
    Ftp,
    Mavlink,
}

/// Summary of the most recent completed parameter pull.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamPullInfo {
    pub method: ParamPullMethod,
    pub duration_secs: f32,
}

/// Status of the parameter list pull operation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ParamPullStatus {
    Idle,
    Pulling {
        received: u16,
        total: u16,
    },
    Complete {
        total: u16,
    },
    Incomplete {
        received: u16,
        total: u16,
        missing: Vec<u16>,
    },
}

/// Errors returned by the parameter engine.
#[derive(Debug, thiserror::Error)]
pub enum ParamError {
    #[error("param '{0}' not found")]
    NotFound(String),
    #[error("protected param '{0}' requires confirm_critical")]
    ProtectedWithoutConfirm(String),
    #[error("invalid value for '{name}': {reason}")]
    InvalidValue { name: String, reason: String },
    #[error("set mismatch for '{name}': requested {requested}, actual {actual}")]
    Mismatch {
        name: String,
        requested: f64,
        actual: f64,
    },
    #[error("set timeout for '{0}'")]
    Timeout(String),
    #[error("no vehicle connected")]
    NoVehicle,
    #[error("link closed")]
    LinkClosed,
    #[error("pull already in progress")]
    PullInProgress,
    #[error("pull timed out")]
    PullTimeout,
}

/// Events emitted by the parameter engine to connection/UI listeners.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ParamEvent {
    Progress {
        received: u16,
        total: u16,
    },
    PullComplete {
        total: u16,
    },
    PullIncomplete {
        missing: Vec<u16>,
    },
    ParamChanged {
        name: String,
        old: Option<f64>,
        new: f64,
        source: ParamChangeSource,
    },
    ExternalParamChange {
        name: String,
        is_protected: bool,
    },
}

pub(crate) enum ParamTaskMsg {
    PullAll {
        reply: oneshot::Sender<Result<(), ParamError>>,
    },
    ApplyFtpParams {
        params: Vec<ParamValue>,
        duration_secs: f32,
        reply: oneshot::Sender<Result<(), ParamError>>,
    },
    Set {
        name: String,
        value: f64,
        confirm_critical: bool,
        reply: oneshot::Sender<Result<ParamValue, ParamError>>,
    },
}

/// Shared handle for querying and modifying vehicle parameters.
#[derive(Clone, Debug)]
pub struct ParamClient {
    task_tx: mpsc::Sender<ParamTaskMsg>,
    values: Arc<tokio::sync::RwLock<HashMap<String, ParamValue>>>,
    status: watch::Receiver<ParamPullStatus>,
    pull_info: watch::Receiver<Option<ParamPullInfo>>,
    ftp: Option<crate::ftp::FtpClient>,
    ftp_capable: watch::Receiver<Option<bool>>,
    ftp_capability_wait: Duration,
    pull_lock: Arc<tokio::sync::Mutex<()>>,
    writing: watch::Receiver<bool>,
}

impl ParamClient {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        task_tx: mpsc::Sender<ParamTaskMsg>,
        values: Arc<tokio::sync::RwLock<HashMap<String, ParamValue>>>,
        status: watch::Receiver<ParamPullStatus>,
        pull_info: watch::Receiver<Option<ParamPullInfo>>,
        ftp: Option<crate::ftp::FtpClient>,
        ftp_capable: watch::Receiver<Option<bool>>,
        ftp_capability_wait: Duration,
        writing: watch::Receiver<bool>,
    ) -> Self {
        Self {
            task_tx,
            values,
            status,
            pull_info,
            ftp,
            ftp_capable,
            ftp_capability_wait,
            pull_lock: Arc::new(tokio::sync::Mutex::new(())),
            writing,
        }
    }

    /// Returns `true` while a `PARAM_SET` write is awaiting echo from the vehicle.
    pub fn is_writing(&self) -> bool {
        *self.writing.borrow()
    }

    /// Download all parameters, trying MAVFTP `@PARAM/param.pck` first when the vehicle
    /// advertises `MAV_PROTOCOL_CAPABILITY_FTP` and falling back to `PARAM_REQUEST_LIST`
    /// on any FTP error.
    pub async fn pull_all(&self) -> Result<(), ParamError> {
        let _pull_guard = self
            .pull_lock
            .try_lock()
            .map_err(|_| ParamError::PullInProgress)?;

        if let Some(ftp) = &self.ftp {
            let mut cap_rx = self.ftp_capable.clone();
            // AUTOPILOT_VERSION (capabilities) is requested at connect and can take a
            // second or more to arrive; the auto pull starts right at connect.
            if cap_rx.borrow().is_none() {
                let _ = tokio::time::timeout(
                    self.ftp_capability_wait,
                    cap_rx.wait_for(|v| v.is_some()),
                )
                .await;
            }
            if *cap_rx.borrow() == Some(true) {
                let started = Instant::now();
                let cancel = crate::ftp::FtpCancelToken::new();
                match ftp.read("@PARAM/param.pck", &cancel, |_| {}).await {
                    Ok(bytes) => match crate::ftp::parse_param_pck(&bytes) {
                        Ok(pck) => {
                            let param_values = pck.into_param_values();
                            let duration_secs = started.elapsed().as_secs_f32();
                            let (reply_tx, reply_rx) = oneshot::channel();
                            self.task_tx
                                .send(ParamTaskMsg::ApplyFtpParams {
                                    params: param_values,
                                    duration_secs,
                                    reply: reply_tx,
                                })
                                .await
                                .map_err(|_| ParamError::LinkClosed)?;
                            return reply_rx.await.map_err(|_| ParamError::LinkClosed)?;
                        }
                        Err(err) => {
                            tracing::warn!(
                                %err,
                                "failed to parse @PARAM/param.pck; falling back to PARAM_REQUEST_LIST"
                            );
                        }
                    },
                    Err(err) => {
                        tracing::warn!(
                            %err,
                            "FTP @PARAM/param.pck download failed; falling back to PARAM_REQUEST_LIST"
                        );
                    }
                }
            }
        }

        let mut status_rx = self.status.clone();
        let (reply_tx, reply_rx) = oneshot::channel();
        self.task_tx
            .send(ParamTaskMsg::PullAll { reply: reply_tx })
            .await
            .map_err(|_| ParamError::LinkClosed)?;
        reply_rx.await.map_err(|_| ParamError::LinkClosed)??;

        if matches!(
            *status_rx.borrow_and_update(),
            ParamPullStatus::Complete { .. } | ParamPullStatus::Incomplete { .. }
        ) {
            return Ok(());
        }

        loop {
            status_rx
                .changed()
                .await
                .map_err(|_| ParamError::LinkClosed)?;
            match *status_rx.borrow_and_update() {
                ParamPullStatus::Complete { .. } | ParamPullStatus::Incomplete { .. } => {
                    return Ok(());
                }
                ParamPullStatus::Idle => return Err(ParamError::PullTimeout),
                ParamPullStatus::Pulling { .. } => {}
            }
        }
    }

    /// Method and duration of the most recent completed parameter pull.
    pub fn last_pull_info(&self) -> Option<ParamPullInfo> {
        *self.pull_info.borrow()
    }

    /// Read a parameter value from the in-memory cache.
    pub async fn get(&self, name: &str) -> Option<ParamValue> {
        let lock = self.values.read().await;
        lock.get(&name.to_ascii_uppercase()).cloned()
    }

    /// Read all cached parameters.
    pub async fn get_all(&self) -> HashMap<String, ParamValue> {
        self.values.read().await.clone()
    }

    /// Read all parameter values as f64 for calculations/diffing.
    pub async fn get_all_floats(&self) -> HashMap<String, f64> {
        let lock = self.values.read().await;
        lock.iter().map(|(k, v)| (k.clone(), v.value)).collect()
    }

    /// Write a parameter to the vehicle, awaiting verified echo.
    pub async fn set(
        &self,
        name: &str,
        value: f64,
        confirm_critical: bool,
    ) -> Result<ParamValue, ParamError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.task_tx
            .send(ParamTaskMsg::Set {
                name: name.to_string(),
                value,
                confirm_critical,
                reply: reply_tx,
            })
            .await
            .map_err(|_| ParamError::LinkClosed)?;
        reply_rx.await.map_err(|_| ParamError::LinkClosed)?
    }

    /// Current pull status.
    pub fn status(&self) -> ParamPullStatus {
        self.status.borrow().clone()
    }

    /// Subscribe to pull status updates.
    pub fn status_receiver(&self) -> watch::Receiver<ParamPullStatus> {
        self.status.clone()
    }

    /// Evaluate failsafe configuration issues against currently loaded parameters.
    pub async fn failsafe_issues(&self) -> Vec<FailsafeIssue> {
        let floats = self.get_all_floats().await;
        failsafe_issues(&floats)
    }

    /// Whether a full pull has completed successfully.
    pub async fn is_complete(&self) -> bool {
        matches!(*self.status.borrow(), ParamPullStatus::Complete { .. })
    }
}

struct InFlightSet {
    name: String,
    requested_value: f64,
    param_type: u8,
    target: VehicleIdentity,
    tries_left: u8,
    next_deadline: Instant,
    reply: oneshot::Sender<Result<ParamValue, ParamError>>,
}

enum PullingState {
    Idle,
    Pulling {
        target: VehicleIdentity,
        param_count: Option<u16>,
        received_indices: HashSet<u16>,
        missing_round: u8,
        last_param_at: Instant,
    },
}

/// Internal engine executing the parameter protocol inside the connection loop.
pub struct ParamEngine {
    values: Arc<tokio::sync::RwLock<HashMap<String, ParamValue>>>,
    status_tx: watch::Sender<ParamPullStatus>,
    pull_info_tx: watch::Sender<Option<ParamPullInfo>>,
    writing_tx: watch::Sender<bool>,
    pull_started_at: Option<Instant>,
    pull_state: PullingState,
    in_flight_set: Option<InFlightSet>,
}

impl ParamEngine {
    pub fn new(
        values: Arc<tokio::sync::RwLock<HashMap<String, ParamValue>>>,
        status_tx: watch::Sender<ParamPullStatus>,
        pull_info_tx: watch::Sender<Option<ParamPullInfo>>,
        writing_tx: watch::Sender<bool>,
    ) -> Self {
        Self {
            values,
            status_tx,
            pull_info_tx,
            writing_tx,
            pull_started_at: None,
            pull_state: PullingState::Idle,
            in_flight_set: None,
        }
    }

    /// Resets per-vehicle parameter state (cache, pull progress, in-flight writes).
    pub async fn reset(&mut self) {
        if let Some(set_cmd) = self.in_flight_set.take() {
            let _ = set_cmd.reply.send(Err(ParamError::NoVehicle));
        }
        self.writing_tx.send_replace(false);
        self.pull_state = PullingState::Idle;
        self.pull_started_at = None;
        self.status_tx.send_replace(ParamPullStatus::Idle);
        self.pull_info_tx.send_replace(None);
        self.values.write().await.clear();
    }

    /// Earliest deadline among pull timeouts and in-flight set retries.
    pub fn next_deadline(&self) -> Option<Instant> {
        let mut earliest: Option<Instant> = None;

        if let PullingState::Pulling { last_param_at, .. } = self.pull_state {
            let pull_dead = last_param_at + Duration::from_secs(3);
            earliest = Some(pull_dead);
        }

        if let Some(set) = &self.in_flight_set {
            earliest = match earliest {
                Some(e) => Some(e.min(set.next_deadline)),
                None => Some(set.next_deadline),
            };
        }

        earliest
    }

    /// Handles a new incoming `PARAM_VALUE` frame from the link.
    pub async fn on_param_value(
        &mut self,
        pv: &PARAM_VALUE_DATA,
        _sender: &LinkSender,
        event_tx: &mpsc::Sender<crate::connection::ConnectionEvent>,
    ) {
        let name = param_id_to_str(&pv.param_id).to_ascii_uppercase();
        if name.is_empty() {
            return;
        }

        let raw_f32 = pv.param_value;
        let value = raw_f32 as f64;
        let param_type = pv.param_type as u8;
        let index = pv.param_index;

        let new_param = ParamValue {
            name: name.clone(),
            value,
            raw_f32,
            param_type,
            index,
        };

        let old_val = {
            let mut lock = self.values.write().await;
            lock.insert(name.clone(), new_param.clone())
                .map(|p| p.value)
        };

        let now = Instant::now();

        // 1. Check if this resolves our in-flight set command
        let mut was_our_set = false;
        if self.in_flight_set.as_ref().is_some_and(|s| s.name == name) {
            was_our_set = true;
            if let Some(set_cmd) = self.in_flight_set.take() {
                self.writing_tx.send_replace(false);
                let matches = floats_equal(set_cmd.requested_value, value);
                if matches {
                    let _ = set_cmd.reply.send(Ok(new_param.clone()));
                } else {
                    let _ = set_cmd.reply.send(Err(ParamError::Mismatch {
                        name: name.clone(),
                        requested: set_cmd.requested_value,
                        actual: value,
                    }));
                }
            }
        }

        // 2. Track pull progress
        let mut pull_completed = false;
        let mut sysid_to_save: Option<u8> = None;
        if let PullingState::Pulling {
            target,
            param_count,
            received_indices,
            last_param_at,
            ..
        } = &mut self.pull_state
        {
            *last_param_at = now;
            let total = pv.param_count;
            *param_count = Some(total);
            received_indices.insert(index);

            let received = received_indices.len() as u16;
            self.status_tx
                .send_replace(ParamPullStatus::Pulling { received, total });

            let _ = event_tx
                .send(crate::connection::ConnectionEvent::Param(
                    ParamEvent::Progress { received, total },
                ))
                .await;

            if total == 0 || received >= total {
                pull_completed = true;
                sysid_to_save = Some(target.system_id);
            }
        }

        if pull_completed && let PullingState::Pulling { param_count, .. } = self.pull_state {
            let total = param_count.unwrap_or(0);
            let duration_secs = self
                .pull_started_at
                .take()
                .map(|t| t.elapsed().as_secs_f32())
                .unwrap_or(0.0);
            self.pull_state = PullingState::Idle;
            self.pull_info_tx.send_replace(Some(ParamPullInfo {
                method: ParamPullMethod::Mavlink,
                duration_secs,
            }));
            self.status_tx
                .send_replace(ParamPullStatus::Complete { total });

            if let Some(sysid) = sysid_to_save {
                let floats: HashMap<String, f64> = {
                    let lock = self.values.read().await;
                    lock.iter().map(|(k, v)| (k.clone(), v.value)).collect()
                };
                let _ = save_cache(sysid, &floats);
            }

            let _ = event_tx
                .send(crate::connection::ConnectionEvent::Param(
                    ParamEvent::PullComplete { total },
                ))
                .await;
        }

        // 3. Emit change events
        let value_changed = match old_val {
            Some(old) => !floats_equal(old, value),
            None => true,
        };

        if value_changed {
            let source = if was_our_set {
                ParamChangeSource::Ours
            } else {
                ParamChangeSource::External
            };

            let _ = event_tx
                .send(crate::connection::ConnectionEvent::Param(
                    ParamEvent::ParamChanged {
                        name: name.clone(),
                        old: old_val,
                        new: value,
                        source,
                    },
                ))
                .await;

            if source == ParamChangeSource::External {
                let _ = event_tx
                    .send(crate::connection::ConnectionEvent::Param(
                        ParamEvent::ExternalParamChange {
                            name: name.clone(),
                            is_protected: is_protected(&name),
                        },
                    ))
                    .await;
            }
        }
    }

    /// Check timeouts for pull recovery and set retries.
    pub async fn check_deadlines(
        &mut self,
        now: Instant,
        sender: &LinkSender,
        event_tx: &mpsc::Sender<crate::connection::ConnectionEvent>,
    ) {
        // 1. In-flight set deadline
        if let Some(set) = self.in_flight_set.as_mut()
            && set.next_deadline <= now
        {
            if set.tries_left > 1 {
                set.tries_left -= 1;
                set.next_deadline = now + Duration::from_secs(1);
                tracing::info!(name = %set.name, tries_left = set.tries_left, "PARAM_SET timeout, retrying");
                let msg = MavMessage::PARAM_SET(PARAM_SET_DATA {
                    target_system: set.target.system_id,
                    target_component: set.target.component_id,
                    param_id: str_to_param_id(&set.name).into(),
                    param_value: set.requested_value as f32,
                    param_type: u8_to_mav_param_type(set.param_type),
                });
                let _ = sender.send(&msg).await;
            } else if let Some(set_cmd) = self.in_flight_set.take() {
                self.writing_tx.send_replace(false);
                let _ = set_cmd.reply.send(Err(ParamError::Timeout(set_cmd.name)));
            }
        }

        // 2. Pulling state deadline (3 seconds without new values)
        let mut transition_to = None;
        if let PullingState::Pulling {
            target,
            param_count,
            received_indices,
            missing_round,
            last_param_at,
        } = &mut self.pull_state
            && now.saturating_duration_since(*last_param_at) >= Duration::from_millis(2950)
        {
            if let Some(total) = *param_count {
                let missing: Vec<u16> = (0..total)
                    .filter(|idx| !received_indices.contains(idx))
                    .collect();

                if missing.is_empty() {
                    transition_to = Some((true, total, missing, target.system_id));
                } else if *missing_round < 5 {
                    *missing_round += 1;
                    *last_param_at = now;
                    tracing::info!(
                        round = *missing_round,
                        missing_count = missing.len(),
                        "re-requesting missing parameters"
                    );
                    for &idx in &missing {
                        let msg = MavMessage::PARAM_REQUEST_READ(PARAM_REQUEST_READ_DATA {
                            target_system: target.system_id,
                            target_component: target.component_id,
                            param_id: [0u8; 16].into(),
                            param_index: idx as i16,
                        });
                        let _ = sender.send(&msg).await;
                    }
                } else {
                    transition_to = Some((false, total, missing, target.system_id));
                }
            } else {
                // param_count was never learned
                transition_to = Some((false, 0, Vec::new(), target.system_id));
            }
        }

        if let Some((success, total, missing, sysid)) = transition_to {
            let duration_secs = self
                .pull_started_at
                .take()
                .map(|t| t.elapsed().as_secs_f32())
                .unwrap_or(0.0);
            self.pull_state = PullingState::Idle;
            if success {
                self.pull_info_tx.send_replace(Some(ParamPullInfo {
                    method: ParamPullMethod::Mavlink,
                    duration_secs,
                }));
                self.status_tx
                    .send_replace(ParamPullStatus::Complete { total });
                let floats: HashMap<String, f64> = {
                    let lock = self.values.read().await;
                    lock.iter().map(|(k, v)| (k.clone(), v.value)).collect()
                };
                let _ = save_cache(sysid, &floats);
                let _ = event_tx
                    .send(crate::connection::ConnectionEvent::Param(
                        ParamEvent::PullComplete { total },
                    ))
                    .await;
            } else {
                let received = total.saturating_sub(missing.len() as u16);
                self.status_tx.send_replace(ParamPullStatus::Incomplete {
                    received,
                    total,
                    missing: missing.clone(),
                });
                let _ = event_tx
                    .send(crate::connection::ConnectionEvent::Param(
                        ParamEvent::PullIncomplete { missing },
                    ))
                    .await;
            }
        }
    }

    /// Populates the parameter store from an FTP `@PARAM/param.pck` download.
    pub async fn apply_ftp_params(
        &mut self,
        params: Vec<ParamValue>,
        sysid: u8,
        duration_secs: f32,
        event_tx: &mpsc::Sender<crate::connection::ConnectionEvent>,
    ) {
        let total = params.len() as u16;
        {
            let mut lock = self.values.write().await;
            lock.clear();
            for p in params {
                lock.insert(p.name.clone(), p);
            }
        }
        self.pull_state = PullingState::Idle;
        self.pull_started_at = None;
        self.pull_info_tx.send_replace(Some(ParamPullInfo {
            method: ParamPullMethod::Ftp,
            duration_secs,
        }));
        self.status_tx
            .send_replace(ParamPullStatus::Complete { total });

        let floats: HashMap<String, f64> = {
            let lock = self.values.read().await;
            lock.iter().map(|(k, v)| (k.clone(), v.value)).collect()
        };
        let _ = save_cache(sysid, &floats);

        let _ = event_tx
            .send(crate::connection::ConnectionEvent::Param(
                ParamEvent::PullComplete { total },
            ))
            .await;
    }

    /// Initiate `PARAM_REQUEST_LIST` pull.
    pub async fn start_pull(
        &mut self,
        target: VehicleIdentity,
        sender: &LinkSender,
    ) -> Result<(), ParamError> {
        if matches!(self.pull_state, PullingState::Pulling { .. }) {
            return Err(ParamError::PullInProgress);
        }

        self.pull_started_at = Some(Instant::now());
        self.pull_info_tx.send_replace(None);
        self.pull_state = PullingState::Pulling {
            target: target.clone(),
            param_count: None,
            received_indices: HashSet::new(),
            missing_round: 0,
            last_param_at: Instant::now(),
        };

        self.status_tx.send_replace(ParamPullStatus::Pulling {
            received: 0,
            total: 0,
        });

        let msg = MavMessage::PARAM_REQUEST_LIST(PARAM_REQUEST_LIST_DATA {
            target_system: target.system_id,
            target_component: target.component_id,
        });

        sender
            .send(&msg)
            .await
            .map_err(|_| ParamError::LinkClosed)?;
        Ok(())
    }

    /// Initiate writing a parameter to the vehicle with validation.
    pub async fn start_set(
        &mut self,
        name: String,
        value: f64,
        confirm_critical: bool,
        target: VehicleIdentity,
        sender: &LinkSender,
        reply: oneshot::Sender<Result<ParamValue, ParamError>>,
    ) {
        let name_upper = name.to_ascii_uppercase();

        // 1. Must exist in current parameters
        let existing = {
            let lock = self.values.read().await;
            lock.get(&name_upper).cloned()
        };
        let Some(existing) = existing else {
            let _ = reply.send(Err(ParamError::NotFound(name)));
            return;
        };

        // 2. Protected parameter check
        if is_protected(&name_upper) && !confirm_critical {
            let _ = reply.send(Err(ParamError::ProtectedWithoutConfirm(name)));
            return;
        }

        // 3. Integer type validation
        let is_int_type = matches!(
            existing.param_type,
            1..=8 // UINT8..INT64
        );
        if is_int_type && value.fract() != 0.0 {
            let _ = reply.send(Err(ParamError::InvalidValue {
                name,
                reason: crate::lang::pick(
                    "tam sayı olmalıdır (integer type requires a whole number)",
                    "must be a whole number (integer parameter)",
                )
                .to_string(),
            }));
            return;
        }

        // 4. Metadata Range validation (when known)
        if let Some(meta) = metadata(&name_upper)
            && let Some((low, high)) = meta.range
            && (value < low || value > high)
        {
            let _ = reply.send(Err(ParamError::InvalidValue {
                name,
                reason: if crate::lang::is_english() {
                    format!("value must be between {low} and {high}")
                } else {
                    format!("değer {low} ile {high} aralığında olmalıdır")
                },
            }));
            return;
        }

        // 5. Send PARAM_SET and track in-flight
        let now = Instant::now();
        let msg = MavMessage::PARAM_SET(PARAM_SET_DATA {
            target_system: target.system_id,
            target_component: target.component_id,
            param_id: str_to_param_id(&name_upper).into(),
            param_value: value as f32,
            param_type: u8_to_mav_param_type(existing.param_type),
        });

        if sender.send(&msg).await.is_err() {
            let _ = reply.send(Err(ParamError::LinkClosed));
            return;
        }

        self.in_flight_set = Some(InFlightSet {
            name: name_upper,
            requested_value: value,
            param_type: existing.param_type,
            target,
            tries_left: 3,
            next_deadline: now + Duration::from_secs(1),
            reply,
        });
        self.writing_tx.send_replace(true);
    }

    /// Check whether pre-arm failsafe parameters contain any danger issues.
    pub async fn failsafe_danger(&self) -> bool {
        let lock = self.values.read().await;
        let floats: HashMap<String, f64> = lock.iter().map(|(k, v)| (k.clone(), v.value)).collect();
        failsafe_issues(&floats)
            .iter()
            .any(|i| i.severity == FailsafeSeverity::Danger)
    }

    /// Whether parameters have been completely pulled.
    pub fn is_complete(&self) -> bool {
        matches!(*self.status_tx.borrow(), ParamPullStatus::Complete { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_failsafe_issues_old_firmware_set() {
        let mut params = HashMap::new();
        params.insert("FS_THR_ENABLE".into(), 1.0);
        params.insert("FS_GCS_ENABLE".into(), 1.0);
        params.insert("BATT_FS_LOW_ACT".into(), 2.0);
        params.insert("FS_EKF_ACTION".into(), 1.0);
        params.insert("FENCE_ENABLE".into(), 1.0);
        params.insert("ARMING_CHECK".into(), 1.0);

        let issues = failsafe_issues(&params);
        assert!(
            issues.is_empty(),
            "safe old firmware should produce 0 issues"
        );

        // ARMING_CHECK = 0 -> danger
        params.insert("ARMING_CHECK".into(), 0.0);
        let issues = failsafe_issues(&params);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].param, "ARMING_CHECK");
        assert_eq!(issues[0].severity, FailsafeSeverity::Danger);
        assert_eq!(
            issues[0].message_tr,
            "Tüm pre-arm kontrolleri kapalı (ARMING_CHECK=0)"
        );
    }

    #[test]
    fn test_failsafe_issues_new_firmware_set() {
        let mut params = HashMap::new();
        params.insert("FS_THR_ENABLE".into(), 1.0);
        params.insert("FS_GCS_ENABLE".into(), 1.0);
        params.insert("BATT_FS_LOW_ACT".into(), 2.0);
        params.insert("FS_EKF_ACTION".into(), 1.0);
        params.insert("FENCE_ENABLE".into(), 1.0);

        // 1. SKIPCHK = 0 -> 0 issues
        params.insert("ARMING_SKIPCHK".into(), 0.0);
        let issues = failsafe_issues(&params);
        assert!(issues.is_empty(), "SKIPCHK = 0 should produce 0 issues");

        // 2. SKIPCHK partial -> warn
        params.insert("ARMING_SKIPCHK".into(), 2.0);
        let issues = failsafe_issues(&params);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].param, "ARMING_SKIPCHK");
        assert_eq!(issues[0].severity, FailsafeSeverity::Warn);
        assert_eq!(
            issues[0].message_tr,
            "Bazı pre-arm kontrolleri atlanıyor (ARMING_SKIPCHK=2)"
        );

        // 3. SKIPCHK = -1 -> danger
        params.insert("ARMING_SKIPCHK".into(), -1.0);
        let issues = failsafe_issues(&params);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].param, "ARMING_SKIPCHK");
        assert_eq!(issues[0].severity, FailsafeSeverity::Danger);
        assert_eq!(
            issues[0].message_tr,
            "Tüm pre-arm kontrolleri kapalı (ARMING_SKIPCHK=-1)"
        );

        // 4. SKIPCHK all known check bits set -> danger
        let all_bits = all_known_skip_bits();
        params.insert("ARMING_SKIPCHK".into(), f64::from(all_bits));
        let issues = failsafe_issues(&params);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].param, "ARMING_SKIPCHK");
        assert_eq!(issues[0].severity, FailsafeSeverity::Danger);
        assert!(
            issues[0]
                .message_tr
                .contains("Tüm pre-arm kontrolleri kapalı")
        );
    }

    #[test]
    fn test_failsafe_issues_neither_present() {
        let mut params = HashMap::new();
        params.insert("FS_THR_ENABLE".into(), 1.0);
        params.insert("FS_GCS_ENABLE".into(), 1.0);
        params.insert("BATT_FS_LOW_ACT".into(), 2.0);
        params.insert("FS_EKF_ACTION".into(), 1.0);
        params.insert("FENCE_ENABLE".into(), 1.0);

        let issues = failsafe_issues(&params);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].param, "ARMING_CHECK");
        assert_eq!(issues[0].severity, FailsafeSeverity::Warn);
        assert_eq!(issues[0].message_tr, "Arm kontrol parametresi bulunamadı");
    }

    #[test]
    fn test_failsafe_issues_missing_other_params() {
        let mut params = HashMap::new();
        params.insert("ARMING_CHECK".into(), 1.0);
        // Only FS_THR_ENABLE is provided, the rest are missing
        params.insert("FS_THR_ENABLE".into(), 1.0);

        let issues = failsafe_issues(&params);
        // None should be danger; 1 info-level note listing missing names
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity, FailsafeSeverity::Info);
        assert!(issues[0].message_tr.contains("FS_GCS_ENABLE"));
        assert!(issues[0].message_tr.contains("BATT_FS_LOW_ACT"));
        assert!(issues[0].message_tr.contains("FS_EKF_ACTION"));
        assert!(issues[0].message_tr.contains("FENCE_ENABLE"));
        assert!(!issues[0].message_tr.contains("FS_THR_ENABLE"));
    }

    #[test]
    fn test_floats_equal() {
        assert!(floats_equal(1.0, 1.0));
        assert!(floats_equal(1.0, 1.0000005));
        assert!(!floats_equal(1.0, 1.01));
        assert!(floats_equal(0.0, 0.0));
    }

    #[test]
    fn test_str_param_id_roundtrip() {
        let name = "ARMING_CHECK";
        let id = str_to_param_id(name);
        assert_eq!(param_id_to_str(&id), name);

        let long_name = "VERY_LONG_PARAM_NAME_EXCEEDING";
        let long_id = str_to_param_id(long_name);
        assert_eq!(param_id_to_str(&long_id), &long_name[..16]);
    }

    #[test]
    fn test_is_protected() {
        assert!(is_protected("FS_THR_ENABLE"));
        assert!(is_protected("fs_gcs_enable"));
        assert!(is_protected("ARMING_CHECK"));
        assert!(is_protected("BATT_LOW_MAH"));
        assert!(is_protected("RC1_MIN"));
        assert!(!is_protected("RTL_ALT"));
        assert!(!is_protected("PILOT_SPEED_UP"));
    }

    #[test]
    fn test_failsafe_issues_detection() {
        let mut params = HashMap::new();
        // Safe configuration
        params.insert("FS_THR_ENABLE".into(), 1.0);
        params.insert("FS_GCS_ENABLE".into(), 1.0);
        params.insert("BATT_FS_LOW_ACT".into(), 2.0);
        params.insert("BATT_FS_CRT_ACT".into(), 1.0);
        params.insert("FS_EKF_ACTION".into(), 1.0);
        params.insert("FENCE_ENABLE".into(), 1.0);
        params.insert("ARMING_CHECK".into(), 1.0);

        let issues = failsafe_issues(&params);
        assert!(
            issues.is_empty(),
            "safe configuration should produce 0 issues"
        );

        // Disable each failsafe
        params.insert("FS_THR_ENABLE".into(), 0.0);
        params.insert("FS_GCS_ENABLE".into(), 0.0);
        params.insert("BATT_FS_LOW_ACT".into(), 0.0);
        params.insert("BATT_FS_CRT_ACT".into(), 0.0);
        params.insert("FS_EKF_ACTION".into(), 0.0);
        params.insert("FENCE_ENABLE".into(), 0.0);
        params.insert("ARMING_CHECK".into(), 0.0);

        let issues = failsafe_issues(&params);
        assert_eq!(issues.len(), 6);

        // Check FENCE_ENABLE is Warn, all others are Danger
        let fence = issues.iter().find(|i| i.param == "FENCE_ENABLE").unwrap();
        assert_eq!(fence.severity, FailsafeSeverity::Warn);

        let arming = issues.iter().find(|i| i.param == "ARMING_CHECK").unwrap();
        assert_eq!(arming.severity, FailsafeSeverity::Danger);

        let thr = issues.iter().find(|i| i.param == "FS_THR_ENABLE").unwrap();
        assert_eq!(thr.severity, FailsafeSeverity::Danger);
    }
}
