//! SITL integration smoke tests for LunarUAV GCS native app vehicle actions.
//!
//! Run with:
//! cargo test -p lunar-app --test sitl_smoke -- --ignored --test-threads=1 --nocapture

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use lunar_app::health::gps_fix_3d;
use lunar_app::mission::{MissionDraft, download_vehicle_mission, missions_equal};
use lunar_app::session::{Session, SessionStatus};
use lunar_app::setup::{MotorTestUiStatus, run_motor_test};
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
    session.send_arm(false);
    let arm_deadline = Instant::now() + Duration::from_secs(15);
    let mut arm_acked = false;
    while Instant::now() < arm_deadline {
        for outcome in session.poll_outcomes() {
            if outcome.name == "Arm" {
                outcome.result.expect("Arac Arm komutunu reddetti");
                arm_acked = true;
            }
        }
        if arm_acked && session.snapshot().telemetry.armed == Some(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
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
    session.send_arm(false);
    let arm_deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < arm_deadline {
        if session.snapshot().telemetry.armed == Some(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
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
    session.send_arm(false);
    let arm_deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < arm_deadline {
        if session.snapshot().telemetry.armed == Some(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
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
