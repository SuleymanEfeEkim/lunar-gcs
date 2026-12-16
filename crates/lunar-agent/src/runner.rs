//! Agent startup, MAVLink vehicle tracking, plugin lifecycle, and graceful shutdown.

use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::Instant;

use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
use lunar_core::identity::SourceIdentity;
use lunar_core::link::{LinkError, LinkOptions, MavMessage};
use lunar_core::vehicle::copter_mode_name;
use tokio::sync::watch;

use crate::config::{AgentConfig, ConfigError};
use crate::control::{ControlContext, ControlServer};
use crate::plugins::{AgentBridge, AgentPlugins, VehicleSnapshot};

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("config error: {0}")]
    Config(#[from] ConfigError),
    #[error("MAVLink link error: {0}")]
    Link(#[from] LinkError),
    #[error("control server bind error: {0}")]
    ControlBind(#[from] std::io::Error),
}

/// Running agent handle returned by [`start_agent`].
pub struct AgentHandle {
    pub control_addr: Option<SocketAddr>,
    pub mavlink_addr: Option<SocketAddr>,
    pub vehicle: Arc<RwLock<VehicleSnapshot>>,
    task: tokio::task::JoinHandle<()>,
}

impl AgentHandle {
    /// Wait for the agent task to finish after shutdown is signaled.
    pub async fn wait(self) {
        let _ = self.task.await;
    }
}

fn update_vehicle_from_frame(snap: &mut VehicleSnapshot, frame: &lunar_core::link::Frame) {
    let sysid = u8::try_from(frame.header.system_id).ok();
    if let Some(expected) = snap.system_id
        && sysid != Some(expected)
    {
        return;
    }

    match &frame.message {
        MavMessage::HEARTBEAT(hb) if hb.autopilot as u32 != 8 => {
            snap.connected = true;
            snap.system_id = sysid;
            snap.last_heartbeat = Some(Instant::now());
            snap.armed = Some(hb.base_mode.bits() & 0x80 != 0);
            snap.custom_mode = Some(hb.custom_mode);
            snap.mode_name = copter_mode_name(hb.custom_mode);
        }
        MavMessage::GLOBAL_POSITION_INT(p) => {
            let lat = f64::from(p.lat) / 1e7;
            let lon = f64::from(p.lon) / 1e7;
            if lat.is_finite() && lon.is_finite() && !(lat == 0.0 && lon == 0.0) {
                snap.lat = Some(lat);
                snap.lon = Some(lon);
            }
            snap.alt_rel_m = Some(p.relative_alt as f32 / 1000.0);
        }
        MavMessage::SYS_STATUS(s) => {
            snap.battery_voltage_v =
                (s.voltage_battery != u16::MAX).then(|| f32::from(s.voltage_battery) / 1000.0);
            snap.battery_remaining_pct = (s.battery_remaining >= 0).then_some(s.battery_remaining);
        }
        MavMessage::GPS_RAW_INT(g) => {
            let fix = format!("{:?}", g.fix_type);
            snap.gps_fix = Some(fix.strip_prefix("GPS_FIX_TYPE_").unwrap_or(&fix).to_owned());
        }
        _ => {}
    }
}

/// Start the Lunar Agent background tasks (MAVLink, plugins, optional control channel).
pub async fn start_agent(
    config: AgentConfig,
    mut shutdown: watch::Receiver<bool>,
) -> Result<AgentHandle, AgentError> {
    config.validate()?;
    let link_cfg = config.link_config()?;
    let control_bind = config.control_addr()?;

    let mut conn = Connection::open_with(
        link_cfg.clone(),
        LinkOptions {
            source: SourceIdentity::companion(config.system_id),
            ..Default::default()
        },
        ConnectionOptions {
            request_streams: false,
            auto_param_pull: false,
            ..Default::default()
        },
    )
    .await?;

    let mavlink_addr = conn.local_addr();
    tracing::info!(
        link = %link_cfg,
        ?mavlink_addr,
        system_id = config.system_id,
        "agent MAVLink connection opened"
    );

    let started_at = Instant::now();
    let vehicle = Arc::new(RwLock::new(VehicleSnapshot::default()));
    let plugins = AgentPlugins::new(
        config.plugins_dir.clone(),
        tokio::runtime::Handle::current(),
    );

    let bridge = AgentBridge {
        vehicle: Arc::clone(&vehicle),
        commands: conn.commands(),
        params: conn.params(),
    };
    let host_pump = plugins.spawn_host_call_pump(bridge).await;
    plugins.start_enabled().await;

    let control_server = if let Some(ctx) =
        ControlContext::from_config(&config, started_at, Arc::clone(&vehicle), plugins.clone())
    {
        Some(ControlServer::bind(control_bind, ctx, shutdown.clone()).await?)
    } else {
        tracing::error!(
            "control channel disabled: no password configured (run `lunar-agent set-password`)"
        );
        None
    };

    let control_addr = control_server.as_ref().map(ControlServer::local_addr);
    let vehicle_loop = Arc::clone(&vehicle);

    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown.changed() => {
                    if *shutdown.borrow() {
                        tracing::info!("shutting down lunar-agent");
                        break;
                    }
                }
                ev = conn.next_event() => {
                    match ev {
                        Some(ConnectionEvent::VehicleConnected(id)) => {
                            tracing::info!(
                                sysid = id.system_id,
                                compid = id.component_id,
                                mav_type = ?id.mav_type,
                                "vehicle connected"
                            );
                            let mut guard = vehicle_loop
                                .write()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            guard.connected = true;
                            guard.system_id = Some(id.system_id);
                            guard.last_heartbeat = Some(Instant::now());
                        }
                        Some(ConnectionEvent::VehicleLost { system_id, silent_for }) => {
                            tracing::warn!(sysid = system_id, ?silent_for, "vehicle lost");
                            let mut guard = vehicle_loop
                                .write()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            guard.connected = false;
                        }
                        Some(ConnectionEvent::Message(frame)) => {
                            let mut guard = vehicle_loop
                                .write()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            update_vehicle_from_frame(&mut guard, &frame);
                        }
                        Some(ConnectionEvent::LinkClosed) | None => {
                            tracing::warn!("MAVLink link closed");
                            let mut guard = vehicle_loop
                                .write()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            guard.connected = false;
                            break;
                        }
                        Some(_) => {}
                    }
                }
            }
        }

        plugins.stop_all().await;
        if let Some(pump) = host_pump {
            pump.abort();
        }
        if let Some(server) = control_server {
            server.join().await;
        }
        drop(conn);
        tracing::info!("lunar-agent stopped");
    });

    Ok(AgentHandle {
        control_addr,
        mavlink_addr,
        vehicle,
        task,
    })
}

/// Run the agent until Ctrl-C or SIGTERM is received.
pub async fn run_until_signal(config: AgentConfig) -> Result<(), AgentError> {
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let handle = start_agent(config, shutdown_rx).await?;

    wait_for_shutdown_signal().await;
    let _ = shutdown_tx.send(true);
    handle.wait().await;
    Ok(())
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut sigterm) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = sigterm.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpStream;

    use crate::auth::hash_new_password;
    use crate::protocol::{
        AgentPluginInfo, AuthResult, ERR_AUTH_FAILED, ERR_NOT_FOUND, ERR_UNAUTHENTICATED,
        RpcRequest, RpcResponse, StatusResult,
    };

    async fn rpc_call(
        writer: &mut tokio::net::tcp::OwnedWriteHalf,
        reader: &mut BufReader<tokio::net::tcp::OwnedReadHalf>,
        req: &RpcRequest,
    ) -> Option<RpcResponse> {
        let mut line = serde_json::to_string(req).unwrap();
        line.push('\n');
        writer.write_all(line.as_bytes()).await.unwrap();
        writer.flush().await.unwrap();

        let mut resp_line = String::new();
        let n = tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut resp_line))
            .await
            .expect("RPC response timeout")
            .unwrap();
        if n == 0 {
            return None;
        }
        Some(serde_json::from_str(&resp_line).unwrap())
    }

    fn test_config(plugins_dir: PathBuf, password: Option<&str>) -> AgentConfig {
        let (salt, sha) = match password {
            Some(pw) => {
                let (s, h) = hash_new_password(pw).unwrap();
                (Some(s), Some(h))
            }
            None => (None, None),
        };
        AgentConfig {
            mavlink: "udp:127.0.0.1:0".to_owned(),
            system_id: 1,
            control_bind: "127.0.0.1:0".to_owned(),
            password_sha256: sha,
            password_salt: salt,
            plugins_dir,
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn control_channel_not_started_without_password() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, rx) = watch::channel(false);
        let handle = start_agent(test_config(tmp.path().to_path_buf(), None), rx)
            .await
            .unwrap();
        assert!(handle.control_addr.is_none());
        assert!(handle.mavlink_addr.is_some());
        let _ = tx.send(true);
        handle.wait().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn control_channel_auth_status_and_plugins_list() {
        let tmp = tempfile::tempdir().unwrap();
        let src_plugin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("plugins")
            .join("ornek-a")
            .join("plugin.toml");
        if src_plugin.is_file() {
            let dst_dir = tmp.path().join("ornek-a");
            std::fs::create_dir_all(&dst_dir).unwrap();
            std::fs::copy(&src_plugin, dst_dir.join("plugin.toml")).unwrap();
        }

        let (tx, rx) = watch::channel(false);
        let handle = start_agent(
            test_config(tmp.path().to_path_buf(), Some("secret-pass")),
            rx,
        )
        .await
        .unwrap();
        let addr = handle.control_addr.expect("control server bound");

        // 1. Unauthenticated call is rejected and connection is closed.
        {
            let stream = TcpStream::connect(addr).await.unwrap();
            let (r, mut w) = stream.into_split();
            let mut reader = BufReader::new(r);
            let resp = rpc_call(
                &mut w,
                &mut reader,
                &RpcRequest::new(1, "status", serde_json::Value::Null),
            )
            .await
            .expect("error response");
            assert_eq!(resp.error.as_ref().unwrap().code, ERR_UNAUTHENTICATED);
            let mut trailing = String::new();
            assert_eq!(reader.read_line(&mut trailing).await.unwrap(), 0);
        }

        // 2. Wrong password closes connection.
        {
            let stream = TcpStream::connect(addr).await.unwrap();
            let (r, mut w) = stream.into_split();
            let mut reader = BufReader::new(r);
            let resp = rpc_call(
                &mut w,
                &mut reader,
                &RpcRequest::new(1, "auth", serde_json::json!({ "password": "wrong" })),
            )
            .await
            .expect("auth failure response");
            assert_eq!(resp.error.as_ref().unwrap().code, ERR_AUTH_FAILED);
            let mut trailing = String::new();
            assert_eq!(reader.read_line(&mut trailing).await.unwrap(), 0);
        }

        // 3. Valid auth -> status, plugins.list, and plugins.logs for unknown plugin.
        {
            let stream = TcpStream::connect(addr).await.unwrap();
            let (r, mut w) = stream.into_split();
            let mut reader = BufReader::new(r);

            let auth_resp = rpc_call(
                &mut w,
                &mut reader,
                &RpcRequest::new(1, "auth", serde_json::json!({ "password": "secret-pass" })),
            )
            .await
            .unwrap();
            let auth: AuthResult = serde_json::from_value(auth_resp.result.unwrap()).unwrap();
            assert!(auth.ok);

            let status_resp = rpc_call(
                &mut w,
                &mut reader,
                &RpcRequest::new(2, "status", serde_json::Value::Null),
            )
            .await
            .unwrap();
            let status: StatusResult = serde_json::from_value(status_resp.result.unwrap()).unwrap();
            assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
            assert!(!status.vehicle.connected);
            assert_eq!(
                status.plugins_dir,
                tmp.path().to_string_lossy().into_owned()
            );

            let list_resp = rpc_call(
                &mut w,
                &mut reader,
                &RpcRequest::new(3, "plugins.list", serde_json::Value::Null),
            )
            .await
            .unwrap();
            let list: Vec<AgentPluginInfo> =
                serde_json::from_value(list_resp.result.unwrap()).unwrap();
            if src_plugin.is_file() {
                assert_eq!(list.len(), 1);
                assert_eq!(list[0].id, "ornek-a");
                assert!(!list[0].requires_companion);
            } else {
                assert!(list.is_empty());
            }

            let missing_logs = rpc_call(
                &mut w,
                &mut reader,
                &RpcRequest::new(
                    4,
                    "plugins.logs",
                    serde_json::json!({ "id": "does-not-exist", "lines": 20 }),
                ),
            )
            .await
            .unwrap();
            assert_eq!(missing_logs.error.as_ref().unwrap().code, ERR_NOT_FOUND);
        }

        let _ = tx.send(true);
        handle.wait().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn three_wrong_passwords_refuse_subsequent_connections() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, rx) = watch::channel(false);
        let handle = start_agent(test_config(tmp.path().to_path_buf(), Some("correct")), rx)
            .await
            .unwrap();
        let addr = handle.control_addr.expect("control server bound");

        for attempt in 1..=3 {
            let stream = TcpStream::connect(addr).await.unwrap();
            let (r, mut w) = stream.into_split();
            let mut reader = BufReader::new(r);
            let resp = rpc_call(
                &mut w,
                &mut reader,
                &RpcRequest::new(attempt, "auth", serde_json::json!({ "password": "bad" })),
            )
            .await
            .expect("auth failure response");
            assert_eq!(resp.error.as_ref().unwrap().code, ERR_AUTH_FAILED);
        }

        // 4th connection from same IP must be refused immediately (EOF on read).
        let stream = TcpStream::connect(addr).await.unwrap();
        let (r, mut w) = stream.into_split();
        let mut reader = BufReader::new(r);
        let _ = w
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"auth\",\"params\":{\"password\":\"correct\"}}\n")
            .await;
        let mut line = String::new();
        let res = tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
            .await
            .unwrap();
        match res {
            Ok(0) | Err(_) => {}
            Ok(n) => panic!("expected refused connection, got {n} bytes: {line}"),
        }

        let _ = tx.send(true);
        handle.wait().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs running ArduCopter SITL"]
    async fn sitl_agent_connects_and_broadcasts_companion_heartbeat() {
        let link =
            std::env::var("LUNAR_SITL_LINK").unwrap_or_else(|_| "tcp:127.0.0.1:5760".to_owned());
        let observer_link = std::env::var("LUNAR_SITL_LINK_OBSERVER")
            .unwrap_or_else(|_| "tcp:127.0.0.1:5762".to_owned());

        let tmp = tempfile::tempdir().unwrap();
        let cfg = AgentConfig {
            mavlink: link,
            system_id: 1,
            control_bind: "127.0.0.1:0".to_owned(),
            password_sha256: None,
            password_salt: None,
            plugins_dir: tmp.path().to_path_buf(),
        };

        let mut observer = lunar_core::link::Link::open(observer_link.parse().unwrap())
            .await
            .unwrap();

        let (tx, rx) = watch::channel(false);
        let handle = start_agent(cfg, rx).await.unwrap();

        // Wait for agent to see the vehicle.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let connected = handle.vehicle.read().unwrap().connected;
            if connected {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "agent did not detect SITL vehicle within 10 s"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        // ArduPilot only forwards broadcasts to links it has heard from, so the observer
        // announces itself as a GCS first.
        let obs_sender = observer.sender();
        let announcer = tokio::spawn(async move {
            loop {
                let _ = obs_sender
                    .send(&lunar_core::connection::gcs_heartbeat())
                    .await;
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        });

        // Verify companion HEARTBEAT observed on second link.
        let hb_deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let mut saw_companion_hb = false;
        while let Ok(Some(inc)) = tokio::time::timeout_at(hb_deadline, observer.recv()).await {
            if let lunar_core::link::Incoming::Frame(frame) = inc
                && let MavMessage::HEARTBEAT(hb) = frame.message
                && frame.header.component_id == 191
                && hb.mavtype
                    == mavlink::dialects::ardupilotmega::MavType::MAV_TYPE_ONBOARD_CONTROLLER
            {
                saw_companion_hb = true;
                break;
            }
        }
        announcer.abort();
        assert!(
            saw_companion_hb,
            "did not observe companion HEARTBEAT (compid 191, MAV_TYPE_ONBOARD_CONTROLLER) on second link"
        );

        let _ = tx.send(true);
        handle.wait().await;
    }
}
