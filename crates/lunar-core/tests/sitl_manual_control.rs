//! SITL check for joystick MANUAL_CONTROL: ArduPilot must apply it as an RC override
//! with the expected axis directions.
//! ```text
//! LUNAR_SITL_LINK=tcp:127.0.0.1:5762 cargo test -p lunar-core --test sitl_manual_control -- --ignored --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
use lunar_core::link::{LinkOptions, MavMessage};

fn link() -> String {
    std::env::var("LUNAR_SITL_LINK").unwrap_or_else(|_| "udp:0.0.0.0:14550".into())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_manual_control_becomes_rc_override() {
    let mut conn = Connection::open_with(
        link().parse().unwrap(),
        LinkOptions { signer: None },
        ConnectionOptions {
            request_streams: true,
            ..ConnectionOptions::default()
        },
    )
    .await
    .unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    loop {
        match tokio::time::timeout_at(deadline, conn.next_event()).await {
            Ok(Some(ConnectionEvent::VehicleConnected(_))) => break,
            Ok(Some(_)) => {}
            _ => panic!("no vehicle on {}", link()),
        }
    }
    tokio::time::sleep(Duration::from_secs(1)).await;

    // Stick: pitch forward (+1), yaw right (+1), roll centre, throttle centre.
    let commands = conn.commands();
    let sender = tokio::spawn(async move {
        for _ in 0..60 {
            commands
                .send_manual_control(0.0, 1.0, 0.0, 1.0)
                .await
                .expect("send");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });

    let mut last = None;
    let until = tokio::time::Instant::now() + Duration::from_secs(3);
    while let Ok(Some(ev)) = tokio::time::timeout_at(until, conn.next_event()).await {
        if let ConnectionEvent::Message(f) = ev
            && let MavMessage::RC_CHANNELS(rc) = &f.message
        {
            last = Some((rc.chan1_raw, rc.chan2_raw, rc.chan3_raw, rc.chan4_raw));
        }
    }
    sender.await.unwrap();
    let (r, p, t, y) = last.expect("no RC_CHANNELS");
    println!("RC while overriding: roll {r} pitch {p} thr {t} yaw {y}");
    assert!(y > 1800, "yaw right must give high RC4, got {y}");
    assert!((1400..=1600).contains(&r), "roll centre, got {r}");
    // ArduCopter reverses pitch for MANUAL_CONTROL: forward stick = low RC2 (nose down).
    assert!(p < 1200, "pitch forward must give low RC2, got {p}");
}
