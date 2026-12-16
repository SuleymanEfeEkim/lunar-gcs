//! LAN WebSocket remote access server for Lunar GCS.
//!
//! Provides authenticated remote viewing and control over local network / hotspot.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::response::{Html, Response};
use axum::routing::get;
use lunar_app::{Role, Session, SessionSnapshot, User, UserStore, session::RemoteCommand};
use serde::{Deserialize, Serialize};

/// Configuration options for [`RemoteServer`].
#[derive(Debug, Clone)]
pub struct RemoteConfig {
    /// Bind address (default: `0.0.0.0:8640`).
    pub bind: SocketAddr,
    /// Maximum concurrent WebSocket clients (default: `8`).
    pub max_clients: usize,
    /// Telemetry broadcast frequency in Hz (default: `5.0`).
    pub telemetry_hz: f32,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([0, 0, 0, 0], 8640)),
            max_clients: 8,
            telemetry_hz: 5.0,
        }
    }
}

/// Information about an active logged-in client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInfo {
    pub username: String,
    pub role: Role,
    pub peer: SocketAddr,
    pub connected_at: SystemTime,
}

/// Errors originating from [`RemoteServer`].
#[derive(Debug)]
pub enum RemoteError {
    Io(std::io::Error),
    Server(String),
}

impl std::fmt::Display for RemoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use lunar_core::lang::{describe_io_error, pick};
        match self {
            Self::Io(e) => write!(
                f,
                "{}: {}",
                pick("Ağ soketi başlatılamadı", "Could not bind network socket"),
                describe_io_error(e)
            ),
            Self::Server(s) => write!(
                f,
                "{}: {s}",
                pick("Sunucu başlatma hatası", "Server startup error")
            ),
        }
    }
}

impl std::error::Error for RemoteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for RemoteError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

#[derive(Clone)]
struct AppState {
    cfg: RemoteConfig,
    session: Arc<Session>,
    users: Arc<std::sync::Mutex<UserStore>>,
    clients: Arc<std::sync::Mutex<HashMap<usize, ClientInfo>>>,
    conn_counter: Arc<std::sync::atomic::AtomicUsize>,
    active_connections: Arc<std::sync::atomic::AtomicUsize>,
    shutdown: tokio::sync::watch::Receiver<bool>,
}

/// Active LAN WebSocket server handle.
pub struct RemoteServer {
    local_addr: SocketAddr,
    clients: Arc<std::sync::Mutex<HashMap<usize, ClientInfo>>>,
    shutdown_tx: Option<tokio::sync::watch::Sender<bool>>,
    server_task: Option<tokio::task::JoinHandle<()>>,
}

impl RemoteServer {
    /// Starts the remote server listening on the configured address.
    pub async fn start(
        cfg: RemoteConfig,
        session: Arc<Session>,
        users: Arc<std::sync::Mutex<UserStore>>,
    ) -> Result<Self, RemoteError> {
        let listener = tokio::net::TcpListener::bind(cfg.bind).await?;
        let local_addr = listener.local_addr()?;

        let clients = Arc::new(std::sync::Mutex::new(HashMap::new()));
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        let state = AppState {
            cfg: cfg.clone(),
            session,
            users,
            clients: Arc::clone(&clients),
            conn_counter: Arc::new(std::sync::atomic::AtomicUsize::new(1)),
            active_connections: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            shutdown: shutdown_rx.clone(),
        };

        let app = Router::new()
            .route("/", get(root_handler))
            .route("/ws", get(ws_handler))
            .with_state(state);

        let server_task = tokio::spawn(async move {
            let server = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let mut rx = shutdown_rx;
                let _ = rx.wait_for(|stop| *stop).await;
            });

            if let Err(e) = server.await {
                tracing::error!("Uzak sunucu axum hatası: {e}");
            }
        });

        Ok(Self {
            local_addr,
            clients,
            shutdown_tx: Some(shutdown_tx),
            server_task: Some(server_task),
        })
    }

    /// Returns the local socket address the server is listening on.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns the currently logged-in remote clients.
    pub fn clients(&self) -> Vec<ClientInfo> {
        let lock = self
            .clients
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.values().cloned().collect()
    }

    /// Gracefully stops the remote server.
    pub async fn stop(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(task) = self.server_task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
    }
}

async fn root_handler() -> Html<&'static str> {
    Html(lunar_core::lang::pick(
        "<!DOCTYPE html><html lang=\"tr\"><head><meta charset=\"utf-8\"><title>LunarUAV</title></head><body><p>LunarUAV uzak istemcisi henüz hazır değil</p></body></html>",
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>LunarUAV</title></head><body><p>LunarUAV remote client is not ready yet</p></body></html>",
    ))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(state): State<AppState>,
) -> Response {
    let current = state
        .active_connections
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if current >= state.cfg.max_clients {
        state
            .active_connections
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        tracing::warn!(peer = %peer, max = state.cfg.max_clients, "Bağlantı sınırı dolu");
        return ws.on_upgrade(move |mut socket| async move {
            let _ = socket
                .send(Message::Close(Some(axum::extract::ws::CloseFrame {
                    code: axum::extract::ws::close_code::POLICY,
                    reason: lunar_core::lang::pick(
                        "Bağlantı sınırı dolu",
                        "Connection limit reached",
                    )
                    .into(),
                })))
                .await;
        });
    }

    let conn_id = state
        .conn_counter
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let guard = ConnGuard {
        conn_id,
        active_connections: Arc::clone(&state.active_connections),
        clients: Arc::clone(&state.clients),
        peer,
    };

    ws.max_message_size(65536)
        .on_upgrade(move |socket| handle_socket(guard, socket, state))
}

struct ConnGuard {
    conn_id: usize,
    active_connections: Arc<std::sync::atomic::AtomicUsize>,
    clients: Arc<std::sync::Mutex<HashMap<usize, ClientInfo>>>,
    peer: SocketAddr,
}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.active_connections
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        let removed = {
            let mut lock = self
                .clients
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.remove(&self.conn_id)
        };
        if let Some(c) = removed {
            tracing::info!(peer = %self.peer, user = %c.username, "Uzak istemci bağlantısı kesildi");
        }
    }
}

pub fn build_telemetry_json(snap: &SessionSnapshot) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert("t".to_string(), serde_json::json!("telemetry"));
    map.insert("armed".to_string(), serde_json::json!(snap.telemetry.armed));
    map.insert(
        "mode".to_string(),
        serde_json::json!(snap.telemetry.mode_name),
    );
    map.insert("lat".to_string(), serde_json::json!(snap.telemetry.lat));
    map.insert("lon".to_string(), serde_json::json!(snap.telemetry.lon));
    map.insert(
        "alt_rel".to_string(),
        serde_json::json!(snap.telemetry.alt_rel_m),
    );
    map.insert(
        "groundspeed".to_string(),
        serde_json::json!(snap.telemetry.groundspeed_ms),
    );
    map.insert(
        "heading".to_string(),
        serde_json::json!(snap.telemetry.heading_deg),
    );
    map.insert(
        "battery_v".to_string(),
        serde_json::json!(snap.telemetry.battery_voltage_v),
    );
    map.insert(
        "battery_pct".to_string(),
        serde_json::json!(snap.telemetry.battery_remaining_pct),
    );
    map.insert(
        "gps_fix".to_string(),
        serde_json::json!(snap.telemetry.gps_fix),
    );
    map.insert(
        "sats".to_string(),
        serde_json::json!(snap.telemetry.satellites),
    );
    let link_val = if snap.status == lunar_app::SessionStatus::Connected {
        snap.link_stats
            .as_ref()
            .map(|s| (100.0 - s.loss_percent).clamp(0.0, 100.0) as u8)
    } else {
        None
    };
    map.insert("link".to_string(), serde_json::json!(link_val));
    serde_json::Value::Object(map)
}

pub fn build_event_json(item: &lunar_app::EventItem) -> serde_json::Value {
    serde_json::json!({
        "t": "event",
        "level": match item.severity {
            lunar_app::EventSeverity::Emergency => "emergency",
            lunar_app::EventSeverity::Alert => "alert",
            lunar_app::EventSeverity::Critical => "critical",
            lunar_app::EventSeverity::Error => "error",
            lunar_app::EventSeverity::Warning => "warning",
            lunar_app::EventSeverity::Notice => "notice",
            lunar_app::EventSeverity::Info => "info",
            lunar_app::EventSeverity::Debug => "debug",
        },
        "text": item.text,
        "source": match item.source {
            lunar_app::EventSource::Vehicle => "vehicle",
            lunar_app::EventSource::Gcs => "gcs",
        },
    })
}

fn parse_remote_command(
    name: &str,
    args: Option<&serde_json::Value>,
) -> Result<RemoteCommand, &'static str> {
    let invalid = || lunar_core::lang::pick("Geçersiz komut", "Invalid command");
    match name {
        "arm" => Ok(RemoteCommand::Arm),
        "disarm" => Ok(RemoteCommand::Disarm),
        "set_mode" => {
            let mode = args
                .and_then(|a| {
                    a.get("mode")
                        .and_then(|v| v.as_u64())
                        .or_else(|| a.as_u64())
                })
                .and_then(|m| u32::try_from(m).ok())
                .ok_or_else(invalid)?;
            Ok(RemoteCommand::SetMode(mode))
        }
        "takeoff" => {
            let alt = args
                .and_then(|a| a.get("alt").and_then(|v| v.as_f64()).or_else(|| a.as_f64()))
                .ok_or_else(invalid)? as f32;
            Ok(RemoteCommand::Takeoff(alt))
        }
        "land" => Ok(RemoteCommand::Land),
        "rtl" => Ok(RemoteCommand::Rtl),
        "pause" => Ok(RemoteCommand::Pause),
        "goto" => {
            let a = args.ok_or_else(invalid)?;
            let lat = a.get("lat").and_then(|v| v.as_f64()).ok_or_else(invalid)?;
            let lon = a.get("lon").and_then(|v| v.as_f64()).ok_or_else(invalid)?;
            let alt = a.get("alt").and_then(|v| v.as_f64()).ok_or_else(invalid)? as f32;
            Ok(RemoteCommand::Goto { lat, lon, alt })
        }
        "start_mission" => Ok(RemoteCommand::StartMission),
        _ => Err(invalid()),
    }
}

async fn handle_socket(guard: ConnGuard, mut socket: WebSocket, state: AppState) {
    let conn_id = guard.conn_id;
    let peer = guard.peer;
    let _guard = guard;
    let mut shutdown = state.shutdown.clone();
    let already_stopped = *shutdown.borrow();
    if already_stopped {
        return;
    }

    let mut logged_in_user: Option<User> = None;
    let mut last_event_time = SystemTime::now();

    let telemetry_interval = Duration::from_secs_f32(1.0 / state.cfg.telemetry_hz.max(0.1));
    let mut ticker = tokio::time::interval(telemetry_interval);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = async { let _ = shutdown.wait_for(|stop| *stop).await; } => {
                let _ = socket
                    .send(Message::Close(Some(axum::extract::ws::CloseFrame {
                        code: axum::extract::ws::close_code::AWAY,
                        reason: lunar_core::lang::pick(
                            "Uzaktan erişim kapatıldı",
                            "Remote access closed",
                        )
                        .into(),
                    })))
                    .await;
                break;
            }
            msg_opt = socket.recv() => {
                let Some(msg_res) = msg_opt else {
                    break;
                };
                let msg = match msg_res {
                    Ok(m) => m,
                    Err(e) => {
                        tracing::debug!(peer = %peer, "Soket okuma hatası: {e}");
                        break;
                    }
                };

                match msg {
                    Message::Text(text) => {
                        if text.len() > 65536 {
                            tracing::warn!(peer = %peer, len = text.len(), "Mesaj boyutu sınırı aşıldı");
                            let _ = socket
                                .send(Message::Close(Some(axum::extract::ws::CloseFrame {
                                    code: 1009,
                                    reason: lunar_core::lang::pick(
                                        "Mesaj boyutu sınırı aşıldı",
                                        "Message size limit exceeded",
                                    )
                                    .into(),
                                })))
                                .await;
                            break;
                        }

                        let Ok(val) = serde_json::from_str::<serde_json::Value>(text.as_str()) else {
                            let err_msg = if logged_in_user.is_none() {
                                lunar_core::lang::pick("Önce giriş yapın", "Sign in first")
                            } else {
                                lunar_core::lang::pick(
                                    "Geçersiz JSON mesajı",
                                    "Invalid JSON message",
                                )
                            };
                            let err_reply = serde_json::json!({
                                "t": "error",
                                "msg": err_msg
                            });
                            if socket.send(Message::Text(err_reply.to_string().into())).await.is_err() {
                                break;
                            }
                            continue;
                        };

                        let msg_type = val.get("t").and_then(|v| v.as_str()).unwrap_or("");

                        if logged_in_user.is_none() {
                            if msg_type != "login" {
                                let err_reply = serde_json::json!({
                                    "t": "error",
                                    "msg": lunar_core::lang::pick("Önce giriş yapın", "Sign in first")
                                });
                                if socket.send(Message::Text(err_reply.to_string().into())).await.is_err() {
                                    break;
                                }
                                continue;
                            }

                            let user_str = val.get("user").and_then(|v| v.as_str()).unwrap_or("");
                            let pass_str = val.get("pass").and_then(|v| v.as_str()).unwrap_or("");

                            let verify_res = {
                                let mut store = state
                                    .users
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                store.verify(user_str, pass_str)
                            };

                            match verify_res {
                                Ok(verified_user) => {
                                    tracing::info!(peer = %peer, user = %verified_user.username, "Uzak istemci bağlandı");
                                    {
                                        let mut clients = state
                                            .clients
                                            .lock()
                                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                                        clients.insert(
                                            conn_id,
                                            ClientInfo {
                                                username: verified_user.username.clone(),
                                                role: verified_user.role,
                                                peer,
                                                connected_at: SystemTime::now(),
                                            },
                                        );
                                    }
                                    let ok_reply = serde_json::json!({
                                        "t": "login_ok",
                                        "role": verified_user.role.label()
                                    });
                                    logged_in_user = Some(verified_user);
                                    last_event_time = state
                                        .session
                                        .snapshot()
                                        .events
                                        .back()
                                        .map(|e| e.time)
                                        .unwrap_or_else(SystemTime::now);
                                    if socket.send(Message::Text(ok_reply.to_string().into())).await.is_err() {
                                        break;
                                    }
                                }
                                Err(auth_err) => {
                                    tracing::warn!(peer = %peer, user = %user_str, "Hatalı uzak giriş denemesi");
                                    let err_reply = serde_json::json!({
                                        "t": "login_err",
                                        "msg": auth_err.to_string()
                                    });
                                    if socket.send(Message::Text(err_reply.to_string().into())).await.is_err() {
                                        break;
                                    }
                                }
                            }
                        } else {
                            let user = match &logged_in_user {
                                Some(u) => u,
                                None => continue,
                            };

                            if msg_type == "cmd" {
                                let id = val.get("id").cloned().unwrap_or(serde_json::Value::Null);
                                let cmd_name = val.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                let args = val.get("args");

                                let (ok, msg) = match parse_remote_command(cmd_name, args) {
                                    Ok(cmd) => match state.session.remote_command(user, cmd).await {
                                        Ok(()) => (
                                            true,
                                            lunar_core::lang::pick("Tamamlandı", "Done").to_string(),
                                        ),
                                        Err(err_msg) => (false, err_msg),
                                    },
                                    Err(err_msg) => (false, err_msg.to_string()),
                                };

                                let reply = serde_json::json!({
                                    "t": "cmd_result",
                                    "id": id,
                                    "ok": ok,
                                    "msg": msg,
                                });
                                if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                                    break;
                                }
                            } else if msg_type == "login" {
                                let ok_reply = serde_json::json!({
                                    "t": "login_ok",
                                    "role": user.role.label()
                                });
                                if socket.send(Message::Text(ok_reply.to_string().into())).await.is_err() {
                                    break;
                                }
                            } else {
                                let err_reply = serde_json::json!({
                                    "t": "error",
                                    "msg": lunar_core::lang::pick(
                                        "Bilinmeyen mesaj tipi",
                                        "Unknown message type",
                                    )
                                });
                                if socket.send(Message::Text(err_reply.to_string().into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Message::Binary(bin) => {
                        if bin.len() > 65536 {
                            break;
                        }
                    }
                    Message::Ping(p) => {
                        if socket.send(Message::Pong(p)).await.is_err() {
                            break;
                        }
                    }
                    Message::Pong(_) => {}
                    Message::Close(_) => {
                        break;
                    }
                }
            }

            _ = ticker.tick(), if logged_in_user.is_some() => {
                let snap = state.session.snapshot();

                let tel = build_telemetry_json(&snap);
                if socket.send(Message::Text(tel.to_string().into())).await.is_err() {
                    break;
                }

                for event in &snap.events {
                    if event.time > last_event_time {
                        let ev_json = build_event_json(event);
                        if socket.send(Message::Text(ev_json.to_string().into())).await.is_err() {
                            return;
                        }
                    }
                }
                if let Some(last) = snap.events.back()
                    && last.time > last_event_time
                {
                    last_event_time = last.time;
                }
            }
        }
    }
}
