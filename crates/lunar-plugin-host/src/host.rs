//! Plugin host manager: discovery, persistent enable/disable, and inspection (SPEC 4).

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::manifest::{DiscoveredPlugin, PluginManifest};
use crate::resolver::{ResolutionResult, resolve_plugins};
use crate::runtime::PluginRuntime;
use crate::state::PluginState;

/// Full information about a plugin for the GCS UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginDetail {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    pub capabilities: Vec<String>,
    pub dependencies: Vec<String>,
    pub dependents: Vec<String>,
    pub permissions: Vec<String>,
    pub state: PluginState,
    pub enabled: bool,
    pub path: String,
}

/// The plugin host managing discovered plugins, configuration, and resolution.
pub struct PluginHost {
    search_paths: Vec<PathBuf>,
    state_file: PathBuf,
    discovered: HashMap<String, DiscoveredPlugin>,
    enabled_map: HashMap<String, bool>,
    runtime_overrides: HashMap<String, PluginState>,
    last_resolution: ResolutionResult,
    runtime: Option<PluginRuntime>,
}

impl PluginHost {
    /// Create a new plugin host with default search paths:
    /// `<repo>/plugins` and `~/.lunaruav/plugins`.
    pub fn new() -> Self {
        let mut search_paths = Vec::new();

        // 1. Current working dir / repo plugins folder
        search_paths.push(PathBuf::from("plugins"));

        // 2. User home ~/.lunaruav/plugins
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map_or_else(|| PathBuf::from("."), PathBuf::from);
        let lunaruav_dir = home.join(".lunaruav");
        search_paths.push(lunaruav_dir.join("plugins"));

        let state_file = lunaruav_dir.join("plugins_state.json");

        let mut host = Self {
            search_paths,
            state_file,
            discovered: HashMap::new(),
            enabled_map: HashMap::new(),
            runtime_overrides: HashMap::new(),
            last_resolution: ResolutionResult {
                states: HashMap::new(),
                start_order: Vec::new(),
                direct_dependencies: HashMap::new(),
                dependents: HashMap::new(),
            },
            runtime: None,
        };

        host.load_persisted_state();
        host.rescan();
        host
    }

    /// Add a custom plugin search directory (e.g. for development or testing).
    pub fn add_search_path(&mut self, path: impl Into<PathBuf>) {
        self.search_paths.push(path.into());
        self.rescan();
    }

    /// Load persisted enable/disable map from disk.
    fn load_persisted_state(&mut self) {
        if let Ok(content) = fs::read_to_string(&self.state_file)
            && let Ok(map) = serde_json::from_str::<HashMap<String, bool>>(&content)
        {
            self.enabled_map = map;
        }
    }

    /// Persist enable/disable map to disk.
    fn save_persisted_state(&self) {
        if let Some(parent) = self.state_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(content) = serde_json::to_string_pretty(&self.enabled_map) {
            let _ = fs::write(&self.state_file, content);
        }
    }

    /// Scan all search paths for `plugin.toml` files and re-resolve.
    pub fn rescan(&mut self) {
        self.discovered.clear();

        for dir in &self.search_paths {
            if !dir.is_dir() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let manifest_path = path.join("plugin.toml");
                        if manifest_path.is_file()
                            && let Ok(manifest) = PluginManifest::load_file(&manifest_path)
                        {
                            let id = manifest.plugin.id.clone();
                            self.discovered.insert(
                                id,
                                DiscoveredPlugin {
                                    manifest,
                                    path: path.clone(),
                                },
                            );
                        }
                    }
                }
            }
        }

        self.re_resolve();
    }

    /// Re-run the dependency resolver.
    fn re_resolve(&mut self) {
        let manifests: HashMap<String, PluginManifest> = self
            .discovered
            .iter()
            .map(|(k, v)| (k.clone(), v.manifest.clone()))
            .collect();

        self.last_resolution =
            resolve_plugins(&manifests, &self.enabled_map, &self.runtime_overrides);
    }

    /// Returns a list of plugin details for all discovered plugins.
    pub fn list_plugins(&self) -> Vec<PluginDetail> {
        let rt_states = self
            .runtime
            .as_ref()
            .map(|rt| rt.states())
            .unwrap_or_default();

        let resolution = if self.runtime.is_some() {
            let mut overrides = self.runtime_overrides.clone();
            for (id, state) in &rt_states {
                overrides.insert(id.clone(), state.clone());
            }
            let manifests: HashMap<String, PluginManifest> = self
                .discovered
                .iter()
                .map(|(k, v)| (k.clone(), v.manifest.clone()))
                .collect();
            resolve_plugins(&manifests, &self.enabled_map, &overrides)
        } else {
            self.last_resolution.clone()
        };

        let mut list = Vec::new();

        for (id, disc) in &self.discovered {
            let m = &disc.manifest;
            let enabled = self.enabled_map.get(id).copied().unwrap_or(true);
            let mut state = resolution
                .states
                .get(id)
                .cloned()
                .unwrap_or(PluginState::Disabled);

            // Runtime state wins over resolver's Ready
            if state == PluginState::Ready
                && let Some(rt_state) = rt_states.get(id)
            {
                state = rt_state.clone();
            }

            let deps = resolution
                .direct_dependencies
                .get(id)
                .cloned()
                .unwrap_or_default();
            let dependents = resolution.dependents.get(id).cloned().unwrap_or_default();

            list.push(PluginDetail {
                id: id.clone(),
                name: m.plugin.name.clone(),
                version: m.plugin.version.clone(),
                description: m.plugin.description.clone(),
                authors: m.plugin.authors.clone(),
                capabilities: m.plugin.capabilities.clone(),
                dependencies: deps,
                dependents,
                permissions: m.all_permissions(),
                state,
                enabled,
                path: disc.path.to_string_lossy().to_string(),
            });
        }

        list.sort_by(|a, b| a.id.cmp(&b.id));
        list
    }

    /// Calculate which active plugins depend on `plugin_id`.
    /// Used by the UI before disabling to show: "Bunu kapatırsan şunlar da kapanır: ..."
    pub fn active_dependents_of(&self, plugin_id: &str) -> Vec<String> {
        let mut affected = Vec::new();
        let mut queue = Vec::new();
        queue.push(plugin_id.to_string());

        while let Some(current) = queue.pop() {
            if let Some(deps) = self.last_resolution.dependents.get(&current) {
                for dep in deps {
                    let is_enabled = self.enabled_map.get(dep).copied().unwrap_or(true);
                    if is_enabled && !affected.contains(dep) {
                        affected.push(dep.clone());
                        queue.push(dep.clone());
                    }
                }
            }
        }

        affected.sort();
        affected
    }

    /// Enable or disable a plugin.
    /// Returns the list of affected dependents if disabling.
    pub fn enable_plugin(&mut self, plugin_id: &str, enable: bool) -> Vec<String> {
        let affected = if !enable {
            self.active_dependents_of(plugin_id)
        } else {
            Vec::new()
        };

        self.enabled_map.insert(plugin_id.to_string(), enable);
        self.save_persisted_state();
        self.re_resolve();

        affected
    }

    /// Attach a plugin runtime to manage child processes.
    pub fn attach_runtime(&mut self, rt: PluginRuntime) {
        self.runtime = Some(rt);
    }

    /// Returns the attached plugin runtime, if any.
    pub fn runtime(&self) -> Option<&PluginRuntime> {
        self.runtime.as_ref()
    }

    /// Returns the map of discovered plugins.
    pub fn discovered(&self) -> &HashMap<String, DiscoveredPlugin> {
        &self.discovered
    }

    /// Returns the last computed resolution result.
    pub fn last_resolution(&self) -> &ResolutionResult {
        &self.last_resolution
    }

    /// Start a plugin process.
    pub fn start_plugin(&self, plugin_id: &str) -> Result<(), String> {
        if let Some(ref rt) = self.runtime {
            rt.start(plugin_id, self)
        } else {
            Err(lunar_core::lang::pick(
                "Plugin çalıştırma Aşama 8b'de eklenecektir",
                "Plugin start will be added in Stage 8b",
            )
            .to_string())
        }
    }

    /// Stop a plugin process.
    pub fn stop_plugin(&self, plugin_id: &str) -> Result<(), String> {
        if let Some(ref rt) = self.runtime {
            rt.stop(plugin_id)
        } else {
            Err(lunar_core::lang::pick(
                "Plugin durdurma Aşama 8b'de eklenecektir",
                "Plugin stop will be added in Stage 8b",
            )
            .to_string())
        }
    }
}

impl Default for PluginHost {
    fn default() -> Self {
        Self::new()
    }
}
