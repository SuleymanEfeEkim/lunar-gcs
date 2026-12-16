//! Bootloader wire protocol implementation (SPEC §2.9).

use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::FirmwareError;

// Protocol reply codes
pub const PROTO_OK: u8 = 0x10;
pub const PROTO_FAILED: u8 = 0x11;
pub const PROTO_INSYNC: u8 = 0x12;
pub const PROTO_INVALID: u8 = 0x13;

// Protocol delimiters and command codes
pub const PROTO_EOC: u8 = 0x20;
pub const PROTO_GET_SYNC: u8 = 0x21;
pub const PROTO_GET_DEVICE: u8 = 0x22;
pub const PROTO_CHIP_ERASE: u8 = 0x23;
pub const PROTO_PROG_MULTI: u8 = 0x27;
pub const PROTO_GET_CRC: u8 = 0x29;
pub const PROTO_REBOOT: u8 = 0x30;

// GET_DEVICE parameter codes
pub const INFO_BL_REV: u8 = 1;
pub const INFO_BOARD_ID: u8 = 2;
pub const INFO_BOARD_REV: u8 = 3;
pub const INFO_FLASH_SIZE: u8 = 4;

// Supported bootloader revisions: 2..=5
pub const MIN_BL_REV: u32 = 2;
pub const MAX_BL_REV: u32 = 5;

// Maximum chunk size for PROG_MULTI (must be <= 252 bytes and 4-byte aligned)
pub const MAX_PROG_CHUNK_SIZE: usize = 252;

// Default timeouts
const SYNC_TIMEOUT: Duration = Duration::from_millis(1500);
const CMD_TIMEOUT: Duration = Duration::from_secs(3);
const ERASE_TIMEOUT: Duration = Duration::from_secs(25);

/// Trait for bootloader communication ports (real serial stream or fake test stream).
pub trait BootloaderPort: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> BootloaderPort for T {}

/// Client for communicating with an ArduPilot/PX4 bootloader over a [`BootloaderPort`].
pub struct BootloaderClient<P> {
    port: P,
}

impl<P: BootloaderPort> BootloaderClient<P> {
    pub fn new(port: P) -> Self {
        Self { port }
    }

    pub fn into_inner(self) -> P {
        self.port
    }

    /// Read the 2-byte sync response: `[PROTO_INSYNC, PROTO_OK]`.
    async fn read_sync(&mut self, timeout: Duration) -> Result<(), FirmwareError> {
        let mut buf = [0u8; 2];
        tokio::time::timeout(timeout, self.port.read_exact(&mut buf))
            .await
            .map_err(|_| {
                FirmwareError::Timeout(
                    lunar_core::lang::pick(
                        "bootloader yanıtı zaman aşımına uğradı",
                        "bootloader response timed out",
                    )
                    .into(),
                )
            })?
            .map_err(FirmwareError::Io)?;

        if buf[0] != PROTO_INSYNC {
            return Err(FirmwareError::InvalidResponse {
                expected: PROTO_INSYNC,
                got: buf[0],
            });
        }
        if buf[1] != PROTO_OK {
            return Err(FirmwareError::InvalidResponse {
                expected: PROTO_OK,
                got: buf[1],
            });
        }
        Ok(())
    }

    /// Send `GET_SYNC` and verify `INSYNC, OK` response. Retries up to 3 times.
    pub async fn sync(&mut self) -> Result<(), FirmwareError> {
        for attempt in 1..=3 {
            let cmd = [PROTO_GET_SYNC, PROTO_EOC];
            if let Err(e) = self.port.write_all(&cmd).await {
                if attempt == 3 {
                    return Err(FirmwareError::Io(e));
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
            if let Err(e) = self.port.flush().await {
                if attempt == 3 {
                    return Err(FirmwareError::Io(e));
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }

            match self.read_sync(SYNC_TIMEOUT).await {
                Ok(()) => return Ok(()),
                Err(err) => {
                    tracing::debug!(attempt, ?err, "sync retry");
                    if attempt == 3 {
                        return Err(FirmwareError::SyncFailed);
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
        Err(FirmwareError::SyncFailed)
    }

    /// Query device info via `GET_DEVICE` (param: 1=BL_REV, 2=BOARD_ID, 3=BOARD_REV, 4=FLASH_SIZE).
    pub async fn get_device(&mut self, param: u8) -> Result<u32, FirmwareError> {
        let cmd = [PROTO_GET_DEVICE, param, PROTO_EOC];
        self.port.write_all(&cmd).await?;
        self.port.flush().await?;

        let mut val_bytes = [0u8; 4];
        tokio::time::timeout(CMD_TIMEOUT, self.port.read_exact(&mut val_bytes))
            .await
            .map_err(|_| {
                FirmwareError::Timeout(if lunar_core::lang::is_english() {
                    format!("GET_DEVICE({param}) timed out")
                } else {
                    format!("GET_DEVICE({param}) zaman aşımı")
                })
            })?
            .map_err(FirmwareError::Io)?;

        self.read_sync(CMD_TIMEOUT).await?;
        Ok(u32::from_le_bytes(val_bytes))
    }

    /// Erase the chip via `CHIP_ERASE` (timeout up to 25 s).
    pub async fn chip_erase(&mut self) -> Result<(), FirmwareError> {
        let cmd = [PROTO_CHIP_ERASE, PROTO_EOC];
        self.port.write_all(&cmd).await?;
        self.port.flush().await?;

        self.read_sync(ERASE_TIMEOUT).await
    }

    /// Program a multi-byte chunk (≤ 252 bytes, 4-byte aligned).
    pub async fn prog_multi(&mut self, chunk: &[u8]) -> Result<(), FirmwareError> {
        if chunk.len() > MAX_PROG_CHUNK_SIZE || chunk.is_empty() || !chunk.len().is_multiple_of(4) {
            return Err(FirmwareError::DeviceFailed(
                if lunar_core::lang::is_english() {
                    format!(
                        "invalid PROG_MULTI chunk size: {} (max {}, must be multiple of 4)",
                        chunk.len(),
                        MAX_PROG_CHUNK_SIZE
                    )
                } else {
                    format!(
                        "geçersiz PROG_MULTI parça boyutu: {} (en fazla {}, 4'ün katı olmalı)",
                        chunk.len(),
                        MAX_PROG_CHUNK_SIZE
                    )
                },
            ));
        }

        let mut packet = Vec::with_capacity(chunk.len() + 3);
        packet.push(PROTO_PROG_MULTI);
        packet.push(chunk.len() as u8);
        packet.extend_from_slice(chunk);
        packet.push(PROTO_EOC);

        self.port.write_all(&packet).await?;
        self.port.flush().await?;

        self.read_sync(CMD_TIMEOUT).await
    }

    /// Read the application CRC via `GET_CRC`.
    pub async fn get_crc(&mut self) -> Result<u32, FirmwareError> {
        let cmd = [PROTO_GET_CRC, PROTO_EOC];
        self.port.write_all(&cmd).await?;
        self.port.flush().await?;

        let mut val_bytes = [0u8; 4];
        tokio::time::timeout(CMD_TIMEOUT, self.port.read_exact(&mut val_bytes))
            .await
            .map_err(|_| {
                FirmwareError::Timeout(
                    lunar_core::lang::pick("GET_CRC zaman aşımı", "GET_CRC timed out").into(),
                )
            })?
            .map_err(FirmwareError::Io)?;

        self.read_sync(CMD_TIMEOUT).await?;
        Ok(u32::from_le_bytes(val_bytes))
    }

    /// Issue `REBOOT` command to restart into the operational firmware.
    pub async fn reboot(&mut self) -> Result<(), FirmwareError> {
        let cmd = [PROTO_REBOOT, PROTO_EOC];
        self.port.write_all(&cmd).await?;
        let _ = self.port.flush().await;

        // Try reading sync, but many bootloaders reset the MCU immediately and drop the port.
        let _ = self.read_sync(Duration::from_millis(200)).await;
        Ok(())
    }
}

/// CRC-32 as computed by the ArduPilot/PX4 bootloader for `GET_CRC`: reflected polynomial
/// 0xEDB88320, table driven, initial state 0 and **no** final XOR (this differs from the
/// zlib/IEEE CRC-32, which starts at 0xFFFFFFFF and inverts the result).
pub fn bootloader_crc32(state: u32, data: &[u8]) -> u32 {
    let mut crc = state;
    for &byte in data {
        crc = CRC_TABLE[((crc ^ u32::from(byte)) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc
}

const CRC_TABLE: [u32; 256] = build_crc_table();

const fn build_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
}

/// Expected `GET_CRC` value: bootloader CRC over the image padded with `0xFF` to `flash_size`.
pub fn calculate_padded_crc(image: &[u8], flash_size: u32) -> Result<u32, FirmwareError> {
    if image.len() > flash_size as usize {
        return Err(FirmwareError::ImageTooLarge {
            image_size: image.len() as u32,
            flash_size,
        });
    }

    let mut crc = bootloader_crc32(0, image);
    let ff_chunk = [0xFFu8; 1024];
    let mut to_pad = flash_size as usize - image.len();
    while to_pad > 0 {
        let take = to_pad.min(ff_chunk.len());
        crc = bootloader_crc32(crc, &ff_chunk[..take]);
        to_pad -= take;
    }
    Ok(crc)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crc_calculation() {
        // Bootloader CRC (init 0, no final XOR) of "123456789"; zlib's CRC-32 would be 0xCBF43926.
        assert_eq!(bootloader_crc32(0, b"123456789"), 0x2DFD_2D88);
        // Incremental update equals one-shot.
        assert_eq!(
            bootloader_crc32(bootloader_crc32(0, b"1234"), b"56789"),
            0x2DFD_2D88
        );

        // Padded CRC
        let data = vec![0x11, 0x22, 0x33, 0x44];
        let calculated = calculate_padded_crc(&data, 8).unwrap();
        assert_eq!(
            calculated,
            bootloader_crc32(0, &[0x11, 0x22, 0x33, 0x44, 0xFF, 0xFF, 0xFF, 0xFF])
        );
    }
}
