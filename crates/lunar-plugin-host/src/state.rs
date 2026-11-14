//! Plugin states and status reporting (SPEC 4.4).

use serde::{Deserialize, Serialize};

/// Lifecycle state of a plugin in the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "detail", rename_all = "camelCase")]
pub enum PluginState {
    /// Disabled by user configuration.
    Disabled,
    /// Mandatory dependencies are missing, disabled, or version-incompatible.
    MissingDeps(Vec<String>),
    /// Manifest error or cyclical dependency detected.
    Error(String),
    /// All dependencies satisfied and ready to start.
    Ready,
    /// Process spawned, completing initialization handshake.
    Starting,
    /// Actively running.
    Running,
    /// A required dependency has stopped or crashed; plugin is paused.
    Waiting(Vec<String>),
    /// Plugin process crashed or exited unexpectedly.
    Crashed(String),
}

impl PluginState {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Ready | Self::Starting | Self::Running | Self::Waiting(_)
        )
    }

    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }

    pub fn is_disabled(&self) -> bool {
        matches!(self, Self::Disabled)
    }
}
