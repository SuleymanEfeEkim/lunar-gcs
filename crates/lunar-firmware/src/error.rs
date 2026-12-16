//! Error types for firmware operations.

#[derive(Debug)]
pub enum FirmwareError {
    Io(std::io::Error),
    Serial(String),
    SyncFailed,
    InvalidResponse {
        expected: u8,
        got: u8,
    },
    UnsupportedBootloaderRev(u32),
    BoardIdMismatch {
        file_id: u32,
        device_id: u32,
    },
    ImageTooLarge {
        image_size: u32,
        flash_size: u32,
    },
    CrcMismatch {
        expected: u32,
        actual: u32,
        stays_in_bootloader: bool,
    },
    ExternalFlashNotSupported,
    ImageSizeMismatch {
        declared: u32,
        actual: usize,
    },
    InvalidApj(String),
    ManifestError(String),
    Timeout(String),
    DeviceFailed(String),
    NoBootloaderFound,
    ArmedRefusal,
    NonUsbRefusal,
}

impl std::fmt::Display for FirmwareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use lunar_core::lang::{describe_io_error, is_english, pick};
        match self {
            Self::Io(e) => write!(
                f,
                "{}: {}",
                pick("Giriş/çıkış hatası", "I/O error"),
                describe_io_error(e)
            ),
            Self::Serial(s) => write!(f, "{}: {s}", pick("Seri port hatası", "Serial port error")),
            Self::SyncFailed => f.write_str(pick(
                "Bootloader ile senkronizasyon sağlanamadı",
                "Failed to synchronize with bootloader",
            )),
            Self::InvalidResponse { expected, got } => {
                if is_english() {
                    write!(
                        f,
                        "Invalid bootloader response: expected 0x{expected:02X}, got 0x{got:02X}"
                    )
                } else {
                    write!(
                        f,
                        "Geçersiz bootloader yanıtı: beklenen 0x{expected:02X}, alınan 0x{got:02X}"
                    )
                }
            }
            Self::UnsupportedBootloaderRev(rev) => {
                if is_english() {
                    write!(
                        f,
                        "Unsupported bootloader revision: {rev} (only 2-5 supported)"
                    )
                } else {
                    write!(
                        f,
                        "Desteklenmeyen bootloader sürümü: {rev} (sadece 2-5 arası desteklenir)"
                    )
                }
            }
            Self::BoardIdMismatch { file_id, device_id } => {
                if is_english() {
                    write!(f, "Board ID mismatch: file={file_id}, board={device_id}")
                } else {
                    write!(f, "Kart ID eşleşmiyor: dosya={file_id}, kart={device_id}")
                }
            }
            Self::ImageTooLarge {
                image_size,
                flash_size,
            } => {
                if is_english() {
                    write!(
                        f,
                        "Firmware size exceeds board flash memory: image={image_size}B, flash={flash_size}B"
                    )
                } else {
                    write!(
                        f,
                        "Firmware boyutu kartın flash hafızasını aşıyor: imaj={image_size}B, flash={flash_size}B"
                    )
                }
            }
            Self::CrcMismatch {
                expected,
                actual,
                stays_in_bootloader,
            } => {
                if is_english() {
                    let note = if *stays_in_bootloader {
                        " Board remained in bootloader; you can retry flashing."
                    } else {
                        ""
                    };
                    write!(
                        f,
                        "CRC verification failed: expected 0x{expected:08X}, got 0x{actual:08X}.{note}"
                    )
                } else {
                    let note = if *stays_in_bootloader {
                        " Kart bootloader'da kaldı; tekrar yükleyebilirsiniz."
                    } else {
                        ""
                    };
                    write!(
                        f,
                        "CRC doğrulama başarısız: beklenen 0x{expected:08X}, okunan 0x{actual:08X}.{note}"
                    )
                }
            }
            Self::ExternalFlashNotSupported => f.write_str(pick(
                "Harici flash imajı (extf_image) henüz desteklenmiyor",
                "External flash image (extf_image) is not supported yet",
            )),
            Self::ImageSizeMismatch { declared, actual } => {
                if is_english() {
                    write!(
                        f,
                        "Image size does not match declared size: declared={declared}, actual={actual}"
                    )
                } else {
                    write!(
                        f,
                        "İmaj boyutu beyan edilen ile eşleşmiyor: beyan={declared}, gerçek={actual}"
                    )
                }
            }
            Self::InvalidApj(s) => {
                write!(
                    f,
                    "{}: {s}",
                    pick("Geçersiz APJ dosyası", "Invalid APJ file")
                )
            }
            Self::ManifestError(s) => {
                write!(f, "{}: {s}", pick("Manifest hatası", "Manifest error"))
            }
            Self::Timeout(s) => write!(
                f,
                "{}: {s}",
                pick("İşlem zaman aşımına uğradı", "Operation timed out")
            ),
            Self::DeviceFailed(s) => {
                write!(f, "{}: {s}", pick("Cihaz hatası", "Device error"))
            }
            Self::NoBootloaderFound => f.write_str(pick(
                "Bootloader portu bulunamadı (15 saniye içinde kart algılanmadı)",
                "Bootloader port not found (no board detected within 15 seconds)",
            )),
            Self::ArmedRefusal => f.write_str(pick(
                "Araç arm durumundayken firmware yüklenemez",
                "Cannot flash firmware while the vehicle is armed",
            )),
            Self::NonUsbRefusal => f.write_str(pick(
                "Firmware yüklemek için kartı USB kablo ile bağlayın",
                "Connect the board with a USB cable to flash firmware",
            )),
        }
    }
}

impl std::error::Error for FirmwareError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for FirmwareError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}
