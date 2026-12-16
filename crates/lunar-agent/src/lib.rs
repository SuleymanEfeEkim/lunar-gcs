//! Lunar Agent — headless companion-computer service and control-channel protocol.

pub mod auth;
pub mod config;
pub mod control;
pub mod plugins;
pub mod protocol;
pub mod runner;

pub use config::{AgentConfig, ConfigError, default_config_path};
pub use protocol::{
    AGENT_PROTOCOL_VERSION, AUTH_LOCKOUT_SECS, AgentPluginInfo, AgentPluginState, AuthParams,
    AuthResult, DEFAULT_CONTROL_PORT, ERR_AUTH_FAILED, ERR_INTERNAL, ERR_INVALID_PARAMS,
    ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, ERR_NOT_FOUND, ERR_PARSE, ERR_PLUGIN_ACTION,
    ERR_UNAUTHENTICATED, IDLE_TIMEOUT_SECS, MAX_AUTH_FAILURES, MAX_CLIENTS, MAX_LINE_BYTES,
    METHOD_AUTH, METHOD_PLUGINS_ENABLE, METHOD_PLUGINS_LIST, METHOD_PLUGINS_LOGS,
    METHOD_PLUGINS_START, METHOD_PLUGINS_STOP, METHOD_STATUS, PluginActionResult,
    PluginEnableParams, PluginEnableResult, PluginIdParams, PluginLogsParams, PluginLogsResult,
    RpcError, RpcId, RpcRequest, RpcResponse, StatusResult, VehicleStatus,
};
