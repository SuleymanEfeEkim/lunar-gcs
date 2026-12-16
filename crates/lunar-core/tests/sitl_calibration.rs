//! SITL integration test for stage 6 calibration and setup flows.
//!
//! Needs a running ArduCopter SITL:
//! ```text
//! LUNAR_SITL_LINK=udp:0.0.0.0:14550 cargo test -p lunar-core --test sitl_calibration -- --ignored --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use lunar_core::calibration::CalibrationEvent;
use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions, VehicleIdentity};
use lunar_core::link::LinkOptions;

fn link() -> String {
    std::env::var("LUNAR_SITL_LINK").unwrap_or_else(|_| "udp:0.0.0.0:14550".into())
}

/// Keep reading connection events in the background: the connection loop applies
/// back-pressure when nobody drains its event channel.
fn spawn_drain(mut conn: Connection) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { while conn.next_event().await.is_some() {} })
}

async fn open_sitl() -> (Connection, VehicleIdentity) {
    let mut conn = Connection::open_with(
        link().parse().unwrap(),
        LinkOptions { signer: None },
        ConnectionOptions {
            request_streams: true,
            allow_blocked_arm: true,
            ..ConnectionOptions::default()
        },
    )
    .await
    .unwrap();

    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    loop {
        match tokio::time::timeout_at(deadline, conn.next_event()).await {
            Ok(Some(ConnectionEvent::VehicleConnected(v))) => return (conn, v),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => panic!("no vehicle heartbeat on {} — is SITL running?", link()),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_level_calibration_ack() {
    let (conn, _v) = open_sitl().await;
    let calib = conn.calibrations();
    let _drain = spawn_drain(conn);

    println!("[SITL] triggering level calibration...");
    calib
        .calibrate_level()
        .await
        .expect("level calibration failed in SITL");
    println!("[SITL] level calibration acknowledged successfully");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_compass_cal_start_and_cancel() {
    let (conn, _v) = open_sitl().await;
    let calib = conn.calibrations();
    let commands = conn.commands();
    let mut events = calib.subscribe();
    let drain = spawn_drain(conn);

    println!("[SITL] starting compass calibration...");
    calib
        .start_compass_cal()
        .await
        .expect("start_compass_cal failed");

    // Wait for at least one progress event or report (timeout 10s)
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while let Ok(Ok(ev)) = tokio::time::timeout_at(deadline, events.recv()).await {
        if let CalibrationEvent::CompassProgress {
            compass_id, pct, ..
        } = ev
        {
            println!("[SITL] compass {compass_id} progress: {pct}%");
            break;
        }
    }

    println!("[SITL] cancelling compass calibration...");
    calib
        .cancel_compass_cal()
        .await
        .expect("cancel_compass_cal failed");
    println!("[SITL] compass calibration cancelled successfully");

    println!("[SITL] rebooting vehicle after compass test...");
    commands
        .reboot_autopilot()
        .await
        .expect("reboot_autopilot failed");
    println!("[SITL] reboot command sent, waiting for heartbeat...");

    // SITL drops the TCP link while rebooting: reconnect and wait for EKF/GPS to settle.
    drain.abort();
    tokio::time::sleep(Duration::from_secs(25)).await;
    let (_conn, _v) = open_sitl().await;
    println!("[SITL] vehicle heartbeat received after reboot");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_flight_mode_params_roundtrip() {
    let (conn, _v) = open_sitl().await;
    let params = conn.params();
    let _drain = spawn_drain(conn);

    println!("[SITL] pulling parameters...");
    params.pull_all().await.expect("pull_all failed");

    // Read FLTMODE1
    let original = params
        .get("FLTMODE1")
        .await
        .expect("FLTMODE1 missing")
        .value;
    let test_val = if original == 0.0 { 2.0 } else { 0.0 };

    println!("[SITL] writing FLTMODE1 = {test_val}...");
    params
        .set("FLTMODE1", test_val, true)
        .await
        .expect("param set FLTMODE1 failed");

    let updated = params
        .get("FLTMODE1")
        .await
        .expect("FLTMODE1 read failed")
        .value;
    assert_eq!(updated, test_val);

    // Restore
    println!("[SITL] restoring FLTMODE1 = {original}...");
    params
        .set("FLTMODE1", original, true)
        .await
        .expect("param restore FLTMODE1 failed");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_motor_test_refused_when_armed() {
    let (conn, _v) = open_sitl().await;
    let commands = conn.commands();
    let calib = conn.calibrations();
    let _drain = spawn_drain(conn);

    // Guided + arm
    commands.set_mode(4).await.expect("set_mode GUIDED failed");
    // Right after a reboot (previous test) GPS/EKF need a while: retry pre-arm failures.
    let arm_deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        match commands.arm(false).await {
            Ok(_) => break,
            Err(e) if tokio::time::Instant::now() < arm_deadline => {
                println!("[SITL] arm not ready yet: {e}");
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
            Err(e) => panic!("arm failed: {e}"),
        }
    }

    // Wait for armed state in live state
    tokio::time::sleep(Duration::from_millis(500)).await;

    println!("[SITL] attempting motor test while armed (must be refused)...");
    let res = calib.motor_test(1, 10.0, 2.0).await;
    assert!(
        res.is_err(),
        "motor test must be refused by GCS while vehicle is armed"
    );

    println!("[SITL] disarming...");
    commands.disarm(false).await.expect("disarm failed");
}

/// CompassMot end-to-end: start, "pilot" throttle via SITL RC input, live status, GCS finish
/// (COMMAND_ACK), vehicle disarms and saves. Needs SITL RC-in UDP (5501 + 10 * instance):
/// ```text
/// LUNAR_SITL_LINK=tcp:127.0.0.1:5782 LUNAR_SITL_RCIN=127.0.0.1:5521 cargo test -p lunar-core \
///   --test sitl_calibration sitl_compassmot -- --ignored --nocapture
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_compassmot_start_throttle_finish() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU16, Ordering};

    let rcin = std::env::var("LUNAR_SITL_RCIN").unwrap_or_else(|_| "127.0.0.1:5501".into());
    let throttle = Arc::new(AtomicU16::new(1000));
    let thr = Arc::clone(&throttle);
    let rc_task = tokio::spawn(async move {
        let sock = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        loop {
            let mut ch = [1500u16; 16];
            ch[2] = thr.load(Ordering::Relaxed);
            let bytes: Vec<u8> = ch.iter().flat_map(|v| v.to_le_bytes()).collect();
            let _ = sock.send_to(&bytes, &rcin).await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    tokio::time::sleep(Duration::from_secs(2)).await; // RC settles at zero throttle

    let (conn, _v) = open_sitl().await;
    let calib = conn.calibrations();
    let commands = conn.commands();
    let params = conn.params();
    let mut events = calib.subscribe();
    let _drain = spawn_drain(conn);
    // Calibration commands need the live vehicle identity, which lands just after the event.
    tokio::time::sleep(Duration::from_secs(3)).await;

    let res = calib.start_compassmot().await.expect("start_compassmot");
    println!("[SITL] compassmot start ACK: {res:?}");

    // Pilot raises throttle to 60 % and holds it.
    throttle.store(1600, Ordering::Relaxed);
    let mut statuses = 0;
    let mut max_thr = 0.0_f32;
    let hold_until = tokio::time::Instant::now() + Duration::from_secs(8);
    while tokio::time::Instant::now() < hold_until {
        if let Ok(Ok(CalibrationEvent::CompassMotStatus {
            throttle_pct,
            current_a,
            interference_pct,
            ..
        })) = tokio::time::timeout(Duration::from_secs(1), events.recv()).await
        {
            statuses += 1;
            max_thr = max_thr.max(throttle_pct);
            println!(
                "[SITL] status thr={throttle_pct:.1}% cur={current_a:.1}A int={interference_pct}%"
            );
        }
    }
    assert!(
        statuses >= 5,
        "expected live COMPASSMOT_STATUS, got {statuses}"
    );
    assert!(
        max_thr > 40.0,
        "throttle never reached the vehicle: {max_thr}"
    );
    assert!(
        commands.is_armed_or_arming(),
        "vehicle should be armed during CompassMot"
    );

    // Pilot lowers throttle; motors stay armed until the GCS finishes.
    throttle.store(1000, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(
        commands.is_armed_or_arming(),
        "CompassMot must keep running after throttle goes to zero"
    );

    calib.finish_compassmot().await.expect("finish_compassmot");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while commands.is_armed_or_arming() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "vehicle did not disarm after finish"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    println!("[SITL] disarmed after finish");

    tokio::time::timeout(Duration::from_secs(45), params.pull_all())
        .await
        .expect("param pull timeout")
        .expect("param pull");
    for name in [
        "COMPASS_MOTCT",
        "COMPASS_MOT_X",
        "COMPASS_MOT_Y",
        "COMPASS_MOT_Z",
    ] {
        println!(
            "[SITL] {name} = {:?}",
            params.get(name).await.map(|p| p.value)
        );
    }
    let motct = params.get("COMPASS_MOTCT").await.map(|p| p.value);
    assert!(
        motct.is_some_and(|v| v > 0.0),
        "COMPASS_MOTCT should be set by the vehicle, got {motct:?}"
    );
    rc_task.abort();
}
