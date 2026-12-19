//! UI-independent application logic for Lunar GCS: telemetry snapshots,
//! health thresholds, connection states, and background sessions.

pub mod agent_client;
pub mod airspace;
pub mod alerts;
pub mod auth;
pub mod commands;
pub mod conn_state;
pub mod ftp;
pub mod health;
pub mod keys;
pub mod layout;
pub mod log_ftp;
pub mod mission;
pub mod params;
pub mod plugins;
pub mod servo_functions;
pub mod session;
pub mod settings;
pub mod setup;
pub mod share;
pub mod signing_ports;
pub mod sim;
pub mod sound;
pub mod survey;
pub mod telemetry;
pub mod updates;
pub mod wx;

pub use agent_client::{AGENT_CALL_TIMEOUT, AgentClient, AgentError};
pub use airspace::{
    AIRSPACE_REFRESH_INTERVAL_SECS, AirspaceError, AirspaceIndex, AirspaceStore, BBox,
    CachedCountryAirspace, CountrySyncOutcome, CountrySyncStatus, Limit as AirspaceLimit,
    LimitUnit as AirspaceLimitUnit, OPENAIP_ATTRIBUTION, ReferenceDatum, Zone as AirspaceZone,
    ZoneKind, countries_near, ensure_countries, parse_openaip_geojson,
};
pub use alerts::{AlertManager, AlertSeverity, HealthAlertKind, SecurityAlertItem};
pub use auth::{AuthError, Permission, Role, User, UserStore, allows};
pub use commands::{CommandOutcome, UiError, map_cmd_error};
pub use conn_state::{ConnectionState, Tone, connection_state};
pub use ftp::{
    Entry as FtpEntry, EntryKind as FtpEntryKind, FtpCancelToken, FtpTransferKind,
    FtpTransferProgress, FtpUploadResult,
};
pub use health::{
    BatteryParams, HealthAudioAction, HealthLevel, HealthMonitorState, battery_level, ekf_level,
    fresh, gps_level, link_level, worst,
};
pub use keys::{KeyInfo, create_signing_key, delete_signing_key, list_signing_keys};
pub use layout::{
    DashboardView, KpiKind, LayoutError, LayoutStore, NormRect, WidgetInstance, WidgetKind,
};
pub use log_ftp::{
    LOG_DIR_CANDIDATES, LogFtpError, LogFtpOutcome, find_log_path, log_number_from_name,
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
pub use plugins::{
    AlertDecision, MAX_UI_NOTICES, NoticeLevel, PluginAlertLimiter, PluginManager, PluginNotice,
};
pub use session::{
    EventItem, EventSeverity, EventSource, LinkStatsSnapshot, Session, SessionSnapshot,
    SessionStatus, SnapshotSource,
};
pub use settings::{
    AltUnit, AppSettings, ConnectionProfile, DEFAULT_SHARE_PORT, DEFAULT_WX_FLIGHT_ALT_M,
    FlyLayoutProfile, LastConnectionSetting, MapLayerSetting, ShareConfig, ShareMode, SpeedUnit,
    TempUnit, ThemeSetting, WindUnit,
};
pub use setup::{
    CalibStatus, CompassCalUiStatus, CompassProgressUi, CompassReportUi, DetectedBoardInfo,
    FlashProgressUi, FlashStage, MotorTestUiStatus, RelayInfo, ServoOutputConfig, ServoParamWrite,
    ServoRowWriteStatus, ServoWriteUpdate, SetupSnapshot, SetupStep, board_id_name,
    calculate_volt_mult, compute_active_slot,
};
pub use share::{
    FilterDecision, SHARE_KICK_BAN_DURATION, SHARE_MAX_PEERS, SHARE_PEER_TTL, ShareClientInfo,
    ShareLiveParams, SharePeerTable, ShareServer, ShareSnapshot, filter_client_packet,
    is_readonly_allowed, parse_target_addr, parse_targets,
};
pub use sim::{
    SimChannel, SimConfig, SimError, SimFrame, SimHome, SimManager, SimSnapshot, SimStatus,
    SimVehicleType, TargetOs, UdpClientRegistry, build_sitl_args, collect_lan_ipv4_addrs,
    format_lan_share_uri, gcs_connect_link, has_instance_eeprom, is_sitl_cached,
    read_cached_version, sitl_channel_dir, sitl_tcp_port,
};
pub use sound::SoundManager;
pub use survey::{
    CAMERA_PRESETS, CameraMetrics, CameraSpec, CameraSurveyConfig, MAX_OVERLAP,
    MAX_SURVEY_WAYPOINTS, SurveyError, SurveyParams, SurveyResult, compute_camera_metrics,
    generate_survey, longest_edge_angle_deg,
};
pub use telemetry::{Telemetry, apply};
pub use updates::{UpdateAsset, UpdateError, UpdateInfo};
pub use wx::{
    Assessment, CachedGnssTle, Constellation, DEFAULT_GNSS_MIN_ELEV_DEG, FlightLevel, GnssCounts,
    GnssSat, KpPoint, Reason, SunTimes, TLE_REFRESH_INTERVAL_SECS, WxError, WxField, WxForecast,
    WxHour, WxLimits, WxSource, assess, build_http_client as build_wx_http_client,
    classify_constellation, compute_sun_times, fetch_forecast, fetch_gnss_tle_cached,
    fetch_gnss_tle_cached_at, fetch_kp, hourly_counts, kp_for_timestamp, parse_kp,
    parse_met_norway, parse_open_meteo, parse_tle_text, round_coord_01, satellite_elevation_deg,
    visible_counts,
};
