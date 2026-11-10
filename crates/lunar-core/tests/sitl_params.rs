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
    let event_pump = tokio::spawn(async move { while let Some(_ev) = conn.next_event().await {} });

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

    // 2. Test reading and modifying RTL altitude (handles RTL_ALT_M in 4.8+ and RTL_ALT in <=4.6)
    let floats = params_client.get_all_floats().await;
    let (rtl_param_name, rtl_alt_orig) =
        lunar_core::params::alias::resolve(&floats, &["RTL_ALT_M", "RTL_ALT"]).expect(
            "RTL altitude parameter (RTL_ALT_M or RTL_ALT) should exist on SITL ArduCopter",
        );
    println!("Original {rtl_param_name}: {rtl_alt_orig}");

    let delta = if rtl_param_name == "RTL_ALT" {
        100.0
    } else {
        1.0
    };
    let test_val = rtl_alt_orig + delta;
    println!("Setting {rtl_param_name} to {test_val}...");
    let set_res = params_client
        .set(rtl_param_name, test_val, true)
        .await
        .expect("set RTL altitude should succeed");
    assert_eq!(set_res.value, test_val);

    // Verify readback matches test_val
    let current_val = params_client.get(rtl_param_name).await.unwrap().value;
    assert_eq!(current_val, test_val);

    // Restore original RTL altitude
    println!("Restoring original {rtl_param_name} to {rtl_alt_orig}...");
    let restore_res = params_client
        .set(rtl_param_name, rtl_alt_orig, true)
        .await
        .expect("restoring RTL altitude should succeed");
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
