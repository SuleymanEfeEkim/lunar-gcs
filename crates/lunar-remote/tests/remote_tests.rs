#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Unique per-test suffix: two tests can read the same nanosecond on coarse clocks (macOS)
/// and would otherwise share (and delete) one temp dir.
static TEST_SEQ: AtomicU64 = AtomicU64::new(0);
use std::time::{Duration, SystemTime};

use futures_util::{SinkExt, StreamExt};
use lunar_app::{Role, Session, UserStore};
use lunar_remote::{RemoteConfig, RemoteServer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

struct TestContext {
    temp_dir: std::path::PathBuf,
    server: Option<RemoteServer>,
    ws_url: String,
}

impl Drop for TestContext {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.temp_dir);
    }
}

async fn setup_test_server(max_clients: usize) -> (TestContext, Arc<Session>) {
    let nanos = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_dir = std::env::temp_dir().join(format!(
        "lunar_remote_test_{}_{}_{}",
        nanos,
        std::process::id(),
        TEST_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::create_dir_all(&temp_dir);
    let store_path = temp_dir.join("users.json");

    let mut store = UserStore::load(store_path).unwrap();
    store
        .create_user("admin", Role::Admin, "admin12345")
        .unwrap();
    store
        .create_user("moderator", Role::Moderator, "mod12345")
        .unwrap();
    store
        .create_user("viewer", Role::Viewer, "view12345")
        .unwrap();

    let users = Arc::new(std::sync::Mutex::new(store));
    let session = Arc::new(Session::new(|| {}));

    let cfg = RemoteConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        max_clients,
        telemetry_hz: 5.0,
    };

    let server = RemoteServer::start(cfg, Arc::clone(&session), users)
        .await
        .unwrap();
    let port = server.local_addr().port();
    let ws_url = format!("ws://127.0.0.1:{port}/ws");

    (
        TestContext {
            temp_dir,
            server: Some(server),
            ws_url,
        },
        session,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn test_root_html() {
    let (ctx, _session) = setup_test_server(8).await;
    let local_addr = ctx.server.as_ref().unwrap().local_addr();
    let mut stream = tokio::net::TcpStream::connect(local_addr).await.unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();

    assert!(response.contains("200 OK"));
    assert!(response.contains("LunarUAV uzak istemcisi henüz hazır değil"));
    assert!(!response.contains("<script"));
}

#[tokio::test(flavor = "multi_thread")]
async fn test_wrong_password_returns_login_err() {
    let (ctx, _session) = setup_test_server(8).await;
    let (mut ws, _) = connect_async(&ctx.ws_url).await.unwrap();

    let login_msg = serde_json::json!({
        "t": "login",
        "user": "admin",
        "pass": "wrong_password"
    });
    ws.send(Message::Text(login_msg.to_string().into()))
        .await
        .unwrap();

    let resp = ws.next().await.unwrap().unwrap();
    let val: serde_json::Value = serde_json::from_str(resp.to_text().unwrap()).unwrap();
    assert_eq!(val["t"], "login_err");
    assert!(val["msg"].as_str().unwrap().contains("hatalı"));
}

#[tokio::test(flavor = "multi_thread")]
async fn test_command_before_login_returns_error() {
    let (ctx, _session) = setup_test_server(8).await;
    let (mut ws, _) = connect_async(&ctx.ws_url).await.unwrap();

    let cmd_msg = serde_json::json!({
        "t": "cmd",
        "id": "1",
        "name": "rtl"
    });
    ws.send(Message::Text(cmd_msg.to_string().into()))
        .await
        .unwrap();

    let resp = ws.next().await.unwrap().unwrap();
    let val: serde_json::Value = serde_json::from_str(resp.to_text().unwrap()).unwrap();
    assert_eq!(val["t"], "error");
    assert_eq!(val["msg"], "Önce giriş yapın");
}

#[tokio::test(flavor = "multi_thread")]
async fn test_viewer_login_and_telemetry() {
    let (ctx, _session) = setup_test_server(8).await;
    let (mut ws, _) = connect_async(&ctx.ws_url).await.unwrap();

    let login_msg = serde_json::json!({
        "t": "login",
        "user": "viewer",
        "pass": "view12345"
    });
    ws.send(Message::Text(login_msg.to_string().into()))
        .await
        .unwrap();

    let login_resp = ws.next().await.unwrap().unwrap();
    let val: serde_json::Value = serde_json::from_str(login_resp.to_text().unwrap()).unwrap();
    assert_eq!(val["t"], "login_ok");
    assert_eq!(val["role"], "Seyirci");

    // Must receive a telemetry message within 2 seconds
    let res = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let msg = ws.next().await.unwrap().unwrap();
            let v: serde_json::Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
            if v["t"] == "telemetry" {
                return v;
            }
        }
    })
    .await;

    assert!(res.is_ok(), "Telemetry message not received within 2s");
    let tel = res.unwrap();
    assert!(tel.get("armed").is_some());
    assert!(tel.get("mode").is_some());
    assert!(tel.get("lat").is_some());
    assert!(tel.get("lon").is_some());
    assert!(tel.get("alt_rel").is_some());
    assert!(tel.get("groundspeed").is_some());
    assert!(tel.get("heading").is_some());
    assert!(tel.get("battery_v").is_some());
    assert!(tel.get("battery_pct").is_some());
    assert!(tel.get("gps_fix").is_some());
    assert!(tel.get("sats").is_some());
    assert!(tel.get("link").is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn test_viewer_rtl_refused() {
    let (ctx, _session) = setup_test_server(8).await;
    let (mut ws, _) = connect_async(&ctx.ws_url).await.unwrap();

    let login_msg = serde_json::json!({
        "t": "login",
        "user": "viewer",
        "pass": "view12345"
    });
    ws.send(Message::Text(login_msg.to_string().into()))
        .await
        .unwrap();

    let _ = ws.next().await.unwrap().unwrap();

    let cmd_msg = serde_json::json!({
        "t": "cmd",
        "id": "rtl-test-1",
        "name": "rtl"
    });
    ws.send(Message::Text(cmd_msg.to_string().into()))
        .await
        .unwrap();

    let res = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let msg = ws.next().await.unwrap().unwrap();
            let v: serde_json::Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
            if v["t"] == "cmd_result" && v["id"] == "rtl-test-1" {
                return v;
            }
        }
    })
    .await
    .unwrap();

    assert_eq!(res["ok"], false);
    assert!(res["msg"].as_str().unwrap().contains("yetkiniz yok"));
}

#[tokio::test(flavor = "multi_thread")]
async fn test_moderator_rtl_authorized_and_arm_refused() {
    let (ctx, _session) = setup_test_server(8).await;
    let (mut ws, _) = connect_async(&ctx.ws_url).await.unwrap();

    let login_msg = serde_json::json!({
        "t": "login",
        "user": "moderator",
        "pass": "mod12345"
    });
    ws.send(Message::Text(login_msg.to_string().into()))
        .await
        .unwrap();

    let _ = ws.next().await.unwrap().unwrap();

    // 1. Moderator RTL -> authorization passed, vehicle error "Bağlı araç yok"
    let rtl_cmd = serde_json::json!({
        "t": "cmd",
        "id": "mod-rtl",
        "name": "rtl"
    });
    ws.send(Message::Text(rtl_cmd.to_string().into()))
        .await
        .unwrap();

    let rtl_res = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let msg = ws.next().await.unwrap().unwrap();
            let v: serde_json::Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
            if v["t"] == "cmd_result" && v["id"] == "mod-rtl" {
                return v;
            }
        }
    })
    .await
    .unwrap();

    assert_eq!(rtl_res["ok"], false);
    assert_eq!(rtl_res["msg"], "Bağlı araç yok");

    // 2. Moderator Arm -> authorization fails with "yetkiniz yok"
    let arm_cmd = serde_json::json!({
        "t": "cmd",
        "id": "mod-arm",
        "name": "arm"
    });
    ws.send(Message::Text(arm_cmd.to_string().into()))
        .await
        .unwrap();

    let arm_res = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let msg = ws.next().await.unwrap().unwrap();
            let v: serde_json::Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
            if v["t"] == "cmd_result" && v["id"] == "mod-arm" {
                return v;
            }
        }
    })
    .await
    .unwrap();

    assert_eq!(arm_res["ok"], false);
    assert!(arm_res["msg"].as_str().unwrap().contains("yetkiniz yok"));
}

#[tokio::test(flavor = "multi_thread")]
async fn test_max_clients_closes_ninth() {
    let (ctx, _session) = setup_test_server(8).await;

    let mut clients = Vec::new();
    for _ in 0..8 {
        let (ws, _) = connect_async(&ctx.ws_url).await.unwrap();
        clients.push(ws);
    }

    // 9th client connection attempt should close
    let (mut ws9, _) = connect_async(&ctx.ws_url).await.unwrap();
    let next = ws9.next().await;
    match next {
        None => {}
        Some(Ok(Message::Close(Some(f)))) => {
            assert_eq!(f.reason.as_str(), "Bağlantı sınırı dolu");
        }
        Some(Ok(Message::Close(None))) => {}
        Some(Err(_)) => {}
        Some(Ok(other)) => panic!("Expected closed connection for 9th client, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_large_message_closes_socket() {
    let (ctx, _session) = setup_test_server(8).await;
    let (mut ws, _) = connect_async(&ctx.ws_url).await.unwrap();

    let large_pass = "x".repeat(70 * 1024);
    let payload = serde_json::json!({
        "t": "login",
        "user": "admin",
        "pass": large_pass
    })
    .to_string();
    assert!(payload.len() >= 70 * 1024);

    let _ = ws.send(Message::Text(payload.into())).await;

    let next = ws.next().await;
    match next {
        None => {}
        Some(Ok(Message::Close(_))) => {}
        Some(Err(_)) => {}
        Some(Ok(other)) => panic!("Expected socket to close, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_clients_lists_logged_in_users() {
    let (ctx, _session) = setup_test_server(8).await;

    let (mut ws1, _) = connect_async(&ctx.ws_url).await.unwrap();
    let login_viewer = serde_json::json!({
        "t": "login",
        "user": "viewer",
        "pass": "view12345"
    });
    ws1.send(Message::Text(login_viewer.to_string().into()))
        .await
        .unwrap();
    let _ = ws1.next().await.unwrap().unwrap();

    let (mut ws2, _) = connect_async(&ctx.ws_url).await.unwrap();
    let login_mod = serde_json::json!({
        "t": "login",
        "user": "moderator",
        "pass": "mod12345"
    });
    ws2.send(Message::Text(login_mod.to_string().into()))
        .await
        .unwrap();
    let _ = ws2.next().await.unwrap().unwrap();

    let server = ctx.server.as_ref().unwrap();
    let list = server.clients();
    assert_eq!(list.len(), 2);
    assert!(
        list.iter()
            .any(|c| c.username == "viewer" && c.role == Role::Viewer)
    );
    assert!(
        list.iter()
            .any(|c| c.username == "moderator" && c.role == Role::Moderator)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_stop_disconnects_logged_in_client() {
    let (mut ctx, _session) = setup_test_server(8).await;
    let (mut ws, _) = connect_async(&ctx.ws_url).await.unwrap();
    let login_msg = serde_json::json!({"t": "login", "user": "moderator", "pass": "mod12345"});
    ws.send(Message::Text(login_msg.to_string().into()))
        .await
        .unwrap();
    let resp = ws.next().await.unwrap().unwrap();
    let val: serde_json::Value = serde_json::from_str(resp.to_text().unwrap()).unwrap();
    assert_eq!(val["t"], "login_ok");

    let server = ctx.server.take().unwrap();
    tokio::time::timeout(Duration::from_secs(5), server.stop())
        .await
        .expect("stop must finish");

    // The socket must end (close frame or EOF) within 5 s; telemetry may arrive before it.
    let closed = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return true,
                Some(Ok(_)) => continue,
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(closed, "client must be disconnected when the server stops");
}
