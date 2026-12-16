//! Companion-side plugin host, runtime lifecycle, and MAVLink HostCall bridge.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use lunar_core::command::CommandClient;
use lunar_core::params::ParamClient;
use lunar_core::vehicle::MODE_GUIDED;
use lunar_plugin_host::api::plugin_command_allowed;
use lunar_plugin_host::{HostCall, PluginHost, PluginRuntime, PluginState, RuntimeConfig, rpc};
use serde_json::Value;

use crate::protocol::{AgentPluginInfo, AgentPluginState};

/// ArduCopter modes a plugin may switch to (same allow-list as GCS).
const PLUGIN_ALLOWED_MODES: [u32; 7] = [3, 4, 5, 6, 9, 16, 17];

/// Shared vehicle telemetry and connectivity snapshot updated by the MAVLink loop.
#[derive(Debug, Clone, Default)]
pub struct VehicleSnapshot {
    pub connected: bool,
    pub system_id: Option<u8>,
    pub last_heartbeat: Option<Instant>,
    pub armed: Option<bool>,
    pub custom_mode: Option<u32>,
    pub mode_name: Option<&'static str>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt_rel_m: Option<f32>,
    pub battery_voltage_v: Option<f32>,
    pub battery_remaining_pct: Option<i8>,
    pub gps_fix: Option<String>,
}

/// Handles shared between the agent MAVLink loop and the plugin HostCall pump.
#[derive(Clone)]
pub struct AgentBridge {
    pub vehicle: Arc<RwLock<VehicleSnapshot>>,
    pub commands: CommandClient,
    pub params: ParamClient,
}

fn canonical_or_raw(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn map_plugin_state(state: &PluginState) -> (AgentPluginState, Option<String>) {
    match state {
        PluginState::Disabled => (AgentPluginState::Disabled, None),
        PluginState::MissingDeps(deps) => (AgentPluginState::MissingDeps, Some(deps.join(", "))),
        PluginState::Error(msg) => (AgentPluginState::Error, Some(msg.clone())),
        PluginState::Ready => (AgentPluginState::Ready, None),
        PluginState::Starting => (AgentPluginState::Starting, None),
        PluginState::Running => (AgentPluginState::Running, None),
        PluginState::Waiting(deps) => (AgentPluginState::Waiting, Some(deps.join(", "))),
        PluginState::Crashed(msg) => (AgentPluginState::Crashed, Some(msg.clone())),
    }
}

/// Manages companion-side plugins in `plugins_dir` using `PluginHost` and `PluginRuntime`.
#[derive(Clone)]
pub struct AgentPlugins {
    plugins_dir: PathBuf,
    host: Arc<tokio::sync::Mutex<PluginHost>>,
    runtime: PluginRuntime,
    host_calls_rx: Arc<tokio::sync::Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<HostCall>>>>,
}

impl AgentPlugins {
    /// Initialize `PluginHost` and `PluginRuntime` for `plugins_dir`.
    pub fn new(plugins_dir: PathBuf, handle: tokio::runtime::Handle) -> Self {
        let storage_dir = plugins_dir.parent().map(|p| p.join("plugin-data"));
        let runtime = PluginRuntime::with_config(
            handle,
            RuntimeConfig {
                storage_dir,
                ..RuntimeConfig::default()
            },
        );
        let host_calls_rx = runtime.take_host_calls();
        let mut host = PluginHost::new();
        host.add_search_path(&plugins_dir);
        host.attach_runtime(runtime.clone());

        Self {
            plugins_dir,
            host: Arc::new(tokio::sync::Mutex::new(host)),
            runtime,
            host_calls_rx: Arc::new(tokio::sync::Mutex::new(host_calls_rx)),
        }
    }

    /// Configured plugins directory.
    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    fn is_in_plugins_dir(&self, plugin_path: &Path) -> bool {
        let root = canonical_or_raw(&self.plugins_dir);
        let target = canonical_or_raw(plugin_path);
        target.starts_with(&root)
    }

    /// Start all enabled & ready plugins located in `plugins_dir` in topological order.
    pub async fn start_enabled(&self) {
        let host = self.host.lock().await;
        let order = host.last_resolution().start_order.clone();
        let states = host.last_resolution().states.clone();
        for id in order {
            let in_dir = host
                .discovered()
                .get(&id)
                .is_some_and(|d| self.is_in_plugins_dir(&d.path));
            if in_dir && states.get(&id) == Some(&PluginState::Ready) {
                tracing::info!(plugin = %id, "starting companion plugin");
                if let Err(err) = self.runtime.start_async(&id, &host).await {
                    tracing::warn!(plugin = %id, %err, "failed to start plugin on boot");
                }
            }
        }
    }

    /// Gracefully stop all running plugin processes.
    pub async fn stop_all(&self) {
        self.runtime.stop_all_async().await;
    }

    /// List plugins discovered in `plugins_dir`.
    pub async fn list(&self) -> Vec<AgentPluginInfo> {
        let mut host = self.host.lock().await;
        host.rescan();
        let details = host.list_plugins();
        let discovered = host.discovered();

        details
            .into_iter()
            .filter(|d| self.is_in_plugins_dir(Path::new(&d.path)))
            .map(|d| {
                let requires_companion = discovered
                    .get(&d.id)
                    .is_some_and(|disc| disc.manifest.requires.companion);
                let (state, error) = map_plugin_state(&d.state);
                AgentPluginInfo {
                    id: d.id,
                    name: d.name,
                    version: d.version,
                    state,
                    enabled: d.enabled,
                    requires_companion,
                    error,
                }
            })
            .collect()
    }

    async fn ensure_plugin_exists(&self, host: &mut PluginHost, id: &str) -> Result<(), String> {
        host.rescan();
        let found = host
            .discovered()
            .get(id)
            .is_some_and(|d| self.is_in_plugins_dir(&d.path));
        if found {
            Ok(())
        } else {
            Err(format!("plugin not found: {id}"))
        }
    }

    /// Start a specific plugin in `plugins_dir`.
    pub async fn start_plugin(&self, id: &str) -> Result<(), String> {
        let mut host = self.host.lock().await;
        self.ensure_plugin_exists(&mut host, id).await?;
        let is_disabled = host
            .last_resolution()
            .states
            .get(id)
            .is_some_and(PluginState::is_disabled);
        if is_disabled {
            return Err(format!("plugin '{id}' is disabled"));
        }
        self.runtime.start_async(id, &host).await
    }

    /// Stop a specific plugin in `plugins_dir`.
    pub async fn stop_plugin(&self, id: &str) -> Result<(), String> {
        {
            let mut host = self.host.lock().await;
            self.ensure_plugin_exists(&mut host, id).await?;
        }
        self.runtime.stop_async(id).await
    }

    /// Enable or disable a plugin in `plugins_dir`. When disabling, stops the plugin if running.
    pub async fn enable_plugin(&self, id: &str, enabled: bool) -> Result<Vec<String>, String> {
        let affected = {
            let mut host = self.host.lock().await;
            self.ensure_plugin_exists(&mut host, id).await?;
            host.enable_plugin(id, enabled)
        };
        if !enabled {
            let _ = self.runtime.stop_async(id).await;
            for dep in &affected {
                let _ = self.runtime.stop_async(dep).await;
            }
        }
        Ok(affected)
    }

    /// Return the last `lines` stderr lines for a plugin in `plugins_dir`.
    pub async fn logs(&self, id: &str, lines: usize) -> Result<Vec<String>, String> {
        {
            let mut host = self.host.lock().await;
            self.ensure_plugin_exists(&mut host, id).await?;
        }
        let tail = self.runtime.stderr_tail(id);
        let start = tail.len().saturating_sub(lines);
        Ok(tail[start..].to_vec())
    }

    /// Spawn the background loop that handles `HostCall`s from companion plugins.
    pub async fn spawn_host_call_pump(
        &self,
        bridge: AgentBridge,
    ) -> Option<tokio::task::JoinHandle<()>> {
        let mut rx = self.host_calls_rx.lock().await.take()?;
        Some(tokio::spawn(async move {
            while let Some(call) = rx.recv().await {
                let b = bridge.clone();
                tokio::spawn(async move {
                    handle_host_call(b, call).await;
                });
            }
        }))
    }
}

async fn handle_host_call(bridge: AgentBridge, call: HostCall) {
    match call {
        HostCall::Notify {
            plugin_id,
            level,
            text,
        } => match level.as_str() {
            "error" => tracing::error!(plugin = %plugin_id, "{text}"),
            "warning" => tracing::warn!(plugin = %plugin_id, "{text}"),
            _ => tracing::info!(plugin = %plugin_id, "{text}"),
        },
        HostCall::Telemetry {
            plugin_id: _,
            reply,
        } => {
            let snap = {
                bridge
                    .vehicle
                    .read()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone()
            };
            let _ = reply.send(Ok(serde_json::json!({
                "armed": snap.armed,
                "mode": snap.mode_name,
                "lat": snap.lat,
                "lon": snap.lon,
                "alt": snap.alt_rel_m,
                "battery_voltage": snap.battery_voltage_v,
                "battery_percent": snap.battery_remaining_pct,
                "gps_fix": snap.gps_fix,
            })));
        }
        HostCall::ParamGet {
            plugin_id: _,
            name,
            reply,
        } => {
            let connected = bridge
                .vehicle
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .connected;
            if !connected {
                let _ = reply.send(Err((
                    rpc::NOT_CONNECTED,
                    "vehicle not connected".to_owned(),
                )));
                return;
            }
            match bridge.params.get(&name).await {
                Some(p) => {
                    let _ = reply.send(Ok(serde_json::json!({
                        "name": p.name,
                        "value": p.value,
                    })));
                }
                None => {
                    let _ = reply.send(Err((
                        rpc::INVALID_PARAMS,
                        format!("parameter not found: {name}"),
                    )));
                }
            }
        }
        HostCall::ParamSet {
            plugin_id,
            name,
            value,
            reply,
        } => {
            if lunar_core::params::protocol::is_protected(&name) {
                tracing::warn!(plugin = %plugin_id, param = %name, "blocked protected parameter write from plugin");
                let _ = reply.send(Err((
                    rpc::PROTECTED_PARAM,
                    format!("protected parameter cannot be written by plugin: {name}"),
                )));
                return;
            }
            let connected = bridge
                .vehicle
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .connected;
            if !connected {
                let _ = reply.send(Err((
                    rpc::NOT_CONNECTED,
                    "vehicle not connected".to_owned(),
                )));
                return;
            }
            tracing::info!(plugin = %plugin_id, param = %name, value, "plugin param.set");
            match bridge.params.set(&name, value, false).await {
                Ok(confirmed) => {
                    let _ = reply.send(Ok(serde_json::json!({
                        "name": name,
                        "value": confirmed,
                        "status": "ACCEPTED",
                    })));
                }
                Err(err) => {
                    let _ = reply.send(Err((rpc::INTERNAL_ERROR, err.to_string())));
                }
            }
        }
        HostCall::VehicleCommand {
            plugin_id,
            cmd,
            params,
            reply,
        } => {
            if !plugin_command_allowed(&cmd) {
                tracing::warn!(plugin = %plugin_id, cmd = %cmd, "blocked disallowed plugin vehicle command");
                let _ = reply.send(Err((
                    rpc::PERMISSION_DENIED,
                    format!("plugins cannot send command: {cmd}"),
                )));
                return;
            }

            let snap = {
                bridge
                    .vehicle
                    .read()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone()
            };
            if !snap.connected {
                let _ = reply.send(Err((
                    rpc::NOT_CONNECTED,
                    "vehicle not connected".to_owned(),
                )));
                return;
            }

            tracing::info!(plugin = %plugin_id, cmd = %cmd, "plugin vehicle.command");
            let res: Result<(), String> = match cmd.as_str() {
                "rtl" => bridge
                    .commands
                    .rtl()
                    .await
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
                "land" => bridge
                    .commands
                    .land()
                    .await
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
                "pause" => bridge
                    .commands
                    .set_mode(lunar_core::vehicle::MODE_BRAKE)
                    .await
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
                "set_mode" => {
                    let mode = params
                        .get("mode")
                        .and_then(Value::as_u64)
                        .or_else(|| {
                            params
                                .get("params")
                                .and_then(|p| p.get("mode"))
                                .and_then(Value::as_u64)
                        })
                        .and_then(|v| u32::try_from(v).ok());
                    match mode {
                        Some(m) if PLUGIN_ALLOWED_MODES.contains(&m) => bridge
                            .commands
                            .set_mode(m)
                            .await
                            .map(|_| ())
                            .map_err(|e| e.to_string()),
                        Some(m) => {
                            let _ = reply.send(Err((
                                rpc::PERMISSION_DENIED,
                                format!("plugins cannot switch to mode {m}"),
                            )));
                            return;
                        }
                        None => {
                            let _ = reply.send(Err((
                                rpc::INVALID_PARAMS,
                                "missing 'mode' parameter".to_owned(),
                            )));
                            return;
                        }
                    }
                }
                "goto" => {
                    if snap.custom_mode != Some(MODE_GUIDED) {
                        let _ = reply.send(Err((
                            rpc::INVALID_REQUEST,
                            "goto is only available in GUIDED mode".to_owned(),
                        )));
                        return;
                    }
                    let lat = params.get("lat").and_then(Value::as_f64).or_else(|| {
                        params
                            .get("params")
                            .and_then(|p| p.get("lat"))
                            .and_then(Value::as_f64)
                    });
                    let lon = params.get("lon").and_then(Value::as_f64).or_else(|| {
                        params
                            .get("params")
                            .and_then(|p| p.get("lon"))
                            .and_then(Value::as_f64)
                    });
                    let alt = params
                        .get("alt")
                        .and_then(Value::as_f64)
                        .or_else(|| {
                            params
                                .get("params")
                                .and_then(|p| p.get("alt"))
                                .and_then(Value::as_f64)
                        })
                        .map(|a| a as f32);
                    match (lat, lon, alt) {
                        (Some(lat), Some(lon), Some(alt)) => bridge
                            .commands
                            .goto(lat, lon, alt)
                            .await
                            .map_err(|e| e.to_string()),
                        _ => {
                            let _ = reply.send(Err((
                                rpc::INVALID_PARAMS,
                                "missing lat, lon, or alt parameter".to_owned(),
                            )));
                            return;
                        }
                    }
                }
                _ => Err(format!("unsupported command: {cmd}")),
            };

            match res {
                Ok(()) => {
                    let _ = reply.send(Ok(Value::Null));
                }
                Err(msg) => {
                    let _ = reply.send(Err((rpc::INTERNAL_ERROR, msg)));
                }
            }
        }
    }
}
