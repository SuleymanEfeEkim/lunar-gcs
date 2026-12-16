//! SITL integration test: a GCS without the signing key must not be able to change the
//! flight mode (the 2023 TEKNOFEST incident), while the keyed GCS can.
//!
//! Needs a running ArduCopter SITL that already has the key installed:
//! ```text
//! lunar-cli key new sitl-test
//! lunar-cli key install tcp:127.0.0.1:5762 sitl-test --insecure-link
//! LUNAR_SITL_LINK=udp:0.0.0.0:14550 cargo test -p lunar-core --test sitl_signing -- --ignored --nocapture
//! ```
//! The vehicle must be DISARMED; only STABILIZE ↔ GUIDED is used.

// Test crate: panicking on setup failure is the desired behaviour.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions, VehicleIdentity};
use lunar_core::link::{LinkOptions, MavMessage};
use lunar_core::security::{KeyStore, Signer};
use mavlink::dialects::ardupilotmega::{COMMAND_LONG_DATA, MavCmd};

const STABILIZE: u32 = 0;
const GUIDED: u32 = 4;

fn link() -> String {
    std::env::var("LUNAR_SITL_LINK").unwrap_or_else(|_| "udp:0.0.0.0:14550".into())
}

async fn open(signed: bool) -> (Connection, VehicleIdentity) {
    let signer = signed.then(|| {
        let key = KeyStore::default_location()
            .load("sitl-test")
            .expect("key 'sitl-test' missing (see module docs)");
        Signer::new(&key, 1)
    });
    let mut conn = Connection::open_with(
        link().parse().unwrap(),
        LinkOptions {
            signer,
            ..Default::default()
        },
        ConnectionOptions {
            request_streams: false,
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
            Ok(None) | Err(_) => {
                // Unsigned link to a signing vehicle still receives its (unverified) heartbeats,
                // so reaching here means SITL is not running.
                panic!("no vehicle heartbeat on {} — is SITL running?", link())
            }
        }
    }
}

fn set_mode(v: &VehicleIdentity, mode: u32) -> MavMessage {
    MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: v.system_id,
        target_component: v.component_id,
        command: MavCmd::MAV_CMD_DO_SET_MODE,
        confirmation: 0,
        param1: 1.0, // MAV_MODE_FLAG_CUSTOM_MODE_ENABLED
        param2: mode as f32,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    })
}

/// Latest custom_mode and whether any COMMAND_ACK for DO_SET_MODE arrived, observed for `dur`.
async fn observe(conn: &mut Connection, dur: Duration) -> (Option<u32>, bool) {
    let deadline = tokio::time::Instant::now() + dur;
    let (mut mode, mut acked) = (None, false);
    while let Ok(Some(ev)) = tokio::time::timeout_at(deadline, conn.next_event()).await {
        if let ConnectionEvent::Message(f) = ev {
            match &f.message {
                MavMessage::HEARTBEAT(hb) if f.header.system_id == 1 => mode = Some(hb.custom_mode),
                MavMessage::COMMAND_ACK(a) if a.command == MavCmd::MAV_CMD_DO_SET_MODE => {
                    acked = true
                }
                _ => {}
            }
        }
    }
    (mode, acked)
}

async fn request_mode(
    conn: &mut Connection,
    v: &VehicleIdentity,
    mode: u32,
) -> (Option<u32>, bool) {
    for _ in 0..3 {
        conn.sender().send(&set_mode(v, mode)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    observe(conn, Duration::from_secs(3)).await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL with the sitl-test key installed"]
async fn unsigned_gcs_cannot_change_mode_signed_gcs_can() {
    // Start from STABILIZE using the keyed link.
    {
        let (mut conn, v) = open(true).await;
        let (mode, _) = request_mode(&mut conn, &v, STABILIZE).await;
        assert_eq!(mode, Some(STABILIZE), "could not reset to STABILIZE");
    }

    // Attacker: no key.
    {
        let (mut conn, v) = open(false).await;
        let (mode, acked) = request_mode(&mut conn, &v, GUIDED).await;
        println!("unsigned GCS → mode {mode:?}, ack {acked}");
        assert_eq!(mode, Some(STABILIZE), "UNSIGNED GCS CHANGED THE MODE");
        assert!(!acked, "vehicle acknowledged an unsigned command");
    }

    // Keyed GCS.
    {
        let (mut conn, v) = open(true).await;
        let (mode, acked) = request_mode(&mut conn, &v, GUIDED).await;
        println!("signed GCS → mode {mode:?}, ack {acked}");
        assert_eq!(mode, Some(GUIDED), "signed GCS could not change the mode");
        assert!(acked);
        let (mode, _) = request_mode(&mut conn, &v, STABILIZE).await;
        assert_eq!(mode, Some(STABILIZE));
    }
}
