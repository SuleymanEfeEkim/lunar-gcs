//! Vehicle command engine: COMMAND_LONG dispatch, ACK matching, retry logic,
//! pre-arm security gating, mode change tracking, and high-level vehicle operations (SPEC 2.5).

use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};

use mavlink::dialects::ardupilotmega::{
    COMMAND_LONG_DATA, MANUAL_CONTROL_DATA, MavCmd, MavFrame, MavMessage, MavResult,
    PositionTargetTypemask, SET_POSITION_TARGET_GLOBAL_INT_DATA,
};

use crate::connection::VehicleIdentity;
use crate::link::{LinkError, LinkSender, Signature};
use crate::security::arm_gate::{self, ArmBlocker, ArmContext};

/// Origin of a vehicle command (logged with every command).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandSource {
    User,
    Plugin(String),
}

impl std::fmt::Display for CommandSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::User => write!(f, "User"),
            Self::Plugin(name) => write!(f, "Plugin({name})"),
        }
    }
}

/// Options controlling command timeouts, retries, and source attribution.
#[derive(Debug, Clone)]
pub struct CmdOpts {
    pub timeout: Duration,
    pub retries: u8,
    pub source: CommandSource,
}

impl Default for CmdOpts {
    fn default() -> Self {
        Self {
            timeout: Duration::from_millis(1500),
            retries: 3,
            source: CommandSource::User,
        }
    }
}

/// Errors returned by command execution.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error("command rejected: {result:?}, reasons: {reasons:?}")]
    Rejected {
        result: MavResult,
        reasons: Vec<String>,
    },
    #[error("command timed out")]
    Timeout,
    #[error("no vehicle connected")]
    NoVehicle,
    #[error("command blocked by security rules: {0:?}")]
    Blocked(Vec<ArmBlocker>),
    #[error("link error: {0}")]
    Link(#[from] LinkError),
    #[error("invalid argument: {0}")]
    InvalidInput(String),
    #[error("precondition failed: {0}")]
    PreconditionFailed(String),
}

/// Live vehicle state snapshot tracked by the connection run loop.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveVehicleState {
    pub identity: Option<VehicleIdentity>,
    pub armed: bool,
    pub custom_mode: u32,
    pub last_heartbeat_signature: Signature,
    pub mavlink1_seen: bool,
    pub foreign_gcs_recent: bool,
    pub link_degraded: bool,
    pub allow_blocked_arm: bool,
    pub params_loaded: bool,
    pub failsafe_danger: bool,
}

impl Default for LiveVehicleState {
    fn default() -> Self {
        Self {
            identity: None,
            armed: false,
            custom_mode: 0,
            last_heartbeat_signature: Signature::None,
            mavlink1_seen: false,
            foreign_gcs_recent: false,
            link_degraded: false,
            allow_blocked_arm: false,
            params_loaded: false,
            failsafe_danger: false,
        }
    }
}

pub(crate) enum CommandTaskMsg {
    ExecuteCommandLong {
        cmd: MavCmd,
        params: [f32; 7],
        opts: CmdOpts,
        reply: oneshot::Sender<Result<MavResult, CommandError>>,
    },
    NoteModeRequest(u32),
    SetAllowBlockedArm(bool),
    SetActiveVehicle {
        sysid: u8,
        reply: oneshot::Sender<Result<VehicleIdentity, CommandError>>,
    },
}

/// Client handle for issuing commands to the connected vehicle.
/// Cloneable and safely shareable across async tasks.
#[derive(Clone, Debug)]
pub struct CommandClient {
    pub(crate) cmd_tx: mpsc::Sender<CommandTaskMsg>,
    pub(crate) live_state: watch::Receiver<LiveVehicleState>,
    pub(crate) sender: LinkSender,
    /// `(system_id, instant)` when our last ARM command was accepted. The armed bit only
    /// arrives with the next HEARTBEAT (up to ~1 s later); safety guards treat that gap
    /// as armed for that specific vehicle.
    pub(crate) arm_accepted_at: std::sync::Arc<std::sync::Mutex<Option<(u8, std::time::Instant)>>>,
}

/// After an accepted ARM, guards treat the vehicle as armed for this long even if no
/// armed HEARTBEAT has arrived yet.
const ARM_ACK_GRACE: Duration = Duration::from_secs(3);

impl CommandClient {
    pub(crate) fn new(
        cmd_tx: mpsc::Sender<CommandTaskMsg>,
        live_state: watch::Receiver<LiveVehicleState>,
        sender: LinkSender,
    ) -> Self {
        Self {
            cmd_tx,
            live_state,
            sender,
            arm_accepted_at: std::sync::Arc::new(std::sync::Mutex::new(None)),
        }
    }

    fn set_arm_accepted(&self, at: Option<(u8, std::time::Instant)>) {
        let mut guard = self
            .arm_accepted_at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = at;
    }

    /// True if the vehicle reports armed, or our ARM was accepted moments ago and the armed
    /// HEARTBEAT may simply not have arrived yet. Used by motor test / reboot / calibration guards.
    pub fn is_armed_or_arming(&self) -> bool {
        let state = self.live_state.borrow();
        if state.armed {
            return true;
        }
        let active_sysid = state.identity.as_ref().map(|v| v.system_id);
        let guard = self
            .arm_accepted_at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.is_some_and(|(sysid, at)| active_sysid == Some(sysid) && at.elapsed() < ARM_ACK_GRACE)
    }

    /// Send a `COMMAND_LONG` to the locked vehicle, awaiting `COMMAND_ACK`.
    ///
    /// One in-flight command per `MavCmd` is allowed at a time. If another command for the
    /// same `MavCmd` is already in flight, this call immediately returns
    /// `Err(CommandError::InvalidInput("command already in-flight"))`.
    pub async fn command_long(
        &self,
        cmd: MavCmd,
        params: [f32; 7],
        opts: CmdOpts,
    ) -> Result<MavResult, CommandError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.cmd_tx
            .send(CommandTaskMsg::ExecuteCommandLong {
                cmd,
                params,
                opts,
                reply: reply_tx,
            })
            .await
            .map_err(|_| CommandError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CommandError::Link(LinkError::Closed))?
    }

    /// Arm vehicle motors.
    ///
    /// First evaluates security arm blockers (`arm_gate::arm_blockers`).
    /// If blockers exist, returns `Err(CommandError::Blocked(..))` unless `allow_blocked_arm: true`.
    pub async fn arm(&self, force: bool) -> Result<MavResult, CommandError> {
        let (has_identity, ctx, allow_blocked_arm) = {
            let state = self.live_state.borrow();
            let has_identity = state.identity.is_some();
            let ctx = ArmContext {
                link_signing: self.sender.is_signing(),
                vehicle_heartbeat_verified: state.last_heartbeat_signature == Signature::Verified,
                mavlink1_seen: state.mavlink1_seen,
                foreign_gcs_recent: state.foreign_gcs_recent,
                link_degraded: state.link_degraded,
                params_loaded: state.params_loaded,
                failsafe_danger: state.failsafe_danger,
            };
            let allow_blocked_arm = state.allow_blocked_arm;
            (has_identity, ctx, allow_blocked_arm)
        };
        if !has_identity {
            return Err(CommandError::NoVehicle);
        }
        let blockers = arm_gate::arm_blockers(&ctx);
        if !blockers.is_empty() && !allow_blocked_arm {
            return Err(CommandError::Blocked(blockers));
        }
        let param1 = 1.0;
        let param2 = if force { 21196.0 } else { 0.0 };
        let result = self
            .command_long(
                MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                [param1, param2, 0.0, 0.0, 0.0, 0.0, 0.0],
                CmdOpts::default(),
            )
            .await?;
        if result == MavResult::MAV_RESULT_ACCEPTED {
            let sysid = self
                .live_state
                .borrow()
                .identity
                .as_ref()
                .map(|v| v.system_id);
            self.set_arm_accepted(sysid.map(|id| (id, std::time::Instant::now())));
        }
        Ok(result)
    }

    /// Disarm vehicle motors. Disarming is never blocked by security gates.
    pub async fn disarm(&self, force: bool) -> Result<MavResult, CommandError> {
        let has_identity = self.live_state.borrow().identity.is_some();
        if !has_identity {
            return Err(CommandError::NoVehicle);
        }
        let param1 = 0.0;
        let param2 = if force { 21196.0 } else { 0.0 };
        let result = self
            .command_long(
                MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                [param1, param2, 0.0, 0.0, 0.0, 0.0, 0.0],
                CmdOpts::default(),
            )
            .await?;
        if result == MavResult::MAV_RESULT_ACCEPTED {
            self.set_arm_accepted(None);
        }
        Ok(result)
    }

    /// Change ArduPilot custom mode via `MAV_CMD_DO_SET_MODE`.
    ///
    /// Notifies `SecurityMonitor::note_own_mode_request` before transmitting so the mode
    /// switch is recognized as expected.
    pub async fn set_mode(&self, mode: u32) -> Result<MavResult, CommandError> {
        let has_identity = self.live_state.borrow().identity.is_some();
        if !has_identity {
            return Err(CommandError::NoVehicle);
        }
        let _ = self
            .cmd_tx
            .send(CommandTaskMsg::NoteModeRequest(mode))
            .await;
        let param1 = 1.0; // MAV_MODE_FLAG_CUSTOM_MODE_ENABLED
        let param2 = mode as f32;
        self.command_long(
            MavCmd::MAV_CMD_DO_SET_MODE,
            [param1, param2, 0.0, 0.0, 0.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Takeoff to target relative altitude in meters (1..=120 m).
    /// Requires the vehicle to already be armed and in GUIDED mode (does not auto-arm).
    pub async fn takeoff(&self, alt_m: f32) -> Result<MavResult, CommandError> {
        if !alt_m.is_finite() || alt_m < 1.0 || alt_m > 120.0 {
            return Err(CommandError::InvalidInput(format!(
                "takeoff altitude must be between 1.0 and 120.0 m, got {alt_m}"
            )));
        }
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        // Armed state and mode come from the 1 Hz HEARTBEAT: right after an accepted ARM or
        // SET_MODE the snapshot can still be stale. Give the vehicle up to 2 s to report it
        // (found by the SITL arm→takeoff test) before refusing.
        let mut rx = self.live_state.clone();
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            rx.wait_for(|s| s.armed && s.custom_mode == crate::vehicle::MODE_GUIDED),
        )
        .await;
        let (armed, custom_mode) = {
            let state = self.live_state.borrow();
            (state.armed, state.custom_mode)
        };
        if !armed {
            return Err(CommandError::PreconditionFailed(
                "vehicle must be armed before takeoff".to_string(),
            ));
        }
        if custom_mode != crate::vehicle::MODE_GUIDED {
            return Err(CommandError::PreconditionFailed(
                "vehicle must be in GUIDED mode for takeoff".to_string(),
            ));
        }
        self.command_long(
            MavCmd::MAV_CMD_NAV_TAKEOFF,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, alt_m],
            CmdOpts::default(),
        )
        .await
    }

    /// Switch to LAND mode (custom_mode 9).
    pub async fn land(&self) -> Result<MavResult, CommandError> {
        self.set_mode(crate::vehicle::MODE_LAND).await
    }

    /// Switch to RTL mode (custom_mode 6).
    pub async fn rtl(&self) -> Result<MavResult, CommandError> {
        self.set_mode(crate::vehicle::MODE_RTL).await
    }

    /// Start the active mission: sets mode to AUTO (custom_mode 3) and sends
    /// `MAV_CMD_MISSION_START`. Requires the vehicle to be armed.
    pub async fn start_mission(&self) -> Result<MavResult, CommandError> {
        let (has_identity, armed) = {
            let state = self.live_state.borrow();
            (state.identity.is_some(), state.armed)
        };
        if !has_identity {
            return Err(CommandError::NoVehicle);
        }
        if !armed {
            return Err(CommandError::PreconditionFailed(
                "vehicle must be armed before starting mission".to_string(),
            ));
        }
        self.set_mode(crate::vehicle::MODE_AUTO).await?;
        self.command_long(
            MavCmd::MAV_CMD_MISSION_START,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Reboot the autopilot via `MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN` (param1 = 1.0).
    /// Refused if the vehicle is currently armed (`CommandError::PreconditionFailed`).
    pub async fn reboot_autopilot(&self) -> Result<MavResult, CommandError> {
        let (has_identity, armed) = {
            let state = self.live_state.borrow();
            (state.identity.is_some(), state.armed)
        };
        if !has_identity {
            return Err(CommandError::NoVehicle);
        }
        if armed || self.is_armed_or_arming() {
            return Err(CommandError::PreconditionFailed(
                "vehicle must be disarmed before reboot".to_string(),
            ));
        }
        self.command_long(
            MavCmd::MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN,
            [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Reboot the autopilot into bootloader mode via `MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN` (param1 = 3.0).
    /// Refused if the vehicle is currently armed (`CommandError::PreconditionFailed`).
    pub async fn reboot_to_bootloader(&self) -> Result<MavResult, CommandError> {
        let (has_identity, armed) = {
            let state = self.live_state.borrow();
            (state.identity.is_some(), state.armed)
        };
        if !has_identity {
            return Err(CommandError::NoVehicle);
        }
        if armed || self.is_armed_or_arming() {
            return Err(CommandError::PreconditionFailed(
                "vehicle must be disarmed before reboot to bootloader".to_string(),
            ));
        }
        self.command_long(
            MavCmd::MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN,
            [3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Navigate to target coordinate in GUIDED mode via `SET_POSITION_TARGET_GLOBAL_INT`.
    /// Validates latitude (-90..=90), longitude (-180..=180), and altitude (1..=120 m).
    pub async fn goto(&self, lat: f64, lon: f64, rel_alt_m: f32) -> Result<(), CommandError> {
        if !lat.is_finite() || lat < -90.0 || lat > 90.0 {
            return Err(CommandError::InvalidInput(format!(
                "latitude must be between -90.0 and +90.0 degrees, got {lat}"
            )));
        }
        if !lon.is_finite() || lon < -180.0 || lon > 180.0 {
            return Err(CommandError::InvalidInput(format!(
                "longitude must be between -180.0 and +180.0 degrees, got {lon}"
            )));
        }
        if !rel_alt_m.is_finite() || rel_alt_m < 1.0 || rel_alt_m > 120.0 {
            return Err(CommandError::InvalidInput(format!(
                "goto altitude must be between 1.0 and 120.0 m, got {rel_alt_m}"
            )));
        }
        let (target, custom_mode) = {
            let state = self.live_state.borrow();
            (state.identity.clone(), state.custom_mode)
        };
        let target = target.ok_or(CommandError::NoVehicle)?;
        if custom_mode != crate::vehicle::MODE_GUIDED {
            return Err(CommandError::PreconditionFailed(
                "vehicle must be in GUIDED mode for goto".to_string(),
            ));
        }
        let msg = MavMessage::SET_POSITION_TARGET_GLOBAL_INT(SET_POSITION_TARGET_GLOBAL_INT_DATA {
            time_boot_ms: 0,
            target_system: target.system_id,
            target_component: target.component_id,
            coordinate_frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            type_mask: PositionTargetTypemask::from_bits_truncate(0x0DF8),
            lat_int: (lat * 1e7).round() as i32,
            lon_int: (lon * 1e7).round() as i32,
            alt: rel_alt_m,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            afx: 0.0,
            afy: 0.0,
            afz: 0.0,
            yaw: 0.0,
            yaw_rate: 0.0,
        });
        self.sender.send(&msg).await?;
        tracing::info!(lat, lon, rel_alt_m, "sent goto target position");
        Ok(())
    }

    /// Active arm blockers evaluated against current live state.
    pub fn arm_blockers(&self) -> Vec<ArmBlocker> {
        let state = self.live_state.borrow();
        let ctx = ArmContext {
            link_signing: self.sender.is_signing(),
            vehicle_heartbeat_verified: state.last_heartbeat_signature == Signature::Verified,
            mavlink1_seen: state.mavlink1_seen,
            foreign_gcs_recent: state.foreign_gcs_recent,
            link_degraded: state.link_degraded,
            params_loaded: state.params_loaded,
            failsafe_danger: state.failsafe_danger,
        };
        arm_gate::arm_blockers(&ctx)
    }

    /// Returns the currently locked vehicle identity, if any.
    pub fn identity(&self) -> Option<VehicleIdentity> {
        self.live_state.borrow().identity.clone()
    }

    /// Whether dev override `allow_blocked_arm` is active.
    pub fn allow_blocked_arm(&self) -> bool {
        self.live_state.borrow().allow_blocked_arm
    }

    /// Set dev override `allow_blocked_arm` on the live connection.
    pub fn set_allow_blocked_arm(&self, allow: bool) {
        let _ = self
            .cmd_tx
            .try_send(CommandTaskMsg::SetAllowBlockedArm(allow));
    }

    /// Whether vehicle is currently reported armed.
    pub fn is_armed(&self) -> bool {
        self.live_state.borrow().armed
    }

    /// Current custom flight mode number.
    pub fn custom_mode(&self) -> u32 {
        self.live_state.borrow().custom_mode
    }

    /// Identity of connected vehicle, if any.
    pub fn vehicle_identity(&self) -> Option<VehicleIdentity> {
        self.live_state.borrow().identity.clone()
    }

    /// Gyroscope calibration (MAV_CMD_PREFLIGHT_CALIBRATION param1=1).
    pub async fn calibrate_gyro(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        self.command_long(
            MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
            [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Level horizon calibration (MAV_CMD_PREFLIGHT_CALIBRATION param5=2).
    pub async fn calibrate_level(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        self.command_long(
            MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
            [0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Barometer calibration (MAV_CMD_PREFLIGHT_CALIBRATION param3=1).
    pub async fn calibrate_baro(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        self.command_long(
            MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
            [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Start 6-position accelerometer calibration (MAV_CMD_PREFLIGHT_CALIBRATION param5=1).
    pub async fn start_accel_cal(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        self.command_long(
            MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
            [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Start onboard compass calibration (MAV_CMD_DO_START_MAG_CAL param1=0 all, param3=1 autosave).
    pub async fn start_mag_cal(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        self.command_long(
            MavCmd::MAV_CMD_DO_START_MAG_CAL,
            [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Accept onboard compass calibration (MAV_CMD_DO_ACCEPT_MAG_CAL param1=0).
    pub async fn accept_mag_cal(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        self.command_long(
            MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Cancel onboard compass calibration (MAV_CMD_DO_CANCEL_MAG_CAL param1=0).
    pub async fn cancel_mag_cal(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        self.command_long(
            MavCmd::MAV_CMD_DO_CANCEL_MAG_CAL,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            CmdOpts::default(),
        )
        .await
    }

    /// Send a single `MANUAL_CONTROL` frame to the locked vehicle (`buttons = 0`).
    /// Returns `Err(CommandError::NoVehicle)` if no vehicle is currently connected.
    pub async fn send_manual_control(
        &self,
        roll: f32,
        pitch: f32,
        thr: f32,
        yaw: f32,
    ) -> Result<(), CommandError> {
        let target_sysid = self
            .live_state
            .borrow()
            .identity
            .as_ref()
            .map(|id| id.system_id)
            .ok_or(CommandError::NoVehicle)?;
        let (x, y, z, r) = axes_to_manual(roll, pitch, thr, yaw);
        let msg = manual_control_msg(target_sysid, x, y, z, r);
        self.sender.send(&msg).await?;
        Ok(())
    }

    /// Motor test (MAV_CMD_DO_MOTOR_TEST). Throttle is capped at [MOTOR_TEST_MAX_THROTTLE_PCT]
    /// and duration at [MOTOR_TEST_MAX_DURATION_S] in the core, whatever the UI sends.
    ///
    /// Refused immediately if vehicle is armed.
    /// param1 = motor index (1-based), param2 = 0 (percent), param3 = throttle %, param4 = seconds.
    pub async fn motor_test(
        &self,
        motor: u8,
        throttle_pct: f32,
        duration_s: f32,
    ) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        if self.is_armed_or_arming() {
            return Err(CommandError::PreconditionFailed(
                "motor test refused while armed".to_string(),
            ));
        }
        if motor == 0 {
            return Err(CommandError::InvalidInput(
                "motor index must be >= 1".to_string(),
            ));
        }
        if !throttle_pct.is_finite() || !(0.0..=MOTOR_TEST_MAX_THROTTLE_PCT).contains(&throttle_pct)
        {
            return Err(CommandError::InvalidInput(format!(
                "throttle percentage must be between 0 and {MOTOR_TEST_MAX_THROTTLE_PCT}, got {throttle_pct}"
            )));
        }
        if !duration_s.is_finite() || duration_s <= 0.0 || duration_s > MOTOR_TEST_MAX_DURATION_S {
            return Err(CommandError::InvalidInput(format!(
                "duration must be between 0 and {MOTOR_TEST_MAX_DURATION_S} seconds, got {duration_s}"
            )));
        }
        self.command_long(
            MavCmd::MAV_CMD_DO_MOTOR_TEST,
            [
                motor as f32,
                0.0, // MOTOR_TEST_THROTTLE_PERCENT
                throttle_pct,
                duration_s,
                0.0,
                0.0,
                0.0,
            ],
            CmdOpts::default(),
        )
        .await
    }

    /// Trigger a single camera shutter capture via `MAV_CMD_DO_DIGICAM_CONTROL` (param5 = 1).
    pub async fn take_photo(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        let (cmd, params) = take_photo_params();
        self.command_long(cmd, params, CmdOpts::default()).await
    }

    /// Enable or disable distance-based camera triggering via `MAV_CMD_DO_SET_CAM_TRIGG_DIST`
    /// (`distance_m == 0.0` disables triggering).
    pub async fn set_camera_trigger_distance(
        &self,
        distance_m: f32,
    ) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        let (cmd, params) = trigger_distance_params(distance_m)?;
        self.command_long(cmd, params, CmdOpts::default()).await
    }

    /// Point the gimbal to `(pitch_deg, yaw_deg)` in MAVLink targeting mode (`MAV_CMD_DO_MOUNT_CONTROL`).
    /// Pitch is clamped to `[-90, +30]` deg and yaw to `[-180, +180]` deg.
    pub async fn set_gimbal_angles(
        &self,
        pitch_deg: f32,
        yaw_deg: f32,
    ) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        let (cmd, params) = mount_control_params(pitch_deg, yaw_deg)?;
        self.command_long(cmd, params, CmdOpts::default()).await
    }

    /// Reset gimbal mount to neutral preset (`MAV_MOUNT_MODE_NEUTRAL` = 1).
    pub async fn set_gimbal_neutral(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        let (cmd, params) = mount_neutral_params();
        self.command_long(cmd, params, CmdOpts::default()).await
    }

    /// Switch gimbal mount to RC targeting preset (`MAV_MOUNT_MODE_RC_TARGETING` = 3).
    pub async fn set_gimbal_rc_targeting(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        let (cmd, params) = mount_rc_targeting_params();
        self.command_long(cmd, params, CmdOpts::default()).await
    }

    /// Point camera/gimbal Region of Interest to `(lat, lon, alt_m)` via `MAV_CMD_DO_SET_ROI_LOCATION`.
    pub async fn set_roi_location(
        &self,
        lat: f64,
        lon: f64,
        alt_m: f32,
    ) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        let (cmd, params) = set_roi_location_params(lat, lon, alt_m)?;
        self.command_long(cmd, params, CmdOpts::default()).await
    }

    /// Clear active Region of Interest via `MAV_CMD_DO_SET_ROI_NONE`.
    pub async fn set_roi_none(&self) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        let (cmd, params) = set_roi_none_params();
        self.command_long(cmd, params, CmdOpts::default()).await
    }

    /// Sets a single servo output PWM value (`MAV_CMD_DO_SET_SERVO`).
    /// `instance` is 1-based (`1..=16`), `pwm` is in `800..=2200` µs.
    /// Refused immediately if the vehicle is armed or in the arm window.
    pub async fn set_servo(&self, instance: u8, pwm: u16) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        if self.is_armed_or_arming() {
            return Err(CommandError::PreconditionFailed(
                "servo test refused while armed".to_string(),
            ));
        }
        let (cmd, params) = set_servo_params(instance, pwm)?;
        self.command_long(cmd, params, CmdOpts::default()).await
    }

    /// Sets a relay state (`MAV_CMD_DO_SET_RELAY`).
    /// `instance` is 0-based (`0..=5` for `RELAY1..RELAY6` / `RELAY_PIN..`).
    /// Refused immediately if the vehicle is armed or in the arm window.
    pub async fn set_relay(&self, instance: u8, on: bool) -> Result<MavResult, CommandError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CommandError::NoVehicle);
        }
        if self.is_armed_or_arming() {
            return Err(CommandError::PreconditionFailed(
                "relay command refused while armed".to_string(),
            ));
        }
        let (cmd, params) = set_relay_params(instance, on)?;
        self.command_long(cmd, params, CmdOpts::default()).await
    }

    /// Requests a telemetry message emission interval via `MAV_CMD_SET_MESSAGE_INTERVAL`.
    /// `interval_us` is in microseconds (`> 0.0`), `0.0` for default rate, or `-1.0` to disable.
    pub async fn set_message_interval_us(
        &self,
        message_id: u32,
        interval_us: f32,
    ) -> Result<(), CommandError> {
        let target = self
            .live_state
            .borrow()
            .identity
            .clone()
            .ok_or(CommandError::NoVehicle)?;
        let msg = set_message_interval_msg(
            target.system_id,
            target.component_id,
            message_id,
            interval_us,
        );
        self.sender.send(&msg).await?;
        Ok(())
    }
}

/// Hard core limit for motor test throttle (percent). Props may be on: keep it low.
pub const MOTOR_TEST_MAX_THROTTLE_PCT: f32 = 20.0;
/// Hard core limit for one motor test run (seconds).
pub const MOTOR_TEST_MAX_DURATION_S: f32 = 5.0;

/// Maximum servo output channel index supported (`1..=16`).
pub const SERVO_MAX_OUTPUTS: u8 = 16;
/// Minimum allowed servo PWM in microseconds.
pub const SERVO_PWM_MIN: u16 = 800;
/// Maximum allowed servo PWM in microseconds.
pub const SERVO_PWM_MAX: u16 = 2200;
/// Maximum relay instance count (`0..=5` for `RELAY1..6`).
pub const RELAY_MAX_OUTPUTS: u8 = 6;

/// Minimum gimbal pitch angle in degrees.
pub const GIMBAL_PITCH_MIN_DEG: f32 = -90.0;
/// Maximum gimbal pitch angle in degrees.
pub const GIMBAL_PITCH_MAX_DEG: f32 = 30.0;
/// Minimum gimbal yaw angle in degrees.
pub const GIMBAL_YAW_MIN_DEG: f32 = -180.0;
/// Maximum gimbal yaw angle in degrees.
pub const GIMBAL_YAW_MAX_DEG: f32 = 180.0;

/// MAVLink mount mode: neutral (1).
pub const MAV_MOUNT_MODE_NEUTRAL: u8 = 1;
/// MAVLink mount mode: MAVLink targeting (2).
pub const MAV_MOUNT_MODE_MAVLINK_TARGETING: u8 = 2;
/// MAVLink mount mode: RC targeting (3).
pub const MAV_MOUNT_MODE_RC_TARGETING: u8 = 3;

/// Clamps gimbal pitch to `[-90, +30]` deg and yaw to `[-180, +180]` deg
/// (non-finite values map to `0.0`).
pub fn clamp_gimbal_angles(pitch_deg: f32, yaw_deg: f32) -> (f32, f32) {
    let p = if pitch_deg.is_finite() {
        pitch_deg.clamp(GIMBAL_PITCH_MIN_DEG, GIMBAL_PITCH_MAX_DEG)
    } else {
        0.0
    };
    let y = if yaw_deg.is_finite() {
        yaw_deg.clamp(GIMBAL_YAW_MIN_DEG, GIMBAL_YAW_MAX_DEG)
    } else {
        0.0
    };
    (p, y)
}

/// Returns `(MavCmd, params)` for taking one photo via `MAV_CMD_DO_DIGICAM_CONTROL` (param5 = 1).
pub fn take_photo_params() -> (MavCmd, [f32; 7]) {
    (
        MavCmd::MAV_CMD_DO_DIGICAM_CONTROL,
        [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    )
}

/// Returns `(MavCmd, params)` for `MAV_CMD_DO_SET_CAM_TRIGG_DIST` (`distance_m == 0.0` disables).
pub fn trigger_distance_params(distance_m: f32) -> Result<(MavCmd, [f32; 7]), CommandError> {
    if !distance_m.is_finite() || distance_m < 0.0 {
        return Err(CommandError::InvalidInput(format!(
            "camera trigger distance must be finite and >= 0, got {distance_m}"
        )));
    }
    Ok((
        MavCmd::MAV_CMD_DO_SET_CAM_TRIGG_DIST,
        [distance_m, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ))
}

/// Returns `(MavCmd, params)` for `MAV_CMD_DO_MOUNT_CONTROL` in MAVLink targeting mode (mode 2).
#[allow(deprecated)]
pub fn mount_control_params(
    pitch_deg: f32,
    yaw_deg: f32,
) -> Result<(MavCmd, [f32; 7]), CommandError> {
    if !pitch_deg.is_finite() || !yaw_deg.is_finite() {
        return Err(CommandError::InvalidInput(format!(
            "gimbal angles must be finite, got pitch={pitch_deg}, yaw={yaw_deg}"
        )));
    }
    let (pitch, yaw) = clamp_gimbal_angles(pitch_deg, yaw_deg);
    Ok((
        MavCmd::MAV_CMD_DO_MOUNT_CONTROL,
        [
            pitch,
            0.0,
            yaw,
            0.0,
            0.0,
            0.0,
            f32::from(MAV_MOUNT_MODE_MAVLINK_TARGETING),
        ],
    ))
}

/// Returns `(MavCmd, params)` for gimbal neutral preset (`MAV_MOUNT_MODE_NEUTRAL` = 1).
#[allow(deprecated)]
pub fn mount_neutral_params() -> (MavCmd, [f32; 7]) {
    (
        MavCmd::MAV_CMD_DO_MOUNT_CONTROL,
        [
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            f32::from(MAV_MOUNT_MODE_NEUTRAL),
        ],
    )
}

/// Returns `(MavCmd, params)` for gimbal RC targeting preset (`MAV_MOUNT_MODE_RC_TARGETING` = 3).
#[allow(deprecated)]
pub fn mount_rc_targeting_params() -> (MavCmd, [f32; 7]) {
    (
        MavCmd::MAV_CMD_DO_MOUNT_CONTROL,
        [
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            f32::from(MAV_MOUNT_MODE_RC_TARGETING),
        ],
    )
}

/// Returns `(MavCmd, params)` for `MAV_CMD_DO_SET_ROI_LOCATION` (param5 = lat, param6 = lon, param7 = alt).
pub fn set_roi_location_params(
    lat: f64,
    lon: f64,
    alt_m: f32,
) -> Result<(MavCmd, [f32; 7]), CommandError> {
    if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
        return Err(CommandError::InvalidInput(format!(
            "ROI latitude must be between -90.0 and +90.0 degrees, got {lat}"
        )));
    }
    if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
        return Err(CommandError::InvalidInput(format!(
            "ROI longitude must be between -180.0 and +180.0 degrees, got {lon}"
        )));
    }
    if !alt_m.is_finite() {
        return Err(CommandError::InvalidInput(format!(
            "ROI altitude must be finite, got {alt_m}"
        )));
    }
    Ok((
        MavCmd::MAV_CMD_DO_SET_ROI_LOCATION,
        [0.0, 0.0, 0.0, 0.0, lat as f32, lon as f32, alt_m],
    ))
}

/// Returns `(MavCmd, params)` for `MAV_CMD_DO_SET_ROI_NONE`.
pub fn set_roi_none_params() -> (MavCmd, [f32; 7]) {
    (MavCmd::MAV_CMD_DO_SET_ROI_NONE, [0.0; 7])
}

/// Builds a `COMMAND_LONG` MAVLink message with `confirmation = 0`.
pub fn build_command_long_msg(
    target_system: u8,
    target_component: u8,
    command: MavCmd,
    params: [f32; 7],
) -> MavMessage {
    MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system,
        target_component,
        command,
        confirmation: 0,
        param1: params[0],
        param2: params[1],
        param3: params[2],
        param4: params[3],
        param5: params[4],
        param6: params[5],
        param7: params[6],
    })
}

/// Builds a `COMMAND_LONG` message to take a single photo (`MAV_CMD_DO_DIGICAM_CONTROL`).
pub fn take_photo_msg(target_system: u8, target_component: u8) -> MavMessage {
    let (cmd, params) = take_photo_params();
    build_command_long_msg(target_system, target_component, cmd, params)
}

/// Builds a `COMMAND_LONG` message for `MAV_CMD_DO_SET_CAM_TRIGG_DIST`.
pub fn trigger_distance_msg(
    target_system: u8,
    target_component: u8,
    distance_m: f32,
) -> Result<MavMessage, CommandError> {
    let (cmd, params) = trigger_distance_params(distance_m)?;
    Ok(build_command_long_msg(
        target_system,
        target_component,
        cmd,
        params,
    ))
}

/// Builds a `COMMAND_LONG` message for `MAV_CMD_DO_MOUNT_CONTROL` in MAVLink targeting mode (2).
pub fn mount_control_msg(
    target_system: u8,
    target_component: u8,
    pitch_deg: f32,
    yaw_deg: f32,
) -> Result<MavMessage, CommandError> {
    let (cmd, params) = mount_control_params(pitch_deg, yaw_deg)?;
    Ok(build_command_long_msg(
        target_system,
        target_component,
        cmd,
        params,
    ))
}

/// Builds a `COMMAND_LONG` message for gimbal neutral mode (1).
pub fn mount_neutral_msg(target_system: u8, target_component: u8) -> MavMessage {
    let (cmd, params) = mount_neutral_params();
    build_command_long_msg(target_system, target_component, cmd, params)
}

/// Builds a `COMMAND_LONG` message for gimbal RC targeting mode (3).
pub fn mount_rc_targeting_msg(target_system: u8, target_component: u8) -> MavMessage {
    let (cmd, params) = mount_rc_targeting_params();
    build_command_long_msg(target_system, target_component, cmd, params)
}

/// Builds a `COMMAND_LONG` message for `MAV_CMD_DO_SET_ROI_LOCATION`.
pub fn set_roi_location_msg(
    target_system: u8,
    target_component: u8,
    lat: f64,
    lon: f64,
    alt_m: f32,
) -> Result<MavMessage, CommandError> {
    let (cmd, params) = set_roi_location_params(lat, lon, alt_m)?;
    Ok(build_command_long_msg(
        target_system,
        target_component,
        cmd,
        params,
    ))
}

/// Builds a `COMMAND_LONG` message for `MAV_CMD_DO_SET_ROI_NONE`.
pub fn set_roi_none_msg(target_system: u8, target_component: u8) -> MavMessage {
    let (cmd, params) = set_roi_none_params();
    build_command_long_msg(target_system, target_component, cmd, params)
}

/// Returns `(MavCmd, params)` for `MAV_CMD_DO_SET_SERVO` (`instance` in `1..=16`, `pwm` in `800..=2200`).
pub fn set_servo_params(instance: u8, pwm: u16) -> Result<(MavCmd, [f32; 7]), CommandError> {
    if !(1..=SERVO_MAX_OUTPUTS).contains(&instance) {
        return Err(CommandError::InvalidInput(format!(
            "servo instance must be between 1 and {SERVO_MAX_OUTPUTS}, got {instance}"
        )));
    }
    if !(SERVO_PWM_MIN..=SERVO_PWM_MAX).contains(&pwm) {
        return Err(CommandError::InvalidInput(format!(
            "servo PWM must be between {SERVO_PWM_MIN} and {SERVO_PWM_MAX}, got {pwm}"
        )));
    }
    Ok((
        MavCmd::MAV_CMD_DO_SET_SERVO,
        [f32::from(instance), f32::from(pwm), 0.0, 0.0, 0.0, 0.0, 0.0],
    ))
}

/// Builds a `COMMAND_LONG` message for `MAV_CMD_DO_SET_SERVO`.
pub fn set_servo_msg(
    target_system: u8,
    target_component: u8,
    instance: u8,
    pwm: u16,
) -> Result<MavMessage, CommandError> {
    let (cmd, params) = set_servo_params(instance, pwm)?;
    Ok(build_command_long_msg(
        target_system,
        target_component,
        cmd,
        params,
    ))
}

/// Returns `(MavCmd, params)` for `MAV_CMD_DO_SET_RELAY` (`instance` 0-based `0..16`).
pub fn set_relay_params(instance: u8, on: bool) -> Result<(MavCmd, [f32; 7]), CommandError> {
    if instance >= 16 {
        return Err(CommandError::InvalidInput(format!(
            "relay instance must be < 16, got {instance}"
        )));
    }
    let state = if on { 1.0 } else { 0.0 };
    Ok((
        MavCmd::MAV_CMD_DO_SET_RELAY,
        [f32::from(instance), state, 0.0, 0.0, 0.0, 0.0, 0.0],
    ))
}

/// Formats a `MavResult` ACK returned by `DO_SET_SERVO` / `DO_SET_RELAY`.
pub fn format_ack_result(result: MavResult) -> String {
    match result {
        MavResult::MAV_RESULT_ACCEPTED => {
            crate::lang::pick("Kabul edildi (ACCEPTED)", "Accepted (ACCEPTED)").to_string()
        }
        other => format!("{other:?}"),
    }
}

/// Builds a `COMMAND_LONG` message for `MAV_CMD_DO_SET_RELAY`.
pub fn set_relay_msg(
    target_system: u8,
    target_component: u8,
    instance: u8,
    on: bool,
) -> Result<MavMessage, CommandError> {
    let (cmd, params) = set_relay_params(instance, on)?;
    Ok(build_command_long_msg(
        target_system,
        target_component,
        cmd,
        params,
    ))
}

/// Builds a `COMMAND_LONG` message for `MAV_CMD_SET_MESSAGE_INTERVAL`.
/// `interval_us`: `> 0.0` for microsecond interval, `0.0` for default rate, `-1.0` to disable.
pub fn set_message_interval_msg(
    target_system: u8,
    target_component: u8,
    message_id: u32,
    interval_us: f32,
) -> MavMessage {
    build_command_long_msg(
        target_system,
        target_component,
        MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
        [message_id as f32, interval_us, 0.0, 0.0, 0.0, 0.0, 0.0],
    )
}

fn sanitize_manual_axis(val: f32) -> f32 {
    if val.is_finite() {
        val.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Converts normalized stick axes (`-1.0..=1.0`, centre `0.0`; non-finite -> `0.0`)
/// into MAVLink `MANUAL_CONTROL` integer ranges:
/// `(x = pitch [-1000..=1000], y = roll [-1000..=1000], z = throttle [0..=1000] with centre 500, r = yaw [-1000..=1000])`.
pub fn axes_to_manual(roll: f32, pitch: f32, thr: f32, yaw: f32) -> (i16, i16, i16, i16) {
    let x = (sanitize_manual_axis(pitch) * 1000.0)
        .round()
        .clamp(-1000.0, 1000.0) as i16;
    let y = (sanitize_manual_axis(roll) * 1000.0)
        .round()
        .clamp(-1000.0, 1000.0) as i16;
    let z = ((sanitize_manual_axis(thr) + 1.0) * 500.0)
        .round()
        .clamp(0.0, 1000.0) as i16;
    let r = (sanitize_manual_axis(yaw) * 1000.0)
        .round()
        .clamp(-1000.0, 1000.0) as i16;
    (x, y, z, r)
}

/// Builds a `MANUAL_CONTROL` MAVLink message targeting `target_sysid` with `buttons = 0`.
pub fn manual_control_msg(target_sysid: u8, x: i16, y: i16, z: i16, r: i16) -> MavMessage {
    MavMessage::MANUAL_CONTROL(MANUAL_CONTROL_DATA {
        target: target_sysid,
        x: x.clamp(-1000, 1000),
        y: y.clamp(-1000, 1000),
        z: z.clamp(0, 1000),
        r: r.clamp(-1000, 1000),
        buttons: 0,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::{Connection, ConnectionEvent, ConnectionOptions};
    use crate::link::{Link, MavHeader, decode_datagram, encode_v2};
    use crate::security::Signer;
    use mavlink::dialects::ardupilotmega::{
        COMMAND_ACK_DATA, COMMAND_LONG_DATA, HEARTBEAT_DATA, MavAutopilot, MavCmd, MavModeFlag,
        MavSeverity, MavState, MavType, STATUSTEXT_DATA,
    };
    use tokio::net::UdpSocket;

    fn fast_options(allow_blocked_arm: bool) -> ConnectionOptions {
        ConnectionOptions {
            heartbeat_interval: Duration::from_millis(50),
            vehicle_timeout: Duration::from_millis(500),
            request_streams: false,
            stream_retry_after: Duration::from_secs(60),
            stream_max_retries: 0,
            monitor: crate::security::MonitorConfig::default(),
            allow_blocked_arm,
            ..ConnectionOptions::default()
        }
    }

    fn vehicle_heartbeat(custom_mode: u32, armed: bool) -> MavMessage {
        let mut base_mode = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
        if armed {
            base_mode = MavModeFlag::from_bits_truncate(base_mode.bits() | 0x80);
        }
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode,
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

    fn statustext(text: &str) -> MavMessage {
        let mut text_bytes = [0u8; 50];
        let bytes = text.as_bytes();
        let len = bytes.len().min(50);
        text_bytes[..len].copy_from_slice(&bytes[..len]);
        MavMessage::STATUSTEXT(STATUSTEXT_DATA {
            severity: MavSeverity::MAV_SEVERITY_CRITICAL,
            text: text_bytes.into(),
            id: 0,
            chunk_seq: 0,
        })
    }

    struct FakeVehicle {
        socket: UdpSocket,
        gcs: std::net::SocketAddr,
        seq: u8,
        signer: Option<Signer>,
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

        async fn collect_command_longs(&self, dur: Duration) -> Vec<COMMAND_LONG_DATA> {
            let deadline = tokio::time::Instant::now() + dur;
            let mut out = Vec::new();
            let mut buf = vec![0u8; 2048];
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f
                        && let MavMessage::COMMAND_LONG(c) = f.message
                    {
                        out.push(c);
                    }
                }
            }
            out
        }

        async fn wait_set_position_target(
            &self,
            dur: Duration,
        ) -> Option<SET_POSITION_TARGET_GLOBAL_INT_DATA> {
            let deadline = tokio::time::Instant::now() + dur;
            let mut buf = vec![0u8; 2048];
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f
                        && let MavMessage::SET_POSITION_TARGET_GLOBAL_INT(p) = f.message
                    {
                        return Some(p);
                    }
                }
            }
            None
        }
    }

    async fn setup_test_conn(allow_blocked_arm: bool) -> (Connection, FakeVehicle) {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let conn = Connection::start(link, fast_options(allow_blocked_arm));
        let vehicle = FakeVehicle::new(addr).await;
        (conn, vehicle)
    }

    async fn wait_vehicle_connected(conn: &mut Connection, vehicle: &mut FakeVehicle) {
        vehicle.send(&vehicle_heartbeat(0, false)).await;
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
        // Give run loop a small moment to flush watch channel
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_ack_accepted() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        let cmd_task = tokio::spawn(async move {
            client
                .command_long(
                    MavCmd::MAV_CMD_DO_SET_MODE,
                    [1.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    CmdOpts {
                        timeout: Duration::from_millis(400),
                        retries: 1,
                        source: CommandSource::User,
                    },
                )
                .await
        });

        let received = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive COMMAND_LONG");
        assert_eq!(received.command, MavCmd::MAV_CMD_DO_SET_MODE);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_MODE,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = cmd_task.await.unwrap();
        assert_eq!(res.unwrap(), MavResult::MAV_RESULT_ACCEPTED);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_ack_denied_with_statustext_reasons() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        // Vehicle sends a pre-arm status message first
        vehicle
            .send(&statustext("PreArm: Compass not calibrated"))
            .await;
        tokio::time::sleep(Duration::from_millis(50)).await;

        let cmd_task = tokio::spawn(async move {
            client
                .command_long(
                    MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                    [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    CmdOpts {
                        timeout: Duration::from_millis(500),
                        retries: 1,
                        source: CommandSource::User,
                    },
                )
                .await
        });

        let _ = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive COMMAND_LONG");

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                MavResult::MAV_RESULT_DENIED,
            ))
            .await;

        // Vehicle sends a second status message 100 ms after ACK
        tokio::time::sleep(Duration::from_millis(100)).await;
        vehicle.send(&statustext("PreArm: Check GPS")).await;

        let res = cmd_task.await.unwrap();
        match res {
            Err(CommandError::Rejected { result, reasons }) => {
                assert_eq!(result, MavResult::MAV_RESULT_DENIED);
                assert!(
                    reasons.contains(&"PreArm: Compass not calibrated".to_string()),
                    "missing pre-ACK reason in {reasons:?}"
                );
                assert!(
                    reasons.contains(&"PreArm: Check GPS".to_string()),
                    "missing post-ACK reason in {reasons:?}"
                );
            }
            other => panic!("expected Rejected with reasons, got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_timeout_and_retries_confirmation_increments() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        let cmd_task = tokio::spawn(async move {
            client
                .command_long(
                    MavCmd::MAV_CMD_DO_SET_MODE,
                    [1.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    CmdOpts {
                        timeout: Duration::from_millis(100),
                        retries: 3,
                        source: CommandSource::User,
                    },
                )
                .await
        });

        // Collect all packets over 600 ms without acknowledging
        let packets = vehicle
            .collect_command_longs(Duration::from_millis(600))
            .await;
        let confs: Vec<u8> = packets.iter().map(|p| p.confirmation).collect();
        assert!(confs.contains(&0), "expected confirmation 0");
        assert!(confs.contains(&1), "expected confirmation 1");
        assert!(confs.contains(&2), "expected confirmation 2");
        assert!(confs.contains(&3), "expected confirmation 3");

        let res = cmd_task.await.unwrap();
        assert!(matches!(res, Err(CommandError::Timeout)));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_in_progress_then_accepted() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        let cmd_task = tokio::spawn(async move {
            client
                .command_long(
                    MavCmd::MAV_CMD_DO_SET_MODE,
                    [1.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    CmdOpts {
                        timeout: Duration::from_millis(150),
                        retries: 1,
                        source: CommandSource::User,
                    },
                )
                .await
        });

        let _ = vehicle
            .wait_command_long(Duration::from_millis(200))
            .await
            .expect("vehicle did not receive initial command");

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_MODE,
                MavResult::MAV_RESULT_IN_PROGRESS,
            ))
            .await;

        // Wait longer than timeout (150ms). Vehicle should NOT receive a retry packet.
        let extra = vehicle
            .collect_command_longs(Duration::from_millis(300))
            .await;
        assert!(
            extra.is_empty(),
            "expected NO retries while IN_PROGRESS, got {extra:?}"
        );

        // Now vehicle sends ACCEPTED
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_MODE,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = cmd_task.await.unwrap();
        assert_eq!(res.unwrap(), MavResult::MAV_RESULT_ACCEPTED);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_arm_blocked_by_unsigned_link() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        let res = client.arm(false).await;
        match res {
            Err(CommandError::Blocked(blockers)) => {
                assert!(blockers.contains(&ArmBlocker::UnsignedLink));
                assert!(blockers.contains(&ArmBlocker::ParamsNotLoaded));
            }
            other => panic!("expected Blocked by UnsignedLink, got {other:?}"),
        }

        let sent = vehicle
            .collect_command_longs(Duration::from_millis(150))
            .await;
        assert!(
            sent.is_empty(),
            "blocked arm must NOT send any packet to vehicle"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_arm_allowed_with_allow_blocked_arm() {
        let (mut conn, mut vehicle) = setup_test_conn(true).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        let arm_task = tokio::spawn(async move { client.arm(false).await });

        let cmd = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected ARM command to be sent when override is enabled");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_COMPONENT_ARM_DISARM);
        assert_eq!(cmd.param1, 1.0);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = arm_task.await.unwrap();
        assert_eq!(res.unwrap(), MavResult::MAV_RESULT_ACCEPTED);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_set_mode_marks_change_expected() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        let mode_task = tokio::spawn(async move { client.set_mode(4).await });

        let _ = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected DO_SET_MODE command");

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_MODE,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = mode_task.await.unwrap();
        assert_eq!(res.unwrap(), MavResult::MAV_RESULT_ACCEPTED);

        // Vehicle switches mode to 4 and sends HEARTBEAT
        vehicle.send(&vehicle_heartbeat(4, false)).await;

        // Drain events until ModeChanged is received
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        let mut saw_expected_mode_change = false;
        while let Ok(Some(ev)) = tokio::time::timeout_at(deadline, conn.next_event()).await {
            if let ConnectionEvent::Security(crate::security::SecurityEvent::ModeChanged {
                from,
                to,
                expected,
            }) = ev
            {
                assert_eq!(from, 0);
                assert_eq!(to, 4);
                assert!(expected, "mode change must be marked expected");
                saw_expected_mode_change = true;
                break;
            }
        }
        assert!(
            saw_expected_mode_change,
            "did not observe ModeChanged event"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_takeoff_refused_when_not_guided_or_disarmed() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        // 1. Disarmed + STABILIZE (0)
        assert!(matches!(
            client.takeoff(10.0).await,
            Err(CommandError::PreconditionFailed(_))
        ));

        // 2. Armed + STABILIZE (0)
        vehicle.send(&vehicle_heartbeat(0, true)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(matches!(
            client.takeoff(10.0).await,
            Err(CommandError::PreconditionFailed(_))
        ));

        // 3. Disarmed + GUIDED (4)
        vehicle.send(&vehicle_heartbeat(4, false)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(matches!(
            client.takeoff(10.0).await,
            Err(CommandError::PreconditionFailed(_))
        ));

        // 4. Armed + GUIDED (4) -> allowed!
        vehicle.send(&vehicle_heartbeat(4, true)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;

        let to_task = tokio::spawn(async move { client.takeoff(15.0).await });

        let cmd = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected TAKEOFF command to be sent");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_NAV_TAKEOFF);
        assert_eq!(cmd.param7, 15.0);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_NAV_TAKEOFF,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert_eq!(
            to_task.await.unwrap().unwrap(),
            MavResult::MAV_RESULT_ACCEPTED
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_goto_validation() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        // Altitude out of bounds (< 1.0 or > 120.0)
        assert!(matches!(
            client.goto(41.0, 29.0, 0.5).await,
            Err(CommandError::InvalidInput(_))
        ));
        assert!(matches!(
            client.goto(41.0, 29.0, 150.0).await,
            Err(CommandError::InvalidInput(_))
        ));

        // Coordinates out of bounds
        assert!(matches!(
            client.goto(95.0, 29.0, 10.0).await,
            Err(CommandError::InvalidInput(_))
        ));
        assert!(matches!(
            client.goto(41.0, 190.0, 10.0).await,
            Err(CommandError::InvalidInput(_))
        ));

        // Not GUIDED (mode 0)
        assert!(matches!(
            client.goto(41.0, 29.0, 10.0).await,
            Err(CommandError::PreconditionFailed(_))
        ));

        // Set GUIDED mode (4)
        vehicle.send(&vehicle_heartbeat(4, true)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;

        // Valid goto
        let res = client.goto(41.0123456, 28.9876543, 25.0).await;
        assert!(res.is_ok());

        let target = vehicle
            .wait_set_position_target(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive SET_POSITION_TARGET_GLOBAL_INT");
        assert_eq!(
            target.coordinate_frame,
            MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT
        );
        assert_eq!(target.lat_int, 410123456);
        assert_eq!(target.lon_int, 289876543);
        assert_eq!(target.alt, 25.0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_start_mission_requires_armed() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        // Not armed -> PreconditionFailed
        let res = client.start_mission().await;
        assert!(matches!(res, Err(CommandError::PreconditionFailed(_))));

        // Armed -> set_mode(AUTO) then MISSION_START
        vehicle.send(&vehicle_heartbeat(0, true)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;

        let start_task = tokio::spawn(async move { client.start_mission().await });

        // Vehicle receives DO_SET_MODE (mode 3 = AUTO)
        let cmd = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive DO_SET_MODE");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_DO_SET_MODE);
        assert_eq!(cmd.param2, crate::vehicle::MODE_AUTO as f32);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_MODE,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        // Vehicle receives MAV_CMD_MISSION_START
        let cmd2 = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive MAV_CMD_MISSION_START");
        assert_eq!(cmd2.command, MavCmd::MAV_CMD_MISSION_START);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_MISSION_START,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = start_task.await.unwrap();
        assert_eq!(res.unwrap(), MavResult::MAV_RESULT_ACCEPTED);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_reboot_autopilot_refused_when_armed_sent_when_disarmed() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        // 1. Armed -> PreconditionFailed
        vehicle.send(&vehicle_heartbeat(0, true)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        let res = client.reboot_autopilot().await;
        assert!(matches!(res, Err(CommandError::PreconditionFailed(_))));

        // 2. Disarmed -> sent and ACK accepted
        vehicle.send(&vehicle_heartbeat(0, false)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;

        let reboot_task = tokio::spawn(async move { client.reboot_autopilot().await });

        let cmd = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN);
        assert_eq!(cmd.param1, 1.0);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = reboot_task.await.unwrap();
        assert_eq!(res.unwrap(), MavResult::MAV_RESULT_ACCEPTED);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_reboot_to_bootloader_refused_when_armed_sent_when_disarmed() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        // 1. Armed -> PreconditionFailed
        vehicle.send(&vehicle_heartbeat(0, true)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        let res = client.reboot_to_bootloader().await;
        assert!(matches!(res, Err(CommandError::PreconditionFailed(_))));

        // 2. Disarmed -> sent with param1 = 3.0 and ACK accepted
        vehicle.send(&vehicle_heartbeat(0, false)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;

        let reboot_task = tokio::spawn(async move { client.reboot_to_bootloader().await });

        let cmd = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN);
        assert_eq!(cmd.param1, 3.0);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = reboot_task.await.unwrap();
        assert_eq!(res.unwrap(), MavResult::MAV_RESULT_ACCEPTED);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_motor_test_refused_right_after_arm_ack_before_heartbeat() {
        let (mut conn, mut vehicle) = setup_test_conn(true).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        let arm_client = client.clone();
        let arm_task = tokio::spawn(async move { arm_client.arm(false).await });
        let cmd = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive ARM");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_COMPONENT_ARM_DISARM);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert_eq!(
            arm_task.await.unwrap().unwrap(),
            MavResult::MAV_RESULT_ACCEPTED
        );

        // No armed HEARTBEAT yet: the guard must still refuse.
        assert!(!client.live_state.borrow().armed);
        let res = client.motor_test(1, 10.0, 1.0).await;
        assert!(matches!(res, Err(CommandError::PreconditionFailed(_))));
        let res = client.reboot_autopilot().await;
        assert!(matches!(res, Err(CommandError::PreconditionFailed(_))));
    }

    #[test]
    fn test_axes_to_manual_centre_and_deflections() {
        assert_eq!(axes_to_manual(0.0, 0.0, 0.0, 0.0), (0, 0, 500, 0));
        assert_eq!(axes_to_manual(1.0, 1.0, 1.0, 1.0), (1000, 1000, 1000, 1000));
        assert_eq!(
            axes_to_manual(-1.0, -1.0, -1.0, -1.0),
            (-1000, -1000, 0, -1000)
        );
        // Pitch maps to x, roll maps to y
        assert_eq!(axes_to_manual(0.5, -0.25, 0.0, 0.75), (-250, 500, 500, 750));
    }

    #[test]
    fn test_axes_to_manual_clamping_and_nan() {
        assert_eq!(
            axes_to_manual(5.0, -3.0, 2.0, -10.0),
            (-1000, 1000, 1000, -1000)
        );
        assert_eq!(
            axes_to_manual(-5.0, 3.0, -2.0, 10.0),
            (1000, -1000, 0, 1000)
        );
        assert_eq!(
            axes_to_manual(f32::NAN, f32::NAN, f32::NAN, f32::NAN),
            (0, 0, 500, 0)
        );
        assert_eq!(
            axes_to_manual(f32::INFINITY, f32::NEG_INFINITY, f32::NAN, 0.5),
            (0, 0, 500, 500)
        );
    }

    #[test]
    fn test_manual_control_msg_fields_and_clamping() {
        let msg = manual_control_msg(42, 1500, -1500, -10, 2000);
        match msg {
            MavMessage::MANUAL_CONTROL(d) => {
                assert_eq!(d.target, 42);
                assert_eq!(d.x, 1000);
                assert_eq!(d.y, -1000);
                assert_eq!(d.z, 0);
                assert_eq!(d.r, 1000);
                assert_eq!(d.buttons, 0);
            }
            other => panic!("expected MANUAL_CONTROL, got {other:?}"),
        }
    }

    #[test]
    fn test_camera_msg_builders() {
        match take_photo_msg(1, 1) {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.target_system, 1);
                assert_eq!(c.target_component, 1);
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_DIGICAM_CONTROL);
                assert_eq!(c.param5, 1.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }

        match trigger_distance_msg(1, 1, 12.5).unwrap() {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_SET_CAM_TRIGG_DIST);
                assert_eq!(c.param1, 12.5);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }

        match trigger_distance_msg(1, 1, 0.0).unwrap() {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_SET_CAM_TRIGG_DIST);
                assert_eq!(c.param1, 0.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }

        assert!(matches!(
            trigger_distance_msg(1, 1, -1.0),
            Err(CommandError::InvalidInput(_))
        ));
        assert!(matches!(
            trigger_distance_msg(1, 1, f32::NAN),
            Err(CommandError::InvalidInput(_))
        ));
    }

    #[test]
    #[allow(deprecated)]
    fn test_gimbal_and_roi_msg_builders() {
        // Clamping out-of-range pitch/yaw
        match mount_control_msg(1, 1, -120.0, 220.0).unwrap() {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_MOUNT_CONTROL);
                assert_eq!(c.param1, -90.0);
                assert_eq!(c.param3, 180.0);
                assert_eq!(c.param7, 2.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }

        match mount_control_msg(1, 1, 45.0, -210.0).unwrap() {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.param1, 30.0);
                assert_eq!(c.param3, -180.0);
                assert_eq!(c.param7, 2.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }

        assert!(matches!(
            mount_control_msg(1, 1, f32::NAN, 0.0),
            Err(CommandError::InvalidInput(_))
        ));

        match mount_neutral_msg(1, 1) {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_MOUNT_CONTROL);
                assert_eq!(c.param7, 1.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }

        match mount_rc_targeting_msg(1, 1) {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_MOUNT_CONTROL);
                assert_eq!(c.param7, 3.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }

        match set_roi_location_msg(1, 1, 41.0082, 28.9784, 15.0).unwrap() {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_SET_ROI_LOCATION);
                assert!((c.param5 - 41.0082_f32).abs() < 1e-5);
                assert!((c.param6 - 28.9784_f32).abs() < 1e-5);
                assert_eq!(c.param7, 15.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }

        assert!(matches!(
            set_roi_location_msg(1, 1, 95.0, 28.0, 0.0),
            Err(CommandError::InvalidInput(_))
        ));
        assert!(matches!(
            set_roi_location_msg(1, 1, 41.0, 185.0, 0.0),
            Err(CommandError::InvalidInput(_))
        ));
        assert!(matches!(
            set_roi_location_msg(1, 1, 41.0, 28.0, f32::INFINITY),
            Err(CommandError::InvalidInput(_))
        ));

        match set_roi_none_msg(1, 1) {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_SET_ROI_NONE);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    #[allow(deprecated)]
    async fn test_camera_gimbal_roi_command_ack_roundtrip() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        // 1. Take photo
        let c1 = client.clone();
        let t1 = tokio::spawn(async move { c1.take_photo().await });
        let rx1 = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected DO_DIGICAM_CONTROL");
        assert_eq!(rx1.command, MavCmd::MAV_CMD_DO_DIGICAM_CONTROL);
        assert_eq!(rx1.param5, 1.0);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_DIGICAM_CONTROL,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert_eq!(t1.await.unwrap().unwrap(), MavResult::MAV_RESULT_ACCEPTED);

        // 2. Trigger distance
        let c2 = client.clone();
        let t2 = tokio::spawn(async move { c2.set_camera_trigger_distance(15.0).await });
        let rx2 = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected DO_SET_CAM_TRIGG_DIST");
        assert_eq!(rx2.command, MavCmd::MAV_CMD_DO_SET_CAM_TRIGG_DIST);
        assert_eq!(rx2.param1, 15.0);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_CAM_TRIGG_DIST,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert_eq!(t2.await.unwrap().unwrap(), MavResult::MAV_RESULT_ACCEPTED);

        // 3. Gimbal angles
        let c3 = client.clone();
        let t3 = tokio::spawn(async move { c3.set_gimbal_angles(-45.0, 90.0).await });
        let rx3 = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected DO_MOUNT_CONTROL");
        assert_eq!(rx3.command, MavCmd::MAV_CMD_DO_MOUNT_CONTROL);
        assert_eq!(rx3.param1, -45.0);
        assert_eq!(rx3.param3, 90.0);
        assert_eq!(rx3.param7, 2.0);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_MOUNT_CONTROL,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert_eq!(t3.await.unwrap().unwrap(), MavResult::MAV_RESULT_ACCEPTED);

        // 4. ROI location + none
        let c4 = client.clone();
        let t4 = tokio::spawn(async move { c4.set_roi_location(41.0, 29.0, 10.0).await });
        let rx4 = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected DO_SET_ROI_LOCATION");
        assert_eq!(rx4.command, MavCmd::MAV_CMD_DO_SET_ROI_LOCATION);
        assert_eq!(rx4.param7, 10.0);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_ROI_LOCATION,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert_eq!(t4.await.unwrap().unwrap(), MavResult::MAV_RESULT_ACCEPTED);

        let c5 = client.clone();
        let t5 = tokio::spawn(async move { c5.set_roi_none().await });
        let rx5 = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected DO_SET_ROI_NONE");
        assert_eq!(rx5.command, MavCmd::MAV_CMD_DO_SET_ROI_NONE);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_ROI_NONE,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert_eq!(t5.await.unwrap().unwrap(), MavResult::MAV_RESULT_ACCEPTED);
    }

    #[test]
    fn test_servo_and_relay_msg_builders() {
        match set_servo_msg(1, 1, 5, 1500).unwrap() {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.target_system, 1);
                assert_eq!(c.target_component, 1);
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_SET_SERVO);
                assert_eq!(c.param1, 5.0);
                assert_eq!(c.param2, 1500.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }

        assert!(matches!(
            set_servo_msg(1, 1, 0, 1500),
            Err(CommandError::InvalidInput(_))
        ));
        assert!(matches!(
            set_servo_msg(1, 1, 17, 1500),
            Err(CommandError::InvalidInput(_))
        ));
        assert!(matches!(
            set_servo_msg(1, 1, 1, 799),
            Err(CommandError::InvalidInput(_))
        ));
        assert!(matches!(
            set_servo_msg(1, 1, 1, 2201),
            Err(CommandError::InvalidInput(_))
        ));

        match set_relay_msg(1, 1, 0, true).unwrap() {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_SET_RELAY);
                assert_eq!(c.param1, 0.0);
                assert_eq!(c.param2, 1.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }
        match set_relay_msg(1, 1, 3, false).unwrap() {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_DO_SET_RELAY);
                assert_eq!(c.param1, 3.0);
                assert_eq!(c.param2, 0.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }
        assert!(matches!(
            set_relay_msg(1, 1, 16, true),
            Err(CommandError::InvalidInput(_))
        ));

        match set_message_interval_msg(1, 1, 36, 200_000.0) {
            MavMessage::COMMAND_LONG(c) => {
                assert_eq!(c.command, MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL);
                assert_eq!(c.param1, 36.0);
                assert_eq!(c.param2, 200_000.0);
            }
            other => panic!("expected COMMAND_LONG, got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_servo_and_relay_armed_guard_and_ack() {
        let (mut conn, mut vehicle) = setup_test_conn(false).await;
        wait_vehicle_connected(&mut conn, &mut vehicle).await;
        let client = conn.commands();

        // Armed -> refused immediately without sending
        vehicle.send(&vehicle_heartbeat(0, true)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(matches!(
            client.set_servo(9, 1500).await,
            Err(CommandError::PreconditionFailed(_))
        ));
        assert!(matches!(
            client.set_relay(0, true).await,
            Err(CommandError::PreconditionFailed(_))
        ));

        // Disarmed -> sent and ACK returned
        vehicle.send(&vehicle_heartbeat(0, false)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;

        let c_servo = client.clone();
        let t_servo = tokio::spawn(async move { c_servo.set_servo(9, 1650).await });
        let rx_servo = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected DO_SET_SERVO");
        assert_eq!(rx_servo.command, MavCmd::MAV_CMD_DO_SET_SERVO);
        assert_eq!(rx_servo.param1, 9.0);
        assert_eq!(rx_servo.param2, 1650.0);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_SERVO,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert_eq!(
            t_servo.await.unwrap().unwrap(),
            MavResult::MAV_RESULT_ACCEPTED
        );

        let c_relay = client.clone();
        let t_relay = tokio::spawn(async move { c_relay.set_relay(2, true).await });
        let rx_relay = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("expected DO_SET_RELAY");
        assert_eq!(rx_relay.command, MavCmd::MAV_CMD_DO_SET_RELAY);
        assert_eq!(rx_relay.param1, 2.0);
        assert_eq!(rx_relay.param2, 1.0);
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_RELAY,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        assert_eq!(
            t_relay.await.unwrap().unwrap(),
            MavResult::MAV_RESULT_ACCEPTED
        );
    }
}
