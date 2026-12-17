//! Plugin manifest parsing and validation (`plugin.toml`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("I/O error reading manifest: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML syntax error in manifest: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid plugin ID '{0}': must use lowercase letters, digits, '.', '-', or '_'")]
    InvalidId(String),
    #[error("invalid semver version '{0}': {1}")]
    InvalidVersion(String, semver::Error),
    #[error("invalid version requirement '{0}' for dependency '{1}': {2}")]
    InvalidVersionReq(String, String, semver::Error),
}

/// A parsed and validated `plugin.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PluginManifest {
    pub plugin: PluginMeta,
    #[serde(default)]
    pub dependencies: HashMap<String, DependencySpec>,
    #[serde(default)]
    pub requires: PluginRequires,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub entrypoint: Option<PluginEntrypoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginMeta {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum DependencySpec {
    Simple(String),
    Detailed {
        version: Option<String>,
        #[serde(default)]
        capability: Option<String>,
        #[serde(default)]
        optional: bool,
    },
}

impl DependencySpec {
    pub fn is_optional(&self) -> bool {
        match self {
            Self::Simple(_) => false,
            Self::Detailed { optional, .. } => *optional,
        }
    }

    pub fn version_req(&self) -> Option<&str> {
        match self {
            Self::Simple(v) => Some(v.as_str()),
            Self::Detailed { version, .. } => version.as_deref(),
        }
    }

    pub fn capability(&self) -> Option<&str> {
        match self {
            Self::Simple(_) => None,
            Self::Detailed { capability, .. } => capability.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginRequires {
    #[serde(default)]
    pub companion: bool,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginEntrypoint {
    #[serde(default)]
    pub bin: Option<String>,
    #[serde(default)]
    pub main_py: Option<String>,
    #[serde(default)]
    pub ui: Option<String>,
}

/// Optional `[settings]` manifest table declaring editable TOML files in the plugin's `data_dir`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginSettings {
    #[serde(default, deserialize_with = "deserialize_settings_files")]
    pub files: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ManifestSettingsOnly {
    #[serde(default)]
    settings: PluginSettings,
}

impl PluginSettings {
    /// Parses only the optional `[settings]` table from a `plugin.toml` string,
    /// validating and dropping invalid filenames with `tracing::warn!`.
    pub fn from_manifest_toml(content: &str) -> Result<Self, ManifestError> {
        let parsed: ManifestSettingsOnly = toml::from_str(content)?;
        Ok(parsed.settings)
    }

    /// Loads and validates the optional `[settings]` table from a `plugin.toml` file path.
    pub fn load_manifest_file(path: impl AsRef<Path>) -> Result<Self, ManifestError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_manifest_toml(&text)
    }
}

/// Returns `true` if `entry` is a plain relative `.toml` filename without path separators or traversal.
pub fn is_valid_settings_filename(entry: &str) -> bool {
    if entry.is_empty() || entry != entry.trim() || entry == "." {
        return false;
    }
    if entry.chars().any(char::is_control) {
        return false;
    }
    if entry.contains('/') || entry.contains('\\') || entry.contains("..") || entry.contains(':') {
        return false;
    }
    if Path::new(entry).is_absolute() {
        return false;
    }
    entry.len() > ".toml".len() && entry.ends_with(".toml")
}

fn deserialize_settings_files<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Vec::<String>::deserialize(deserializer)?;
    let mut valid = Vec::with_capacity(raw.len());
    for entry in raw {
        if !is_valid_settings_filename(&entry) {
            tracing::warn!(
                file = %entry,
                "Dropping invalid [settings].files entry from plugin manifest"
            );
            continue;
        }
        if !valid.contains(&entry) {
            valid.push(entry);
        }
    }
    Ok(valid)
}

/// Syntax error returned by [`validate_toml_syntax`], including 1-based line and column when available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TomlSyntaxError {
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

fn offset_to_line_col(content: &str, byte_offset: usize) -> (usize, usize) {
    let mut end = byte_offset.min(content.len());
    while end > 0 && !content.is_char_boundary(end) {
        end -= 1;
    }
    let prefix = &content[..end];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let col = match prefix.rfind('\n') {
        Some(idx) => prefix[idx + 1..].chars().count() + 1,
        None => prefix.chars().count() + 1,
    };
    (line, col)
}

/// Parses `content` as a generic TOML table/value to check syntax before saving settings files.
pub fn validate_toml_syntax(content: &str) -> Result<(), TomlSyntaxError> {
    match toml::from_str::<toml::Value>(content) {
        Ok(_) => Ok(()),
        Err(err) => {
            let (line, column) = match err.span() {
                Some(span) => {
                    let (l, c) = offset_to_line_col(content, span.start);
                    (Some(l), Some(c))
                }
                None => (None, None),
            };
            Err(TomlSyntaxError {
                line,
                column,
                message: err.message().to_string(),
            })
        }
    }
}

/// A plugin discovered on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPlugin {
    pub manifest: PluginManifest,
    pub path: PathBuf,
}

impl PluginManifest {
    /// Parse and validate from a TOML string.
    pub fn from_toml(content: &str) -> Result<Self, ManifestError> {
        let manifest: PluginManifest = toml::from_str(content)?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Load and validate from a file path.
    pub fn load_file(path: impl AsRef<Path>) -> Result<Self, ManifestError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_toml(&text)
    }

    pub fn all_permissions(&self) -> Vec<String> {
        let mut perms = self.plugin.permissions.clone();
        for p in &self.permissions {
            if !perms.contains(p) {
                perms.push(p.clone());
            }
        }
        perms
    }

    /// Effective permissions for the plugin: union of top-level and [plugin] permissions (deduplicated).
    pub fn effective_permissions(&self) -> Vec<String> {
        self.all_permissions()
    }

    /// Validate manifest fields (ID syntax, semver, dependency requirements).
    pub fn validate(&self) -> Result<(), ManifestError> {
        // ID check
        let id = &self.plugin.id;
        let valid_id = !id.is_empty()
            && id.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' || c == '_'
            });
        if !valid_id {
            return Err(ManifestError::InvalidId(id.clone()));
        }

        // Semver parse
        Version::parse(&self.plugin.version)
            .map_err(|e| ManifestError::InvalidVersion(self.plugin.version.clone(), e))?;

        // Dependency version requirements
        for (dep_name, dep_spec) in &self.dependencies {
            if let Some(req_str) = dep_spec.version_req() {
                VersionReq::parse(req_str).map_err(|e| {
                    ManifestError::InvalidVersionReq(req_str.to_string(), dep_name.clone(), e)
                })?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_manifest_parse() {
        let toml = r#"
            [plugin]
            id = "ornek-a"
            name = "Örnek Eklenti A"
            version = "1.2.3"
            description = "Test plugin"
            authors = ["Lunar Team"]
            capabilities = ["demo-source"]
            permissions = ["telemetry_read", "vehicle_command"]

            [dependencies]
            core-dep = ">=0.1.0"
            opt-dep = { version = "^1.0", optional = true }
            cap-dep = { capability = "video-stream", optional = true }

            [requires]
            companion = false
            capabilities = ["telemetry-source"]
        "#;
        let m = PluginManifest::from_toml(toml).unwrap();
        assert_eq!(m.plugin.id, "ornek-a");
        assert_eq!(m.plugin.name, "Örnek Eklenti A");
        assert_eq!(m.plugin.version, "1.2.3");
        assert_eq!(m.plugin.capabilities, vec!["demo-source"]);
        assert_eq!(m.dependencies.len(), 3);
        assert!(m.dependencies["opt-dep"].is_optional());
        assert!(!m.dependencies["core-dep"].is_optional());
        assert_eq!(m.requires.capabilities, vec!["telemetry-source"]);
        assert_eq!(
            m.all_permissions(),
            vec!["telemetry_read", "vehicle_command"]
        );
        assert_eq!(
            m.effective_permissions(),
            vec!["telemetry_read", "vehicle_command"]
        );
    }

    #[test]
    fn test_effective_permissions_union_and_deduplication() {
        let toml = r#"
            permissions = ["telemetry_read", "vehicle_command", "param_write"]

            [plugin]
            id = "test-perms"
            name = "Test Perms"
            version = "1.0.0"
            permissions = ["telemetry_read", "param_read"]
        "#;
        let m = PluginManifest::from_toml(toml).expect("parse manifest");
        assert_eq!(
            m.effective_permissions(),
            vec![
                "telemetry_read".to_string(),
                "param_read".to_string(),
                "vehicle_command".to_string(),
                "param_write".to_string(),
            ]
        );
    }

    #[test]
    fn test_invalid_id() {
        let toml = r#"
            [plugin]
            id = "Invalid ID with spaces"
            name = "Test"
            version = "1.0.0"
        "#;
        assert!(matches!(
            PluginManifest::from_toml(toml),
            Err(ManifestError::InvalidId(_))
        ));
    }

    #[test]
    fn test_invalid_version() {
        let toml = r#"
            [plugin]
            id = "test-plugin"
            name = "Test"
            version = "not-a-version"
        "#;
        assert!(matches!(
            PluginManifest::from_toml(toml),
            Err(ManifestError::InvalidVersion(_, _))
        ));
    }

    #[test]
    fn test_settings_files_validation() {
        let toml = r#"
            [plugin]
            id = "test-settings"
            name = "Test Settings"
            version = "1.0.0"

            [settings]
            files = [
                "ayarlar.toml",
                "kurallar.toml",
                "ayarlar.toml",
                "../escape.toml",
                "sub/nested.toml",
                "sub\\win.toml",
                "/etc/passwd.toml",
                "C:\\secret.toml",
                "C:drive.toml",
                "notes.txt",
                "noext",
                ".toml",
                "",
                " spaced.toml "
            ]
        "#;
        let m =
            PluginManifest::from_toml(toml).expect("manifest parses with invalid entries dropped");
        assert_eq!(m.plugin.id, "test-settings");
        let s = PluginSettings::from_manifest_toml(toml)
            .expect("settings parse with invalid entries dropped");
        assert_eq!(s.files, vec!["ayarlar.toml", "kurallar.toml"]);

        assert!(is_valid_settings_filename("a.toml"));
        assert!(!is_valid_settings_filename(".."));
        assert!(!is_valid_settings_filename("a..b.toml"));
        assert!(!is_valid_settings_filename("/abs.toml"));
        assert!(!is_valid_settings_filename("dir/file.toml"));
        assert!(!is_valid_settings_filename("dir\\file.toml"));
        assert!(!is_valid_settings_filename("file.json"));
    }

    #[test]
    fn test_validate_toml_syntax_reports_line_and_column() {
        assert_eq!(
            validate_toml_syntax("hz = 2.0\nher_zaman = false\n"),
            Ok(())
        );

        let err = validate_toml_syntax("hz = 2.0\nbad_key = =\n").expect_err("invalid toml");
        assert_eq!(err.line, Some(2));
        assert_eq!(err.column, Some(11));
        assert!(!err.message.is_empty());

        let eof_err = validate_toml_syntax("bad = [1, 2").expect_err("unclosed array");
        assert_eq!(eof_err.line, Some(1));
        assert!(eof_err.column.is_some());
    }
}
