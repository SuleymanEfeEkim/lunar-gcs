//! GitHub release update checker for Lunar GCS.
//!
//! Queries the GitHub Releases API (`User-Agent: LunarGCS/<version>`, no other
//! identifying data), parses semver-like release tags (`vX.Y.Z[-pre]`), and
//! returns metadata for the newest qualifying release without auto-installing.

use std::cmp::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// GitHub Releases API endpoint for Lunar GCS.
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/SuleymanEfeEkim/lunar-gcs/releases?per_page=10";

/// Minimum interval between automatic startup update checks (24 hours).
/// Only release pages of this repository are ever opened in the browser.
pub const RELEASES_PAGE_PREFIX: &str = "https://github.com/SuleymanEfeEkim/lunar-gcs/releases/";

pub const UPDATE_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

/// HTTP request timeout for release checks.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Errors produced while checking for application updates.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("GitHub API returned HTTP {0}")]
    Status(u16),
    #[error("Invalid release JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Invalid version string: {0}")]
    InvalidVersion(String),
}

/// Downloadable release asset metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

/// Information about a newer available release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes_md: String,
    pub html_url: String,
    pub assets: Vec<UpdateAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreId {
    Num(u64),
    Str(String),
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Num(_), Self::Str(_)) => Ordering::Less,
            (Self::Str(_), Self::Num(_)) => Ordering::Greater,
            (Self::Str(a), Self::Str(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Semver {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PreId>,
    normalized: String,
}

impl Ord for Semver {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)) {
            Ordering::Equal => match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.prerelease.cmp(&other.prerelease),
            },
            ord => ord,
        }
    }
}

impl PartialOrd for Semver {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_semver(raw: &str) -> Option<Semver> {
    let trimmed = raw.trim();
    let no_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let no_build = no_v.split_once('+').map_or(no_v, |(before, _)| before);
    let (core_str, pre_opt) = match no_build.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (no_build, None),
    };

    let mut core_parts = core_str.split('.');
    let major: u64 = core_parts.next()?.parse().ok()?;
    let minor: u64 = core_parts.next()?.parse().ok()?;
    let patch: u64 = core_parts.next()?.parse().ok()?;
    if core_parts.next().is_some() {
        return None;
    }

    let mut prerelease = Vec::new();
    let normalized = if let Some(pre_str) = pre_opt {
        if pre_str.is_empty() {
            return None;
        }
        for part in pre_str.split('.') {
            if part.is_empty() {
                return None;
            }
            if part.bytes().all(|b| b.is_ascii_digit())
                && let Ok(n) = part.parse::<u64>()
            {
                prerelease.push(PreId::Num(n));
            } else {
                prerelease.push(PreId::Str(part.to_string()));
            }
        }
        format!("{major}.{minor}.{patch}-{pre_str}")
    } else {
        format!("{major}.{minor}.{patch}")
    };

    Some(Semver {
        major,
        minor,
        patch,
        prerelease,
        normalized,
    })
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Parses a GitHub Releases API JSON array and selects the newest qualifying release
/// strictly greater than `current`.
pub fn parse_releases_and_select(
    json_str: &str,
    current: &str,
    include_prereleases: bool,
) -> Result<Option<UpdateInfo>, UpdateError> {
    let current_ver =
        parse_semver(current).ok_or_else(|| UpdateError::InvalidVersion(current.to_string()))?;

    let releases: Vec<GitHubRelease> = serde_json::from_str(json_str)?;

    let mut best: Option<(Semver, UpdateInfo)> = None;
    for rel in releases {
        if rel.draft {
            continue;
        }
        let Some(ver) = parse_semver(&rel.tag_name) else {
            continue;
        };
        let is_pre = rel.prerelease || !ver.prerelease.is_empty();
        if is_pre && !include_prereleases {
            continue;
        }
        if ver <= current_ver {
            continue;
        }

        let replace = match &best {
            None => true,
            Some((best_ver, _)) => ver > *best_ver,
        };
        if replace {
            let info = UpdateInfo {
                version: ver.normalized.clone(),
                notes_md: rel.body.unwrap_or_default(),
                html_url: if rel.html_url.starts_with(RELEASES_PAGE_PREFIX) {
                    rel.html_url
                } else {
                    RELEASES_PAGE_PREFIX.trim_end_matches('/').to_string()
                },
                assets: rel
                    .assets
                    .into_iter()
                    .map(|a| UpdateAsset {
                        name: a.name,
                        url: a.browser_download_url,
                        size: a.size,
                    })
                    .collect(),
            };
            best = Some((ver, info));
        }
    }

    Ok(best.map(|(_, info)| info))
}

/// Queries GitHub Releases for a newer version than `current` (pre-releases included).
#[allow(dead_code)]
pub async fn check_latest(current: &str) -> Result<Option<UpdateInfo>, UpdateError> {
    check_latest_with_prereleases(current, true).await
}

/// Queries GitHub Releases for a newer version than `current`, optionally filtering pre-releases.
pub async fn check_latest_with_prereleases(
    current: &str,
    include_prereleases: bool,
) -> Result<Option<UpdateInfo>, UpdateError> {
    let current_ver =
        parse_semver(current).ok_or_else(|| UpdateError::InvalidVersion(current.to_string()))?;

    let user_agent = format!("LunarGCS/{}", current_ver.normalized);
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()?;

    let resp = client
        .get(RELEASES_API_URL)
        .header(reqwest::header::USER_AGENT, user_agent)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await?;

    let status = resp.status();
    if !status.is_success() {
        return Err(UpdateError::Status(status.as_u16()));
    }

    let body = resp.text().await?;
    parse_releases_and_select(&body, current, include_prereleases)
}

/// Returns `true` when an automatic startup update check should run.
pub fn should_auto_check(
    check_updates: bool,
    last_check_epoch_s: Option<u64>,
    now_epoch_s: u64,
) -> bool {
    if !check_updates {
        return false;
    }
    match last_check_epoch_s {
        None => true,
        Some(prev) => now_epoch_s.saturating_sub(prev) >= UPDATE_CHECK_INTERVAL_SECS,
    }
}

/// Current Unix epoch time in seconds.
pub fn current_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_RELEASES: &str = r#"[
        {
            "tag_name": "v0.3.0-draft",
            "draft": true,
            "prerelease": false,
            "body": "Draft notes",
            "html_url": "https://github.com/SuleymanEfeEkim/lunar-gcs/releases/tag/v0.3.0-draft",
            "assets": []
        },
        {
            "tag_name": "v0.2.1-alpha.10",
            "draft": false,
            "prerelease": true,
            "body": "Alpha 10 fixes",
            "html_url": "https://github.com/SuleymanEfeEkim/lunar-gcs/releases/tag/v0.2.1-alpha.10",
            "assets": [
                {
                    "name": "LunarGCS-0.2.1-alpha.10-setup.exe",
                    "browser_download_url": "https://example.invalid/setup.exe",
                    "size": 12345678
                }
            ]
        },
        {
            "tag_name": "v0.2.1-alpha.2",
            "draft": false,
            "prerelease": true,
            "body": "Alpha 2",
            "html_url": "https://github.com/SuleymanEfeEkim/lunar-gcs/releases/tag/v0.2.1-alpha.2",
            "assets": []
        },
        {
            "tag_name": "v0.2.0",
            "draft": false,
            "prerelease": false,
            "body": "Stable 0.2.0 notes",
            "html_url": "https://github.com/SuleymanEfeEkim/lunar-gcs/releases/tag/v0.2.0",
            "assets": [
                {
                    "name": "LunarGCS-0.2.0-x86_64.AppImage",
                    "browser_download_url": "https://example.invalid/appimage",
                    "size": 42000000
                }
            ]
        },
        {
            "tag_name": "nightly",
            "draft": false,
            "prerelease": false,
            "body": null,
            "html_url": "https://github.com/SuleymanEfeEkim/lunar-gcs/releases/tag/nightly",
            "assets": []
        },
        {
            "tag_name": "v0.1.0",
            "draft": false,
            "prerelease": false,
            "body": "Initial release",
            "html_url": "https://github.com/SuleymanEfeEkim/lunar-gcs/releases/tag/v0.1.0",
            "assets": []
        }
    ]"#;

    #[test]
    fn test_selects_newest_stable_when_prereleases_disabled() {
        let res = parse_releases_and_select(FIXTURE_RELEASES, "0.1.0", false)
            .expect("fixture json should parse")
            .expect("0.2.0 should be selected");
        assert_eq!(res.version, "0.2.0");
        assert_eq!(res.notes_md, "Stable 0.2.0 notes");
        assert_eq!(
            res.html_url,
            "https://github.com/SuleymanEfeEkim/lunar-gcs/releases/tag/v0.2.0"
        );
        assert_eq!(res.assets.len(), 1);
        assert_eq!(res.assets[0].name, "LunarGCS-0.2.0-x86_64.AppImage");
        assert_eq!(res.assets[0].size, 42_000_000);
    }

    #[test]
    fn test_selects_newest_prerelease_when_enabled() {
        let res = parse_releases_and_select(FIXTURE_RELEASES, "0.1.0", true)
            .expect("fixture json should parse")
            .expect("0.2.1-alpha.10 should be selected");
        assert_eq!(res.version, "0.2.1-alpha.10");
        assert_eq!(res.notes_md, "Alpha 10 fixes");
        assert_eq!(res.assets.len(), 1);
        assert_eq!(res.assets[0].name, "LunarGCS-0.2.1-alpha.10-setup.exe");
    }

    #[test]
    fn test_returns_none_when_already_up_to_date() {
        let res = parse_releases_and_select(FIXTURE_RELEASES, "0.2.0", false)
            .expect("fixture json should parse");
        assert!(res.is_none());

        let res_pre = parse_releases_and_select(FIXTURE_RELEASES, "0.2.1-alpha.10", true)
            .expect("fixture json should parse");
        assert!(res_pre.is_none());
    }

    #[test]
    fn test_prerelease_vs_stable_ordering() {
        let json = r#"[
            {
                "tag_name": "v0.2.0-rc.1",
                "draft": false,
                "prerelease": false,
                "body": "RC1",
                "html_url": "https://example.invalid/rc1",
                "assets": []
            },
            {
                "tag_name": "v0.2.0",
                "draft": false,
                "prerelease": false,
                "body": null,
                "html_url": "https://example.invalid/stable",
                "assets": []
            }
        ]"#;
        // Stable 0.2.0 > 0.2.0-rc.1
        let from_rc = parse_releases_and_select(json, "0.2.0-rc.1", true)
            .unwrap()
            .unwrap();
        assert_eq!(from_rc.version, "0.2.0");
        assert_eq!(from_rc.notes_md, "");

        // Even with prereleases disabled, tag `v0.2.0-rc.1` is filtered by its `-rc.1` suffix
        let only_stable = r#"[{"tag_name":"v0.2.0-rc.1","draft":false,"prerelease":false,"html_url":"https://example.invalid"}]"#;
        assert!(
            parse_releases_and_select(only_stable, "0.1.0", false)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn test_invalid_current_version_returns_error() {
        let err = parse_releases_and_select("[]", "not-a-version", true).unwrap_err();
        assert!(matches!(err, UpdateError::InvalidVersion(_)));
    }

    #[test]
    fn test_should_auto_check_interval() {
        let day = UPDATE_CHECK_INTERVAL_SECS;
        assert!(!should_auto_check(false, None, 1_000_000));
        assert!(should_auto_check(true, None, 1_000_000));
        assert!(!should_auto_check(
            true,
            Some(1_000_000),
            1_000_000 + day - 1
        ));
        assert!(should_auto_check(true, Some(1_000_000), 1_000_000 + day));
        assert!(should_auto_check(
            true,
            Some(1_000_000),
            1_000_000 + day + 500
        ));
        assert!(!should_auto_check(true, Some(2_000_000), 1_000_000));
    }
}
