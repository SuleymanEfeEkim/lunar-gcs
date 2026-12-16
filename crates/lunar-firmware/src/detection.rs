//! Bootloader discovery and serial port polling (SPEC §2.9).

use std::time::Duration;
use tokio::time::{Instant, sleep};
use tokio_serial::SerialPortBuilderExt;

use crate::error::FirmwareError;
use crate::protocol::{BootloaderClient, INFO_BOARD_ID};
use lunar_core::link::usb_ids::{self, PortClassification};

/// Poll serial ports for up to `timeout` (up to 15s) to find a running bootloader.
///
/// Matches either:
/// 1. A port with known ArduPilot bootloader USB ID (0x1209:0x5741), or
/// 2. Any flight-controller USB port that answers `GET_SYNC`.
pub async fn detect_bootloader_port(timeout: Duration) -> Result<String, FirmwareError> {
    let deadline = Instant::now() + timeout;

    while Instant::now() < deadline {
        let ports = usb_ids::list_serial_ports();

        // 1. Check for dedicated bootloader USB ID
        for p in &ports {
            if usb_ids::is_bootloader_port(p) {
                tracing::info!(port = %p.name, "detected bootloader by USB ID");
                return Ok(p.name.clone());
            }
        }

        // 2. Check other autopilot ports by attempting GET_SYNC
        for p in &ports {
            if p.kind == PortClassification::Autopilot
                && let Ok(stream) = tokio_serial::new(&p.name, 115_200).open_native_async()
            {
                let mut client =
                    BootloaderClient::new(lunar_core::link::ZeroReadRetry::serial(stream));
                if client.sync().await.is_ok() {
                    tracing::info!(port = %p.name, "detected bootloader via GET_SYNC probe");
                    return Ok(p.name.clone());
                }
            }
        }

        sleep(Duration::from_millis(300)).await;
    }

    Err(FirmwareError::NoBootloaderFound)
}

/// Query the board ID from a running bootloader on the given port.
pub async fn probe_bootloader_board_id(port_name: &str) -> Result<u32, FirmwareError> {
    let stream = tokio_serial::new(port_name, 115_200)
        .open_native_async()
        .map_err(|e| FirmwareError::Serial(e.to_string()))?;

    let mut client = BootloaderClient::new(lunar_core::link::ZeroReadRetry::serial(stream));
    client.sync().await?;
    client.get_device(INFO_BOARD_ID).await
}
