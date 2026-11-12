//! UI-independent application logic for LunarUAV GCS: telemetry snapshots,
//! health thresholds, connection states, and background sessions.

pub mod alerts;
pub mod commands;
pub mod conn_state;
pub mod health;
pub mod params;
pub mod session;
pub mod sound;
pub mod telemetry;

pub use alerts::{AlertManager, AlertSeverity, HealthAlertKind, SecurityAlertItem};
pub use commands::{CommandOutcome, UiError, map_cmd_error};
pub use conn_state::{ConnectionState, Tone, connection_state};
pub use health::{
    BatteryParams, HealthAudioAction, HealthLevel, HealthMonitorState, battery_level, ekf_level,
    fresh, gps_level, link_level, worst,
};
pub use params::{
    FailsafeIssue, FailsafeSeverity, ParamDiff, ParamError, ParamFilter, ParamPullStatus,
    ParamValue, ParamWriteStatus, UiParam, diff_params, failsafe_issues, format_param_file,
    map_param_error, parse_param_file,
};
pub use session::{
    EventItem, EventSeverity, EventSource, LinkStatsSnapshot, Session, SessionSnapshot,
    SessionStatus,
};
pub use sound::SoundManager;
pub use telemetry::{Telemetry, apply};
