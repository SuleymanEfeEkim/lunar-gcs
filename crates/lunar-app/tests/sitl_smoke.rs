//! SITL integration smoke tests for LunarUAV GCS native app vehicle actions.
//!
//! Run with:
//! cargo test -p lunar-app --test sitl_smoke -- --ignored --test-threads=1 --nocapture

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::collapsible_if)]

use std::time::{Duration, Instant};

use lunar_app::health::gps_fix_3d;
use lunar_app::mission::{MissionDraft, download_vehicle_mission, missions_equal};
use lunar_app::session::{EventSource, Session, SessionStatus};
use lunar_app::setup::{
    CalibStatus, CompassCalUiStatus, MotorTestUiStatus, SetupStep, run_motor_test,
    write_esc_calibration,
};
use lunar_core::calibration::CalibrationEvent;
use lunar_core::connection::ConnectionOptions;
use lunar_core::vehicle::{MODE_BRAKE, MODE_GUIDED};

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

fn create_sitl_session() -> Session {
    Session::with_default_options(|| {}, Some(sitl_connection_options()))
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

async fn cleanup_and_disarm(session: &Session) {
    let snap = session.snapshot();
    if snap.telemetry.armed == Some(true) {
        if snap.telemetry.alt_rel_m.unwrap_or(0.0) > 1.0 {
            session.send_land();
            let land_deadline = Instant::now() + Duration::from_secs(30);
            while Instant::now() < land_deadline {
                if session.snapshot().telemetry.armed == Some(false) {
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
    session.disconnect();
}

async fn arm_on_ground(session: &Session) -> bool {
    let deadline = Instant::now() + Duration::from_secs(45);
    session.send_arm(false);
    let mut last_send = Instant::now();
    let mut last_refusal: Option<String> = None;

    while Instant::now() < deadline {
        let snap = session.snapshot();
        if snap.telemetry.armed == Some(true) {
            let _ = session.poll_outcomes();
            return true;
        }

        let newest_vehicle_event = snap
            .events
            .iter()
            .rev()
            .find(|ev| ev.source == EventSource::Vehicle)
            .map(|ev| ev.text.clone());

        if let Some(ref text) = newest_vehicle_event {
            if text.starts_with("PreArm") || text.starts_with("Arm:") {
                last_refusal = Some(text.clone());
            }
        }

        if last_send.elapsed() >= Duration::from_secs(2) {
            let _ = session.poll_outcomes();
            session.send_arm(false);
            last_send = Instant::now();
        }

        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let snap = session.snapshot();
    if snap.telemetry.armed == Some(true) {
        let _ = session.poll_outcomes();
        return true;
    }

    if let Some(ref text) = last_refusal {
        eprintln!("{text}");
    }
    false
}

async fn reboot_and_wait(session: &Session) {
    session.setup_reboot_autopilot();
    let reboot_deadline = Instant::now() + Duration::from_secs(10);
    let mut reboot_acked = false;
    while Instant::now() < reboot_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Otopilot Yeniden Başlat" {
                assert!(
                    outcome.result.is_ok(),
                    "Otopilot yeniden baslatma reddedildi"
                );
                reboot_acked = true;
                break;
            }
        }
        if reboot_acked {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(reboot_acked, "Otopilot yeniden baslat komutu onaylanamadi");

    tokio::time::sleep(Duration::from_secs(5)).await;

    let reconnect_deadline = Instant::now() + Duration::from_secs(60);
    let mut reconnected = false;
    while Instant::now() < reconnect_deadline {
        let snap = session.snapshot();
        if snap.status == SessionStatus::Connected
            && gps_fix_3d(snap.telemetry.gps_fix.as_deref()) == Some(true)
        {
            break;
        }
        if !reconnected && matches!(snap.status, SessionStatus::Idle | SessionStatus::Lost) {
            session.connect_with_options(&sitl_link(), sitl_connection_options(), None);
            reconnected = true;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let snap = session.snapshot();
    assert!(
        snap.status == SessionStatus::Connected
            && gps_fix_3d(snap.telemetry.gps_fix.as_deref()) == Some(true),
        "Yeniden baslatma sonrasi baglanti/GPS gelmedi"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_connect_and_telemetry() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut got_connected = false;
    let mut got_heartbeat = false;
    let mut got_gps_fix_3d = false;
    let mut got_battery_voltage = false;

    while Instant::now() < deadline {
        let snap = session.snapshot();
        if snap.status == SessionStatus::Connected {
            got_connected = true;
        }
        if snap.telemetry.system_id.is_some() {
            got_heartbeat = true;
        }
        if gps_fix_3d(snap.telemetry.gps_fix.as_deref()) == Some(true) {
            got_gps_fix_3d = true;
        }
        if snap.telemetry.battery_voltage_v.is_some_and(|v| v > 0.0) {
            got_battery_voltage = true;
        }

        if got_connected && got_heartbeat && got_gps_fix_3d && got_battery_voltage {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    assert!(
        got_connected,
        "Arac baglantisi 15 s icinde kurulamadi (status != Connected)"
    );
    assert!(got_heartbeat, "Aractan HEARTBEAT telemetrisi alinamadi");
    assert!(
        got_gps_fix_3d,
        "GPS fix >= 3D verisi alinamadi (telemetri: {:?})",
        session.snapshot().telemetry.gps_fix
    );
    assert!(
        got_battery_voltage,
        "Batarya voltaj verisi mevcut degil (telemetri: {:?})",
        session.snapshot().telemetry.battery_voltage_v
    );

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_param_write_readback() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    let pc = session
        .param_client()
        .expect("ParamClient bagli oturumda mevcut olmalidir");

    let pull_deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < pull_deadline {
        let snap = session.snapshot();
        if matches!(
            snap.param_pull_status,
            lunar_core::params::ParamPullStatus::Complete { .. }
        ) {
            break;
        }
        if snap.param_pull_status == lunar_core::params::ParamPullStatus::Idle {
            session.pull_params();
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(
        matches!(
            session.snapshot().param_pull_status,
            lunar_core::params::ParamPullStatus::Complete { .. }
        ),
        "Parametre cekme islemi 90 saniye icinde tamamlanamadi (mevcut durum: {:?})",
        session.snapshot().param_pull_status
    );

    // ArduCopter 4.7+ renamed RTL_ALT (cm) to RTL_ALT_M (m); accept either.
    let mut found = None;
    for name in ["RTL_ALT_M", "RTL_ALT"] {
        if let Some(pv) = pc.get(name).await {
            found = Some((name, pv.value));
            break;
        }
    }
    let (param_name, orig) = found.expect("RTL_ALT_M / RTL_ALT parametresi SITL'den okunamadi");
    let (a, b) = if param_name == "RTL_ALT_M" {
        (15.0, 20.0)
    } else {
        (1500.0, 2000.0)
    };

    // Write the RTL altitude to a new value (same function Parameters page uses: pc.set)
    let new_val = if (orig - a).abs() < 0.01 { b } else { a };
    let echo = pc
        .set(param_name, new_val, false)
        .await
        .expect("RTL_ALT yazma islemi ve PARAM_VALUE yankisi basarisiz oldu");

    assert_eq!(
        echo.name, param_name,
        "PARAM_VALUE yanki parametre adi eslesmiyor"
    );
    assert!(
        (echo.value - new_val).abs() < 0.01,
        "PARAM_VALUE yanki degeri eslesmiyor: beklenen {}, okunan {}",
        new_val,
        echo.value
    );

    // Read back through cache get() and snapshot
    let readback = pc
        .get(param_name)
        .await
        .expect("RTL_ALT readback parametresi bulunamadi");
    assert!(
        (readback.value - new_val).abs() < 0.01,
        "Readback degeri beklenen deger ile uyusmuyor: beklenen {}, okunan {}",
        new_val,
        readback.value
    );

    let snap_deadline = Instant::now() + Duration::from_secs(5);
    let mut snap_matched = false;
    while Instant::now() < snap_deadline {
        let snap = session.snapshot();
        if let Some(p) = snap.params.iter().find(|p| p.name == param_name)
            && (p.value - new_val).abs() < 0.01
        {
            snap_matched = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        snap_matched,
        "SessionSnapshot params listesinde RTL_ALT yeni degeriyle guncellenmedi"
    );

    // Restore original value
    let restore_echo = pc
        .set(param_name, orig, false)
        .await
        .expect("RTL_ALT orijinal degerine geri yuklenemedi");
    assert!(
        (restore_echo.value - orig).abs() < 0.01,
        "Geri yukleme yanki degeri orijinal degerle uyusmuyor"
    );

    let restored_readback = pc
        .get(param_name)
        .await
        .expect("Geri yuklenen parametre bulunamadi");
    assert!(
        (restored_readback.value - orig).abs() < 0.01,
        "Geri yuklenen readback degeri orijinal degerle uyusmuyor"
    );

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_mission_upload_readback() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    // Get home or current position for reference
    let snap = session.snapshot();
    let (h_lat, h_lon, h_alt) =
        if let (Some(lat), Some(lon)) = (snap.telemetry.home_lat, snap.telemetry.home_lon) {
            (lat, lon, snap.telemetry.home_alt_m.unwrap_or(584.0))
        } else if let (Some(lat), Some(lon)) = (snap.telemetry.lat, snap.telemetry.lon) {
            (lat, lon, snap.telemetry.alt_rel_m.unwrap_or(0.0) + 584.0)
        } else {
            (-35.363_262, 149.165_237, 584.0)
        };

    // 50 m square offsets
    let lat_50m = 50.0 / 111_139.0;
    let cos_lat = h_lat.to_radians().cos().abs().max(0.1);
    let lon_50m = 50.0 / (111_139.0 * cos_lat);

    // Build 3-waypoint draft around home (50 m square, 20 m alt)
    let mut draft = MissionDraft::new();
    draft.default_altitude = 20.0;
    draft.home_position = Some([h_lat, h_lon, h_alt as f64]);
    // 1: Takeoff 20 m (draft.add_item assigns command 22 TAKEOFF to the first item)
    draft.add_item(h_lat, h_lon, Some(20.0));
    // 2: Waypoint 20 m (50 m north)
    draft.add_item(h_lat + lat_50m, h_lon, Some(20.0));
    // 3: Waypoint 20 m (50 m north, 50 m east)
    draft.add_item(h_lat + lat_50m, h_lon + lon_50m, Some(20.0));

    assert_eq!(draft.items.len(), 3, "3-noktali taslak olusturulmali");

    // Upload with the same function the Plan page uses
    session.set_mission_draft(draft.clone());
    session.upload_mission(false);

    let upload_deadline = Instant::now() + Duration::from_secs(20);
    let mut upload_done = false;
    while Instant::now() < upload_deadline {
        if let Some(outcome) = session.poll_outcome()
            && outcome.name == "Görev Yükle"
        {
            outcome
                .result
                .expect("Plan sayfasi upload_mission basarisiz oldu");
            upload_done = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        upload_done,
        "Gorev yukleme islemi 20 s icinde tamamlanamadi"
    );

    // Download again directly and verify against draft with missions_equal
    let mc = session
        .mission_client()
        .expect("MissionClient bagli oturumda mevcut olmalidir");
    let downloaded = download_vehicle_mission(&mc)
        .await
        .expect("Aractan gorev tekrar indirilemedi");

    assert!(
        missions_equal(Some(&draft.items), Some(&downloaded)),
        "Aractan indirilen gorev taslak ile uyusmuyor (missions_equal basarisiz)"
    );

    assert!(
        missions_equal(
            Some(&draft.items),
            session.snapshot().mission_on_vehicle.as_deref()
        ),
        "SessionSnapshot uzerindeki mission_on_vehicle taslak ile uyusmuyor"
    );

    // Clear the mission
    session.clear_mission();
    let clear_deadline = Instant::now() + Duration::from_secs(15);
    let mut clear_done = false;
    while Instant::now() < clear_deadline {
        if let Some(outcome) = session.poll_outcome()
            && outcome.name == "Görev Temizle"
        {
            outcome
                .result
                .expect("Gorev temizleme islemi basarisiz oldu");
            clear_done = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(clear_done, "Gorev temizleme islemi zaman asimina ugradi");

    let downloaded_after_clear = download_vehicle_mission(&mc)
        .await
        .expect("Temizleme sonrasi gorev indirilemedi");
    let user_items_count = downloaded_after_clear
        .iter()
        .filter(|it| it.seq != 0)
        .count();
    assert_eq!(
        user_items_count, 0,
        "Temizleme sonrasi aracta gorev noktasi kalmamali"
    );

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_arm_takeoff_land() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    // 1. GUIDED mode
    session.send_set_mode(MODE_GUIDED);
    let mode_deadline = Instant::now() + Duration::from_secs(10);
    let mut is_guided = false;
    while Instant::now() < mode_deadline {
        if session.snapshot().telemetry.custom_mode == Some(MODE_GUIDED) {
            is_guided = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(is_guided, "GUIDED moda gecilemedi");

    // 2. Arm (the ACK must come from the vehicle)
    let arm_acked = arm_on_ground(&session).await;
    assert!(arm_acked, "Aractan Arm onay yaniti (ACK) alinamadi");
    assert_eq!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Arac telemetrisi armed=true gostermiyor"
    );

    // 3. Takeoff 10 m
    session.send_takeoff(10.0);
    let takeoff_deadline = Instant::now() + Duration::from_secs(10);
    let mut takeoff_acked = false;
    while Instant::now() < takeoff_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Kalkış" {
                outcome.result.expect("Kalkis komutu reddedildi");
                takeoff_acked = true;
                break;
            }
        }
        if takeoff_acked {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(takeoff_acked, "Kalkis komut onayi alinamadi");

    // 4. Wait relative altitude >= 8 m (timeout 40 s)
    let alt_deadline = Instant::now() + Duration::from_secs(40);
    let mut reached_alt = false;
    while Instant::now() < alt_deadline {
        let alt = session.snapshot().telemetry.alt_rel_m.unwrap_or(0.0);
        if alt >= 8.0 {
            reached_alt = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(reached_alt, "Arac 40 s icinde 8 m irtifaya ulasamadi");

    // 5. Land
    session.send_land();
    let land_ack_deadline = Instant::now() + Duration::from_secs(10);
    let mut land_acked = false;
    while Instant::now() < land_ack_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "İniş" {
                outcome.result.expect("Inis komutu reddedildi");
                land_acked = true;
                break;
            }
        }
        if land_acked {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(land_acked, "Inis komutu onaylanamadi");

    // 6. Wait disarmed (timeout 60 s)
    let disarm_deadline = Instant::now() + Duration::from_secs(60);
    let mut is_disarmed = false;
    while Instant::now() < disarm_deadline {
        if session.snapshot().telemetry.armed == Some(false) {
            is_disarmed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(is_disarmed, "Arac inis sonrasi 60 s icinde disarm olmadi");

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_pause_and_rtl() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    // GUIDED mode
    session.send_set_mode(MODE_GUIDED);
    let mode_deadline = Instant::now() + Duration::from_secs(10);
    let mut is_guided = false;
    while Instant::now() < mode_deadline {
        if session.snapshot().telemetry.custom_mode == Some(MODE_GUIDED) {
            is_guided = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(is_guided, "GUIDED moda gecilemedi");

    // Arm
    let arm_ok = arm_on_ground(&session).await;
    assert!(arm_ok, "Arac arm durumuna gecmedi");
    assert_eq!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Arac arm durumuna gecmedi"
    );

    // Takeoff 10 m
    session.send_takeoff(10.0);
    let alt_deadline = Instant::now() + Duration::from_secs(40);
    let mut reached_alt = false;
    while Instant::now() < alt_deadline {
        let alt = session.snapshot().telemetry.alt_rel_m.unwrap_or(0.0);
        if alt >= 8.0 {
            reached_alt = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(reached_alt, "Arac kalkista 8 m irtifaya ulasamadi");

    // Goto a point 30 m north
    let snap = session.snapshot();
    let cur_lat = snap
        .telemetry
        .lat
        .expect("Mevcut enlem bilgisi goto icin gerekli");
    let cur_lon = snap
        .telemetry
        .lon
        .expect("Mevcut boylam bilgisi goto icin gerekli");
    let target_lat = cur_lat + (30.0 / 111_139.0);
    session.send_goto(target_lat, cur_lon, 10.0);

    // After 3 s Duraklat (BRAKE)
    tokio::time::sleep(Duration::from_secs(3)).await;
    session.send_pause();

    // Mode must become BRAKE (mode 17) and ground speed < 1 m/s within 8 s
    let brake_deadline = Instant::now() + Duration::from_secs(8);
    let mut brake_ok = false;
    while Instant::now() < brake_deadline {
        let s = session.snapshot();
        let is_brake =
            s.telemetry.custom_mode == Some(MODE_BRAKE) || s.telemetry.mode_name == Some("BRAKE");
        let speed_low = s.telemetry.groundspeed_ms.is_some_and(|spd| spd < 1.0);
        if is_brake && speed_low {
            brake_ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        brake_ok,
        "Arac 8 s icinde BRAKE moduna gecip hizi 1 m/s altina dusuremedi (mod: {:?}, hiz: {:?})",
        session.snapshot().telemetry.mode_name,
        session.snapshot().telemetry.groundspeed_ms
    );

    // RTL
    session.send_rtl();

    // Wait disarmed at home (timeout 90 s)
    let rtl_deadline = Instant::now() + Duration::from_secs(90);
    let mut rtl_disarmed = false;
    while Instant::now() < rtl_deadline {
        if session.snapshot().telemetry.armed == Some(false) {
            rtl_disarmed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(
        rtl_disarmed,
        "Arac RTL komutu sonrasi 90 s icinde eve donup inis yapamadi ve disarm olmadi"
    );

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_motor_test_refused_when_armed() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    // GUIDED mode
    session.send_set_mode(MODE_GUIDED);
    let mode_deadline = Instant::now() + Duration::from_secs(10);
    let mut is_guided = false;
    while Instant::now() < mode_deadline {
        if session.snapshot().telemetry.custom_mode == Some(MODE_GUIDED) {
            is_guided = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(is_guided, "GUIDED moda gecilemedi");

    // Arm on the ground
    let arm_ok = arm_on_ground(&session).await;
    assert!(arm_ok, "Arac yerde arm olamadi");
    assert_eq!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Arac yerde arm olamadi"
    );

    // Call the motor-test function: must be refused without sending the command
    let calib = session
        .calibration_client()
        .expect("CalibrationClient mevcut olmali");
    let cmd = session
        .command_client()
        .expect("CommandClient mevcut olmali");

    // Direct public function test
    let res = run_motor_test(&calib, &cmd, 1, 5.0, 2.0).await;
    assert!(
        res.is_err(),
        "run_motor_test arm durumundayken hata dondurmeli"
    );
    let err = res.unwrap_err();
    assert!(
        err.message_tr.contains("engellendi") || err.detail.contains("arm"),
        "Beklenmeyen hata: {:?}",
        err
    );

    // UI session motor-test dispatch
    session.setup_motor_test(1, 5.0, 2.0);
    let outcome_deadline = Instant::now() + Duration::from_secs(5);
    let mut ui_refused = false;
    while Instant::now() < outcome_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name.contains("Motor Testi") {
                assert!(
                    outcome.result.is_err(),
                    "Motor testi arm durumundayken basarili olmamali"
                );
                ui_refused = true;
                break;
            }
        }
        if ui_refused {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        ui_refused,
        "setup_motor_test arm durumundayken reddedilmedi"
    );

    assert!(
        matches!(
            session.snapshot().setup.motor_test,
            MotorTestUiStatus::Failed { .. }
        ),
        "Snapshot motor_test durumu Failed olmali"
    );

    // Disarm
    session.send_disarm(false);
    let disarm_deadline = Instant::now() + Duration::from_secs(10);
    let mut is_disarmed = false;
    while Instant::now() < disarm_deadline {
        if session.snapshot().telemetry.armed == Some(false) {
            is_disarmed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(is_disarmed, "Arac disarm olamadi");

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_level_and_gyro_cal() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    assert_ne!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Arac kalibrasyon oncesi disarm durumunda olmali"
    );

    // 1. Level calibration
    session.setup_calibrate_level();
    let level_deadline = Instant::now() + Duration::from_secs(15);
    let mut level_done = false;
    while Instant::now() < level_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Seviye Kalibrasyonu" {
                outcome
                    .result
                    .expect("Seviye kalibrasyon komutu aractan kabul edilmedi");
                level_done = true;
                break;
            }
        }
        if level_done && session.snapshot().setup.level_status == CalibStatus::Success {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        level_done,
        "Seviye kalibrasyonu 15 s icinde onaylanamadi veya tamamlanamadi"
    );
    assert_eq!(
        session.snapshot().setup.level_status,
        CalibStatus::Success,
        "Snapshot level_status Success olmali"
    );
    assert!(
        session.snapshot().setup.is_step_completed(SetupStep::Level),
        "SetupStep::Level tamamlandi olarak isaretlenmeli"
    );

    // 2. Gyro calibration
    session.setup_calibrate_gyro();
    let gyro_deadline = Instant::now() + Duration::from_secs(15);
    let mut gyro_done = false;
    while Instant::now() < gyro_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Jiroskop Kalibrasyonu" {
                outcome
                    .result
                    .expect("Jiroskop kalibrasyon komutu aractan kabul edilmedi");
                gyro_done = true;
                break;
            }
        }
        if gyro_done && session.snapshot().setup.gyro_status == CalibStatus::Success {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        gyro_done,
        "Jiroskop kalibrasyonu 15 s icinde onaylanamadi veya tamamlanamadi"
    );
    assert_eq!(
        session.snapshot().setup.gyro_status,
        CalibStatus::Success,
        "Snapshot gyro_status Success olmali"
    );

    assert_ne!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Arac kalibrasyon sonrasi disarm kalmali"
    );

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_baro_cal() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    assert_ne!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Arac barometre kalibrasyonu oncesi disarm durumunda olmali"
    );

    session.setup_calibrate_baro();
    let baro_deadline = Instant::now() + Duration::from_secs(15);
    let mut baro_done = false;
    while Instant::now() < baro_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Barometre Kalibrasyonu" {
                outcome
                    .result
                    .expect("Barometre kalibrasyon komutu aractan kabul edilmedi");
                baro_done = true;
                break;
            }
        }
        if baro_done && session.snapshot().setup.baro_status == CalibStatus::Success {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        baro_done,
        "Barometre kalibrasyonu 15 s icinde onaylanamadi veya tamamlanamadi"
    );
    assert_eq!(
        session.snapshot().setup.baro_status,
        CalibStatus::Success,
        "Snapshot baro_status Success olmali"
    );

    assert_ne!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Arac kalibrasyon sonrasi disarm kalmali"
    );

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_compass_cal_start_cancel() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    // Start compass calibration
    session.setup_start_compass();
    let start_deadline = Instant::now() + Duration::from_secs(10);
    let mut start_acked = false;
    while Instant::now() < start_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Pusula Kalibrasyonu Başlat" {
                outcome
                    .result
                    .expect("Pusula kalibrasyonu baslatma komutu aractan reddedildi");
                start_acked = true;
                break;
            }
        }
        if start_acked {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(start_acked, "Pusula baslat komutu onaylanamadi");

    // Wait for at least one progress report (MAG_CAL_PROGRESS) within 20 s
    let progress_deadline = Instant::now() + Duration::from_secs(20);
    let mut got_progress = false;
    while Instant::now() < progress_deadline {
        let snap = session.snapshot();
        if !snap.setup.compass_progress.is_empty()
            || snap.setup.compass_status == CompassCalUiStatus::Running
        {
            got_progress = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        got_progress,
        "20 s icinde pusula ilerleme raporu (MAG_CAL_PROGRESS) gelmedi"
    );

    // Cancel compass calibration
    session.setup_cancel_compass();
    let cancel_deadline = Instant::now() + Duration::from_secs(10);
    let mut cancel_acked = false;
    while Instant::now() < cancel_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Pusula Kalibrasyonunu İptal Et" {
                outcome
                    .result
                    .expect("Pusula kalibrasyonu iptal islemi basarisiz oldu");
                cancel_acked = true;
                break;
            }
        }
        if cancel_acked && session.snapshot().setup.compass_status == CompassCalUiStatus::Idle {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(cancel_acked, "Pusula iptal komutu onaylanamadi");

    // The state must return to idle
    assert_eq!(
        session.snapshot().setup.compass_status,
        CompassCalUiStatus::Idle,
        "Pusula kalibrasyonu iptal sonrasi durum Idle olmali"
    );

    // The calibration may already have been saved; ArduPilot then needs a
    // reboot before it will arm again. Always reboot so later tests can arm.
    reboot_and_wait(&session).await;

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_flight_modes_write() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    let pc = session
        .param_client()
        .expect("ParamClient bagli oturumda mevcut olmalidir");

    // Ensure parameters are loaded
    let pull_deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < pull_deadline {
        let snap = session.snapshot();
        if matches!(
            snap.param_pull_status,
            lunar_core::params::ParamPullStatus::Complete { .. }
        ) {
            break;
        }
        if snap.param_pull_status == lunar_core::params::ParamPullStatus::Idle {
            session.pull_params();
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // Read FLTMODE1..6 and FLTMODE_CH
    let mut orig_modes = [0i32; 6];
    for i in 1..=6 {
        let name = format!("FLTMODE{i}");
        let p = pc
            .get(&name)
            .await
            .unwrap_or_else(|| panic!("{name} missing"));
        orig_modes[i - 1] = p.value.round() as i32;
    }
    let fltmode_ch = pc
        .get("FLTMODE_CH")
        .await
        .map(|p| p.value.round() as i32)
        .unwrap_or(5);

    // Change FLTMODE2 (Copter mode: 0=Stabilize, 2=AltHold)
    let original_mode2 = orig_modes[1];
    let test_mode2 = if original_mode2 == 2 { 0 } else { 2 };
    let mut changed_modes = orig_modes;
    changed_modes[1] = test_mode2;

    // Write through the Setup function
    session.setup_write_flight_modes(fltmode_ch, changed_modes);
    let write_deadline = Instant::now() + Duration::from_secs(15);
    let mut write_done = false;
    while Instant::now() < write_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Uçuş Modları Kaydet" {
                outcome
                    .result
                    .expect("Ucus modlari kaydetme islemi basarisiz oldu");
                write_done = true;
                break;
            }
        }
        if write_done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(write_done, "Ucus modlari 15 s icinde kaydedilemedi");

    // Read back the echo via ParamClient get() and SessionSnapshot
    let readback = pc
        .get("FLTMODE2")
        .await
        .expect("FLTMODE2 parametresi okunamadi");
    assert_eq!(
        readback.value.round() as i32,
        test_mode2,
        "FLTMODE2 yanki degeri degistirilen degerle eslesmiyor"
    );

    let snap_deadline = Instant::now() + Duration::from_secs(5);
    let mut snap_matched = false;
    while Instant::now() < snap_deadline {
        let snap = session.snapshot();
        if let Some(p) = snap.params.iter().find(|p| p.name == "FLTMODE2")
            && p.value.round() as i32 == test_mode2
        {
            snap_matched = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        snap_matched,
        "SessionSnapshot params listesinde FLTMODE2 guncellenmedi"
    );

    // Restore original modes
    session.setup_write_flight_modes(fltmode_ch, orig_modes);
    let restore_deadline = Instant::now() + Duration::from_secs(15);
    let mut restore_done = false;
    while Instant::now() < restore_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Uçuş Modları Kaydet" {
                outcome
                    .result
                    .expect("Orijinal ucus modlari geri yuklenemedi");
                restore_done = true;
                break;
            }
        }
        if restore_done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        restore_done,
        "Ucus modlari geri yukleme islemi zaman asimina ugradi"
    );

    let restored_readback = pc
        .get("FLTMODE2")
        .await
        .expect("FLTMODE2 geri yukleme sonrasi okunamadi");
    assert_eq!(
        restored_readback.value.round() as i32,
        original_mode2,
        "Geri yuklenen FLTMODE2 orijinal degerle eslesmiyor"
    );

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_failsafe_and_battery_params() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    let pc = session
        .param_client()
        .expect("ParamClient bagli oturumda mevcut olmalidir");

    // Pull params if not pulled yet
    let pull_deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < pull_deadline {
        let snap = session.snapshot();
        if matches!(
            snap.param_pull_status,
            lunar_core::params::ParamPullStatus::Complete { .. }
        ) {
            break;
        }
        if snap.param_pull_status == lunar_core::params::ParamPullStatus::Idle {
            session.pull_params();
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let orig_fs_thr_enable = pc
        .get("FS_THR_ENABLE")
        .await
        .map(|p| p.value.round() as i32)
        .unwrap_or(1);
    let orig_fs_thr_value = pc
        .get("FS_THR_VALUE")
        .await
        .map(|p| p.value.round() as i32)
        .unwrap_or(975);
    let orig_fs_gcs_enable = pc
        .get("FS_GCS_ENABLE")
        .await
        .expect("FS_GCS_ENABLE missing")
        .value
        .round() as i32;
    let orig_batt_low_act = pc
        .get("BATT_FS_LOW_ACT")
        .await
        .map(|p| p.value.round() as i32)
        .unwrap_or(1);
    let orig_batt_low_volt = pc
        .get("BATT_LOW_VOLT")
        .await
        .expect("BATT_LOW_VOLT missing")
        .value as f32;
    let orig_batt_crt_act = pc
        .get("BATT_FS_CRT_ACT")
        .await
        .map(|p| p.value.round() as i32)
        .unwrap_or(2);
    let orig_batt_crt_volt = pc
        .get("BATT_CRT_VOLT")
        .await
        .map(|p| p.value as f32)
        .unwrap_or(13.2);
    let orig_fence_enable = pc
        .get("FENCE_ENABLE")
        .await
        .map(|p| p.value.round() as i32)
        .unwrap_or(0);
    let orig_fence_action = pc
        .get("FENCE_ACTION")
        .await
        .map(|p| p.value.round() as i32)
        .unwrap_or(1);
    let orig_fence_alt_max = pc
        .get("FENCE_ALT_MAX")
        .await
        .map(|p| p.value.round() as i32)
        .unwrap_or(120);

    // Pick new test values
    let test_fs_gcs = if orig_fs_gcs_enable == 1 { 2 } else { 1 };
    let test_batt_low = if (orig_batt_low_volt - 10.5).abs() < 0.1 {
        11.0
    } else {
        10.5
    };

    // Write new values through Setup function
    session.setup_write_failsafe(
        orig_fs_thr_enable,
        orig_fs_thr_value,
        test_fs_gcs,
        orig_batt_low_act,
        test_batt_low,
        orig_batt_crt_act,
        orig_batt_crt_volt,
        orig_fence_enable,
        orig_fence_action,
        orig_fence_alt_max,
    );

    let write_deadline = Instant::now() + Duration::from_secs(15);
    let mut write_done = false;
    while Instant::now() < write_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Failsafe Parametreleri Kaydet" {
                outcome
                    .result
                    .expect("Failsafe parametreleri kaydetme basarisiz oldu");
                write_done = true;
                break;
            }
        }
        if write_done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(write_done, "Failsafe parametreleri 15 s icinde yazilamadi");

    // Check readback echo
    let readback_gcs = pc
        .get("FS_GCS_ENABLE")
        .await
        .expect("FS_GCS_ENABLE readback");
    assert_eq!(
        readback_gcs.value.round() as i32,
        test_fs_gcs,
        "FS_GCS_ENABLE readback eslesmiyor"
    );

    let readback_batt = pc
        .get("BATT_LOW_VOLT")
        .await
        .expect("BATT_LOW_VOLT readback");
    assert!(
        ((readback_batt.value as f32) - test_batt_low).abs() < 0.05,
        "BATT_LOW_VOLT readback eslesmiyor: beklenen {}, okunan {}",
        test_batt_low,
        readback_batt.value
    );

    // Restore original values
    session.setup_write_failsafe(
        orig_fs_thr_enable,
        orig_fs_thr_value,
        orig_fs_gcs_enable,
        orig_batt_low_act,
        orig_batt_low_volt,
        orig_batt_crt_act,
        orig_batt_crt_volt,
        orig_fence_enable,
        orig_fence_action,
        orig_fence_alt_max,
    );

    let restore_deadline = Instant::now() + Duration::from_secs(15);
    let mut restore_done = false;
    while Instant::now() < restore_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Failsafe Parametreleri Kaydet" {
                outcome
                    .result
                    .expect("Failsafe parametreleri geri yukleme basarisiz oldu");
                restore_done = true;
                break;
            }
        }
        if restore_done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(restore_done, "Failsafe geri yukleme zaman asimina ugradi");

    let restored_gcs = pc
        .get("FS_GCS_ENABLE")
        .await
        .expect("FS_GCS_ENABLE restore");
    assert_eq!(
        restored_gcs.value.round() as i32,
        orig_fs_gcs_enable,
        "FS_GCS_ENABLE geri yuklenemedi"
    );

    let restored_batt = pc
        .get("BATT_LOW_VOLT")
        .await
        .expect("BATT_LOW_VOLT restore");
    assert!(
        ((restored_batt.value as f32) - orig_batt_low_volt).abs() < 0.05,
        "BATT_LOW_VOLT geri yuklenemedi"
    );

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_rc_channels_live() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    // Trigger RC channels stream (same as Setup page RC step does)
    session.setup_set_rc_stream(true);

    let calib = session
        .calibration_client()
        .expect("CalibrationClient bagli oturumda mevcut olmalidir");
    let mut rx = calib.subscribe();

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut valid_channels_arrived = false;
    let mut last_channels: Vec<u16> = Vec::new();

    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let CalibrationEvent::RcChannelsRaw { channels, .. } = ev {
                if channels.len() >= 8 && channels[..8].iter().all(|&v| (800..=2200).contains(&v)) {
                    last_channels = channels;
                    valid_channels_arrived = true;
                    break;
                }
            }
        }
        if valid_channels_arrived {
            break;
        }

        let snap = session.snapshot();
        if snap.setup.rc_stream_active
            && snap.setup.rc_channels.len() >= 8
            && snap.setup.rc_channels[..8]
                .iter()
                .all(|&v| (800..=2200).contains(&v))
        {
            last_channels = snap.setup.rc_channels;
            valid_channels_arrived = true;
            break;
        }

        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    session.setup_set_rc_stream(false);

    assert!(
        valid_channels_arrived,
        "5 s icinde gecerli RC_CHANNELS verisi (>=8 kanal, 800..2200 araligi) alinamadi. Son degerler: {:?}",
        last_channels
    );

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_dataflash_log_list() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    // Request the log list through the Analyze function (session.logs_list) within 10 s
    let list_deadline = Instant::now() + Duration::from_secs(10);
    let mut log_entries = Vec::new();
    while Instant::now() < list_deadline {
        if let Ok(entries) = session.logs_list().await {
            if !entries.is_empty() {
                log_entries = entries;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    assert!(
        !log_entries.is_empty(),
        "10 s icinde aractan log listesi alinamadi (en az 1 log bekleniyordu)"
    );

    let non_empty_logs: Vec<_> = log_entries.iter().filter(|e| e.size > 0).collect();
    assert!(
        !non_empty_logs.is_empty(),
        "Aracta boyutu > 0 olan en az 1 DataFlash logu bulunmalidir"
    );

    // Pick the smallest log with size > 0
    let smallest = non_empty_logs
        .into_iter()
        .min_by_key(|e| e.size)
        .expect("en kucuk log");

    let temp_dir = std::env::temp_dir();
    let temp_file = temp_dir.join(format!("sitl_smoke_log_{}.bin", smallest.id));
    if temp_file.exists() {
        let _ = std::fs::remove_file(&temp_file);
    }

    // Download the smallest log with progress reporting (timeout 120 s)
    let log_id = smallest.id;
    let log_size = smallest.size;
    let dest_path = temp_file.clone();

    let mut download_fut =
        Box::pin(session.logs_start_download(log_id, log_size, dest_path.clone()));

    let dl_deadline = Instant::now() + Duration::from_secs(120);
    let mut saw_progress = false;
    let mut download_done = false;

    while Instant::now() < dl_deadline {
        tokio::select! {
            res = &mut download_fut => {
                res.expect("Log indirme basarisiz oldu");
                download_done = true;
                break;
            }
            _ = tokio::time::sleep(Duration::from_millis(100)) => {
                if let Some(prog) = session.logs_progress() {
                    if prog.id == log_id && (prog.received_bytes > 0 || prog.pct > 0.0) {
                        saw_progress = true;
                    }
                }
            }
        }
    }

    assert!(download_done, "Log indirme 120 s icinde tamamlanamadi");
    assert!(
        saw_progress,
        "Log indirme sirasinda ilerleme bildirimi (progress) gorulmedi"
    );
    assert!(
        temp_file.exists(),
        "Indirilen log dosyasi diskte mevcut degil"
    );
    let downloaded_len = std::fs::metadata(&temp_file)
        .expect("Indirilen log dosya bilgisi alinamadi")
        .len();
    assert_eq!(
        downloaded_len, log_size as u64,
        "Indirilen dosya boyutu bildirilen log boyutu ile eslesmiyor"
    );

    // Delete temp file
    let _ = std::fs::remove_file(&temp_file);

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_esc_calibration_refused_when_armed() {
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    // GUIDED mode
    session.send_set_mode(MODE_GUIDED);
    let mode_deadline = Instant::now() + Duration::from_secs(10);
    let mut is_guided = false;
    while Instant::now() < mode_deadline {
        if session.snapshot().telemetry.custom_mode == Some(MODE_GUIDED) {
            is_guided = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(is_guided, "GUIDED moda gecilemedi");

    // Arm on the ground
    let arm_ok = arm_on_ground(&session).await;
    assert!(arm_ok, "Arac yerde arm olamadi");
    assert_eq!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Arac yerde arm olamadi"
    );

    let cmd = session
        .command_client()
        .expect("CommandClient mevcut olmali");
    let params = session.param_client().expect("ParamClient mevcut olmali");

    // 1. Direct public function test: write_esc_calibration must refuse when armed
    let res = write_esc_calibration(&cmd, &params).await;
    assert!(
        res.is_err(),
        "write_esc_calibration arm durumundayken hata dondurmeli"
    );
    let err = res.unwrap_err();
    assert!(
        err.message_tr.contains("arm") || err.detail.contains("arm"),
        "Beklenmeyen hata: {:?}",
        err
    );

    // 2. UI session dispatch: setup_write_esc_calibration must also be refused
    session.setup_write_esc_calibration();
    let outcome_deadline = Instant::now() + Duration::from_secs(5);
    let mut ui_refused = false;
    while Instant::now() < outcome_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name.contains("ESC Kalibrasyon") {
                assert!(
                    outcome.result.is_err(),
                    "ESC kalibrasyonu arm durumundayken basarili olmamali"
                );
                ui_refused = true;
                break;
            }
        }
        if ui_refused {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        ui_refused,
        "setup_write_esc_calibration arm durumundayken reddedilmedi"
    );

    // Disarm
    session.send_disarm(false);
    let disarm_deadline = Instant::now() + Duration::from_secs(10);
    let mut is_disarmed = false;
    while Instant::now() < disarm_deadline {
        if session.snapshot().telemetry.armed == Some(false) {
            is_disarmed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(is_disarmed, "Arac disarm olamadi");

    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_auth_roles_enforced() {
    use lunar_app::auth::{Role, UserStore};

    // 1. Create a UserStore at a unique temp path, create users yonetici (Admin),
    // moderator (Moderator), seyirci (Viewer), password "sifre12345" each.
    let auth_path = std::env::temp_dir().join(format!("lunar-auth-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&auth_path);
    struct AuthFileGuard(std::path::PathBuf);
    impl Drop for AuthFileGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _auth_guard = AuthFileGuard(auth_path.clone());

    let mut store = UserStore::load(auth_path.clone()).expect("UserStore yuklenemedi");
    store
        .create_user("yonetici", Role::Admin, "sifre12345")
        .expect("yonetici kullanicisi olusturulamadi");
    store
        .create_user("moderator", Role::Moderator, "sifre12345")
        .expect("moderator kullanicisi olusturulamadi");
    store
        .create_user("seyirci", Role::Viewer, "sifre12345")
        .expect("seyirci kullanicisi olusturulamadi");

    // 2. Session as in other tests; connect while auth is OFF (implicit admin),
    // wait for connection and 3D fix like the existing tests.
    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    let fix_deadline = Instant::now() + Duration::from_secs(30);
    let mut got_3d_fix = false;
    while Instant::now() < fix_deadline {
        let snap = session.snapshot();
        if gps_fix_3d(snap.telemetry.gps_fix.as_deref()) == Some(true) {
            got_3d_fix = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(got_3d_fix, "3D GPS fix alinamadi");

    // 3. session.set_auth_required(true, &store) must be Ok.
    session
        .set_auth_required(true, &store)
        .expect("set_auth_required(true) basarisiz");

    // 4. Not logged in: send_arm(false); wait 3 s; vehicle must NOT be armed,
    // and poll_outcomes() contains an "Arm" outcome whose Err text contains "yetkiniz yok".
    let _ = session.poll_outcomes();
    session.send_arm(false);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_ne!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Giris yapilmamisken arac arm olmamali"
    );
    let outcomes = session.poll_outcomes();
    let arm_refused = outcomes.iter().any(|o| {
        o.name.contains("Arm")
            && o.result.as_ref().err().is_some_and(|e| {
                e.message_tr.contains("yetkiniz yok") || e.detail.contains("yetkiniz yok")
            })
    });
    assert!(
        arm_refused,
        "Giris yapilmamisken Arm yetki reddi alinamadi. Outcomes: {:?}",
        outcomes
    );

    // 5. Login seyirci: same arm check (still not armed, refusal outcome).
    // Also session.param_client().is_none().
    session
        .login(&mut store, "seyirci", "sifre12345")
        .expect("seyirci girisi basarisiz");

    let _ = session.poll_outcomes();
    session.send_arm(false);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_ne!(
        session.snapshot().telemetry.armed,
        Some(true),
        "seyirci rolunde arac arm olmamali"
    );
    let outcomes = session.poll_outcomes();
    let arm_refused = outcomes.iter().any(|o| {
        o.name.contains("Arm")
            && o.result.as_ref().err().is_some_and(|e| {
                e.message_tr.contains("yetkiniz yok") || e.detail.contains("yetkiniz yok")
            })
    });
    assert!(
        arm_refused,
        "seyirci rolunde Arm yetki reddi alinamadi. Outcomes: {:?}",
        outcomes
    );
    assert!(
        session.param_client().is_none(),
        "seyirci rolunde param_client None olmali"
    );

    // 6. Login moderator: send_arm(false) -> refused, not armed.
    // send_rtl() -> an outcome named like the RTL action arrives within 10 s
    // and is NOT a permission refusal.
    session
        .login(&mut store, "moderator", "sifre12345")
        .expect("moderator girisi basarisiz");

    let _ = session.poll_outcomes();
    session.send_arm(false);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_ne!(
        session.snapshot().telemetry.armed,
        Some(true),
        "moderator rolunde arac arm olmamali"
    );
    let outcomes = session.poll_outcomes();
    let arm_refused = outcomes.iter().any(|o| {
        o.name.contains("Arm")
            && o.result.as_ref().err().is_some_and(|e| {
                e.message_tr.contains("yetkiniz yok") || e.detail.contains("yetkiniz yok")
            })
    });
    assert!(
        arm_refused,
        "moderator rolunde Arm yetki reddi alinamadi. Outcomes: {:?}",
        outcomes
    );

    let _ = session.poll_outcomes();
    session.send_rtl();
    let rtl_deadline = Instant::now() + Duration::from_secs(10);
    let mut rtl_outcome_seen = false;
    while Instant::now() < rtl_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name.contains("RTL") || outcome.name.contains("Dön") {
                if let Err(ref err) = outcome.result {
                    assert!(
                        !err.message_tr.contains("yetkiniz yok")
                            && !err.detail.contains("yetkiniz yok"),
                        "RTL yetki reddi vermemeliydi, hata: {:?}",
                        err
                    );
                }
                rtl_outcome_seen = true;
                break;
            }
        }
        if rtl_outcome_seen {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(rtl_outcome_seen, "10 s icinde RTL sonucu alinamadi");

    // 7. Login yonetici: arm_on_ground(&session).await must be true;
    // then send_disarm(false) and wait until disarmed.
    session
        .login(&mut store, "yonetici", "sifre12345")
        .expect("yonetici girisi basarisiz");

    // The moderator's RTL may have switched the vehicle to RTL, which is not
    // armable; the admin switches back to GUIDED first.
    session.send_set_mode(MODE_GUIDED);
    let mode_deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < mode_deadline
        && session.snapshot().telemetry.custom_mode != Some(MODE_GUIDED)
    {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        session.snapshot().telemetry.custom_mode,
        Some(MODE_GUIDED),
        "yonetici GUIDED moda gecemedi"
    );

    let armed = arm_on_ground(&session).await;
    assert!(armed, "yonetici rolunde arac yerde arm olamadi");

    session.send_disarm(false);
    let disarm_deadline = Instant::now() + Duration::from_secs(10);
    let mut is_disarmed = false;
    while Instant::now() < disarm_deadline {
        if session.snapshot().telemetry.armed == Some(false) {
            is_disarmed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        is_disarmed,
        "yonetici disarm komutu sonrasi arac disarm olmadi"
    );

    // 8. set_auth_required(false, &store) Ok (admin logged in),
    // delete the temp users file, cleanup_and_disarm.
    session
        .set_auth_required(false, &store)
        .expect("set_auth_required(false) basarisiz");
    let _ = std::fs::remove_file(&auth_path);
    cleanup_and_disarm(&session).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_plugin_commands_limited() {
    use lunar_app::plugins::{HostCall, PluginManager};
    use lunar_plugin_host::rpc;

    let session = create_sitl_session();
    let _guard = CleanupGuard(&session);
    let link = sitl_link();
    session.connect_with_options(&link, sitl_connection_options(), None);
    wait_for_connection(&session, Duration::from_secs(15)).await;

    let fix_deadline = Instant::now() + Duration::from_secs(30);
    let mut got_3d_fix = false;
    while Instant::now() < fix_deadline {
        let snap = session.snapshot();
        if gps_fix_3d(snap.telemetry.gps_fix.as_deref()) == Some(true) {
            got_3d_fix = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(got_3d_fix, "3D GPS fix alinamadi");

    let manager = PluginManager::new();

    async fn call_cmd(
        manager: &PluginManager,
        session: &Session,
        cmd: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i64, String)> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let call = HostCall::VehicleCommand {
            plugin_id: "test.sitl".to_string(),
            cmd: cmd.to_string(),
            params,
            reply: tx,
        };
        manager.handle_host_call(session, call);
        tokio::time::timeout(Duration::from_secs(10), rx)
            .await
            .expect("host call timed out after 10 s")
            .expect("reply channel dropped")
    }

    async fn call_param(
        manager: &PluginManager,
        session: &Session,
        name: &str,
        value: f64,
    ) -> Result<serde_json::Value, (i64, String)> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let call = HostCall::ParamSet {
            plugin_id: "test.sitl".to_string(),
            name: name.to_string(),
            value,
            reply: tx,
        };
        manager.handle_host_call(session, call);
        tokio::time::timeout(Duration::from_secs(10), rx)
            .await
            .expect("host call timed out after 10 s")
            .expect("reply channel dropped")
    }

    // 1. VehicleCommand { cmd: "arm" } -> Err code PERMISSION_DENIED; after 3 s the vehicle is NOT armed.
    let arm_res = call_cmd(&manager, &session, "arm", serde_json::Value::Null).await;
    match arm_res {
        Err((code, _msg)) => {
            assert_eq!(
                code,
                rpc::PERMISSION_DENIED,
                "arm komutu PERMISSION_DENIED dondurmeli"
            );
        }
        Ok(_) => panic!("arm komutuna izin verilmemeli"),
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_ne!(
        session.snapshot().telemetry.armed,
        Some(true),
        "Eklenti arm komutu sonrasi arac arm olmamali"
    );

    // 2. VehicleCommand { cmd: "set_mode", params: {"mode": 1} } (ACRO) -> Err (mode not allowed); mode is not 1 after 2 s.
    let acro_res = call_cmd(
        &manager,
        &session,
        "set_mode",
        serde_json::json!({ "mode": 1 }),
    )
    .await;
    assert!(
        acro_res.is_err(),
        "set_mode(1/ACRO) eklentiler icin reddedilmeli"
    );
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_ne!(
        session.snapshot().telemetry.custom_mode,
        Some(1),
        "Arac ACRO (1) moduna gecmemeli"
    );

    // 3. VehicleCommand { cmd: "set_mode", params: {"mode": 4} } -> Ok; within 10 s telemetry.custom_mode == Some(4).
    let guided_res = call_cmd(
        &manager,
        &session,
        "set_mode",
        serde_json::json!({ "mode": 4 }),
    )
    .await;
    assert!(
        guided_res.is_ok(),
        "set_mode(4) basarili olmali: {:?}",
        guided_res
    );

    let mode_deadline = Instant::now() + Duration::from_secs(10);
    let mut mode_is_4 = false;
    while Instant::now() < mode_deadline {
        let t = &session.snapshot().telemetry;
        if t.custom_mode == Some(4)
            && t.mode_name
                .map(|m| m.eq_ignore_ascii_case("GUIDED"))
                .unwrap_or(false)
        {
            mode_is_4 = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        mode_is_4,
        "10 s icinde telemetry.custom_mode == Some(4) ve GUIDED mod adi olmadi"
    );

    // 4. VehicleCommand { cmd: "goto", params: {lat, lon, alt: 10} } using current position -> Ok or vehicle refusal, but NOT PERMISSION_DENIED.
    let snap = session.snapshot();
    let lat = snap
        .telemetry
        .lat
        .expect("telemetry lat mevcut olmali (3D fix alindi)");
    let lon = snap
        .telemetry
        .lon
        .expect("telemetry lon mevcut olmali (3D fix alindi)");

    let goto_res = call_cmd(
        &manager,
        &session,
        "goto",
        serde_json::json!({
            "lat": lat,
            "lon": lon,
            "alt": 10.0,
        }),
    )
    .await;

    if let Err((code, ref msg)) = goto_res {
        assert_ne!(
            code,
            rpc::PERMISSION_DENIED,
            "goto komutu PERMISSION_DENIED donmemeli, alinan hata: ({code}, {msg})"
        );
    }

    // 5. ParamSet { name: "FS_THR_ENABLE", value: 0.0 } -> Err code PROTECTED_PARAM;
    // read FS_THR_ENABLE back through the session parameter cache and assert it did not change.
    let param_deadline = Instant::now() + Duration::from_secs(15);
    let initial_fs_thr = loop {
        let snap = session.snapshot();
        if let Some(p) = snap
            .params
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case("FS_THR_ENABLE"))
        {
            break p.value;
        }
        assert!(
            Instant::now() < param_deadline,
            "FS_THR_ENABLE parametresi 15 s icinde parametre onbelleginde bulunamadi"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    };

    let fs_res = call_param(&manager, &session, "FS_THR_ENABLE", 0.0).await;
    match fs_res {
        Err((code, _msg)) => {
            assert_eq!(
                code,
                rpc::PROTECTED_PARAM,
                "FS_THR_ENABLE yazma denemesi PROTECTED_PARAM donmeli"
            );
        }
        Ok(_) => panic!("FS_THR_ENABLE parametresinin degistirilmesine izin verilmemeli"),
    }

    let snap_after = session.snapshot();
    let current_fs_thr = snap_after
        .params
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case("FS_THR_ENABLE"))
        .map(|p| p.value);
    assert_eq!(
        current_fs_thr,
        Some(initial_fs_thr),
        "FS_THR_ENABLE parametresi degismemis olmali"
    );

    // 6. ParamSet { name: "RTL_ALT", value: <current value> } -> Ok.
    // Pull the full parameter list first (same pattern as sitl_param_write_readback).
    let pull_deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < pull_deadline
        && !matches!(
            session.snapshot().param_pull_status,
            lunar_core::params::ParamPullStatus::Complete { .. }
        )
    {
        if session.snapshot().param_pull_status == lunar_core::params::ParamPullStatus::Idle {
            session.pull_params();
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // ArduCopter 4.7+ renamed RTL_ALT (cm) to RTL_ALT_M (m); accept either.
    let pc = session.param_client().expect("ParamClient mevcut olmali");
    let mut found = None;
    for name in ["RTL_ALT_M", "RTL_ALT"] {
        if let Some(pv) = pc.get(name).await {
            found = Some((name, f64::from(pv.value)));
            break;
        }
    }
    let (rtl_name, current_rtl_alt) = found.expect("RTL_ALT_M / RTL_ALT bulunamadi");

    let rtl_alt_res = call_param(&manager, &session, rtl_name, current_rtl_alt).await;
    assert!(
        rtl_alt_res.is_ok(),
        "RTL_ALT ayni degerle yazilabilmeli: {:?}",
        rtl_alt_res
    );

    // 7. cleanup_and_disarm
    cleanup_and_disarm(&session).await;
}
