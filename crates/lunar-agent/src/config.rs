//! Agent configuration (`agent.toml`).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use lunar_core::link::LinkConfig;
use serde::{Deserialize, Serialize};

use crate::protocol::DEFAULT_CONTROL_PORT;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("config file not found: {0}")]
    NotFound(PathBuf),
    #[error("I/O error accessing config {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("invalid TOML in {path}: {source}")]
    TomlParse {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },
    #[error("failed to serialize TOML config: {0}")]
    TomlSerialize(#[from] toml::ser::Error),
    #[error("invalid config: {0}")]
    Validation(String),
}

#[cfg(not(target_os = "linux"))]
fn lunaruav_home_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    home.join(".lunaruav")
}

/// Default config file path (`/etc/lunar-agent/agent.toml` on Linux, `~/.lunaruav/agent.toml` elsewhere).
pub fn default_config_path() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        PathBuf::from("/etc/lunar-agent/agent.toml")
    }
    #[cfg(not(target_os = "linux"))]
    {
        lunaruav_home_dir().join("agent.toml")
    }
}

/// Default plugins directory (`/opt/lunar-agent/plugins` on Linux, `~/.lunaruav/agent-plugins` elsewhere).
pub fn default_plugins_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        PathBuf::from("/opt/lunar-agent/plugins")
    }
    #[cfg(not(target_os = "linux"))]
    {
        lunaruav_home_dir().join("agent-plugins")
    }
}

fn default_mavlink() -> String {
    "udp:0.0.0.0:14560".to_owned()
}

fn default_system_id() -> u8 {
    1
}

fn default_control_bind() -> String {
    format!("0.0.0.0:{DEFAULT_CONTROL_PORT}")
}

/// Persistent configuration loaded from `agent.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AgentConfig {
    pub mavlink: String,
    pub system_id: u8,
    pub control_bind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password_salt: Option<String>,
    pub plugins_dir: PathBuf,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            mavlink: default_mavlink(),
            system_id: default_system_id(),
            control_bind: default_control_bind(),
            password_sha256: None,
            password_salt: None,
            plugins_dir: default_plugins_dir(),
        }
    }
}

impl AgentConfig {
    /// Parse and validate from a TOML string.
    pub fn from_toml(content: &str) -> Result<Self, ConfigError> {
        let cfg: Self = toml::from_str(content).map_err(|source| ConfigError::TomlParse {
            path: PathBuf::from("<memory>"),
            source: Box::new(source),
        })?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Load from disk, or return defaults if using the implicit default path and it does not exist yet.
    pub fn load_or_default(path: &Path, explicit: bool) -> Result<Self, ConfigError> {
        if !path.exists() {
            if explicit {
                return Err(ConfigError::NotFound(path.to_path_buf()));
            }
            return Ok(Self::default());
        }
        Self::load_file(path)
    }

    /// Load an existing config file, or initialize defaults when running `set-password` on a new path.
    pub fn load_or_init(path: &Path) -> Result<Self, ConfigError> {
        if path.exists() {
            Self::load_file(path)
        } else {
            Ok(Self::default())
        }
    }

    /// Load and validate from a specific file path.
    pub fn load_file(path: &Path) -> Result<Self, ConfigError> {
        let content = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let cfg: Self = toml::from_str(&content).map_err(|source| ConfigError::TomlParse {
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Persist config to disk as TOML, creating parent directories if needed.
    pub fn save_file(&self, path: &Path) -> Result<(), ConfigError> {
        self.validate()?;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|source| ConfigError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let body = toml::to_string_pretty(self)?;
        std::fs::write(path, body).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(())
    }

    /// Validate fields (MAVLink link string, control bind address, system ID).
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.system_id == 0 {
            return Err(ConfigError::Validation(
                "system_id must be between 1 and 255".to_owned(),
            ));
        }
        self.mavlink
            .parse::<LinkConfig>()
            .map_err(|e| ConfigError::Validation(format!("invalid mavlink link: {e}")))?;
        self.control_bind
            .parse::<SocketAddr>()
            .map_err(|e| ConfigError::Validation(format!("invalid control_bind address: {e}")))?;
        Ok(())
    }

    /// Parse `mavlink` into a `lunar_core::link::LinkConfig`.
    pub fn link_config(&self) -> Result<LinkConfig, ConfigError> {
        self.mavlink
            .parse::<LinkConfig>()
            .map_err(|e| ConfigError::Validation(format!("invalid mavlink link: {e}")))
    }

    /// Parse `control_bind` into a `SocketAddr`.
    pub fn control_addr(&self) -> Result<SocketAddr, ConfigError> {
        self.control_bind
            .parse::<SocketAddr>()
            .map_err(|e| ConfigError::Validation(format!("invalid control_bind address: {e}")))
    }

    /// Whether a non-empty password hash is configured.
    pub fn has_password(&self) -> bool {
        self.password_sha256
            .as_deref()
            .is_some_and(|h| !h.trim().is_empty())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_partial_toml_parse() {
        let cfg = AgentConfig::from_toml("").unwrap();
        assert_eq!(cfg.mavlink, "udp:0.0.0.0:14560");
        assert_eq!(cfg.system_id, 1);
        assert_eq!(cfg.control_bind, "0.0.0.0:5800");
        assert!(!cfg.has_password());

        let custom = AgentConfig::from_toml(
            r#"
            mavlink = "tcp:127.0.0.1:5760"
            system_id = 3
            control_bind = "127.0.0.1:5900"
            plugins_dir = "/tmp/plugins"
            password_sha256 = "abcd"
            "#,
        )
        .unwrap();
        assert_eq!(custom.mavlink, "tcp:127.0.0.1:5760");
        assert_eq!(custom.system_id, 3);
        assert_eq!(custom.control_bind, "127.0.0.1:5900");
        assert_eq!(custom.plugins_dir, PathBuf::from("/tmp/plugins"));
        assert!(custom.has_password());
    }

    #[test]
    fn rejects_invalid_config_values() {
        assert!(AgentConfig::from_toml("system_id = 0").is_err());
        assert!(AgentConfig::from_toml(r#"mavlink = "bogus""#).is_err());
        assert!(AgentConfig::from_toml(r#"control_bind = "not-an-addr""#).is_err());
    }

    #[test]
    fn save_and_reload_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("agent.toml");
        let cfg = AgentConfig {
            system_id: 2,
            password_salt: Some("00112233".to_owned()),
            password_sha256: Some("aabbccdd".to_owned()),
            ..AgentConfig::default()
        };
        cfg.save_file(&path).unwrap();
        let reloaded = AgentConfig::load_file(&path).unwrap();
        assert_eq!(reloaded, cfg);
    }
}
