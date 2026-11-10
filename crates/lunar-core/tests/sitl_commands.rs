//! SITL integration test for stage 4 vehicle commands.
//!
//! Needs a running ArduCopter SITL:
//! ```text
//! LUNAR_SITL_LINK=udp:0.0.0.0:14550 cargo test -p lunar-core --test sitl_commands -- --ignored --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use lunar_core::command::CommandError;
use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions, VehicleIdentity};
use lunar_core::link::{LinkOptions, MavMessage};
use lunar_core::vehicle::{MODE_AUTO, MODE_GUIDED};

fn link() -> String {
    std::env::var("LUNAR_SITL_LINK").unwrap_or_else(|_| "udp:0.0.0.0:14550".into())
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
async fn sitl_guided_arm_takeoff_rtl_flight_cycle() {
    let (mut conn, _v) = open_sitl().await;
    let commands = conn.commands();

    // 1. Set mode to GUIDED
    println!("[SITL] setting mode to GUIDED (4)...");
    commands
        .set_mode(MODE_GUIDED)
        .await
        .expect("set_mode(GUIDED) failed");

    // 2. Arm vehicle (override enabled)
    println!("[SITL] arming...");
    commands.arm(false).await.expect("arm failed");

    // 3. Takeoff to 10 m
    println!("[SITL] taking off to 10 m...");
    commands.takeoff(10.0).await.expect("takeoff(10m) failed");

    // 4. Wait until alt_rel > 8 m (from GLOBAL_POSITION_INT, timeout 30 s)
    println!("[SITL] waiting until relative altitude > 8 m...");
    let alt_deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let mut reached_altitude = false;
    while let Ok(Some(ev)) = tokio::time::timeout_at(alt_deadline, conn.next_event()).await {
        if let ConnectionEvent::Message(f) = ev
            && let MavMessage::GLOBAL_POSITION_INT(p) = f.message
        {
            let alt_m = p.relative_alt as f32 / 1000.0;
            if alt_m > 8.0 {
                println!("[SITL] reached altitude: {:.2} m", alt_m);
                reached_altitude = true;
                break;
            }
        }
    }
    assert!(reached_altitude, "failed to climb above 8 m within 30 s");

    // 5. Command RTL
    println!("[SITL] commanding RTL...");
    commands.rtl().await.expect("rtl() command failed");

    // 6. Wait landed and disarmed (timeout 90 s)
    println!("[SITL] waiting for landing and disarm (timeout 90 s)...");
    let land_deadline = tokio::time::Instant::now() + Duration::from_secs(90);
    let mut landed_and_disarmed = false;
    while let Ok(Some(ev)) = tokio::time::timeout_at(land_deadline, conn.next_event()).await {
        if let ConnectionEvent::Message(f) = ev
            && let MavMessage::HEARTBEAT(hb) = f.message
        {
            let armed = hb.base_mode.bits() & 0x80 != 0;
            if !armed {
                println!("[SITL] vehicle confirmed disarmed on ground");
                landed_and_disarmed = true;
                break;
            }
        }
    }
    assert!(
        landed_and_disarmed,
        "vehicle did not land and disarm within 90 s"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_arm_rejected_in_invalid_mode_provides_reasons() {
    let (conn, _v) = open_sitl().await;
    let commands = conn.commands();

    // Switch to AUTO mode without an active mission: ArduPilot rejects arming in AUTO
    println!("[SITL] switching to AUTO mode...");
    let _ = commands.set_mode(MODE_AUTO).await;

    println!("[SITL] attempting to arm in AUTO mode without mission...");
    let result = commands.arm(false).await;
    match result {
        Err(CommandError::Rejected {
            result: mav_res,
            reasons,
        }) => {
            println!("[SITL] arm rejected as expected: {mav_res:?}, reasons: {reasons:?}");
            assert!(
                !reasons.is_empty(),
                "expected rejection reasons from STATUSTEXT messages"
            );
        }
        other => panic!("expected arm rejection in AUTO mode, got {other:?}"),
    }
}
