//! Downloads the real ArduPilot manifest and an apj for CubeOrange (board_id 140).
//!
//! ```text
//! cargo test -p lunar-firmware --test real_manifest -- --ignored --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use lunar_firmware::manifest::{fetch_manifest_gz, parse_and_filter_manifest};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet"]
async fn real_manifest_lists_cubeorange_copter_and_apj_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("manifest.json.gz");
    let gz = fetch_manifest_gz(&cache).await.expect("download manifest");
    let list = parse_and_filter_manifest(&gz, Some(140)).expect("parse manifest");
    for fw in &list {
        println!("{fw:?}");
    }
    assert!(!list.is_empty(), "no Copter apj for CubeOrange in manifest");

    let stable = list
        .iter()
        .find(|f| f.url.contains("/stable"))
        .unwrap_or(&list[0]);
    let apj = lunar_firmware::load_apj("url", &stable.url)
        .await
        .expect("download + decode apj");
    println!(
        "apj board_id={} image_size={} version={:?}",
        apj.board_id, apj.image_size, apj.version
    );
    assert_eq!(apj.board_id, 140);
    assert!(apj.image_size > 500_000);
}
