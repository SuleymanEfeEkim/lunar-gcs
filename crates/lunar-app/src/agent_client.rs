//! Async TCP JSON-RPC 2.0 client for `lunar-agent` control channel (port 5800).
//!
//! Reuses the shared protocol types from `lunar_agent::protocol`. All RPC calls enforce a
//! 5-second timeout and never auto-reconnect; callers reconnect manually when desired.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use lunar_core::lang::{describe_io_error, pick};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::Mutex;

pub use lunar_agent::protocol::{
    AgentPluginInfo, AgentPluginState, AuthParams, AuthResult, DEFAULT_CONTROL_PORT,
    ERR_AUTH_FAILED, ERR_PLUGIN_ACTION, ERR_UNAUTHENTICATED, MAX_LINE_BYTES, METHOD_AUTH,
    METHOD_PLUGINS_ENABLE, METHOD_PLUGINS_LIST, METHOD_PLUGINS_LOGS, METHOD_PLUGINS_START,
    METHOD_PLUGINS_STOP, METHOD_STATUS, PluginActionResult, PluginEnableParams, PluginEnableResult,
    PluginIdParams, PluginLogsParams, PluginLogsResult, RpcId, RpcRequest, RpcResponse,
    StatusResult, VehicleStatus,
};

/// Per-call timeout for connecting to and querying `lunar-agent`.
pub const AGENT_CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// Errors returned by [`AgentClient`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AgentError {
    #[error("{}", fmt_invalid_address(.0))]
    InvalidAddress(String),
    #[error(
        "{}",
        pick("Zaman aşımı: ajan yanıt vermedi", "Timeout: agent did not respond")
    )]
    Timeout,
    #[error("{}", pick("Hatalı şifre", "Wrong password"))]
    WrongPassword,
    #[error(
        "{}",
        pick(
            "Bağlantı reddedildi; ajan çalışmıyor veya erişilemiyor",
            "Connection refused; agent is not running or unreachable"
        )
    )]
    ConnectionRefused,
    #[error("{}", pick("Ajan bağlantısı kapandı", "Agent connection closed"))]
    ConnectionClosed,
    #[error("{0}")]
    Io(String),
    #[error("{}", fmt_protocol(.0))]
    Protocol(String),
    #[error("{message}")]
    Rpc { code: i64, message: String },
}

fn fmt_invalid_address(detail: &str) -> String {
    if lunar_core::lang::is_english() {
        format!("Invalid agent address: {detail}")
    } else {
        format!("Geçersiz ajan adresi: {detail}")
    }
}

fn fmt_protocol(detail: &str) -> String {
    if lunar_core::lang::is_english() {
        format!("Agent protocol error: {detail}")
    } else {
        format!("Ajan protokol hatası: {detail}")
    }
}

impl AgentError {
    /// Returns `true` when the underlying TCP connection is no longer usable and a manual
    /// reconnect is required.
    pub fn is_connection_lost(&self) -> bool {
        matches!(
            self,
            Self::Timeout
                | Self::ConnectionRefused
                | Self::ConnectionClosed
                | Self::Io(_)
                | Self::Protocol(_)
        )
    }

    fn from_io(err: &std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        match err.kind() {
            K::ConnectionRefused => Self::ConnectionRefused,
            K::TimedOut => Self::Timeout,
            K::UnexpectedEof | K::BrokenPipe | K::ConnectionReset | K::ConnectionAborted => {
                Self::ConnectionClosed
            }
            _ => Self::Io(describe_io_error(err)),
        }
    }
}

/// Validates and normalizes an agent address (`host` or `host:port`), defaulting to port 5800.
pub fn normalize_agent_addr(raw: &str) -> Result<String, AgentError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AgentError::InvalidAddress(
            pick("adres boş olamaz", "address cannot be empty").to_string(),
        ));
    }

    if let Ok(sock) = trimmed.parse::<SocketAddr>() {
        if sock.port() == 0 {
            return Err(AgentError::InvalidAddress(
                pick("port 0 olamaz", "port cannot be 0").to_string(),
            ));
        }
        return Ok(sock.to_string());
    }

    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, DEFAULT_CONTROL_PORT).to_string());
    }

    if let Some(rest) = trimmed.strip_prefix('[') {
        let Some((host, port_part)) = rest.split_once(']') else {
            return Err(AgentError::InvalidAddress(trimmed.to_string()));
        };
        if host.is_empty() {
            return Err(AgentError::InvalidAddress(trimmed.to_string()));
        }
        if port_part.is_empty() {
            return Ok(format!("[{host}]:{DEFAULT_CONTROL_PORT}"));
        }
        let Some(port_str) = port_part.strip_prefix(':') else {
            return Err(AgentError::InvalidAddress(trimmed.to_string()));
        };
        let port = parse_nonzero_port(port_str, trimmed)?;
        return Ok(format!("[{host}]:{port}"));
    }

    if let Some((host, port_str)) = trimmed.rsplit_once(':') {
        let host = host.trim();
        if host.is_empty() || host.contains(':') {
            return Err(AgentError::InvalidAddress(trimmed.to_string()));
        }
        let port = parse_nonzero_port(port_str.trim(), trimmed)?;
        return Ok(format!("{host}:{port}"));
    }

    if trimmed.chars().any(char::is_whitespace) {
        return Err(AgentError::InvalidAddress(trimmed.to_string()));
    }

    Ok(format!("{trimmed}:{DEFAULT_CONTROL_PORT}"))
}

fn parse_nonzero_port(port_str: &str, raw: &str) -> Result<u16, AgentError> {
    let port: u16 = port_str
        .parse()
        .map_err(|_| AgentError::InvalidAddress(raw.to_string()))?;
    if port == 0 {
        return Err(AgentError::InvalidAddress(
            pick("port 0 olamaz", "port cannot be 0").to_string(),
        ));
    }
    Ok(port)
}

struct RpcTransport {
    reader: BufReader<OwnedReadHalf>,
    writer: OwnedWriteHalf,
}

impl RpcTransport {
    fn new(stream: TcpStream) -> Self {
        let _ = stream.set_nodelay(true);
        let (read_half, write_half) = stream.into_split();
        Self {
            reader: BufReader::new(read_half),
            writer: write_half,
        }
    }

    async fn roundtrip(&mut self, req: &RpcRequest) -> Result<RpcResponse, AgentError> {
        let mut line =
            serde_json::to_string(req).map_err(|e| AgentError::Protocol(e.to_string()))?;
        if line.len() > MAX_LINE_BYTES {
            return Err(AgentError::Protocol(
                pick(
                    "istek satırı 64 KiB sınırını aşıyor",
                    "request line exceeds 64 KiB limit",
                )
                .to_string(),
            ));
        }
        line.push('\n');

        self.writer
            .write_all(line.as_bytes())
            .await
            .map_err(|e| AgentError::from_io(&e))?;
        self.writer
            .flush()
            .await
            .map_err(|e| AgentError::from_io(&e))?;

        let mut buf = Vec::new();
        let n = {
            let mut limited = (&mut self.reader).take((MAX_LINE_BYTES + 1) as u64);
            limited
                .read_until(b'\n', &mut buf)
                .await
                .map_err(|e| AgentError::from_io(&e))?
        };
        if n == 0 {
            return Err(AgentError::ConnectionClosed);
        }
        if buf.len() > MAX_LINE_BYTES {
            return Err(AgentError::Protocol(
                pick(
                    "yanıt satırı 64 KiB sınırını aşıyor",
                    "response line exceeds 64 KiB limit",
                )
                .to_string(),
            ));
        }
        while matches!(buf.last(), Some(b'\n' | b'\r')) {
            buf.pop();
        }

        let resp_str = String::from_utf8(buf).map_err(|e| AgentError::Protocol(e.to_string()))?;
        let resp: RpcResponse =
            serde_json::from_str(&resp_str).map_err(|e| AgentError::Protocol(e.to_string()))?;
        if resp.id != req.id {
            return Err(AgentError::Protocol(
                pick("yanıt kimliği eşleşmedi", "response id mismatch").to_string(),
            ));
        }
        Ok(resp)
    }
}

/// Authenticated TCP JSON-RPC 2.0 client for a running `lunar-agent` instance.
#[derive(Clone)]
pub struct AgentClient {
    inner: Arc<AgentClientInner>,
}

struct AgentClientInner {
    addr: String,
    next_id: AtomicU64,
    transport: Mutex<Option<RpcTransport>>,
}

impl AgentClient {
    /// Connects to `addr` and authenticates with `password` using the default 5-second timeout.
    pub async fn connect(addr: &str, password: &str) -> Result<Self, AgentError> {
        Self::connect_with_timeout(addr, password, AGENT_CALL_TIMEOUT).await
    }

    async fn connect_with_timeout(
        addr: &str,
        password: &str,
        timeout: Duration,
    ) -> Result<Self, AgentError> {
        let normalized = normalize_agent_addr(addr)?;
        let password = password.to_owned();

        let connect_fut = async {
            let stream = TcpStream::connect(&normalized)
                .await
                .map_err(|e| AgentError::from_io(&e))?;
            let mut transport = RpcTransport::new(stream);
            let req_id = RpcId::from(1_u64);
            let params = serde_json::to_value(AuthParams { password })
                .map_err(|e| AgentError::Protocol(e.to_string()))?;
            let req = RpcRequest::new(req_id, METHOD_AUTH, params);

            let resp = match transport.roundtrip(&req).await {
                Ok(r) => r,
                // When the agent refuses an IP after repeated failures, it closes immediately on accept.
                Err(AgentError::ConnectionClosed) => return Err(AgentError::ConnectionRefused),
                Err(e) => return Err(e),
            };

            if let Some(err) = resp.error {
                if err.code == ERR_AUTH_FAILED {
                    return Err(AgentError::WrongPassword);
                }
                return Err(AgentError::Rpc {
                    code: err.code,
                    message: err.message,
                });
            }

            let val = resp.result.ok_or_else(|| {
                AgentError::Protocol(pick("eksik auth yanıtı", "missing auth result").to_string())
            })?;
            let auth: AuthResult =
                serde_json::from_value(val).map_err(|e| AgentError::Protocol(e.to_string()))?;
            if !auth.ok {
                return Err(AgentError::WrongPassword);
            }
            Ok(transport)
        };

        let transport = tokio::time::timeout(timeout, connect_fut)
            .await
            .map_err(|_| AgentError::Timeout)??;

        Ok(Self {
            inner: Arc::new(AgentClientInner {
                addr: normalized,
                next_id: AtomicU64::new(2),
                transport: Mutex::new(Some(transport)),
            }),
        })
    }

    /// Normalized `host:port` target address of this connection.
    pub fn addr(&self) -> &str {
        &self.inner.addr
    }

    /// Closes the active transport connection.
    pub async fn disconnect(&self) {
        let mut guard = self.inner.transport.lock().await;
        *guard = None;
    }

    /// Fetches agent version, uptime, vehicle connectivity, and plugins directory.
    pub async fn status(&self) -> Result<StatusResult, AgentError> {
        self.call(METHOD_STATUS, &Value::Null, AGENT_CALL_TIMEOUT)
            .await
    }

    /// Lists all plugins discovered by the agent.
    pub async fn plugins_list(&self) -> Result<Vec<AgentPluginInfo>, AgentError> {
        self.call(METHOD_PLUGINS_LIST, &Value::Null, AGENT_CALL_TIMEOUT)
            .await
    }

    /// Starts a plugin on the agent.
    pub async fn plugin_start(&self, id: &str) -> Result<PluginActionResult, AgentError> {
        self.call(
            METHOD_PLUGINS_START,
            &PluginIdParams { id: id.to_owned() },
            AGENT_CALL_TIMEOUT,
        )
        .await
    }

    /// Stops a running plugin on the agent.
    pub async fn plugin_stop(&self, id: &str) -> Result<PluginActionResult, AgentError> {
        self.call(
            METHOD_PLUGINS_STOP,
            &PluginIdParams { id: id.to_owned() },
            AGENT_CALL_TIMEOUT,
        )
        .await
    }

    /// Enables or disables a plugin on the agent.
    pub async fn plugin_enable(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<PluginEnableResult, AgentError> {
        self.call(
            METHOD_PLUGINS_ENABLE,
            &PluginEnableParams {
                id: id.to_owned(),
                enabled,
            },
            AGENT_CALL_TIMEOUT,
        )
        .await
    }

    /// Fetches the last `n` stderr lines for a plugin on the agent.
    pub async fn plugin_logs(&self, id: &str, n: usize) -> Result<PluginLogsResult, AgentError> {
        self.call(
            METHOD_PLUGINS_LOGS,
            &PluginLogsParams {
                id: id.to_owned(),
                lines: n,
            },
            AGENT_CALL_TIMEOUT,
        )
        .await
    }

    async fn call<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
        timeout: Duration,
    ) -> Result<R, AgentError> {
        let params_val =
            serde_json::to_value(params).map_err(|e| AgentError::Protocol(e.to_string()))?;
        let id_num = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let req = RpcRequest::new(RpcId::from(id_num), method, params_val);

        let guard_res = tokio::time::timeout(timeout, self.inner.transport.lock()).await;
        let mut guard = guard_res.map_err(|_| AgentError::Timeout)?;

        let Some(transport) = guard.as_mut() else {
            return Err(AgentError::ConnectionClosed);
        };

        let resp = match tokio::time::timeout(timeout, transport.roundtrip(&req)).await {
            Ok(Ok(r)) => r,
            Ok(Err(err)) => {
                // Drop broken stream so caller must reconnect manually.
                *guard = None;
                return Err(err);
            }
            Err(_) => {
                // Drop stream on timeout to avoid desynchronized framing.
                *guard = None;
                return Err(AgentError::Timeout);
            }
        };

        if let Some(err) = resp.error {
            if err.code == ERR_AUTH_FAILED {
                *guard = None;
                return Err(AgentError::WrongPassword);
            }
            if err.code == ERR_UNAUTHENTICATED {
                *guard = None;
                return Err(AgentError::ConnectionClosed);
            }
            return Err(AgentError::Rpc {
                code: err.code,
                message: err.message,
            });
        }

        let val = resp.result.ok_or_else(|| {
            *guard = None;
            AgentError::Protocol(pick("eksik RPC yanıtı", "missing RPC result").to_string())
        })?;
        serde_json::from_value(val).map_err(|e| AgentError::Protocol(e.to_string()))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::RwLock;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    use lunar_agent::auth::hash_new_password;
    use lunar_agent::config::AgentConfig;
    use lunar_agent::control::{ControlContext, ControlServer};
    use lunar_agent::plugins::{AgentPlugins, VehicleSnapshot};
    use lunar_agent::protocol::ERR_NOT_FOUND;
    use tokio::net::TcpListener;
    use tokio::sync::watch;

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "lunar_agent_client_{prefix}_{}_{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn spawn_test_server(
        plugins_dir: PathBuf,
        password: &str,
    ) -> (SocketAddr, watch::Sender<bool>, ControlServer) {
        let (salt, sha) = hash_new_password(password).unwrap();
        let cfg = AgentConfig {
            mavlink: "udp:127.0.0.1:0".to_owned(),
            system_id: 1,
            control_bind: "127.0.0.1:0".to_owned(),
            password_sha256: Some(sha),
            password_salt: Some(salt),
            plugins_dir: plugins_dir.clone(),
        };
        let vehicle = Arc::new(RwLock::new(VehicleSnapshot {
            connected: true,
            system_id: Some(7),
            last_heartbeat: Some(Instant::now()),
            ..VehicleSnapshot::default()
        }));
        let plugins = AgentPlugins::new(plugins_dir, tokio::runtime::Handle::current());
        let ctx = ControlContext::from_config(&cfg, Instant::now(), vehicle, plugins)
            .expect("valid control context");
        let (tx, rx) = watch::channel(false);
        let server = ControlServer::bind("127.0.0.1:0".parse().unwrap(), ctx, rx)
            .await
            .unwrap();
        let addr = server.local_addr();
        (addr, tx, server)
    }

    #[test]
    fn test_normalize_agent_addr() {
        assert_eq!(
            normalize_agent_addr("192.168.1.25:5800").unwrap(),
            "192.168.1.25:5800"
        );
        assert_eq!(
            normalize_agent_addr("192.168.1.25").unwrap(),
            "192.168.1.25:5800"
        );
        assert_eq!(
            normalize_agent_addr("  drone.local  ").unwrap(),
            "drone.local:5800"
        );
        assert_eq!(normalize_agent_addr("::1").unwrap(), "[::1]:5800");
        assert_eq!(normalize_agent_addr("[::1]:5900").unwrap(), "[::1]:5900");

        assert!(matches!(
            normalize_agent_addr("   "),
            Err(AgentError::InvalidAddress(_))
        ));
        assert!(matches!(
            normalize_agent_addr("192.168.1.25:0"),
            Err(AgentError::InvalidAddress(_))
        ));
        assert!(matches!(
            normalize_agent_addr("192.168.1.25:99999"),
            Err(AgentError::InvalidAddress(_))
        ));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn connect_status_plugins_enable_logs_against_in_process_server() {
        let tmp = TempDirGuard::new("ok");
        let plugin_dir = tmp.0.join("sample-companion");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(
            plugin_dir.join("plugin.toml"),
            r#"
[plugin]
id = "sample-companion"
name = "Sample Companion"
version = "0.2.0"
description = "Test companion plugin"

[requires]
companion = true

[entrypoint]
bin = "bin/sample-companion"
"#,
        )
        .unwrap();

        let (addr, shutdown_tx, server) =
            spawn_test_server(tmp.0.clone(), "agent-secret-123").await;

        let client = AgentClient::connect(&addr.to_string(), "agent-secret-123")
            .await
            .unwrap();

        let st = client.status().await.unwrap();
        assert_eq!(st.version, env!("CARGO_PKG_VERSION"));
        assert!(st.vehicle.connected);
        assert_eq!(st.vehicle.system_id, Some(7));
        assert_eq!(st.plugins_dir, tmp.0.to_string_lossy().into_owned());

        let list = client.plugins_list().await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "sample-companion");
        assert_eq!(list[0].name, "Sample Companion");
        assert_eq!(list[0].version, "0.2.0");
        assert!(list[0].requires_companion);

        let ena_init = client
            .plugin_enable("sample-companion", true)
            .await
            .unwrap();
        assert!(ena_init.ok);
        let list_enabled = client.plugins_list().await.unwrap();
        assert!(list_enabled[0].enabled);

        let dis = client
            .plugin_enable("sample-companion", false)
            .await
            .unwrap();
        assert!(dis.ok);
        let list_after_disable = client.plugins_list().await.unwrap();
        assert!(!list_after_disable[0].enabled);
        assert_eq!(list_after_disable[0].state, AgentPluginState::Disabled);

        let ena = client
            .plugin_enable("sample-companion", true)
            .await
            .unwrap();
        assert!(ena.ok);

        let logs = client.plugin_logs("sample-companion", 200).await.unwrap();
        assert!(logs.lines.is_empty());

        let err_missing = client.plugin_start("does-not-exist").await.unwrap_err();
        assert!(matches!(
            err_missing,
            AgentError::Rpc {
                code: ERR_NOT_FOUND,
                ..
            }
        ));

        let err_stop_missing = client.plugin_stop("does-not-exist").await.unwrap_err();
        assert!(matches!(
            err_stop_missing,
            AgentError::Rpc {
                code: ERR_NOT_FOUND,
                ..
            }
        ));

        client.disconnect().await;
        assert!(matches!(
            client.status().await,
            Err(AgentError::ConnectionClosed)
        ));

        let _ = shutdown_tx.send(true);
        server.join().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn wrong_password_and_refused_errors() {
        let tmp = TempDirGuard::new("auth");
        let (addr, shutdown_tx, server) = spawn_test_server(tmp.0.clone(), "right-pw").await;

        let err = AgentClient::connect(&addr.to_string(), "wrong-pw")
            .await
            .err()
            .expect("wrong password must fail");
        assert_eq!(err, AgentError::WrongPassword);

        let _ = shutdown_tx.send(true);
        server.join().await;

        // Closed port -> ConnectionRefused
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = listener.local_addr().unwrap();
        drop(listener);

        let refused = AgentClient::connect(&closed_addr.to_string(), "right-pw")
            .await
            .err()
            .expect("closed port must refuse");
        assert_eq!(refused, AgentError::ConnectionRefused);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn unresponsive_server_times_out() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let accept_task = tokio::spawn(async move {
            let (_stream, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(2)).await;
        });

        let err =
            AgentClient::connect_with_timeout(&addr.to_string(), "pw", Duration::from_millis(80))
                .await
                .err()
                .expect("stalled handshake must time out");
        assert_eq!(err, AgentError::Timeout);
        assert!(err.is_connection_lost());

        accept_task.abort();
    }
}
