//! LunarUAV firmware flashing library for ArduPilot / PX4 bootloaders (Stage 9, SPEC §2.9).

pub mod apj;
pub mod detection;
pub mod error;
pub mod flasher;
pub mod manifest;
pub mod protocol;

#[cfg(test)]
mod tests;

pub use apj::ApjFile;
pub use error::FirmwareError;
pub use flasher::{
    FirmwareProgress, flash_firmware, flash_to_port, load_apj, open_bootloader_serial,
};
pub use manifest::{
    FirmwareReleaseType, ManifestFirmware, parse_and_filter_json, parse_and_filter_manifest,
};
pub use protocol::{
    BootloaderClient, BootloaderPort, INFO_BL_REV, INFO_BOARD_ID, INFO_BOARD_REV, INFO_FLASH_SIZE,
    calculate_padded_crc,
};
