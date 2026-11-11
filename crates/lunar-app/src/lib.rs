//! UI-independent application logic for LunarUAV GCS: telemetry snapshots,
//! health thresholds, connection states, and background sessions.

pub mod commands;
pub mod conn_state;
pub mod health;
pub mod session;
pub mod telemetry;

pub use commands::{CommandOutcome, UiError, map_cmd_error};
pub use conn_state::{ConnectionState, Tone, connection_state};
pub use health::{
    BatteryParams, HealthLevel, battery_level, ekf_level, fresh, gps_level, link_level, worst,
};
pub use session::{
    EventItem, EventSeverity, EventSource, LinkStatsSnapshot, Session, SessionSnapshot,
    SessionStatus,
};
pub use telemetry::{Telemetry, apply};
