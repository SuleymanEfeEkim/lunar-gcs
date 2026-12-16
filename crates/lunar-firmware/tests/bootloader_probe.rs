//! Read-only hardware probe: finds a board sitting in the bootloader and reads its board ID.
//! Run with a board in bootloader mode:
//! `cargo test -p lunar-firmware --test bootloader_probe -- --ignored --nocapture`

use std::time::Duration;

#[tokio::test]
#[ignore = "needs a real board in bootloader mode on USB"]
async fn probe_bootloader_board_id() {
    let port = lunar_firmware::detection::detect_bootloader_port(Duration::from_secs(10))
        .await
        .expect("no bootloader found");
    println!("bootloader on {port}");
    let stream = lunar_firmware::open_bootloader_serial(&port)
        .await
        .expect("open");
    let mut client =
        lunar_firmware::BootloaderClient::new(lunar_core::link::ZeroReadRetry::serial(stream));
    client.sync().await.expect("sync");
    let bl_rev = client.get_device(1).await.expect("bl rev");
    let board_id = client.get_device(2).await.expect("board id");
    println!("bootloader rev {bl_rev}, board id {board_id}");
}
