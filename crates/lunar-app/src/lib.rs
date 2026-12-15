//! UI-independent application logic for LunarUAV GCS: telemetry snapshots,
//! health thresholds, connection states, and background sessions.

pub mod alerts;
pub mod auth;
pub mod commands;
pub mod conn_state;
pub mod health;
pub mod keys;
pub mod layout;
pub mod mission;
pub mod params;
pub mod plugins;
pub mod session;
pub mod settings;
pub mod setup;
pub mod sound;
pub mod telemetry;

pub use alerts::{AlertManager, AlertSeverity, HealthAlertKind, SecurityAlertItem};
pub use auth::{AuthError, Permission, Role, User, UserStore, allows};
pub use commands::{CommandOutcome, UiError, map_cmd_error};
pub use conn_state::{ConnectionState, Tone, connection_state};
pub use health::{
    BatteryParams, HealthAudioAction, HealthLevel, HealthMonitorState, battery_level, ekf_level,
    fresh, gps_level, link_level, worst,
};
pub use keys::{KeyInfo, create_signing_key, delete_signing_key, list_signing_keys};
pub use layout::{
    DashboardView, KpiKind, LayoutError, LayoutStore, NormRect, WidgetInstance, WidgetKind,
};
pub use mission::{
    FenceCircle, FencePolygon, MissionDraft, RallyPoint, StartMissionGuard, UploadError,
    build_plan_json, clear_vehicle_mission, download_vehicle_mission, map_mission_error,
    missions_equal, parse_plan_json, start_mission_guard, upload_draft, validate_draft,
};
pub use params::{
    FailsafeIssue, FailsafeSeverity, ParamDiff, ParamError, ParamFilter, ParamPullStatus,
    ParamValue, ParamWriteStatus, UiParam, diff_params, failsafe_issues, format_param_file,
    map_param_error, parse_param_file,
};
pub use plugins::PluginManager;
pub use session::{
    EventItem, EventSeverity, EventSource, LinkStatsSnapshot, Session, SessionSnapshot,
    SessionStatus,
};
pub use settings::{
    AltUnit, AppSettings, ConnectionProfile, FlyLayoutProfile, LastConnectionSetting,
    MapLayerSetting, SpeedUnit, ThemeSetting,
};
pub use setup::{
    CalibStatus, CompassCalUiStatus, CompassProgressUi, CompassReportUi, DetectedBoardInfo,
    FlashProgressUi, FlashStage, MotorTestUiStatus, SetupSnapshot, SetupStep, board_id_name,
    calculate_volt_mult, compute_active_slot,
};
pub use sound::SoundManager;
pub use telemetry::{Telemetry, apply};
