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

/// Evaluates ArduCopter failsafe parameters and returns detected issues (ROADMAP 8.3.6).
pub fn failsafe_issues(params: &HashMap<String, f64>) -> Vec<FailsafeIssue> {
    let mut issues = Vec::new();

    // 1. FS_THR_ENABLE = 0 (RC loss off)
    if let Some(&val) = params.get("FS_THR_ENABLE") {
        if val == 0.0 {
            issues.push(FailsafeIssue {
                param: "FS_THR_ENABLE".into(),
                current_value: val,
                severity: FailsafeSeverity::Danger,
                message_tr: "Gaz (RC) failsafe devre dışı (FS_THR_ENABLE = 0)".into(),
            });
        }
    }

    // 2. FS_GCS_ENABLE = 0 (GCS loss off)
    if let Some(&val) = params.get("FS_GCS_ENABLE") {
        if val == 0.0 {
            issues.push(FailsafeIssue {
                param: "FS_GCS_ENABLE".into(),
                current_value: val,
                severity: FailsafeSeverity::Danger,
                message_tr: "GCS bağlantı kaybı failsafe devre dışı (FS_GCS_ENABLE = 0)".into(),
            });
        }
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
                message_tr: "Batarya failsafe devre dışı (BATT_FS_LOW_ACT = 0 ve BATT_FS_CRT_ACT = 0)".into(),
            });
        }
    } else if let Some(low) = low_act {
        if low == 0.0 {
            issues.push(FailsafeIssue {
                param: "BATT_FS_LOW_ACT".into(),
                current_value: low,
                severity: FailsafeSeverity::Danger,
                message_tr: "Düşük batarya failsafe devre dışı (BATT_FS_LOW_ACT = 0)".into(),
            });
        }
    }

    // 4. FS_EKF_ACTION = 0
    if let Some(&val) = params.get("FS_EKF_ACTION") {
        if val == 0.0 {
            issues.push(FailsafeIssue {
                param: "FS_EKF_ACTION".into(),
                current_value: val,
                severity: FailsafeSeverity::Danger,
                message_tr: "EKF failsafe eylemi devre dışı (FS_EKF_ACTION = 0)".into(),
            });
        }
    }

    // 5. FENCE_ENABLE = 0 (warn only)
    if let Some(&val) = params.get("FENCE_ENABLE") {
        if val == 0.0 {
            issues.push(FailsafeIssue {
                param: "FENCE_ENABLE".into(),
                current_value: val,
                severity: FailsafeSeverity::Warn,
                message_tr: "Geofence devre dışı (FENCE_ENABLE = 0)".into(),
            });
        }
    }

    // 6. ARMING_CHECK = 0 (all pre-arm checks disabled → danger)
    if let Some(&val) = params.get("ARMING_CHECK") {
        if val == 0.0 {
            issues.push(FailsafeIssue {
                param: "ARMING_CHECK".into(),
                current_value: val,
                severity: FailsafeSeverity::Danger,
                message_tr: "Tüm pre-arm güvenlik kontrolleri devre dışı (ARMING_CHECK = 0)".into(),
            });
        }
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

/// Source of a parameter value modification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamChangeSource {
    Ours,
    External,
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
    #[error("set timeout for '{name}'")]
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
}

impl ParamClient {
    pub(crate) fn new(
        task_tx: mpsc::Sender<ParamTaskMsg>,
        values: Arc<tokio::sync::RwLock<HashMap<String, ParamValue>>>,
        status: watch::Receiver<ParamPullStatus>,
    ) -> Self {
        Self {
            task_tx,
            values,
            status,
        }
    }

    /// Trigger downloading all parameters via `PARAM_REQUEST_LIST`.
    pub async fn pull_all(&self) -> Result<(), ParamError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.task_tx
            .send(ParamTaskMsg::PullAll { reply: reply_tx })
            .await
            .map_err(|_| ParamError::LinkClosed)?;
        reply_rx.await.map_err(|_| ParamError::LinkClosed)?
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
    pull_state: PullingState,
    in_flight_set: Option<InFlightSet>,
}

impl ParamEngine {
    pub fn new(
        values: Arc<tokio::sync::RwLock<HashMap<String, ParamValue>>>,
        status_tx: watch::Sender<ParamPullStatus>,
    ) -> Self {
        Self {
            values,
            status_tx,
            pull_state: PullingState::Idle,
            in_flight_set: None,
        }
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
        sender: &LinkSender,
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
            lock.insert(name.clone(), new_param.clone()).map(|p| p.value)
        };

        let now = Instant::now();

        // 1. Check if this resolves our in-flight set command
        let mut was_our_set = false;
        if self
            .in_flight_set
            .as_ref()
            .is_some_and(|s| s.name == name)
        {
            was_our_set = true;
            if let Some(set_cmd) = self.in_flight_set.take() {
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
            self.status_tx.send_replace(ParamPullStatus::Pulling {
                received,
                total,
            });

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

        if pull_completed {
            if let PullingState::Pulling { param_count, .. } = self.pull_state {
                let total = param_count.unwrap_or(0);
                self.pull_state = PullingState::Idle;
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
        if let Some(set) = self.in_flight_set.as_mut() {
            if set.next_deadline <= now {
                if set.tries_left > 1 {
                    set.tries_left -= 1;
                    set.next_deadline = now + Duration::from_secs(1);
                    tracing::info!(name = %set.name, tries_left = set.tries_left, "PARAM_SET timeout, retrying");
                    let msg = MavMessage::PARAM_SET(PARAM_SET_DATA {
                        target_system: set.target.system_id,
                        target_component: set.target.component_id,
                        param_id: str_to_param_id(&set.name),
                        param_value: set.requested_value as f32,
                        param_type: set.param_type as MavParamType,
                    });
                    let _ = sender.send(&msg).await;
                } else if let Some(set_cmd) = self.in_flight_set.take() {
                    let _ = set_cmd
                        .reply
                        .send(Err(ParamError::Timeout(set_cmd.name)));
                }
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
        {
            if now.saturating_duration_since(*last_param_at) >= Duration::from_secs(3) {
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
                                param_id: [0u8; 16],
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
        }

        if let Some((success, total, missing, sysid)) = transition_to {
            self.pull_state = PullingState::Idle;
            if success {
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

    /// Initiate `PARAM_REQUEST_LIST` pull.
    pub async fn start_pull(
        &mut self,
        target: VehicleIdentity,
        sender: &LinkSender,
    ) -> Result<(), ParamError> {
        if matches!(self.pull_state, PullingState::Pulling { .. }) {
            return Err(ParamError::PullInProgress);
        }

        self.pull_state = PullingState::Pulling {
            target: target.clone(),
            param_count: None,
            received_indices: HashSet::new(),
            missing_round: 0,
            last_param_at: Instant::now(),
        };

        self.status_tx
            .send_replace(ParamPullStatus::Pulling { received: 0, total: 0 });

        let msg = MavMessage::PARAM_REQUEST_LIST(PARAM_REQUEST_LIST_DATA {
            target_system: target.system_id,
            target_component: target.component_id,
        });

        sender.send(&msg).await.map_err(|_| ParamError::LinkClosed)?;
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
            1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 // UINT8..INT64
        );
        if is_int_type && value.fract() != 0.0 {
            let _ = reply.send(Err(ParamError::InvalidValue {
                name,
                reason: "tam sayı olmalıdır (integer type requires a whole number)".to_string(),
            }));
            return;
        }

        // 4. Metadata Range validation (when known)
        if let Some(meta) = metadata(&name_upper) {
            if let Some((low, high)) = meta.range {
                if value < low || value > high {
                    let _ = reply.send(Err(ParamError::InvalidValue {
                        name,
                        reason: format!("değer {low} ile {high} aralığında olmalıdır"),
                    }));
                    return;
                }
            }
        }

        // 5. Send PARAM_SET and track in-flight
        let now = Instant::now();
        let msg = MavMessage::PARAM_SET(PARAM_SET_DATA {
            target_system: target.system_id,
            target_component: target.component_id,
            param_id: str_to_param_id(&name_upper),
            param_value: value as f32,
            param_type: existing.param_type as MavParamType,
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
        assert!(issues.is_empty(), "safe configuration should produce 0 issues");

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
