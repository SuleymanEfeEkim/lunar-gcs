//! TCP JSON-RPC 2.0 control-channel server.

use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};

use crate::auth::{IpRateLimiter, verify_password};
use crate::config::AgentConfig;
use crate::plugins::{AgentPlugins, VehicleSnapshot};
use crate::protocol::{
    AuthParams, AuthResult, ERR_AUTH_FAILED, ERR_INTERNAL, ERR_INVALID_PARAMS, ERR_INVALID_REQUEST,
    ERR_METHOD_NOT_FOUND, ERR_NOT_FOUND, ERR_PARSE, ERR_PLUGIN_ACTION, ERR_UNAUTHENTICATED,
    IDLE_TIMEOUT_SECS, MAX_CLIENTS, MAX_LINE_BYTES, METHOD_AUTH, METHOD_PLUGINS_ENABLE,
    METHOD_PLUGINS_LIST, METHOD_PLUGINS_LOGS, METHOD_PLUGINS_START, METHOD_PLUGINS_STOP,
    METHOD_STATUS, PluginActionResult, PluginEnableParams, PluginEnableResult, PluginIdParams,
    PluginLogsParams, PluginLogsResult, RpcId, RpcRequest, RpcResponse, StatusResult,
    VehicleStatus,
};

/// Shared runtime context passed to control-channel client tasks.
#[derive(Clone)]
pub struct ControlContext {
    pub started_at: Instant,
    pub password_sha256: String,
    pub password_salt: Option<String>,
    pub vehicle: Arc<RwLock<VehicleSnapshot>>,
    pub plugins: AgentPlugins,
    pub rate_limiter: Arc<IpRateLimiter>,
}

impl ControlContext {
    pub fn from_config(
        config: &AgentConfig,
        started_at: Instant,
        vehicle: Arc<RwLock<VehicleSnapshot>>,
        plugins: AgentPlugins,
    ) -> Option<Self> {
        let password_sha256 = config
            .password_sha256
            .clone()
            .filter(|s| !s.trim().is_empty())?;
        Some(Self {
            started_at,
            password_sha256,
            password_salt: config.password_salt.clone(),
            vehicle,
            plugins,
            rate_limiter: Arc::new(IpRateLimiter::default()),
        })
    }
}

/// Bound TCP control-channel server handle.
pub struct ControlServer {
    local_addr: SocketAddr,
    task: tokio::task::JoinHandle<()>,
}

impl ControlServer {
    /// Bind the control TCP listener and spawn the accept loop.
    pub async fn bind(
        bind_addr: SocketAddr,
        ctx: ControlContext,
        shutdown: watch::Receiver<bool>,
    ) -> Result<Self, std::io::Error> {
        let listener = TcpListener::bind(bind_addr).await?;
        let local_addr = listener.local_addr()?;
        tracing::info!(%local_addr, "control channel listening");

        let task = tokio::spawn(run_accept_loop(listener, ctx, shutdown));
        Ok(Self { local_addr, task })
    }

    /// Actual bound socket address (useful when binding to port 0 in tests).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Wait for the accept loop task to exit (after shutdown signal).
    pub async fn join(self) {
        let _ = self.task.await;
    }
}

async fn run_accept_loop(
    listener: TcpListener,
    ctx: ControlContext,
    mut shutdown: watch::Receiver<bool>,
) {
    let slots = Arc::new(Semaphore::new(MAX_CLIENTS));

    loop {
        tokio::select! {
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                let (stream, peer) = match accepted {
                    Ok(pair) => pair,
                    Err(err) => {
                        tracing::warn!(%err, "control channel accept error");
                        continue;
                    }
                };
                let peer_ip = peer.ip();
                if ctx.rate_limiter.is_blocked(peer_ip, Instant::now()) {
                    tracing::warn!(%peer, "refusing control connection from temporarily blocked IP");
                    drop(stream);
                    continue;
                }
                let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
                    tracing::warn!(%peer, max = MAX_CLIENTS, "control client limit reached, rejecting");
                    drop(stream);
                    continue;
                };
                let client_ctx = ctx.clone();
                let client_shutdown = shutdown.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    handle_client(stream, peer, client_ctx, client_shutdown).await;
                });
            }
        }
    }
}

enum ReadLineOutcome {
    Line(String),
    Eof,
    TooLong,
    TimedOut,
    Io(std::io::Error),
}

async fn read_bounded_line<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    idle_timeout: Duration,
) -> ReadLineOutcome {
    let mut buf = Vec::new();
    let read_fut = async {
        let mut limited = reader.take((MAX_LINE_BYTES + 1) as u64);
        limited.read_until(b'\n', &mut buf).await
    };

    match tokio::time::timeout(idle_timeout, read_fut).await {
        Err(_) => ReadLineOutcome::TimedOut,
        Ok(Err(err)) => ReadLineOutcome::Io(err),
        Ok(Ok(0)) => ReadLineOutcome::Eof,
        Ok(Ok(_)) => {
            if buf.len() > MAX_LINE_BYTES {
                return ReadLineOutcome::TooLong;
            }
            while matches!(buf.last(), Some(b'\n' | b'\r')) {
                buf.pop();
            }
            match String::from_utf8(buf) {
                Ok(s) => ReadLineOutcome::Line(s),
                Err(e) => {
                    ReadLineOutcome::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e))
                }
            }
        }
    }
}

async fn write_response<W: tokio::io::AsyncWrite + Unpin>(
    writer: &mut W,
    resp: &RpcResponse,
) -> Result<(), std::io::Error> {
    let mut line = serde_json::to_string(resp)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    line.push('\n');
    writer.write_all(line.as_bytes()).await?;
    writer.flush().await
}

fn parse_rpc_request(line: &str) -> Result<RpcRequest, Box<RpcResponse>> {
    let req: RpcRequest = serde_json::from_str(line).map_err(|e| {
        Box::new(RpcResponse::err(
            RpcId::Num(0),
            ERR_PARSE,
            format!("invalid JSON: {e}"),
        ))
    })?;
    if req.jsonrpc != "2.0" {
        return Err(Box::new(RpcResponse::err(
            req.id,
            ERR_INVALID_REQUEST,
            "jsonrpc version must be \"2.0\"",
        )));
    }
    Ok(req)
}

async fn handle_client(
    stream: TcpStream,
    peer: SocketAddr,
    ctx: ControlContext,
    mut shutdown: watch::Receiver<bool>,
) {
    let _ = stream.set_nodelay(true);
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let idle = Duration::from_secs(IDLE_TIMEOUT_SECS);
    let mut authenticated = false;

    loop {
        let outcome = tokio::select! {
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    break;
                }
                continue;
            }
            out = read_bounded_line(&mut reader, idle) => out,
        };

        let line = match outcome {
            ReadLineOutcome::Line(l) => l,
            ReadLineOutcome::Eof => break,
            ReadLineOutcome::TooLong => {
                let _ = write_response(
                    &mut write_half,
                    &RpcResponse::err(RpcId::Num(0), ERR_INVALID_REQUEST, "line exceeds 64 KiB"),
                )
                .await;
                break;
            }
            ReadLineOutcome::TimedOut => {
                tracing::debug!(%peer, "control client idle timeout");
                break;
            }
            ReadLineOutcome::Io(err) => {
                tracing::debug!(%peer, %err, "control client read error");
                break;
            }
        };

        if line.trim().is_empty() {
            continue;
        }

        let req = match parse_rpc_request(&line) {
            Ok(r) => r,
            Err(resp) => {
                let _ = write_response(&mut write_half, &resp).await;
                if !authenticated {
                    break;
                }
                continue;
            }
        };

        if !authenticated {
            if req.method != METHOD_AUTH {
                let _ = write_response(
                    &mut write_half,
                    &RpcResponse::err(req.id, ERR_UNAUTHENTICATED, "authentication required"),
                )
                .await;
                break;
            }
            let auth_params: AuthParams = match serde_json::from_value(req.params) {
                Ok(p) => p,
                Err(e) => {
                    let _ = ctx.rate_limiter.record_failure(peer.ip(), Instant::now());
                    let _ = write_response(
                        &mut write_half,
                        &RpcResponse::err(
                            req.id,
                            ERR_INVALID_PARAMS,
                            format!("invalid auth params: {e}"),
                        ),
                    )
                    .await;
                    break;
                }
            };
            if !verify_password(
                &ctx.password_sha256,
                ctx.password_salt.as_deref(),
                &auth_params.password,
            ) {
                let locked = ctx.rate_limiter.record_failure(peer.ip(), Instant::now());
                tracing::warn!(%peer, locked, "control channel authentication failed");
                let _ = write_response(
                    &mut write_half,
                    &RpcResponse::err(req.id, ERR_AUTH_FAILED, "invalid password"),
                )
                .await;
                break;
            }
            ctx.rate_limiter.record_success(peer.ip());
            authenticated = true;
            tracing::info!(%peer, "control client authenticated");
            let resp = match RpcResponse::ok(req.id.clone(), &AuthResult { ok: true }) {
                Ok(r) => r,
                Err(e) => RpcResponse::err(req.id, ERR_INTERNAL, e.to_string()),
            };
            if write_response(&mut write_half, &resp).await.is_err() {
                break;
            }
            continue;
        }

        let resp = dispatch_authenticated(&ctx, req).await;
        if write_response(&mut write_half, &resp).await.is_err() {
            break;
        }
    }
}

async fn dispatch_authenticated(ctx: &ControlContext, req: RpcRequest) -> RpcResponse {
    let id = req.id;
    match req.method.as_str() {
        METHOD_STATUS => {
            let snap = {
                ctx.vehicle
                    .read()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone()
            };
            let last_heartbeat_ms = snap
                .last_heartbeat
                .map(|t| u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX));
            let res = StatusResult {
                version: env!("CARGO_PKG_VERSION").to_owned(),
                uptime_s: ctx.started_at.elapsed().as_secs(),
                vehicle: VehicleStatus {
                    connected: snap.connected,
                    system_id: snap.system_id,
                    last_heartbeat_ms,
                },
                plugins_dir: ctx.plugins.plugins_dir().to_string_lossy().into_owned(),
            };
            RpcResponse::ok(id.clone(), &res)
                .unwrap_or_else(|e| RpcResponse::err(id, ERR_INTERNAL, e.to_string()))
        }
        METHOD_PLUGINS_LIST => {
            let list = ctx.plugins.list().await;
            RpcResponse::ok(id.clone(), &list)
                .unwrap_or_else(|e| RpcResponse::err(id, ERR_INTERNAL, e.to_string()))
        }
        METHOD_PLUGINS_START => {
            let params: PluginIdParams = match serde_json::from_value(req.params) {
                Ok(p) => p,
                Err(e) => {
                    return RpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        format!("invalid params: {e}"),
                    );
                }
            };
            match ctx.plugins.start_plugin(&params.id).await {
                Ok(()) => RpcResponse::ok(id.clone(), &PluginActionResult { ok: true })
                    .unwrap_or_else(|e| RpcResponse::err(id, ERR_INTERNAL, e.to_string())),
                Err(msg) if msg.starts_with("plugin not found") => {
                    RpcResponse::err(id, ERR_NOT_FOUND, msg)
                }
                Err(msg) => RpcResponse::err(id, ERR_PLUGIN_ACTION, msg),
            }
        }
        METHOD_PLUGINS_STOP => {
            let params: PluginIdParams = match serde_json::from_value(req.params) {
                Ok(p) => p,
                Err(e) => {
                    return RpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        format!("invalid params: {e}"),
                    );
                }
            };
            match ctx.plugins.stop_plugin(&params.id).await {
                Ok(()) => RpcResponse::ok(id.clone(), &PluginActionResult { ok: true })
                    .unwrap_or_else(|e| RpcResponse::err(id, ERR_INTERNAL, e.to_string())),
                Err(msg) if msg.starts_with("plugin not found") => {
                    RpcResponse::err(id, ERR_NOT_FOUND, msg)
                }
                Err(msg) => RpcResponse::err(id, ERR_PLUGIN_ACTION, msg),
            }
        }
        METHOD_PLUGINS_ENABLE => {
            let params: PluginEnableParams = match serde_json::from_value(req.params) {
                Ok(p) => p,
                Err(e) => {
                    return RpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        format!("invalid params: {e}"),
                    );
                }
            };
            match ctx.plugins.enable_plugin(&params.id, params.enabled).await {
                Ok(affected_dependents) => RpcResponse::ok(
                    id.clone(),
                    &PluginEnableResult {
                        ok: true,
                        affected_dependents,
                    },
                )
                .unwrap_or_else(|e| RpcResponse::err(id, ERR_INTERNAL, e.to_string())),
                Err(msg) if msg.starts_with("plugin not found") => {
                    RpcResponse::err(id, ERR_NOT_FOUND, msg)
                }
                Err(msg) => RpcResponse::err(id, ERR_PLUGIN_ACTION, msg),
            }
        }
        METHOD_PLUGINS_LOGS => {
            let params: PluginLogsParams = match serde_json::from_value(req.params) {
                Ok(p) => p,
                Err(e) => {
                    return RpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        format!("invalid params: {e}"),
                    );
                }
            };
            match ctx.plugins.logs(&params.id, params.lines).await {
                Ok(lines) => RpcResponse::ok(id.clone(), &PluginLogsResult { lines })
                    .unwrap_or_else(|e| RpcResponse::err(id, ERR_INTERNAL, e.to_string())),
                Err(msg) if msg.starts_with("plugin not found") => {
                    RpcResponse::err(id, ERR_NOT_FOUND, msg)
                }
                Err(msg) => RpcResponse::err(id, ERR_PLUGIN_ACTION, msg),
            }
        }
        other => RpcResponse::err(id, ERR_METHOD_NOT_FOUND, format!("unknown method: {other}")),
    }
}
