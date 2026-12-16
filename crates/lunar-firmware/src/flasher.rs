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
fn post_erase_note() -> &'static str {
    lunar_core::lang::pick(
        " Kart bootloader'da kaldı; tekrar yükleyebilirsiniz.",
        " Board remained in bootloader; you can retry flashing.",
    )
}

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
        let reason = format!(
            "{}: {e}",
            lunar_core::lang::pick(
                "Bootloader senkronizasyon hatası",
                "Bootloader synchronization error"
            )
        );
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        e
    })?;

    // 2. Query bootloader device info
    let bl_rev = client.get_device(INFO_BL_REV).await.map_err(|e| {
        let reason = format!(
            "{}: {e}",
            lunar_core::lang::pick(
                "Bootloader sürümü alınamadı",
                "Could not read bootloader revision"
            )
        );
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
        let reason = format!(
            "{}: {e}",
            lunar_core::lang::pick("Kart ID alınamadı", "Could not read board ID")
        );
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        e
    })?;

    let _board_rev = client.get_device(INFO_BOARD_REV).await.map_err(|e| {
        let reason = format!(
            "{}: {e}",
            lunar_core::lang::pick("Kart revizyonu alınamadı", "Could not read board revision")
        );
        progress(FirmwareProgress::Failed {
            reason: reason.clone(),
        });
        e
    })?;

    let flash_size = client.get_device(INFO_FLASH_SIZE).await.map_err(|e| {
        let reason = format!(
            "{}: {e}",
            lunar_core::lang::pick("Flash boyutu alınamadı", "Could not read flash size")
        );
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
        let reason = format!(
            "{}: {e}",
            lunar_core::lang::pick("Kart silinemedi", "Could not erase board")
        );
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
            let reason = if lunar_core::lang::is_english() {
                format!(
                    "Programming error (chunk {}/{}): {e}.{}",
                    i + 1,
                    total_chunks,
                    post_erase_note()
                )
            } else {
                format!(
                    "Programlama hatası (parça {}/{}): {e}.{}",
                    i + 1,
                    total_chunks,
                    post_erase_note()
                )
            };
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
            let reason = format!(
                "{}: {e}.{}",
                lunar_core::lang::pick(
                    "Beklenen CRC hesaplanamadı",
                    "Could not compute expected CRC"
                ),
                post_erase_note()
            );
            progress(FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(e);
        }
    };

    let device_crc = match client.get_crc().await {
        Ok(c) => c,
        Err(e) => {
            let reason = format!(
                "{}: {e}.{}",
                lunar_core::lang::pick("CRC doğrulama okuma hatası", "CRC verification read error"),
                post_erase_note()
            );
            progress(FirmwareProgress::Failed {
                reason: reason.clone(),
            });
            return Err(FirmwareError::DeviceFailed(reason));
        }
    };

    if device_crc != expected_crc {
        let reason = if lunar_core::lang::is_english() {
            format!(
                "CRC verification failed: expected 0x{expected_crc:08X}, got 0x{device_crc:08X}.{}",
                post_erase_note()
            )
        } else {
            format!(
                "CRC doğrulaması başarısız: beklenen 0x{expected_crc:08X}, okunan 0x{device_crc:08X}.{}",
                post_erase_note()
            )
        };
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
                    lunar_core::lang::pick(
                        "firmware sadece https://firmware.ardupilot.org adresinden indirilebilir",
                        "firmware can only be downloaded from https://firmware.ardupilot.org",
                    )
                    .into(),
                ));
            }
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .map_err(|e| {
                    FirmwareError::ManifestError(format!(
                        "{}: {e}",
                        lunar_core::lang::pick(
                            "HTTP istemcisi oluşturulamadı",
                            "Could not create HTTP client"
                        )
                    ))
                })?;
            let resp = client.get(source).send().await.map_err(|e| {
                FirmwareError::ManifestError(format!(
                    "{}: {e}",
                    lunar_core::lang::pick(
                        "Firmware dosyası indirilemedi",
                        "Could not download firmware file"
                    )
                ))
            })?;
            if !resp.status().is_success() {
                return Err(FirmwareError::ManifestError(
                    if lunar_core::lang::is_english() {
                        format!("Firmware download failed (HTTP {})", resp.status())
                    } else {
                        format!("Firmware indirme başarısız (HTTP {})", resp.status())
                    },
                ));
            }
            let apj_text = resp.text().await.map_err(|e| {
                FirmwareError::ManifestError(format!(
                    "{}: {e}",
                    lunar_core::lang::pick(
                        "Firmware içeriği okunamadı",
                        "Could not read firmware content"
                    )
                ))
            })?;
            ApjFile::parse(&apj_text)
        }
        "file" => ApjFile::from_file(source),
        other => Err(FirmwareError::InvalidApj(
            if lunar_core::lang::is_english() {
                format!("invalid source type: {other} (only 'url' or 'file' is supported)")
            } else {
                format!("geçersiz kaynak türü: {other} (sadece 'url' veya 'file' desteklenir)")
            },
        )),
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
    let stream = open_bootloader_serial(port_name).await?;
    let client = BootloaderClient::new(lunar_core::link::ZeroReadRetry::serial(stream));
    flash_firmware(client, apj, progress).await
}

/// Opens the bootloader's serial port. Windows keeps a just-closed COM handle busy for a
/// moment ("Access denied" right after the detection probe closed it), so retry for ~3 s.
pub async fn open_bootloader_serial(
    port_name: &str,
) -> Result<tokio_serial::SerialStream, FirmwareError> {
    use tokio_serial::SerialPortBuilderExt;
    let mut last_err = String::new();
    for _ in 0..15 {
        match tokio_serial::new(port_name, 115_200).open_native_async() {
            Ok(s) => return Ok(s),
            Err(e) => {
                last_err = e.to_string();
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
    }
    Err(FirmwareError::Serial(format!("{port_name}: {last_err}")))
}
