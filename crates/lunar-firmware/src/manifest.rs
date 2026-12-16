//! ArduPilot firmware manifest fetching, caching, and filtering (SPEC §2.9).

use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::error::FirmwareError;

pub const MANIFEST_URL: &str = "https://firmware.ardupilot.org/manifest.json.gz";
const MAX_CACHE_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FirmwareReleaseType {
    Official,
    Beta,
    Dev,
}

impl FirmwareReleaseType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Official => lunar_core::lang::pick("Kararlı (Official)", "Stable (Official)"),
            Self::Beta => "Beta",
            Self::Dev => lunar_core::lang::pick("En Son (Dev)", "Latest (Dev)"),
        }
    }
}

/// Filtered firmware item ready for display and download.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestFirmware {
    pub version: String,
    pub release_type: FirmwareReleaseType,
    pub url: String,
    pub git_sha: Option<String>,
    pub board_id: u32,
    pub platform: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawManifest {
    #[serde(default)]
    firmware: Vec<RawItem>,
}

#[derive(Debug, Deserialize)]
struct RawItem {
    board_id: Option<u32>,
    #[serde(default)]
    vehicletype: Option<String>,
    #[serde(default)]
    format: Option<String>,
    url: Option<String>,
    #[serde(default)]
    platform: Option<String>,
    #[serde(default)]
    git_sha: Option<String>,
    #[serde(
        default,
        alias = "mav-firmware-version",
        alias = "mav_firmware_version",
        alias = "version"
    )]
    version: Option<String>,
    #[serde(
        default,
        alias = "mav-firmware-version-type",
        alias = "mav_firmware_version_type",
        alias = "release_type",
        alias = "release-type"
    )]
    version_type: Option<String>,
}

/// Helper to get the standard cache path: `~/.lunaruav/firmware/manifest.json.gz`.
pub fn default_manifest_cache_path() -> PathBuf {
    let base = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join(".lunaruav")
        .join("firmware")
        .join("manifest.json.gz")
}

/// Parse release type from string (OFFICIAL/STABLE -> Official, BETA -> Beta, DEV/LATEST -> Dev).
pub fn parse_release_type(raw: &str) -> Option<FirmwareReleaseType> {
    let upper = raw.to_ascii_uppercase();
    if upper.contains("OFFICIAL") || upper.contains("STABLE") {
        Some(FirmwareReleaseType::Official)
    } else if upper.contains("BETA") {
        Some(FirmwareReleaseType::Beta)
    } else if upper.contains("DEV") || upper.contains("LATEST") {
        Some(FirmwareReleaseType::Dev)
    } else {
        None
    }
}

/// Numeric key for a dotted version like `4.7.2` (non-numeric parts count as 0).
fn version_key(v: &str) -> Vec<u32> {
    v.split(['.', '-'])
        .map(|p| p.trim().parse::<u32>().unwrap_or(0))
        .collect()
}

/// Decompress raw `.gz` bytes and filter items for the given board.
pub fn parse_and_filter_manifest(
    gz_bytes: &[u8],
    board_id: Option<u32>,
) -> Result<Vec<ManifestFirmware>, FirmwareError> {
    let mut decoder = flate2::read::GzDecoder::new(gz_bytes);
    let mut json_str = String::new();
    decoder.read_to_string(&mut json_str).map_err(|e| {
        FirmwareError::ManifestError(format!(
            "{}: {e}",
            lunar_core::lang::pick("Gzip açma hatası", "Gzip decompression error")
        ))
    })?;

    parse_and_filter_json(&json_str, board_id)
}

/// Filter parsed JSON string: `vehicletype == "Copter"`, `format == "apj"`, `board_id == <board>`,
/// release type OFFICIAL / BETA / DEV.
pub fn parse_and_filter_json(
    json_str: &str,
    board_id: Option<u32>,
) -> Result<Vec<ManifestFirmware>, FirmwareError> {
    let manifest: RawManifest = serde_json::from_str(json_str).map_err(|e| {
        FirmwareError::ManifestError(format!(
            "{}: {e}",
            lunar_core::lang::pick("JSON ayrıştırma hatası", "JSON parse error")
        ))
    })?;

    let mut out = Vec::new();
    for item in manifest.firmware {
        let Some(b_id) = item.board_id else { continue };
        if let Some(target) = board_id
            && b_id != target
        {
            continue;
        }

        let is_copter = item
            .vehicletype
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case("Copter"));
        if !is_copter {
            continue;
        }

        let is_apj = item
            .format
            .as_deref()
            .is_some_and(|f| f.eq_ignore_ascii_case("apj"));
        if !is_apj {
            continue;
        }

        let Some(url) = item.url.filter(|u| !u.trim().is_empty()) else {
            continue;
        };
        // Multirotor ArduCopter only: skip traditional-heli and simulation-on-hardware builds.
        if url.contains("-heli") || url.contains("SimOnHardWare") {
            continue;
        }

        let Some(rel_type) = item.version_type.as_deref().and_then(parse_release_type) else {
            continue;
        };

        let version = item
            .version
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| rel_type.as_str().to_string());

        out.push(ManifestFirmware {
            version,
            release_type: rel_type,
            url,
            git_sha: item.git_sha,
            board_id: b_id,
            platform: item.platform,
        });
    }

    // Sort: Official first, then Beta, then Dev
    // Official first, then Beta, then Dev; newest version first inside each group (the
    // manifest also lists old `stable-4.0.x` builds, which must not become the default).
    out.sort_by(|a, b| {
        let rank = |f: &ManifestFirmware| match f.release_type {
            FirmwareReleaseType::Official => 0,
            FirmwareReleaseType::Beta => 1,
            FirmwareReleaseType::Dev => 2,
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| version_key(&b.version).cmp(&version_key(&a.version)))
            .then_with(|| a.url.len().cmp(&b.url.len()))
    });

    Ok(out)
}

/// Fetch the manifest: loads from cache if ≤ 24 h old; otherwise downloads, saving to cache.
/// Falls back to cache if offline.
pub async fn fetch_manifest_gz(cache_path: &Path) -> Result<Vec<u8>, FirmwareError> {
    let is_fresh = if let Ok(meta) = std::fs::metadata(cache_path) {
        if let Ok(modified) = meta.modified() {
            SystemTime::now()
                .duration_since(modified)
                .map(|age| age <= MAX_CACHE_AGE)
                .unwrap_or(false)
        } else {
            false
        }
    } else {
        false
    };

    if is_fresh && let Ok(bytes) = std::fs::read(cache_path) {
        tracing::info!(path = %cache_path.display(), "using fresh cached manifest");
        return Ok(bytes);
    }

    // Attempt download
    tracing::info!(url = MANIFEST_URL, "downloading manifest");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| {
            FirmwareError::ManifestError(format!(
                "{}: {e}",
                lunar_core::lang::pick("HTTP istemci hatası", "HTTP client error")
            ))
        })?;

    match client.get(MANIFEST_URL).send().await {
        Ok(resp) if resp.status().is_success() => {
            match resp.bytes().await {
                Ok(bytes) => {
                    let slice = bytes.to_vec();
                    // Save to cache
                    if let Some(parent) = cache_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if let Err(err) = std::fs::write(cache_path, &slice) {
                        tracing::warn!(%err, "could not write manifest cache");
                    }
                    return Ok(slice);
                }
                Err(err) => {
                    tracing::warn!(%err, "could not read manifest bytes from response");
                }
            }
        }
        Ok(resp) => {
            tracing::warn!(status = %resp.status(), "manifest download received non-200");
        }
        Err(err) => {
            tracing::warn!(%err, "manifest download failed");
        }
    }

    // Fallback to cache (offline mode)
    if let Ok(bytes) = std::fs::read(cache_path) {
        tracing::info!(
            path = %cache_path.display(),
            "manifest download failed; using existing cache"
        );
        return Ok(bytes);
    }

    Err(FirmwareError::ManifestError(
        lunar_core::lang::pick(
            "Manifest indirilemedi ve çevrimdışı önbellek bulunamadı",
            "Could not download manifest and no offline cache found",
        )
        .to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_filter_manifest_json() {
        let json = r#"{
  "firmware": [
    {
      "board_id": 9,
      "vehicletype": "Copter",
      "format": "apj",
      "url": "https://firmware.ardupilot.org/Copter/stable/Pixhawk1/copter.apj",
      "platform": "Pixhawk1",
      "git_sha": "12345678",
      "mav-firmware-version": "4.5.7",
      "mav-firmware-version-type": "OFFICIAL"
    },
    {
      "board_id": 9,
      "vehicletype": "Copter",
      "format": "apj",
      "url": "https://firmware.ardupilot.org/Copter/beta/Pixhawk1/copter.apj",
      "platform": "Pixhawk1",
      "git_sha": "abcdef",
      "mav-firmware-version": "4.6.0-beta1",
      "mav-firmware-version-type": "BETA"
    },
    {
      "board_id": 9,
      "vehicletype": "Copter",
      "format": "apj",
      "url": "https://firmware.ardupilot.org/Copter/latest/Pixhawk1/copter.apj",
      "platform": "Pixhawk1",
      "git_sha": "999999",
      "mav-firmware-version": "4.6.0-dev",
      "mav-firmware-version-type": "DEV"
    },
    {
      "board_id": 9,
      "vehicletype": "Plane",
      "format": "apj",
      "url": "https://firmware.ardupilot.org/Plane/stable/Pixhawk1/plane.apj",
      "mav-firmware-version-type": "OFFICIAL"
    },
    {
      "board_id": 9,
      "vehicletype": "Copter",
      "format": "hex",
      "url": "https://firmware.ardupilot.org/Copter/stable/Pixhawk1/copter.hex",
      "mav-firmware-version-type": "OFFICIAL"
    },
    {
      "board_id": 1016,
      "vehicletype": "Copter",
      "format": "apj",
      "url": "https://firmware.ardupilot.org/Copter/stable/CubeOrange/copter.apj",
      "platform": "CubeOrange",
      "mav-firmware-version-type": "OFFICIAL"
    }
  ]
}"#;

        // Filter board 9
        let results = parse_and_filter_json(json, Some(9)).unwrap();
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].release_type, FirmwareReleaseType::Official);
        assert_eq!(results[0].version, "4.5.7");
        assert_eq!(results[1].release_type, FirmwareReleaseType::Beta);
        assert_eq!(results[2].release_type, FirmwareReleaseType::Dev);

        // Filter board 1016
        let cube_results = parse_and_filter_json(json, Some(1016)).unwrap();
        assert_eq!(cube_results.len(), 1);
        assert_eq!(cube_results[0].platform.as_deref(), Some("CubeOrange"));
    }
}
