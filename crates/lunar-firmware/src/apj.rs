//! APJ firmware file parsing (SPEC §2.9).
//!
//! An `.apj` file is JSON packaging the firmware binary (base64-encoded, zlib-compressed),
//! metadata, and target board ID.

use base64::prelude::*;
use serde::Deserialize;
use std::io::Read;
use std::path::Path;

use crate::error::FirmwareError;

#[derive(Debug, Deserialize)]
struct RawApj {
    board_id: u32,
    #[serde(default)]
    board_revision: Option<u32>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    git_identity: Option<String>,
    image_size: u32,
    image: String,
    #[serde(default)]
    extf_image: Option<serde_json::Value>,
    /// Real apj files always carry extf_image (zlib of nothing); this size says whether
    /// there is actually external-flash content.
    #[serde(default)]
    extf_image_size: Option<u64>,
}

/// Parsed ArduPilot `.apj` firmware package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApjFile {
    pub board_id: u32,
    pub board_revision: Option<u32>,
    pub version: Option<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub git_identity: Option<String>,
    pub image_size: u32,
    pub image_bytes: Vec<u8>,
}

impl ApjFile {
    /// Parse an `.apj` JSON string.
    pub fn parse(json_str: &str) -> Result<Self, FirmwareError> {
        let raw: RawApj = serde_json::from_str(json_str).map_err(|e| {
            FirmwareError::InvalidApj(format!(
                "{}: {e}",
                lunar_core::lang::pick("JSON ayrıştırma hatası", "JSON parse error")
            ))
        })?;

        // Refuse external flash images for now
        let declared_extf = raw.extf_image_size;
        if let Some(ref extf) = raw
            .extf_image
            .as_ref()
            .filter(|_| declared_extf.is_none_or(|n| n > 0))
        {
            let has_extf = match extf {
                serde_json::Value::Null => false,
                serde_json::Value::String(s) => !s.trim().is_empty(),
                serde_json::Value::Array(a) => !a.is_empty(),
                _ => true,
            };
            if has_extf {
                return Err(FirmwareError::ExternalFlashNotSupported);
            }
        }

        // Base64 decode
        let clean_b64: String = raw.image.chars().filter(|c| !c.is_whitespace()).collect();
        let compressed = BASE64_STANDARD.decode(&clean_b64).map_err(|e| {
            FirmwareError::InvalidApj(format!(
                "{}: {e}",
                lunar_core::lang::pick("Base64 çözme hatası", "Base64 decode error")
            ))
        })?;

        // Zlib decompress
        let mut decoder = flate2::read::ZlibDecoder::new(&compressed[..]);
        let mut image_bytes = Vec::new();
        decoder.read_to_end(&mut image_bytes).map_err(|e| {
            FirmwareError::InvalidApj(format!(
                "{}: {e}",
                lunar_core::lang::pick("Zlib açma hatası", "Zlib decompression error")
            ))
        })?;

        // Verify image size
        if image_bytes.len() as u32 != raw.image_size {
            return Err(FirmwareError::ImageSizeMismatch {
                declared: raw.image_size,
                actual: image_bytes.len(),
            });
        }

        Ok(Self {
            board_id: raw.board_id,
            board_revision: raw.board_revision,
            version: raw.version,
            summary: raw.summary,
            description: raw.description,
            git_identity: raw.git_identity,
            image_size: raw.image_size,
            image_bytes,
        })
    }

    /// Read and parse an `.apj` file from the filesystem.
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, FirmwareError> {
        let content = std::fs::read_to_string(path)?;
        Self::parse(&content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    pub fn create_synthetic_apj(
        board_id: u32,
        version: &str,
        raw_bytes: &[u8],
        extf: Option<&str>,
    ) -> String {
        // Zlib compress raw_bytes
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(raw_bytes).unwrap();
        let compressed = encoder.finish().unwrap();
        let b64 = BASE64_STANDARD.encode(&compressed);

        let extf_json = match extf {
            Some(s) => format!("\"{}\"", s),
            None => "null".to_string(),
        };

        format!(
            r#"{{
  "board_id": {board_id},
  "board_revision": 0,
  "version": "{version}",
  "summary": "ArduCopter test",
  "description": "Test build",
  "git_identity": "abcdef0123",
  "image_size": {},
  "image": "{b64}",
  "extf_image": {extf_json}
}}"#,
            raw_bytes.len()
        )
    }

    #[test]
    fn test_parse_valid_apj() {
        let fake_bin = b"Hello, ArduPilot Bootloader! Synthetic image content.";
        let json = create_synthetic_apj(9, "4.5.7", fake_bin, None);

        let apj = ApjFile::parse(&json).unwrap();
        assert_eq!(apj.board_id, 9);
        assert_eq!(apj.version.as_deref(), Some("4.5.7"));
        assert_eq!(apj.image_size as usize, fake_bin.len());
        assert_eq!(apj.image_bytes, fake_bin);
    }

    #[test]
    fn test_parse_refuses_extf_image() {
        let fake_bin = b"Firmware with external flash";
        let json = create_synthetic_apj(9, "4.5.7", fake_bin, Some("base64_extf_payload"));

        let res = ApjFile::parse(&json);
        assert!(matches!(res, Err(FirmwareError::ExternalFlashNotSupported)));
    }

    #[test]
    fn test_parse_size_mismatch() {
        let fake_bin = b"Actual binary bytes";
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(fake_bin).unwrap();
        let b64 = BASE64_STANDARD.encode(encoder.finish().unwrap());

        // Declare wrong image_size
        let json = format!(
            r#"{{
  "board_id": 9,
  "image_size": 99999,
  "image": "{b64}"
}}"#
        );

        let res = ApjFile::parse(&json);
        assert!(matches!(res, Err(FirmwareError::ImageSizeMismatch { .. })));
    }
}
