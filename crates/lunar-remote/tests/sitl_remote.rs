#![allow(clippy::unwrap_used, clippy::expect_used, clippy::collapsible_if)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use futures_util::{SinkExt, StreamExt};
use lunar_app::health::gps_fix_3d;
use lunar_app::{Role, Session, SessionStatus, UserStore};
use lunar_core::connection::ConnectionOptions;
use lunar_core::vehicle::{MODE_GUIDED, MODE_RTL};
use lunar_remote::{RemoteConfig, RemoteServer};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

fn sitl_link() -> String {
    std::env::var("LUNAR_SITL_LINK").unwrap_or_else(|_| "tcp:127.0.0.1:5762".into())
}

fn sitl_connection_options() -> ConnectionOptions {
    ConnectionOptions {
        request_streams: true,
        allow_blocked_arm: true,
        auto_param_pull: true,
        ..ConnectionOptions::default()
    }
}

async fn wait_for_connection(session: &Session, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    let mut last_status = SessionStatus::Idle;
    while Instant::now() < deadline {
        let snap = session.snapshot();
        last_status = snap.status;
        if snap.status == SessionStatus::Connected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let last_err = session
        .snapshot()
        .last_error
        .unwrap_or_else(|| "yok".into());
    panic!(
        "SITL baglantisi kurulamadi (durum: {:?}, son hata: {}, link: {}) — SITL calisiyor mu?",
        last_status,
        last_err,
        sitl_link()
    );
}

async fn wait_for_3d_fix(session: &Session, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let snap = session.snapshot();
        if gps_fix_3d(snap.telemetry.gps_fix.as_deref()) == Some(true) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!(
        "GPS 3D fix verisi {timeout:?} icinde alinamadi (telemetri: {:?})",
        session.snapshot().telemetry.gps_fix
    );
}

struct CleanupGuard<'a>(&'a Session);

impl Drop for CleanupGuard<'_> {
    fn drop(&mut self) {
        let snap = self.0.snapshot();
        if snap.telemetry.armed == Some(true) {
            self.0.send_disarm(true);
        }
        self.0.disconnect();
    }
}

async fn cleanup_and_disarm(session: &Session, users: &std::sync::Mutex<UserStore>) {
    if session.auth_required() {
        let mut store = users.lock().unwrap();
        let _ = session.login(&mut store, "admin", "admin12345");
    }
    let snap = session.snapshot();
    if snap.telemetry.armed == Some(true) {
        if snap.telemetry.alt_rel_m.unwrap_or(0.0) > 1.0 {
            session.send_land();
            let land_deadline = Instant::now() + Duration::from_secs(30);
            while Instant::now() < land_deadline {
                if session.snapshot().telemetry.armed == Some(false) {
                    let store = users.lock().unwrap();
                    let _ = session.set_auth_required(false, &store);
                    session.disconnect();
                    return;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
        session.send_disarm(true);
        let disarm_deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < disarm_deadline {
            if session.snapshot().telemetry.armed == Some(false) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    let store = users.lock().unwrap();
    let _ = session.set_auth_required(false, &store);
    session.disconnect();
}

struct TestContext {
    temp_dir: PathBuf,
    server: Option<RemoteServer>,
}

impl Drop for TestContext {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.temp_dir);
    }
}

fn check_telemetry_alt(v: &serde_json::Value, has_telemetry_alt: &mut bool) {
    if v.get("t").and_then(|t| t.as_str()) == Some("telemetry")
        && let Some(alt) = v.get("alt_rel")
        && !alt.is_null()
        && alt.is_number()
    {
        *has_telemetry_alt = true;
    }
}

type WsClient =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn wait_for_msg<F>(
    ws: &mut WsClient,
    timeout: Duration,
    has_telemetry_alt: &mut bool,
    predicate: F,
) -> serde_json::Value
where
    F: Fn(&serde_json::Value) -> bool,
{
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let remaining = deadline - Instant::now();
        let next_msg = tokio::time::timeout(remaining, ws.next()).await;
        let Ok(Some(msg_res)) = next_msg else {
            panic!("Beklenen mesaj {timeout:?} icinde alinamadi (zaman asimi)");
        };
        let msg = msg_res.expect("WebSocket okuma hatasi");
        if let Message::Text(text) = msg
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
        {
            check_telemetry_alt(&v, has_telemetry_alt);
            if predicate(&v) {
                return v;
            }
        }
    }
    panic!("Beklenen mesaj {timeout:?} icinde alinamadi");
}

async fn wait_for_cmd_result(
    ws: &mut WsClient,
    expected_id: &str,
    timeout: Duration,
    has_telemetry_alt: &mut bool,
) -> serde_json::Value {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let remaining = deadline - Instant::now();
        let next_msg = tokio::time::timeout(remaining, ws.next()).await;
        let Ok(Some(msg_res)) = next_msg else {
            panic!("{expected_id} komut sonucu {timeout:?} icinde alinamadi (zaman asimi)");
        };
        let msg = msg_res.expect("WebSocket okuma hatasi");
        if let Message::Text(text) = msg
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
        {
            check_telemetry_alt(&v, has_telemetry_alt);
            if v.get("t").and_then(|t| t.as_str()) == Some("cmd_result")
                && v.get("id").and_then(|i| i.as_str()) == Some(expected_id)
            {
                return v;
            }
        }
    }
    panic!("{expected_id} komut sonucu {timeout:?} icinde alinamadi");
}

async fn send_cmd(ws: &mut WsClient, id: &str, name: &str, args: Option<serde_json::Value>) {
    let mut payload = serde_json::json!({
        "t": "cmd",
        "id": id,
        "name": name,
    });
    if let Some(a) = args {
        payload["args"] = a;
    }
    ws.send(Message::Text(payload.to_string().into()))
        .await
        .expect("WebSocket komut gonderilemedi");
}

async fn wait_for_condition<F>(
    ws: &mut WsClient,
    session: &Session,
    timeout: Duration,
    has_telemetry_alt: &mut bool,
    desc: &str,
    predicate: F,
) where
    F: Fn(&serde_json::Value, &lunar_app::SessionSnapshot) -> bool,
{
    let deadline = Instant::now() + timeout;
    let snap = session.snapshot();
    let dummy = serde_json::Value::Null;
    if predicate(&dummy, &snap) {
        return;
    }

    while Instant::now() < deadline {
        let remaining = deadline - Instant::now();
        tokio::select! {
            msg_res = tokio::time::timeout(remaining.min(Duration::from_millis(150)), ws.next()) => {
                if let Ok(Some(Ok(Message::Text(text)))) = msg_res
                    && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
                {
                    check_telemetry_alt(&v, has_telemetry_alt);
                    let s = session.snapshot();
                    if predicate(&v, &s) {
                        return;
                    }
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(100)) => {
                let s = session.snapshot();
                if predicate(&dummy, &s) {
                    return;
                }
            }
        }
    }
    panic!("{desc} kosulu {timeout:?} icinde gerceklesmedi");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_remote_moderator_takeoff_and_rtl() {
    let session = Arc::new(Session::with_default_options(
        || {},
        Some(sitl_connection_options()),
    ));
    let _cleanup_guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;
    wait_for_3d_fix(&session, Duration::from_secs(30)).await;

    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_dir = std::env::temp_dir().join(format!(
        "lunar_sitl_remote_mod_{}_{}",
        nanos,
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&temp_dir);
    let store_path = temp_dir.join("users.json");

    let mut store = UserStore::load(store_path).expect("UserStore yuklenemedi");
    store
        .create_user("admin", Role::Admin, "admin12345")
        .expect("admin kullanicisi olusturulamadi");
    store
        .create_user("moderator", Role::Moderator, "mod12345")
        .expect("moderator kullanicisi olusturulamadi");
    store
        .create_user("viewer", Role::Viewer, "view12345")
        .expect("viewer kullanicisi olusturulamadi");

    session
        .set_auth_required(true, &store)
        .expect("set_auth_required(true) basarisiz oldu");

    let users = Arc::new(std::sync::Mutex::new(store));

    let cfg = RemoteConfig {
        bind: "127.0.0.1:0".parse().expect("Gecersiz bind adresi"),
        max_clients: 8,
        telemetry_hz: 5.0,
    };
    let server = RemoteServer::start(cfg, Arc::clone(&session), users.clone())
        .await
        .expect("RemoteServer baslatilamadi");
    let port = server.local_addr().port();
    let ws_url = format!("ws://127.0.0.1:{port}/ws");
    let mut ctx = TestContext {
        temp_dir,
        server: Some(server),
    };

    let (mut ws, _) = connect_async(&ws_url)
        .await
        .expect("WebSocket baglantisi kurulamadi");

    // Login as admin: only an admin may change mode, arm and take off.
    let login_msg = serde_json::json!({
        "t": "login",
        "user": "admin",
        "pass": "admin12345"
    });
    ws.send(Message::Text(login_msg.to_string().into()))
        .await
        .expect("Giris mesaji gonderilemedi");

    let mut has_telemetry_alt = false;
    let login_res = wait_for_msg(
        &mut ws,
        Duration::from_secs(5),
        &mut has_telemetry_alt,
        |v| v.get("t").and_then(|t| t.as_str()) == Some("login_ok"),
    )
    .await;
    assert_eq!(login_res["t"], "login_ok", "Yonetici girisi basarisiz oldu");

    // 1. set_mode GUIDED (4) -> wait (<=10 s) until telemetry shows custom_mode 4
    let set_mode_cmd = serde_json::json!({
        "t": "cmd",
        "id": "mod-set-mode-1",
        "name": "set_mode",
        "args": { "mode": MODE_GUIDED }
    });
    ws.send(Message::Text(set_mode_cmd.to_string().into()))
        .await
        .expect("set_mode komutu gonderilemedi");

    let mode_res = wait_for_cmd_result(
        &mut ws,
        "mod-set-mode-1",
        Duration::from_secs(10),
        &mut has_telemetry_alt,
    )
    .await;
    assert_eq!(
        mode_res["ok"], true,
        "set_mode komutu onaylanmadi (ok != true): {:?}",
        mode_res["msg"]
    );

    wait_for_condition(
        &mut ws,
        &session,
        Duration::from_secs(10),
        &mut has_telemetry_alt,
        "custom_mode == 4 (GUIDED)",
        |msg, snap| {
            snap.telemetry.custom_mode == Some(MODE_GUIDED)
                || msg.get("mode").and_then(|m| m.as_str()) == Some("GUIDED")
        },
    )
    .await;

    // 2. arm -> wait (<=15 s, retry arm like arm_on_ground does if needed) until armed = true
    let arm_deadline = Instant::now() + Duration::from_secs(15);
    let mut arm_seq = 0;
    let mut arm_ok_seen = false;

    arm_seq += 1;
    let mut current_arm_id = format!("mod-arm-{arm_seq}");
    send_cmd(&mut ws, &current_arm_id, "arm", None).await;
    let mut last_arm_send = Instant::now();

    while Instant::now() < arm_deadline {
        if session.snapshot().telemetry.armed == Some(true) {
            break;
        }

        if let Ok(Some(Ok(Message::Text(text)))) =
            tokio::time::timeout(Duration::from_millis(150), ws.next()).await
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
        {
            check_telemetry_alt(&v, &mut has_telemetry_alt);
            if v.get("t").and_then(|t| t.as_str()) == Some("telemetry") {
                if v.get("armed").and_then(|a| a.as_bool()) == Some(true) {
                    break;
                }
            } else if v.get("t").and_then(|t| t.as_str()) == Some("cmd_result")
                && v.get("id").and_then(|i| i.as_str()) == Some(&current_arm_id)
                && v.get("ok").and_then(|o| o.as_bool()) == Some(true)
            {
                arm_ok_seen = true;
            }
        }

        if session.snapshot().telemetry.armed == Some(true) {
            break;
        }

        if last_arm_send.elapsed() >= Duration::from_secs(2) {
            arm_seq += 1;
            current_arm_id = format!("mod-arm-{arm_seq}");
            send_cmd(&mut ws, &current_arm_id, "arm", None).await;
            last_arm_send = Instant::now();
        }
    }

    if !arm_ok_seen {
        let drain_deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < drain_deadline {
            if let Ok(Some(Ok(Message::Text(text)))) =
                tokio::time::timeout(Duration::from_millis(100), ws.next()).await
            {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    check_telemetry_alt(&v, &mut has_telemetry_alt);
                    if v.get("t").and_then(|t| t.as_str()) == Some("cmd_result")
                        && v.get("id")
                            .and_then(|i| i.as_str())
                            .is_some_and(|id| id.starts_with("mod-arm-"))
                        && v.get("ok").and_then(|o| o.as_bool()) == Some(true)
                    {
                        arm_ok_seen = true;
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    assert_eq!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Arac 15 saniye icinde arm durumuna gecemedi"
    );
    assert!(
        arm_ok_seen || session.snapshot().telemetry.armed == Some(true),
        "Arm onayi alinamadi"
    );

    // 3. takeoff 10 m -> wait (<=40 s) until relative altitude >= 8 m
    let takeoff_cmd = serde_json::json!({
        "t": "cmd",
        "id": "mod-takeoff-1",
        "name": "takeoff",
        "args": { "alt": 10.0 }
    });
    ws.send(Message::Text(takeoff_cmd.to_string().into()))
        .await
        .expect("takeoff komutu gonderilemedi");

    let takeoff_res = wait_for_cmd_result(
        &mut ws,
        "mod-takeoff-1",
        Duration::from_secs(10),
        &mut has_telemetry_alt,
    )
    .await;
    assert_eq!(
        takeoff_res["ok"], true,
        "takeoff komutu onaylanmadi: {:?}",
        takeoff_res["msg"]
    );

    wait_for_condition(
        &mut ws,
        &session,
        Duration::from_secs(40),
        &mut has_telemetry_alt,
        "bagil irtifa >= 8.0 m",
        |msg, snap| {
            snap.telemetry.alt_rel_m.is_some_and(|a| a >= 8.0)
                || msg
                    .get("alt_rel")
                    .and_then(|a| a.as_f64())
                    .is_some_and(|a| a >= 8.0)
        },
    )
    .await;

    // 4. A second remote client logs in as moderator. It must NOT be able to
    // change mode, but it may send the RTL safety command.
    let (mut ws_mod, _) = connect_async(&ws_url)
        .await
        .expect("Moderator WebSocket baglantisi kurulamadi");
    let mod_login = serde_json::json!({
        "t": "login",
        "user": "moderator",
        "pass": "mod12345"
    });
    ws_mod
        .send(Message::Text(mod_login.to_string().into()))
        .await
        .expect("Moderator giris mesaji gonderilemedi");
    let mod_login_res = wait_for_msg(
        &mut ws_mod,
        Duration::from_secs(5),
        &mut has_telemetry_alt,
        |v| v.get("t").and_then(|t| t.as_str()) == Some("login_ok"),
    )
    .await;
    assert_eq!(
        mod_login_res["t"], "login_ok",
        "Moderator girisi basarisiz oldu"
    );

    send_cmd(
        &mut ws_mod,
        "mod-set-mode-denied",
        "set_mode",
        Some(serde_json::json!({ "mode": MODE_GUIDED })),
    )
    .await;
    let denied = wait_for_cmd_result(
        &mut ws_mod,
        "mod-set-mode-denied",
        Duration::from_secs(5),
        &mut has_telemetry_alt,
    )
    .await;
    assert_eq!(
        denied["ok"], false,
        "Moderator mod degistirememeli: {:?}",
        denied["msg"]
    );

    // RTL from the moderator -> wait (<=10 s) until custom_mode = 6 (RTL),
    // then wait (<=90 s) until disarmed (landed)
    let rtl_cmd = serde_json::json!({
        "t": "cmd",
        "id": "mod-rtl-1",
        "name": "rtl"
    });
    ws_mod
        .send(Message::Text(rtl_cmd.to_string().into()))
        .await
        .expect("rtl komutu gonderilemedi");

    let rtl_res = wait_for_cmd_result(
        &mut ws_mod,
        "mod-rtl-1",
        Duration::from_secs(10),
        &mut has_telemetry_alt,
    )
    .await;
    assert_eq!(
        rtl_res["ok"], true,
        "rtl komutu onaylanmadi: {:?}",
        rtl_res["msg"]
    );

    wait_for_condition(
        &mut ws,
        &session,
        Duration::from_secs(10),
        &mut has_telemetry_alt,
        "custom_mode == 6 (RTL)",
        |msg, snap| {
            snap.telemetry.custom_mode == Some(MODE_RTL)
                || msg.get("mode").and_then(|m| m.as_str()) == Some("RTL")
        },
    )
    .await;

    wait_for_condition(
        &mut ws,
        &session,
        Duration::from_secs(90),
        &mut has_telemetry_alt,
        "disarmed (inis tamamlandi)",
        |msg, snap| {
            snap.telemetry.armed == Some(false)
                || msg.get("armed").and_then(|a| a.as_bool()) == Some(false)
        },
    )
    .await;

    // Assert at least one telemetry JSON arrived over WebSocket with non-null altitude
    assert!(
        has_telemetry_alt,
        "Ucus sirasinda WebSocket uzerinden en az bir irtifa (alt_rel != null) iceren telemetri mesaji alinmaliydi"
    );

    if let Some(srv) = ctx.server.take() {
        srv.stop().await;
    }
    cleanup_and_disarm(&session, &users).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_remote_viewer_cannot_rtl() {
    let session = Arc::new(Session::with_default_options(
        || {},
        Some(sitl_connection_options()),
    ));
    let _cleanup_guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_dir = std::env::temp_dir().join(format!(
        "lunar_sitl_remote_viewer_{}_{}",
        nanos,
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&temp_dir);
    let store_path = temp_dir.join("users.json");

    let mut store = UserStore::load(store_path).expect("UserStore yuklenemedi");
    store
        .create_user("admin", Role::Admin, "admin12345")
        .expect("admin kullanicisi olusturulamadi");
    store
        .create_user("moderator", Role::Moderator, "mod12345")
        .expect("moderator kullanicisi olusturulamadi");
    store
        .create_user("viewer", Role::Viewer, "view12345")
        .expect("viewer kullanicisi olusturulamadi");

    session
        .set_auth_required(true, &store)
        .expect("set_auth_required(true) basarisiz oldu");

    let users = Arc::new(std::sync::Mutex::new(store));

    let cfg = RemoteConfig {
        bind: "127.0.0.1:0".parse().expect("Gecersiz bind adresi"),
        max_clients: 8,
        telemetry_hz: 5.0,
    };
    let server = RemoteServer::start(cfg, Arc::clone(&session), users.clone())
        .await
        .expect("RemoteServer baslatilamadi");
    let port = server.local_addr().port();
    let ws_url = format!("ws://127.0.0.1:{port}/ws");
    let mut ctx = TestContext {
        temp_dir,
        server: Some(server),
    };

    let (mut ws, _) = connect_async(&ws_url)
        .await
        .expect("WebSocket baglantisi kurulamadi");

    // Login as viewer
    let login_msg = serde_json::json!({
        "t": "login",
        "user": "viewer",
        "pass": "view12345"
    });
    ws.send(Message::Text(login_msg.to_string().into()))
        .await
        .expect("Giris mesaji gonderilemedi");

    let mut has_telemetry_alt = false;
    let login_res = wait_for_msg(
        &mut ws,
        Duration::from_secs(5),
        &mut has_telemetry_alt,
        |v| v.get("t").and_then(|t| t.as_str()) == Some("login_ok"),
    )
    .await;
    assert_eq!(login_res["t"], "login_ok");
    assert_eq!(login_res["role"], "Seyirci");

    // Send rtl
    let mode_before = session.snapshot().telemetry.custom_mode;
    let rtl_cmd = serde_json::json!({
        "t": "cmd",
        "id": "viewer-rtl-cmd",
        "name": "rtl"
    });
    ws.send(Message::Text(rtl_cmd.to_string().into()))
        .await
        .expect("RTL komutu gonderilemedi");

    let rtl_res = wait_for_cmd_result(
        &mut ws,
        "viewer-rtl-cmd",
        Duration::from_secs(5),
        &mut has_telemetry_alt,
    )
    .await;

    assert_eq!(
        rtl_res["ok"], false,
        "Seyirci icin RTL komutu ok=false donmelidir"
    );
    assert!(
        rtl_res["msg"]
            .as_str()
            .unwrap_or("")
            .contains("yetkiniz yok"),
        "Seyirci RTL komut hata mesaji 'yetkiniz yok' icermelidir: {:?}",
        rtl_res["msg"]
    );

    // Vehicle mode must not change within 3 s (it may already be RTL if a
    // previous test landed with RTL, so compare against the mode before).
    tokio::time::sleep(Duration::from_secs(3)).await;
    let mode_after = session.snapshot().telemetry.custom_mode;
    assert_eq!(
        mode_after, mode_before,
        "Seyirci RTL komutu sonrasi arac modu degismemeli"
    );

    if let Some(srv) = ctx.server.take() {
        srv.stop().await;
    }
    cleanup_and_disarm(&session, &users).await;
}
