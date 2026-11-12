//! Plugin management wrapper for `lunar_plugin_host`.
//!
//! Exposes thread-safe listing of installed plugins, dependency analysis,
//! and persistent enabling/disabling.

use std::sync::Mutex;

pub use lunar_plugin_host::{PluginDetail, PluginHost};

/// Thread-safe manager for plugins installed on the system.
pub struct PluginManager {
    host: Mutex<PluginHost>,
}

impl Default for PluginManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginManager {
    /// Creates a new plugin manager and discovers available plugins.
    pub fn new() -> Self {
        Self {
            host: Mutex::new(PluginHost::new()),
        }
    }

    /// Rescans plugins on disk and returns the latest list of plugin details.
    pub fn list(&self) -> Vec<PluginDetail> {
        let mut host = self
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        host.rescan();
        host.list_plugins()
    }

    /// Enables or disables a plugin. If disabling, returns the list of affected dependent plugins.
    pub fn toggle_enable(&self, id: &str, enable: bool) -> Vec<String> {
        let mut host = self
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        host.enable_plugin(id, enable)
    }

    /// Returns active plugins that depend on `id`.
    pub fn active_dependents_of(&self, id: &str) -> Vec<String> {
        let host = self
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        host.active_dependents_of(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_manager_creation_and_list() {
        let manager = PluginManager::new();
        let list = manager.list();
        // Discovered plugins can be empty if running in a fresh test environment,
        // but list() should return successfully without error.
        let _ = list;
    }
}
