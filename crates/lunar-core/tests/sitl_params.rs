//! SITL integration test for stage 5 parameters.
//!
//! Needs a running ArduCopter SITL:
//! ```text
//! LUNAR_SITL_LINK=udp:0.0.0.0:14550 cargo test -p lunar-core --test sitl_params -- --ignored --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions, VehicleIdentity};
use lunar_core::link::LinkOptions;
use lunar_core::params::ParamPullStatus;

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
async fn sitl_params_pull_set_and_failsafe_check() {
    let (mut conn, _v) = open_sitl().await;
    let params_client = conn.params();

    // Spawn event pump to process incoming PARAM_VALUE frames
    let event_pump = tokio::spawn(async move {
        while let Some(_ev) = conn.next_event().await {}
    });

    println!("Pulling all parameters from SITL...");
    let pull_res = tokio::time::timeout(Duration::from_secs(45), params_client.pull_all()).await;
    assert!(
        pull_res.is_ok(),
        "pull_all timed out waiting for SITL parameters"
    );
    pull_res.unwrap().expect("pull_all should succeed");

    let status = params_client.status();
    match status {
        ParamPullStatus::Complete { total } => {
            println!("Pulled {total} parameters successfully!");
            assert!(
                total > 500,
                "expected > 500 parameters from SITL, got {total}"
            );
        }
        other => panic!("expected Complete pull status, got {other:?}"),
    }

    // 2. Test reading and modifying RTL_ALT
    let rtl_alt_orig = params_client
        .get("RTL_ALT")
        .await
        .expect("RTL_ALT should exist on SITL ArduCopter")
        .value;
    println!("Original RTL_ALT: {rtl_alt_orig}");

    let test_val = rtl_alt_orig + 100.0;
    println!("Setting RTL_ALT to {test_val}...");
    let set_res = params_client
        .set("RTL_ALT", test_val, true)
        .await
        .expect("set RTL_ALT should succeed");
    assert_eq!(set_res.value, test_val);

    // Verify readback matches test_val
    let current_val = params_client.get("RTL_ALT").await.unwrap().value;
    assert_eq!(current_val, test_val);

    // Restore original RTL_ALT
    println!("Restoring original RTL_ALT to {rtl_alt_orig}...");
    let restore_res = params_client
        .set("RTL_ALT", rtl_alt_orig, true)
        .await
        .expect("restoring RTL_ALT should succeed");
    assert_eq!(restore_res.value, rtl_alt_orig);

    // 3. Evaluate failsafe issues on default SITL parameters and print them
    let issues = params_client.failsafe_issues().await;
    println!("\n=== SITL Failsafe Issues ({} found) ===", issues.len());
    for issue in &issues {
        println!(
            "[{:?}] {}: {} (current: {})",
            issue.severity, issue.param, issue.message_tr, issue.current_value
        );
    }
    println!("====================================\n");

    event_pump.abort();
}
