//! Firmware flashing engine coordinating erase, chunk programming, CRC verify, and reboot (SPEC §2.9).

use serde::{Deserialize, Serialize};

use crate::apj::ApjFile;
use crate::error::FirmwareError;
use crate::protocol::{
    BootloaderClient, BootloaderPort, INFO_BL_REV, INFO_BOARD_ID, INFO_BOARD_REV, INFO_FLASH_SIZE,
    MAX_BL_REV, MAX_PROG_CHUNK_SIZE, MIN_BL_REV, calculate_padded_crc,
};

/// High-level progress reported during firmware upload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "stage", rename_all = "camelCase")]
pub enum FirmwareProgress {
    Detecting,
    Erasing,
    Programming { pct: u8 },
    Verifying,
    Rebooting,
    Done,
    Failed { reason: String },
}

/// Post-erase failure note appended to all errors after `CHIP_ERASE` finishes.
const POST_ERASE_NOTE: &str = " Kart bootloader'da kaldı; tekrar yükleyebilirsiniz.";

/// Flash the provided `.apj` file to the connected bootloader.
///
/// Progress callbacks are emitted at each phase.
/// Precondition checks (board ID match, flash size, bootloader revision) run *before* erase.
pub async fn flash_firmware<P, F>(
    mut client: BootloaderClient<P>,
    apj: &ApjFile,
    mut progress: F,
) -> Result<(), FirmwareError>
where
    P: BootloaderPort,
    F: FnMut(FirmwareProgress) + Send + Sync,
{
    // 1. Sync
    client.sync().await.map_err(|e| {
        let reason = format!("Bootloader senkronizasyon hatası: {e}");
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        e
    })?;

    // 2. Query bootloader device info
    let bl_rev = client.get_device(INFO_BL_REV).await.map_err(|e| {
        let reason = format!("Bootloader sürümü alınamadı: {e}");
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        e
    })?;

    if !(MIN_BL_REV..=MAX_BL_REV).contains(&bl_rev) {
        let err = FirmwareError::UnsupportedBootloaderRev(bl_rev);
        progress(FirmwareProgress::Failed {
            reason: err.to_string(),
        });
        return Err(err);
    }

    let board_id = client.get_device(INFO_BOARD_ID).await.map_err(|e| {
        let reason = format!("Kart ID alınamadı: {e}");
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        e
    })?;

    let _board_rev = client.get_device(INFO_BOARD_REV).await.map_err(|e| {
        let reason = format!("Kart revizyonu alınamadı: {e}");
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        e
    })?;

    let flash_size = client.get_device(INFO_FLASH_SIZE).await.map_err(|e| {
        let reason = format!("Flash boyutu alınamadı: {e}");
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        e
    })?;

    // 3. Strict Pre-Erase Rules (no force option)
    if apj.board_id != board_id {
        let err = FirmwareError::BoardIdMismatch {
            file_id: apj.board_id,
            device_id: board_id,
        };
        progress(FirmwareProgress::Failed {
            reason: err.to_string(),
        });
        return Err(err);
    }

    if apj.image_size > flash_size {
        let err = FirmwareError::ImageTooLarge {
            image_size: apj.image_size,
            flash_size,
        };
        progress(FirmwareProgress::Failed {
            reason: err.to_string(),
        });
        return Err(err);
    }

    // 4. Chip Erase (long timeout ~25s)
    progress(FirmwareProgress::Erasing);
    if let Err(e) = client.chip_erase().await {
        let reason = format!("Kart silinemedi: {e}");
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        return Err(FirmwareError::DeviceFailed(reason));
    }

    // --- FROM HERE ONWARDS: ANY FAILURE REPORT MUST INCLUDE POST_ERASE_NOTE ---

    // 5. Multi-chunk programming
    progress(FirmwareProgress::Programming { pct: 0 });

    let mut padded = apj.image_bytes.clone();
    while !padded.len().is_multiple_of(4) {
        padded.push(0xFF);
    }

    let total_chunks = padded.len().div_ceil(MAX_PROG_CHUNK_SIZE);
    for (i, chunk) in padded.chunks(MAX_PROG_CHUNK_SIZE).enumerate() {
        if let Err(e) = client.prog_multi(chunk).await {
            let reason = format!(
                "Programlama hatası (parça {}/{}): {e}.{POST_ERASE_NOTE}",
                i + 1,
                total_chunks
            );
            progress(FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(FirmwareError::DeviceFailed(reason));
        }

        let pct = (((i + 1) * 100) / total_chunks).min(100) as u8;
        progress(FirmwareProgress::Programming { pct });
    }

    // 6. Verification via GET_CRC
    progress(FirmwareProgress::Verifying);
    let expected_crc = match calculate_padded_crc(&apj.image_bytes, flash_size) {
        Ok(c) => c,
        Err(e) => {
            let reason = format!("Beklenen CRC hesaplanamadı: {e}.{POST_ERASE_NOTE}");
            progress(FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(e);
        }
    };

    let device_crc = match client.get_crc().await {
        Ok(c) => c,
        Err(e) => {
            let reason = format!("CRC doğrulama okuma hatası: {e}.{POST_ERASE_NOTE}");
            progress(FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(FirmwareError::DeviceFailed(reason));
        }
    };

    if device_crc != expected_crc {
        let reason = format!(
            "CRC doğrulaması başarısız: beklenen 0x{expected_crc:08X}, okunan 0x{device_crc:08X}.{POST_ERASE_NOTE}"
        );
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        return Err(FirmwareError::CrcMismatch {
            expected: expected_crc,
            actual: device_crc,
            stays_in_bootloader: true,
        });
    }

    // 7. Reboot
    progress(FirmwareProgress::Rebooting);
    let _ = client.reboot().await;

    // 8. Completed
    progress(FirmwareProgress::Done);
    Ok(())
}

/// Helper to load an APJ firmware package from a URL or local file path.
pub async fn load_apj(source_type: &str, source: &str) -> Result<ApjFile, FirmwareError> {
    match source_type {
        "url" => {
            // Only official ArduPilot firmware server over HTTPS.
            if !source.starts_with("https://firmware.ardupilot.org/") {
                return Err(FirmwareError::InvalidApj(
                    "firmware sadece https://firmware.ardupilot.org adresinden indirilebilir"
                        .into(),
                ));
            }
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .map_err(|e| {
                    FirmwareError::ManifestError(format!("HTTP istemcisi oluşturulamadı: {e}"))
                })?;
            let resp = client.get(source).send().await.map_err(|e| {
                FirmwareError::ManifestError(format!("Firmware dosyası indirilemedi: {e}"))
            })?;
            if !resp.status().is_success() {
                return Err(FirmwareError::ManifestError(format!(
                    "Firmware indirme başarısız (HTTP {})",
                    resp.status()
                )));
            }
            let apj_text = resp.text().await.map_err(|e| {
                FirmwareError::ManifestError(format!("Firmware içeriği okunamadı: {e}"))
            })?;
            ApjFile::parse(&apj_text)
        }
        "file" => ApjFile::from_file(source),
        other => Err(FirmwareError::InvalidApj(format!(
            "geçersiz kaynak türü: {other} (sadece 'url' veya 'file' desteklenir)"
        ))),
    }
}

/// Helper to connect to a detected bootloader port and flash the firmware package.
pub async fn flash_to_port<F>(
    port_name: &str,
    apj: &ApjFile,
    progress: F,
) -> Result<(), FirmwareError>
where
    F: FnMut(FirmwareProgress) + Send + Sync,
{
    use tokio_serial::SerialPortBuilderExt;
    let stream = tokio_serial::new(port_name, 115_200)
        .open_native_async()
        .map_err(|e| FirmwareError::Serial(e.to_string()))?;

    let client = BootloaderClient::new(stream);
    flash_firmware(client, apj, progress).await
}
