//! Fake bootloader test harness and unit tests for the firmware uploader (Stage 9, SPEC §2.9).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex};
use tokio::sync::Mutex;

use crate::apj::ApjFile;
use crate::error::FirmwareError;
use crate::flasher::{FirmwareProgress, flash_firmware};
use crate::manifest::{FirmwareReleaseType, parse_and_filter_json};
use crate::protocol::*;

/// Configuration for the synthetic device-side bootloader.
#[derive(Debug, Clone)]
pub struct FakeBootloaderConfig {
    pub bl_rev: u32,
    pub board_id: u32,
    pub board_rev: u32,
    pub flash_size: u32,
    pub corrupt_crc: bool,
    pub fail_erase: bool,
    pub fail_prog: bool,
}

impl Default for FakeBootloaderConfig {
    fn default() -> Self {
        Self {
            bl_rev: 4,
            board_id: 9, // Pixhawk1
            board_rev: 0,
            flash_size: 2 * 1024 * 1024, // 2MB
            corrupt_crc: false,
            fail_erase: false,
            fail_prog: false,
        }
    }
}

/// Fake bootloader running on the other side of an in-memory duplex channel.
pub struct FakeBootloaderState {
    pub erased: bool,
    pub rebooted: bool,
    pub programmed_bytes: Vec<u8>,
}

pub struct FakeBootloader {
    stream: DuplexStream,
    config: FakeBootloaderConfig,
    state: Arc<Mutex<FakeBootloaderState>>,
    running: Arc<AtomicBool>,
}

impl FakeBootloader {
    pub fn spawn(
        stream: DuplexStream,
        config: FakeBootloaderConfig,
    ) -> (Self, Arc<Mutex<FakeBootloaderState>>) {
        let state = Arc::new(Mutex::new(FakeBootloaderState {
            erased: false,
            rebooted: false,
            programmed_bytes: Vec::new(),
        }));
        let running = Arc::new(AtomicBool::new(true));

        let bootloader = Self {
            stream,
            config,
            state: state.clone(),
            running: running.clone(),
        };

        (bootloader, state)
    }

    pub async fn run(mut self) {
        let mut buf = [0u8; 512];
        while self.running.load(Ordering::Relaxed) {
            let n = match self.stream.read(&mut buf[..1]).await {
                Ok(0) => break,
                Ok(n) => n,
                Err(_) => break,
            };
            if n == 0 {
                break;
            }

            let cmd = buf[0];
            match cmd {
                PROTO_GET_SYNC => {
                    let mut eoc = [0u8; 1];
                    let _ = self.stream.read_exact(&mut eoc).await;
                    if eoc[0] == PROTO_EOC {
                        let _ = self.stream.write_all(&[PROTO_INSYNC, PROTO_OK]).await;
                        let _ = self.stream.flush().await;
                    }
                }
                PROTO_GET_DEVICE => {
                    let mut args = [0u8; 2]; // param + EOC
                    let _ = self.stream.read_exact(&mut args).await;
                    if args[1] == PROTO_EOC {
                        let val = match args[0] {
                            INFO_BL_REV => self.config.bl_rev,
                            INFO_BOARD_ID => self.config.board_id,
                            INFO_BOARD_REV => self.config.board_rev,
                            INFO_FLASH_SIZE => self.config.flash_size,
                            _ => 0,
                        };
                        let _ = self.stream.write_all(&val.to_le_bytes()).await;
                        let _ = self.stream.write_all(&[PROTO_INSYNC, PROTO_OK]).await;
                        let _ = self.stream.flush().await;
                    }
                }
                PROTO_CHIP_ERASE => {
                    let mut eoc = [0u8; 1];
                    let _ = self.stream.read_exact(&mut eoc).await;
                    if eoc[0] == PROTO_EOC {
                        if self.config.fail_erase {
                            let _ = self.stream.write_all(&[PROTO_INSYNC, PROTO_FAILED]).await;
                        } else {
                            {
                                let mut st = self.state.lock().await;
                                st.erased = true;
                                st.programmed_bytes.clear();
                            }
                            let _ = self.stream.write_all(&[PROTO_INSYNC, PROTO_OK]).await;
                        }
                        let _ = self.stream.flush().await;
                    }
                }
                PROTO_PROG_MULTI => {
                    let mut len_buf = [0u8; 1];
                    let _ = self.stream.read_exact(&mut len_buf).await;
                    let len = len_buf[0] as usize;
                    let mut chunk = vec![0u8; len];
                    let _ = self.stream.read_exact(&mut chunk).await;
                    let mut eoc = [0u8; 1];
                    let _ = self.stream.read_exact(&mut eoc).await;

                    if eoc[0] == PROTO_EOC {
                        if self.config.fail_prog {
                            let _ = self.stream.write_all(&[PROTO_INSYNC, PROTO_FAILED]).await;
                        } else {
                            {
                                let mut st = self.state.lock().await;
                                st.programmed_bytes.extend_from_slice(&chunk);
                            }
                            let _ = self.stream.write_all(&[PROTO_INSYNC, PROTO_OK]).await;
                        }
                        let _ = self.stream.flush().await;
                    }
                }
                PROTO_GET_CRC => {
                    let mut eoc = [0u8; 1];
                    let _ = self.stream.read_exact(&mut eoc).await;
                    if eoc[0] == PROTO_EOC {
                        let prog_bytes = {
                            let st = self.state.lock().await;
                            st.programmed_bytes.clone()
                        };
                        let mut crc =
                            calculate_padded_crc(&prog_bytes, self.config.flash_size).unwrap_or(0);
                        if self.config.corrupt_crc {
                            crc ^= 0xDEADBEEF;
                        }
                        let _ = self.stream.write_all(&crc.to_le_bytes()).await;
                        let _ = self.stream.write_all(&[PROTO_INSYNC, PROTO_OK]).await;
                        let _ = self.stream.flush().await;
                    }
                }
                PROTO_REBOOT => {
                    let mut eoc = [0u8; 1];
                    let _ = self.stream.read_exact(&mut eoc).await;
                    if eoc[0] == PROTO_EOC {
                        {
                            let mut st = self.state.lock().await;
                            st.rebooted = true;
                        }
                        let _ = self.stream.write_all(&[PROTO_INSYNC, PROTO_OK]).await;
                        let _ = self.stream.flush().await;
                        break;
                    }
                }
                _ => {
                    // Unknown opcode
                    let _ = self.stream.write_all(&[PROTO_INSYNC, PROTO_INVALID]).await;
                    let _ = self.stream.flush().await;
                }
            }
        }
    }
}

/// Helper to generate synthetic APJ in memory for tests.
fn build_test_apj(board_id: u32, version: &str, raw_image: &[u8]) -> ApjFile {
    use base64::prelude::*;
    use std::io::Write;

    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(raw_image).unwrap();
    let compressed = encoder.finish().unwrap();
    let b64 = BASE64_STANDARD.encode(&compressed);

    let json = format!(
        r#"{{
  "board_id": {board_id},
  "board_revision": 0,
  "version": "{version}",
  "summary": "ArduCopter Test",
  "image_size": {},
  "image": "{b64}"
}}"#,
        raw_image.len()
    );

    ApjFile::parse(&json).unwrap()
}

#[tokio::test]
async fn test_unit_sync() {
    let (client_stream, server_stream) = duplex(1024);
    let (fake_bl, _) = FakeBootloader::spawn(server_stream, FakeBootloaderConfig::default());
    tokio::spawn(fake_bl.run());

    let mut client = BootloaderClient::new(client_stream);
    assert!(client.sync().await.is_ok());
}

#[tokio::test]
async fn test_unit_get_device() {
    let (client_stream, server_stream) = duplex(1024);
    let config = FakeBootloaderConfig {
        bl_rev: 5,
        board_id: 1016, // CubeOrange
        board_rev: 2,
        flash_size: 2097152,
        ..Default::default()
    };
    let (fake_bl, _) = FakeBootloader::spawn(server_stream, config);
    tokio::spawn(fake_bl.run());

    let mut client = BootloaderClient::new(client_stream);
    assert_eq!(client.get_device(INFO_BL_REV).await.unwrap(), 5);
    assert_eq!(client.get_device(INFO_BOARD_ID).await.unwrap(), 1016);
    assert_eq!(client.get_device(INFO_BOARD_REV).await.unwrap(), 2);
    assert_eq!(client.get_device(INFO_FLASH_SIZE).await.unwrap(), 2097152);
}

#[tokio::test]
async fn test_unit_chip_erase() {
    let (client_stream, server_stream) = duplex(1024);
    let (fake_bl, state) = FakeBootloader::spawn(server_stream, FakeBootloaderConfig::default());
    tokio::spawn(fake_bl.run());

    let mut client = BootloaderClient::new(client_stream);
    assert!(client.chip_erase().await.is_ok());
    assert!(state.lock().await.erased);
}

#[tokio::test]
async fn test_unit_program_all_chunks_received_bytes_equal_image() {
    let (client_stream, server_stream) = duplex(4096);
    let (fake_bl, state) = FakeBootloader::spawn(server_stream, FakeBootloaderConfig::default());
    tokio::spawn(fake_bl.run());

    let mut client = BootloaderClient::new(client_stream);
    assert!(client.sync().await.is_ok());

    // Create 600 bytes of patterned image (more than 2 chunks of 252 bytes)
    let mut test_image = Vec::new();
    for i in 0..600 {
        test_image.push((i % 256) as u8);
    }
    // Pad to multiple of 4
    while !test_image.len().is_multiple_of(4) {
        test_image.push(0xFF);
    }

    // Program in chunks of 252
    for chunk in test_image.chunks(MAX_PROG_CHUNK_SIZE) {
        client.prog_multi(chunk).await.unwrap();
    }

    let received = state.lock().await.programmed_bytes.clone();
    assert_eq!(received, test_image);
}

#[tokio::test]
async fn test_unit_flash_crc_match_reboots() {
    let (client_stream, server_stream) = duplex(4096);
    let (fake_bl, state) = FakeBootloader::spawn(server_stream, FakeBootloaderConfig::default());
    tokio::spawn(fake_bl.run());

    let client = BootloaderClient::new(client_stream);
    let apj = build_test_apj(9, "4.5.7", b"Firmware bytes for valid CRC test.");

    let mut events = Vec::new();
    let res = flash_firmware(client, &apj, |ev| events.push(ev)).await;

    assert!(res.is_ok());
    assert!(state.lock().await.rebooted);
    assert_eq!(events.last(), Some(&FirmwareProgress::Done));
}

#[tokio::test]
async fn test_unit_flash_crc_mismatch_fails() {
    let (client_stream, server_stream) = duplex(4096);
    let config = FakeBootloaderConfig {
        corrupt_crc: true,
        ..Default::default()
    };
    let (fake_bl, state) = FakeBootloader::spawn(server_stream, config);
    tokio::spawn(fake_bl.run());

    let client = BootloaderClient::new(client_stream);
    let apj = build_test_apj(9, "4.5.7", b"Firmware bytes where CRC will fail.");

    let mut events = Vec::new();
    let res = flash_firmware(client, &apj, |ev| events.push(ev)).await;

    assert!(matches!(res, Err(FirmwareError::CrcMismatch { .. })));
    // Should NOT have rebooted
    assert!(!state.lock().await.rebooted);
    // Erase was done
    assert!(state.lock().await.erased);

    // Last event must report failure mentioning bootloader note
    let last_ev = events.last().unwrap();
    if let FirmwareProgress::Failed { reason } = last_ev {
        assert!(
            reason.contains("Kart bootloader'da kaldı; tekrar yükleyebilirsiniz"),
            "reason did not contain expected note: {reason}"
        );
    } else {
        panic!("expected Failed event, got {last_ev:?}");
    }
}

#[tokio::test]
async fn test_unit_board_id_mismatch_refused_before_erase() {
    let (client_stream, server_stream) = duplex(1024);
    let config = FakeBootloaderConfig {
        board_id: 1016, // Hardware is CubeOrange
        ..Default::default()
    };
    let (fake_bl, state) = FakeBootloader::spawn(server_stream, config);
    tokio::spawn(fake_bl.run());

    let client = BootloaderClient::new(client_stream);
    // APJ is for Pixhawk1 (9)
    let apj = build_test_apj(9, "4.5.7", b"Some firmware bytes.");

    let mut events = Vec::new();
    let res = flash_firmware(client, &apj, |ev| events.push(ev)).await;

    assert!(matches!(res, Err(FirmwareError::BoardIdMismatch { .. })));
    // Erase MUST NOT have been called!
    assert!(!state.lock().await.erased);
    assert!(!state.lock().await.rebooted);
}

#[tokio::test]
async fn test_unit_image_too_large_refused() {
    let (client_stream, server_stream) = duplex(1024);
    let config = FakeBootloaderConfig {
        flash_size: 64, // Very small flash size
        ..Default::default()
    };
    let (fake_bl, state) = FakeBootloader::spawn(server_stream, config);
    tokio::spawn(fake_bl.run());

    let client = BootloaderClient::new(client_stream);
    // APJ image size is 120 bytes (> 64)
    let large_image = vec![0xAA; 120];
    let apj = build_test_apj(9, "4.5.7", &large_image);

    let mut events = Vec::new();
    let res = flash_firmware(client, &apj, |ev| events.push(ev)).await;

    assert!(matches!(res, Err(FirmwareError::ImageTooLarge { .. })));
    // Erase MUST NOT have been called!
    assert!(!state.lock().await.erased);
}

#[test]
fn test_unit_apj_decode_synthetic() {
    let test_bytes = b"Decoded synthetic APJ test binary content!";
    let apj = build_test_apj(42, "1.2.3", test_bytes);

    assert_eq!(apj.board_id, 42);
    assert_eq!(apj.version.as_deref(), Some("1.2.3"));
    assert_eq!(apj.image_size as usize, test_bytes.len());
    assert_eq!(apj.image_bytes, test_bytes);
}

#[test]
fn test_unit_manifest_filter_synthetic() {
    let synthetic_json = r#"{
  "firmware": [
    {
      "board_id": 9,
      "vehicletype": "Copter",
      "format": "apj",
      "url": "https://firmware.ardupilot.org/Copter/stable/copter.apj",
      "mav-firmware-version": "4.5.7",
      "mav-firmware-version-type": "OFFICIAL",
      "platform": "Pixhawk1",
      "git_sha": "abc1234"
    },
    {
      "board_id": 9,
      "vehicletype": "Copter",
      "format": "apj",
      "url": "https://firmware.ardupilot.org/Copter/beta/copter.apj",
      "mav-firmware-version": "4.6.0-beta",
      "mav-firmware-version-type": "BETA",
      "platform": "Pixhawk1"
    },
    {
      "board_id": 9,
      "vehicletype": "Copter",
      "format": "apj",
      "url": "https://firmware.ardupilot.org/Copter/latest/copter.apj",
      "mav-firmware-version": "4.6.0-dev",
      "mav-firmware-version-type": "DEV",
      "platform": "Pixhawk1"
    },
    {
      "board_id": 9,
      "vehicletype": "Rover",
      "format": "apj",
      "url": "https://firmware.ardupilot.org/Rover/stable/rover.apj",
      "mav-firmware-version-type": "OFFICIAL"
    },
    {
      "board_id": 9,
      "vehicletype": "Copter",
      "format": "bin",
      "url": "https://firmware.ardupilot.org/Copter/stable/copter.bin",
      "mav-firmware-version-type": "OFFICIAL"
    }
  ]
}"#;

    let items = parse_and_filter_json(synthetic_json, Some(9)).unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].release_type, FirmwareReleaseType::Official);
    assert_eq!(items[0].version, "4.5.7");
    assert_eq!(
        items[0].url,
        "https://firmware.ardupilot.org/Copter/stable/copter.apj"
    );
    assert_eq!(items[1].release_type, FirmwareReleaseType::Beta);
    assert_eq!(items[2].release_type, FirmwareReleaseType::Dev);
}
