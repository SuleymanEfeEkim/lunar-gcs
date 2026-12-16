//! JSON-RPC 2.0 control-channel protocol types shared between `lunar-agent` and `lunar-gcs`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Control-channel protocol version string.
pub const AGENT_PROTOCOL_VERSION: &str = "1";
/// Default TCP port for the agent control channel.
pub const DEFAULT_CONTROL_PORT: u16 = 5800;
/// Maximum JSON-RPC line length in bytes (64 KiB).
pub const MAX_LINE_BYTES: usize = 64 * 1024;
/// Maximum concurrent control-channel clients.
pub const MAX_CLIENTS: usize = 4;
/// Idle timeout for control-channel clients in seconds (5 minutes).
pub const IDLE_TIMEOUT_SECS: u64 = 300;
/// Consecutive failed auth attempts before temporarily refusing an IP.
pub const MAX_AUTH_FAILURES: u32 = 3;
/// Lockout duration in seconds after [`MAX_AUTH_FAILURES`] from one IP.
pub const AUTH_LOCKOUT_SECS: u64 = 60;

// JSON-RPC 2.0 standard and agent error codes.
pub const ERR_PARSE: i64 = -32700;
pub const ERR_INVALID_REQUEST: i64 = -32600;
pub const ERR_METHOD_NOT_FOUND: i64 = -32601;
pub const ERR_INVALID_PARAMS: i64 = -32602;
pub const ERR_INTERNAL: i64 = -32603;

pub const ERR_UNAUTHENTICATED: i64 = -32001;
pub const ERR_AUTH_FAILED: i64 = -32002;
pub const ERR_NOT_FOUND: i64 = -32004;
pub const ERR_PLUGIN_ACTION: i64 = -32005;

// Control-channel JSON-RPC method names.
pub const METHOD_AUTH: &str = "auth";
pub const METHOD_STATUS: &str = "status";
pub const METHOD_PLUGINS_LIST: &str = "plugins.list";
pub const METHOD_PLUGINS_START: &str = "plugins.start";
pub const METHOD_PLUGINS_STOP: &str = "plugins.stop";
pub const METHOD_PLUGINS_ENABLE: &str = "plugins.enable";
pub const METHOD_PLUGINS_LOGS: &str = "plugins.logs";

/// JSON-RPC 2.0 request/response identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RpcId {
    Num(i64),
    Str(String),
}

impl From<i64> for RpcId {
    fn from(v: i64) -> Self {
        Self::Num(v)
    }
}

impl From<u64> for RpcId {
    fn from(v: u64) -> Self {
        Self::Num(i64::try_from(v).unwrap_or(i64::MAX))
    }
}

impl From<i32> for RpcId {
    fn from(v: i32) -> Self {
        Self::Num(i64::from(v))
    }
}

impl From<String> for RpcId {
    fn from(v: String) -> Self {
        Self::Str(v)
    }
}

impl From<&str> for RpcId {
    fn from(v: &str) -> Self {
        Self::Str(v.to_owned())
    }
}

fn default_jsonrpc() -> String {
    "2.0".to_owned()
}

/// A JSON-RPC 2.0 request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcRequest {
    #[serde(default = "default_jsonrpc")]
    pub jsonrpc: String,
    pub id: RpcId,
    pub method: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

impl RpcRequest {
    /// Construct a new JSON-RPC 2.0 request.
    pub fn new(id: impl Into<RpcId>, method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            id: id.into(),
            method: method.into(),
            params,
        }
    }
}

/// A JSON-RPC 2.0 error object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// A JSON-RPC 2.0 response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcResponse {
    #[serde(default = "default_jsonrpc")]
    pub jsonrpc: String,
    pub id: RpcId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl RpcResponse {
    /// Build a success response with a typed result payload.
    pub fn ok<T: Serialize>(id: impl Into<RpcId>, result: &T) -> Result<Self, serde_json::Error> {
        Ok(Self {
            jsonrpc: "2.0".to_owned(),
            id: id.into(),
            result: Some(serde_json::to_value(result)?),
            error: None,
        })
    }

    /// Build an error response.
    pub fn err(id: impl Into<RpcId>, code: i64, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            id: id.into(),
            result: None,
            error: Some(RpcError {
                code,
                message: message.into(),
                data: None,
            }),
        }
    }
}

/// Parameters for `auth`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthParams {
    pub password: String,
}

/// Response for `auth`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthResult {
    pub ok: bool,
}

/// Vehicle connectivity snapshot included in `status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VehicleStatus {
    pub connected: bool,
    pub system_id: Option<u8>,
    pub last_heartbeat_ms: Option<u64>,
}

/// Response for `status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusResult {
    pub version: String,
    pub uptime_s: u64,
    pub vehicle: VehicleStatus,
    pub plugins_dir: String,
}

/// Lifecycle state reported by `plugins.list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentPluginState {
    Disabled,
    MissingDeps,
    Error,
    Ready,
    Starting,
    Running,
    Waiting,
    Crashed,
}

/// Single plugin entry returned in `plugins.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub state: AgentPluginState,
    pub enabled: bool,
    pub requires_companion: bool,
    pub error: Option<String>,
}

/// Parameters for `plugins.start` and `plugins.stop`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginIdParams {
    pub id: String,
}

/// Generic success response for `plugins.start` and `plugins.stop`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginActionResult {
    pub ok: bool,
}

/// Parameters for `plugins.enable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginEnableParams {
    pub id: String,
    pub enabled: bool,
}

/// Response for `plugins.enable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginEnableResult {
    pub ok: bool,
    #[serde(default)]
    pub affected_dependents: Vec<String>,
}

fn default_log_lines() -> usize {
    100
}

/// Parameters for `plugins.logs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLogsParams {
    pub id: String,
    #[serde(default = "default_log_lines")]
    pub lines: usize,
}

/// Response for `plugins.logs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLogsResult {
    pub lines: Vec<String>,
}
