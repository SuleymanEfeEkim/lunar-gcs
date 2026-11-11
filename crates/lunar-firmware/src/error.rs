//! Error types for firmware operations.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum FirmwareError {
    #[error("Giriş/çıkış hatası: {0}")]
    Io(#[from] std::io::Error),

    #[error("Seri port hatası: {0}")]
    Serial(String),

    #[error("Bootloader ile senkronizasyon sağlanamadı")]
    SyncFailed,

    #[error("Geçersiz bootloader yanıtı: beklenen 0x{expected:02X}, alınan 0x{got:02X}")]
    InvalidResponse { expected: u8, got: u8 },

    #[error("Desteklenmeyen bootloader sürümü: {0} (sadece 2-5 arası desteklenir)")]
    UnsupportedBootloaderRev(u32),

    #[error("Kart ID eşleşmiyor: dosya={file_id}, kart={device_id}")]
    BoardIdMismatch { file_id: u32, device_id: u32 },

    #[error(
        "Firmware boyutu kartın flash hafızasını aşıyor: imaj={image_size}B, flash={flash_size}B"
    )]
    ImageTooLarge { image_size: u32, flash_size: u32 },

    #[error(
        "CRC doğrulama başarısız: beklenen 0x{expected:08X}, okunan 0x{actual:08X}.{}",
        if *.stays_in_bootloader { " Kart bootloader'da kaldı; tekrar yükleyebilirsiniz." } else { "" }
    )]
    CrcMismatch {
        expected: u32,
        actual: u32,
        stays_in_bootloader: bool,
    },

    #[error("Harici flash imajı (extf_image) henüz desteklenmiyor")]
    ExternalFlashNotSupported,

    #[error("İmaj boyutu beyan edilen ile eşleşmiyor: beyan={declared}, gerçek={actual}")]
    ImageSizeMismatch { declared: u32, actual: usize },

    #[error("Geçersiz APJ dosyası: {0}")]
    InvalidApj(String),

    #[error("Manifest hatası: {0}")]
    ManifestError(String),

    #[error("İşlem zaman aşımına uğradı: {0}")]
    Timeout(String),

    #[error("Cihaz hatası: {0}")]
    DeviceFailed(String),

    #[error("Bootloader portu bulunamadı (15 saniye içinde kart algılanmadı)")]
    NoBootloaderFound,

    #[error("Araç arm durumundayken firmware yüklenemez")]
    ArmedRefusal,

    #[error("Firmware yüklemek için kartı USB kablo ile bağlayın")]
    NonUsbRefusal,
}
