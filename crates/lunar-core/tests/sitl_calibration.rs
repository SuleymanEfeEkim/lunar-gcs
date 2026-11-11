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
