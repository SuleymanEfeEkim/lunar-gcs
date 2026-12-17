//! Plugin runtime manager: child process lifecycle, health checks, and restarts (SPEC 4.2).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::api::{HostCall, check_permission};
use crate::host::PluginHost;
use crate::manifest::DiscoveredPlugin;
use crate::process::{self, PluginProcess};
use crate::rpc::{self, Message, Response};
use crate::state::PluginState;

/// Configuration parameters for plugin runtime health checks and restarts.
#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    /// Interval between heartbeat pings.
    pub ping_interval: Duration,
    /// Timeout for each ping request.
    pub ping_timeout: Duration,
    /// Consecutive missed pings before marking a plugin crashed.
    pub max_misses: u32,
    /// Timeout for the initial handshake request (`initialize`).
    pub init_timeout: Duration,
    /// Grace period given to a plugin during graceful shutdown before killing it.
    pub shutdown_grace: Duration,
    /// Rolling window duration for restart rate-limiting.
    pub restart_window: Duration,
    /// Maximum allowed restarts within the rolling window.
    pub max_restarts: u32,
    /// Optional storage directory override for plugin settings.
    pub storage_dir: Option<PathBuf>,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            ping_interval: Duration::from_secs(2),
            ping_timeout: Duration::from_secs(1),
            max_misses: 3,
            init_timeout: Duration::from_secs(5),
            shutdown_grace: Duration::from_secs(5),
            restart_window: Duration::from_secs(300), // 5 minutes
            max_restarts: 3,
            storage_dir: None,
        }
    }
}

/// Metadata required to spawn and configure a plugin.
#[derive(Debug, Clone)]
struct PluginRegistration {
    discovered: DiscoveredPlugin,
    dependencies: HashMap<String, String>,
    dependents: Vec<String>,
}

/// Tracking for an active running plugin process.
struct RunningPlugin {
    process: Arc<tokio::sync::Mutex<PluginProcess>>,
    stop_tx: tokio::sync::watch::Sender<bool>,
    stopped: Arc<AtomicBool>,
}

struct PluginRuntimeInner {
    handle: tokio::runtime::Handle,
    config: RuntimeConfig,
    states: RwLock<HashMap<String, PluginState>>,
    running: tokio::sync::RwLock<HashMap<String, RunningPlugin>>,
    stderr_cache: RwLock<HashMap<String, Vec<String>>>,
    start_order: RwLock<Vec<String>>,
    registrations: RwLock<HashMap<String, PluginRegistration>>,
    restart_history: Mutex<HashMap<String, Vec<Instant>>>,
    waiting_reasons: RwLock<HashMap<String, HashSet<String>>>,
    host_call_tx: tokio::sync::mpsc::UnboundedSender<HostCall>,
    host_call_rx: Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<HostCall>>>,
}

/// Runtime manager for plugin processes.
#[derive(Clone)]
pub struct PluginRuntime {
    inner: Arc<PluginRuntimeInner>,
}

impl PluginRuntime {
    /// Creates a new `PluginRuntime` with default configuration on the given tokio handle.
    pub fn new(handle: tokio::runtime::Handle) -> Self {
        Self::with_config(handle, RuntimeConfig::default())
    }

    /// Creates a new `PluginRuntime` with custom configuration on the given tokio handle.
    pub fn with_config(handle: tokio::runtime::Handle, config: RuntimeConfig) -> Self {
        let (host_call_tx, host_call_rx) = tokio::sync::mpsc::unbounded_channel();
        let inner = PluginRuntimeInner {
            handle,
            config,
            states: RwLock::new(HashMap::new()),
            running: tokio::sync::RwLock::new(HashMap::new()),
            stderr_cache: RwLock::new(HashMap::new()),
            start_order: RwLock::new(Vec::new()),
            registrations: RwLock::new(HashMap::new()),
            restart_history: Mutex::new(HashMap::new()),
            waiting_reasons: RwLock::new(HashMap::new()),
            host_call_tx,
            host_call_rx: Mutex::new(Some(host_call_rx)),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    /// Takes the receiver for incoming host calls from plugins.
    /// Can only be taken once; returns `None` on subsequent calls.
    pub fn take_host_calls(&self) -> Option<tokio::sync::mpsc::UnboundedReceiver<HostCall>> {
        let mut guard = self
            .inner
            .host_call_rx
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.take()
    }

    /// Returns a snapshot of current plugin states.
    pub fn states(&self) -> HashMap<String, PluginState> {
        let guard = self.inner.states.read().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    }

    /// Returns the tail (up to 200 lines) of stderr output for the specified plugin.
    pub fn stderr_tail(&self, plugin_id: &str) -> Vec<String> {
        if let Ok(running_guard) = self.inner.running.try_read()
            && let Some(item) = running_guard.get(plugin_id)
            && let Ok(guard) = item.process.try_lock()
        {
            return guard.stderr_tail();
        }
        let cache_guard = self
            .inner
            .stderr_cache
            .read()
            .unwrap_or_else(|e| e.into_inner());
        cache_guard.get(plugin_id).cloned().unwrap_or_default()
    }

    /// Synchronously starts all ready plugins in topological order (spawns in background).
    pub fn start_all(&self, host: &PluginHost) {
        let inner = Arc::clone(&self.inner);
        inner.sync_from_host(host);
        let start_order = {
            let guard = inner.start_order.read().unwrap_or_else(|e| e.into_inner());
            guard.clone()
        };

        self.inner.handle.spawn(async move {
            inner.start_all_internal(&start_order).await;
        });
    }

    /// Asynchronously starts all ready plugins in topological order.
    pub async fn start_all_async(&self, host: &PluginHost) {
        let inner = Arc::clone(&self.inner);
        inner.sync_from_host(host);
        let start_order = {
            let guard = inner.start_order.read().unwrap_or_else(|e| e.into_inner());
            guard.clone()
        };
        inner.start_all_internal(&start_order).await;
    }

    /// Synchronously starts a single plugin (spawns in background).
    pub fn start(&self, plugin_id: &str, host: &PluginHost) -> Result<(), String> {
        let inner = Arc::clone(&self.inner);
        inner.sync_from_host(host);
        let id = plugin_id.to_string();

        {
            let regs = inner
                .registrations
                .read()
                .unwrap_or_else(|e| e.into_inner());
            if !regs.contains_key(&id) {
                return Err(if lunar_core::lang::is_english() {
                    format!("Plugin not found: {id}")
                } else {
                    format!("Eklenti bulunamadı: {id}")
                });
            }
        }

        self.inner.handle.spawn(async move {
            let _ = inner.start_one(&id).await;
        });

        Ok(())
    }

    /// Asynchronously starts a single plugin.
    pub async fn start_async(&self, plugin_id: &str, host: &PluginHost) -> Result<(), String> {
        let inner = Arc::clone(&self.inner);
        inner.sync_from_host(host);
        inner.start_one(plugin_id).await
    }

    /// Synchronously stops a single plugin process (spawns in background).
    pub fn stop(&self, plugin_id: &str) -> Result<(), String> {
        let inner = Arc::clone(&self.inner);
        let id = plugin_id.to_string();
        self.inner.handle.spawn(async move {
            let _ = inner.stop_one(&id).await;
        });
        Ok(())
    }

    /// Asynchronously stops a single plugin process.
    pub async fn stop_async(&self, plugin_id: &str) -> Result<(), String> {
        self.inner.stop_one(plugin_id).await
    }

    /// Synchronously restarts a single plugin process (stops then starts sequentially in background).
    pub fn restart(&self, plugin_id: &str, host: &PluginHost) -> Result<(), String> {
        let inner = Arc::clone(&self.inner);
        inner.sync_from_host(host);
        let id = plugin_id.to_string();

        {
            let regs = inner
                .registrations
                .read()
                .unwrap_or_else(|e| e.into_inner());
            if !regs.contains_key(&id) {
                return Err(if lunar_core::lang::is_english() {
                    format!("Plugin not found: {id}")
                } else {
                    format!("Eklenti bulunamadı: {id}")
                });
            }
        }

        {
            let mut states = inner.states.write().unwrap_or_else(|e| e.into_inner());
            states.insert(id.clone(), PluginState::Starting);
        }

        self.inner.handle.spawn(async move {
            let _ = inner.stop_one(&id).await;
            let _ = inner.start_one(&id).await;
        });

        Ok(())
    }

    /// Asynchronously restarts a single plugin process (stops then starts sequentially).
    pub async fn restart_async(&self, plugin_id: &str, host: &PluginHost) -> Result<(), String> {
        let inner = Arc::clone(&self.inner);
        inner.sync_from_host(host);
        inner.stop_one(plugin_id).await?;
        inner.start_one(plugin_id).await
    }

    /// Returns the persistent per-plugin data directory passed to the plugin in `initialize`.
    pub fn data_dir(&self, plugin_id: &str) -> PathBuf {
        plugin_data_dir(&self.inner.config, plugin_id)
    }

    /// Synchronously stops all running plugins in reverse start order.
    pub fn stop_all(&self) {
        let inner = Arc::clone(&self.inner);
        self.inner.handle.spawn(async move {
            inner.stop_all_internal().await;
        });
    }

    /// Asynchronously stops all running plugins in reverse start order.
    pub async fn stop_all_async(&self) {
        self.inner.stop_all_internal().await;
    }

    /// Test helper: directly kills the child process of a plugin to simulate an unexpected crash.
    pub async fn kill_for_test_async(&self, id: &str) {
        let running_guard = self.inner.running.read().await;
        if let Some(item) = running_guard.get(id) {
            let mut proc_guard = item.process.lock().await;
            proc_guard.shutdown(Duration::from_millis(10)).await;
        }
    }

    /// Test helper: synchronously dispatches a simulated kill task.
    pub fn kill_for_test(&self, id: &str) {
        let inner = Arc::clone(&self.inner);
        let id_str = id.to_string();
        self.inner.handle.spawn(async move {
            let running_guard = inner.running.read().await;
            if let Some(item) = running_guard.get(&id_str) {
                let mut proc_guard = item.process.lock().await;
                proc_guard.shutdown(Duration::from_millis(10)).await;
            }
        });
    }
}

impl PluginRuntimeInner {
    fn sync_from_host(&self, host: &PluginHost) {
        let resolution = host.last_resolution();
        let discovered = host.discovered();

        {
            let mut order_guard = self.start_order.write().unwrap_or_else(|e| e.into_inner());
            *order_guard = resolution.start_order.clone();
        }

        {
            let mut states_guard = self.states.write().unwrap_or_else(|e| e.into_inner());
            for (id, state) in &resolution.states {
                states_guard
                    .entry(id.clone())
                    .or_insert_with(|| state.clone());
            }
        }

        {
            let mut regs_guard = self
                .registrations
                .write()
                .unwrap_or_else(|e| e.into_inner());
            for (id, disc) in discovered {
                let mut dep_map = HashMap::new();
                if let Some(deps) = resolution.direct_dependencies.get(id) {
                    for dep_id in deps {
                        let ver = discovered
                            .get(dep_id)
                            .map(|p| p.manifest.plugin.version.clone())
                            .unwrap_or_else(|| "1.0.0".to_string());
                        dep_map.insert(dep_id.clone(), ver);
                    }
                }
                let dependents = resolution.dependents.get(id).cloned().unwrap_or_default();
                regs_guard.insert(
                    id.clone(),
                    PluginRegistration {
                        discovered: disc.clone(),
                        dependencies: dep_map,
                        dependents,
                    },
                );
            }
        }
    }

    async fn start_all_internal(self: &Arc<Self>, start_order: &[String]) {
        for id in start_order {
            let current_state = {
                let guard = self.states.read().unwrap_or_else(|e| e.into_inner());
                guard.get(id).cloned()
            };

            if current_state == Some(PluginState::Ready)
                && let Err(e) = self.start_one(id).await
            {
                tracing::error!("Failed to start plugin {id}: {e}");
            }
        }
    }

    fn start_one<'a>(
        self: &'a Arc<Self>,
        id: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            let reg = {
                let regs = self.registrations.read().unwrap_or_else(|e| e.into_inner());
                regs.get(id).cloned().ok_or_else(|| {
                    if lunar_core::lang::is_english() {
                        format!("Plugin not found: {id}")
                    } else {
                        format!("Eklenti bulunamadı: {id}")
                    }
                })?
            };

            {
                let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                states.insert(id.to_string(), PluginState::Starting);
            }

            let (rel_path_opt, has_entrypoint) = match &reg.discovered.manifest.entrypoint {
                Some(ep) => {
                    let rel = ep.bin.as_deref().or(ep.main_py.as_deref());
                    (rel.map(str::to_string), rel.is_some())
                }
                None => (None, false),
            };

            if !has_entrypoint {
                let err_msg = lunar_core::lang::pick(
                    "Bu eklentinin çalıştırılabilir dosyası tanımlı değil",
                    "No executable entrypoint is defined for this plugin",
                )
                .to_string();
                let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                states.insert(id.to_string(), PluginState::Error(err_msg.clone()));
                return Err(err_msg);
            }

            if let Some(ref rel) = rel_path_opt {
                let file_path = reg.discovered.path.join(rel);
                #[cfg(windows)]
                let exe_path = reg.discovered.path.join(format!("{rel}.exe"));
                #[cfg(not(windows))]
                let exe_path = file_path.clone();

                if !file_path.is_file() && !exe_path.is_file() {
                    let err_msg = if lunar_core::lang::is_english() {
                        format!("Executable file not found: {rel}")
                    } else {
                        format!("Çalıştırılabilir dosya bulunamadı: {rel}")
                    };
                    let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                    states.insert(id.to_string(), PluginState::Error(err_msg.clone()));
                    return Err(err_msg);
                }
            }

            let (cmd, args) = match process::resolve_command(&reg.discovered) {
                Ok(pair) => pair,
                Err(e) => {
                    let err_str = e.to_string();
                    let err_msg = if err_str.to_lowercase().contains("entrypoint") {
                        lunar_core::lang::pick(
                            "Bu eklentinin çalıştırılabilir dosyası tanımlı değil",
                            "No executable entrypoint is defined for this plugin",
                        )
                        .to_string()
                    } else if lunar_core::lang::is_english() {
                        format!("Could not resolve launch command: {e}")
                    } else {
                        format!("Çalıştırma komutu çözülemedi: {e}")
                    };
                    let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                    states.insert(id.to_string(), PluginState::Error(err_msg.clone()));
                    return Err(err_msg);
                }
            };

            let cwd = &reg.discovered.path;
            let mut proc = match PluginProcess::spawn(&cmd, &args, cwd).await {
                Ok(p) => p,
                Err(e) => {
                    let cmd_str = cmd.to_string_lossy();
                    let rel = rel_path_opt.as_deref().unwrap_or(&cmd_str);
                    let s = e.to_string();
                    let is_not_found = s.contains("NotFound")
                        || s.contains("os error 2")
                        || s.contains("bulamıyor")
                        || s.to_lowercase().contains("not found");
                    let err_msg = if is_not_found {
                        if lunar_core::lang::is_english() {
                            format!("Executable file not found: {rel}")
                        } else {
                            format!("Çalıştırılabilir dosya bulunamadı: {rel}")
                        }
                    } else if lunar_core::lang::is_english() {
                        format!("Could not start process: {e}")
                    } else {
                        format!("Süreç başlatılamadı: {e}")
                    };
                    let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                    states.insert(id.to_string(), PluginState::Error(err_msg.clone()));
                    return Err(err_msg);
                }
            };

            let init_params = build_initialize_params(&self.config, id, &reg);

            match proc
                .request("initialize", init_params, self.config.init_timeout)
                .await
            {
                Ok(_) => {}
                Err(e) => {
                    let err_str = e.to_string();
                    let is_timeout = err_str.to_lowercase().contains("time")
                        || err_str.to_lowercase().contains("zaman")
                        || err_str.to_lowercase().contains("elapsed")
                        || err_str.to_lowercase().contains("deadline");
                    let err_msg = if is_timeout {
                        lunar_core::lang::pick(
                            "Eklenti başlangıçta yanıt vermedi",
                            "Plugin did not respond during startup",
                        )
                        .to_string()
                    } else if lunar_core::lang::is_english() {
                        format!("Plugin did not respond during startup: {e}")
                    } else {
                        format!("Eklenti başlangıçta yanıt vermedi: {e}")
                    };
                    proc.shutdown(Duration::from_millis(100)).await;
                    let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                    states.insert(id.to_string(), PluginState::Error(err_msg.clone()));
                    return Err(err_msg);
                }
            }

            if let Err(e) = proc.notify("start", Value::Null).await {
                let err_msg = if lunar_core::lang::is_english() {
                    format!("Could not send start notification: {e}")
                } else {
                    format!("Başlatma bildirimi gönderilemedi: {e}")
                };
                proc.shutdown(Duration::from_millis(100)).await;
                let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                states.insert(id.to_string(), PluginState::Error(err_msg.clone()));
                return Err(err_msg);
            }

            let incoming_rx = proc.take_incoming();
            let proc_arc = Arc::new(tokio::sync::Mutex::new(proc));
            let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
            let stopped = Arc::new(AtomicBool::new(false));

            let host_tx = self.host_call_tx.clone();
            let granted_perms = reg.discovered.manifest.all_permissions();
            let config = self.config.clone();
            let stop_rx_sub = stop_rx.clone();
            let stopped_sub = Arc::clone(&stopped);

            if let Some(mut rx) = incoming_rx {
                let proc_clone = Arc::clone(&proc_arc);
                let id_str = id.to_string();
                tokio::spawn(async move {
                    while let Some(msg) = rx.recv().await {
                        match msg {
                            Message::Request(req) => {
                                let perm_result = check_permission(&granted_perms, &req.method);
                                let is_allowed = perm_result.is_ok();
                                tracing::info!(
                                    plugin = %id_str,
                                    method = %req.method,
                                    allowed = is_allowed,
                                    "plugin={} method={} allowed={}",
                                    id_str,
                                    req.method,
                                    is_allowed
                                );

                                let resp = match perm_result {
                                    Err((code, msg)) => Response::err(req.id, code, msg),
                                    Ok(()) => {
                                        let storage_dir = get_storage_dir(&config);
                                        match req.method.as_str() {
                                            "storage.get" => {
                                                match handle_storage_get(
                                                    &storage_dir,
                                                    &id_str,
                                                    &req.params,
                                                ) {
                                                    Ok(val) => Response::ok(req.id, val),
                                                    Err((code, msg)) => {
                                                        Response::err(req.id, code, msg)
                                                    }
                                                }
                                            }
                                            "storage.set" => {
                                                match handle_storage_set(
                                                    &storage_dir,
                                                    &id_str,
                                                    &req.params,
                                                ) {
                                                    Ok(val) => Response::ok(req.id, val),
                                                    Err((code, msg)) => {
                                                        Response::err(req.id, code, msg)
                                                    }
                                                }
                                            }
                                            "ui.notify" => {
                                                match handle_ui_notify(
                                                    &host_tx,
                                                    &id_str,
                                                    &req.params,
                                                ) {
                                                    Ok(val) => Response::ok(req.id, val),
                                                    Err((code, msg)) => {
                                                        Response::err(req.id, code, msg)
                                                    }
                                                }
                                            }
                                            "param.get" => {
                                                match handle_param_get(
                                                    &host_tx,
                                                    &id_str,
                                                    &req.params,
                                                )
                                                .await
                                                {
                                                    Ok(val) => Response::ok(req.id, val),
                                                    Err((code, msg)) => {
                                                        Response::err(req.id, code, msg)
                                                    }
                                                }
                                            }
                                            "param.set" => {
                                                match handle_param_set(
                                                    &host_tx,
                                                    &id_str,
                                                    &req.params,
                                                )
                                                .await
                                                {
                                                    Ok(val) => Response::ok(req.id, val),
                                                    Err((code, msg)) => {
                                                        Response::err(req.id, code, msg)
                                                    }
                                                }
                                            }
                                            "vehicle.command" => {
                                                match handle_vehicle_command(
                                                    &host_tx,
                                                    &id_str,
                                                    &req.params,
                                                )
                                                .await
                                                {
                                                    Ok(val) => Response::ok(req.id, val),
                                                    Err((code, msg)) => {
                                                        Response::err(req.id, code, msg)
                                                    }
                                                }
                                            }
                                            "vehicle.goto" => {
                                                match handle_vehicle_goto(
                                                    &host_tx,
                                                    &id_str,
                                                    &req.params,
                                                )
                                                .await
                                                {
                                                    Ok(val) => Response::ok(req.id, val),
                                                    Err((code, msg)) => {
                                                        Response::err(req.id, code, msg)
                                                    }
                                                }
                                            }
                                            "bus.subscribe" => {
                                                match handle_bus_subscribe(
                                                    host_tx.clone(),
                                                    id_str.clone(),
                                                    Arc::clone(&proc_clone),
                                                    stop_rx_sub.clone(),
                                                    Arc::clone(&stopped_sub),
                                                    &req.params,
                                                ) {
                                                    Ok(val) => Response::ok(req.id, val),
                                                    Err((code, msg)) => {
                                                        Response::err(req.id, code, msg)
                                                    }
                                                }
                                            }
                                            "bus.publish" => Response::ok(
                                                req.id,
                                                serde_json::json!({ "published": true }),
                                            ),
                                            _ => Response::err(
                                                req.id,
                                                rpc::METHOD_NOT_FOUND,
                                                lunar_core::lang::pick(
                                                    "Henüz desteklenmiyor",
                                                    "Not supported yet",
                                                ),
                                            ),
                                        }
                                    }
                                };

                                let guard = proc_clone.lock().await;
                                if let Err(e) = guard.respond(resp).await {
                                    tracing::warn!("Failed to send response to {id_str}: {e}");
                                }
                            }
                            Message::Notification(notif) => {
                                let perm_result = check_permission(&granted_perms, &notif.method);
                                let is_allowed = perm_result.is_ok();
                                tracing::info!(
                                    plugin = %id_str,
                                    method = %notif.method,
                                    allowed = is_allowed,
                                    "plugin={} method={} allowed={}",
                                    id_str,
                                    notif.method,
                                    is_allowed
                                );
                                if is_allowed && notif.method == "ui.notify" {
                                    let _ = handle_ui_notify(&host_tx, &id_str, &notif.params);
                                }
                            }
                            Message::Response(_) => {}
                        }
                    }
                });
            }

            let hb_inner = Arc::clone(self);
            let hb_id = id.to_string();
            let hb_proc = Arc::clone(&proc_arc);
            let hb_stopped = Arc::clone(&stopped);
            tokio::spawn(async move {
                heartbeat_loop(hb_inner, hb_id, hb_proc, stop_rx, hb_stopped).await;
            });

            {
                let mut running = self.running.write().await;
                running.insert(
                    id.to_string(),
                    RunningPlugin {
                        process: proc_arc,
                        stop_tx,
                        stopped,
                    },
                );
            }

            {
                let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                states.insert(id.to_string(), PluginState::Running);
            }

            {
                let mut waiting_guard = self
                    .waiting_reasons
                    .write()
                    .unwrap_or_else(|e| e.into_inner());
                for dep_id in &reg.dependents {
                    if let Some(reasons) = waiting_guard.get_mut(dep_id) {
                        reasons.remove(id);
                        if reasons.is_empty() {
                            waiting_guard.remove(dep_id);
                            let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                            states.insert(dep_id.clone(), PluginState::Running);
                        } else {
                            let mut reasons_vec: Vec<String> = reasons.iter().cloned().collect();
                            reasons_vec.sort();
                            let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                            states.insert(dep_id.clone(), PluginState::Waiting(reasons_vec));
                        }
                    }
                }
            }

            Ok(())
        })
    }

    async fn handle_crash(self: &Arc<Self>, id: &str) {
        let running_item = {
            let mut running = self.running.write().await;
            running.remove(id)
        };

        if let Some(item) = running_item {
            item.stopped.store(true, Ordering::SeqCst);
            let _ = item.stop_tx.send(true);
            let tail = {
                let guard = item.process.lock().await;
                guard.stderr_tail()
            };
            {
                let mut cache = self.stderr_cache.write().unwrap_or_else(|e| e.into_inner());
                cache.insert(id.to_string(), tail);
            }
            let mut proc_guard = item.process.lock().await;
            proc_guard.shutdown(Duration::from_millis(100)).await;
        }

        let crash_msg = lunar_core::lang::pick("Yanıt vermiyor", "Not responding").to_string();
        {
            let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
            states.insert(id.to_string(), PluginState::Crashed(crash_msg.clone()));
        }

        let dependents = {
            let regs = self.registrations.read().unwrap_or_else(|e| e.into_inner());
            regs.get(id)
                .map(|r| r.dependents.clone())
                .unwrap_or_default()
        };

        for dep_id in &dependents {
            let current_state = {
                let states = self.states.read().unwrap_or_else(|e| e.into_inner());
                states.get(dep_id).cloned()
            };

            if matches!(
                current_state,
                Some(PluginState::Running) | Some(PluginState::Waiting(_))
            ) {
                let mut waiting_guard = self
                    .waiting_reasons
                    .write()
                    .unwrap_or_else(|e| e.into_inner());
                let reasons = waiting_guard.entry(dep_id.clone()).or_default();
                reasons.insert(id.to_string());
                let mut reasons_vec: Vec<String> = reasons.iter().cloned().collect();
                reasons_vec.sort();

                let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                states.insert(dep_id.clone(), PluginState::Waiting(reasons_vec));
            }
        }

        let now = Instant::now();
        let should_restart = {
            let mut history = self
                .restart_history
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let timestamps = history.entry(id.to_string()).or_default();
            timestamps.retain(|&t| now.duration_since(t) <= self.config.restart_window);
            if (timestamps.len() as u32) < self.config.max_restarts {
                timestamps.push(now);
                true
            } else {
                false
            }
        };

        if should_restart {
            tracing::info!("Restarting crashed plugin {id} according to policy");
            tokio::time::sleep(Duration::from_millis(50)).await;
            let this = Arc::clone(self);
            let restart_id = id.to_string();
            self.handle.spawn(async move {
                if let Err(e) = this.start_one(&restart_id).await {
                    tracing::error!("Failed to restart plugin {restart_id}: {e}");
                    let mut states = this.states.write().unwrap_or_else(|e| e.into_inner());
                    states.insert(restart_id, PluginState::Crashed(crash_msg));
                }
            });
        } else {
            tracing::warn!(
                "Plugin {id} reached maximum restart limit ({} in {:?}), remaining Crashed",
                self.config.max_restarts,
                self.config.restart_window
            );
        }
    }

    async fn stop_one(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let running_item = {
            let mut running = self.running.write().await;
            running.remove(id)
        };

        if let Some(item) = running_item {
            item.stopped.store(true, Ordering::SeqCst);
            let _ = item.stop_tx.send(true);
            let tail = {
                let guard = item.process.lock().await;
                guard.stderr_tail()
            };
            {
                let mut cache = self.stderr_cache.write().unwrap_or_else(|e| e.into_inner());
                cache.insert(id.to_string(), tail);
            }
            let mut proc_guard = item.process.lock().await;
            proc_guard.shutdown(self.config.shutdown_grace).await;
        }

        {
            let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
            states.insert(id.to_string(), PluginState::Ready);
        }

        let dependents = {
            let regs = self.registrations.read().unwrap_or_else(|e| e.into_inner());
            regs.get(id)
                .map(|r| r.dependents.clone())
                .unwrap_or_default()
        };

        for dep_id in dependents {
            let current_state = {
                let states = self.states.read().unwrap_or_else(|e| e.into_inner());
                states.get(&dep_id).cloned()
            };

            if matches!(
                current_state,
                Some(PluginState::Running) | Some(PluginState::Waiting(_))
            ) {
                let mut waiting_guard = self
                    .waiting_reasons
                    .write()
                    .unwrap_or_else(|e| e.into_inner());
                let reasons = waiting_guard.entry(dep_id.clone()).or_default();
                reasons.insert(id.to_string());
                let mut reasons_vec: Vec<String> = reasons.iter().cloned().collect();
                reasons_vec.sort();

                let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
                states.insert(dep_id, PluginState::Waiting(reasons_vec));
            }
        }

        Ok(())
    }

    async fn stop_all_internal(self: &Arc<Self>) {
        let order: Vec<String> = {
            let guard = self.start_order.read().unwrap_or_else(|e| e.into_inner());
            guard.clone()
        };

        for id in order.iter().rev() {
            let _ = self.stop_one(id).await;
        }
    }
}

/// Computes the persistent per-plugin data directory (`<storage_dir>/<sanitized_id>/files`).
pub fn plugin_data_dir(config: &RuntimeConfig, plugin_id: &str) -> PathBuf {
    let raw = get_storage_dir(config)
        .join(sanitize_plugin_id(plugin_id))
        .join("files");
    if raw.is_absolute() {
        raw
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(raw)
    } else {
        raw
    }
}

fn build_initialize_params(
    config: &RuntimeConfig,
    plugin_id: &str,
    reg: &PluginRegistration,
) -> Value {
    let data_dir = plugin_data_dir(config, plugin_id);
    if let Err(e) = std::fs::create_dir_all(&data_dir) {
        tracing::warn!(
            plugin = %plugin_id,
            path = %data_dir.display(),
            error = %e,
            "Failed to create plugin data_dir"
        );
    }
    let lang = if lunar_core::lang::is_english() {
        "en"
    } else {
        "tr"
    };
    serde_json::json!({
        "core_api": "1",
        "plugin_id": plugin_id,
        "granted_permissions": reg.discovered.manifest.all_permissions(),
        "dependencies": reg.dependencies,
        "data_dir": data_dir,
        "lang": lang,
    })
}

fn get_storage_dir(config: &RuntimeConfig) -> PathBuf {
    if let Some(dir) = &config.storage_dir {
        return dir.clone();
    }
    let base = if let Ok(val) = std::env::var("LUNAR_HOME") {
        PathBuf::from(val)
    } else if let Ok(val) = std::env::var("HOME") {
        PathBuf::from(val).join(".lunaruav")
    } else if let Ok(val) = std::env::var("USERPROFILE") {
        PathBuf::from(val).join(".lunaruav")
    } else {
        PathBuf::from(".").join(".lunaruav")
    };
    base.join("plugin-data")
}

fn sanitize_plugin_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub(crate) fn handle_storage_get(
    storage_dir: &Path,
    plugin_id: &str,
    params: &Value,
) -> Result<Value, (i64, String)> {
    use lunar_core::lang::{describe_io_error, pick};
    let key = params.get("key").and_then(Value::as_str).ok_or_else(|| {
        (
            rpc::INVALID_PARAMS,
            pick(
                "Eksik veya geçersiz 'key' parametresi",
                "Missing or invalid 'key' parameter",
            )
            .to_string(),
        )
    })?;

    if key.chars().count() > 64 {
        return Err((
            rpc::INVALID_PARAMS,
            pick(
                "Anahtar uzunluğu en fazla 64 karakter olabilir",
                "Key length can be at most 64 characters",
            )
            .to_string(),
        ));
    }

    let file_path = storage_dir.join(format!("{}.json", sanitize_plugin_id(plugin_id)));
    let val = if file_path.exists() {
        let content = std::fs::read_to_string(&file_path).map_err(|e| {
            (
                rpc::INTERNAL_ERROR,
                format!(
                    "{}: {}",
                    pick("Depolama dosyası okunamadı", "Could not read storage file"),
                    describe_io_error(&e)
                ),
            )
        })?;
        let json_map: serde_json::Map<String, Value> =
            serde_json::from_str(&content).map_err(|e| {
                (
                    rpc::INTERNAL_ERROR,
                    format!(
                        "{}: {e}",
                        pick(
                            "Depolama JSON ayrıştırılamadı",
                            "Could not parse storage JSON"
                        )
                    ),
                )
            })?;
        json_map.get(key).cloned().unwrap_or(Value::Null)
    } else {
        Value::Null
    };

    Ok(serde_json::json!({
        "key": key,
        "value": val,
    }))
}

pub(crate) fn handle_storage_set(
    storage_dir: &Path,
    plugin_id: &str,
    params: &Value,
) -> Result<Value, (i64, String)> {
    use lunar_core::lang::{describe_io_error, pick};
    let key = params.get("key").and_then(Value::as_str).ok_or_else(|| {
        (
            rpc::INVALID_PARAMS,
            pick(
                "Eksik veya geçersiz 'key' parametresi",
                "Missing or invalid 'key' parameter",
            )
            .to_string(),
        )
    })?;

    if key.chars().count() > 64 {
        return Err((
            rpc::INVALID_PARAMS,
            pick(
                "Anahtar uzunluğu en fazla 64 karakter olabilir",
                "Key length can be at most 64 characters",
            )
            .to_string(),
        ));
    }

    let value = params.get("value").cloned().ok_or_else(|| {
        (
            rpc::INVALID_PARAMS,
            pick("Eksik 'value' parametresi", "Missing 'value' parameter").to_string(),
        )
    })?;

    let file_path = storage_dir.join(format!("{}.json", sanitize_plugin_id(plugin_id)));

    let mut json_map: serde_json::Map<String, Value> = if file_path.exists() {
        let content = std::fs::read_to_string(&file_path).map_err(|e| {
            (
                rpc::INTERNAL_ERROR,
                format!(
                    "{}: {}",
                    pick("Depolama dosyası okunamadı", "Could not read storage file"),
                    describe_io_error(&e)
                ),
            )
        })?;
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::Map::new()
    };

    json_map.insert(key.to_string(), value.clone());

    let serialized = serde_json::to_string_pretty(&json_map).map_err(|e| {
        (
            rpc::INTERNAL_ERROR,
            format!(
                "{}: {e}",
                pick("JSON serileştirilemedi", "Could not serialize JSON")
            ),
        )
    })?;

    if serialized.len() > 1024 * 1024 {
        return Err((
            rpc::INVALID_PARAMS,
            pick(
                "Depolama boyutu 1 MiB sınırını aşıyor",
                "Storage size exceeds the 1 MiB limit",
            )
            .to_string(),
        ));
    }

    if let Some(parent) = file_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            (
                rpc::INTERNAL_ERROR,
                format!(
                    "{}: {}",
                    pick("Dizin oluşturulamadı", "Could not create directory"),
                    describe_io_error(&e)
                ),
            )
        })?;
    }

    let tmp_path = file_path.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp_path, serialized.as_bytes()).map_err(|e| {
        (
            rpc::INTERNAL_ERROR,
            format!(
                "{}: {}",
                pick(
                    "Geçici dosyaya yazılamadı",
                    "Could not write temporary file"
                ),
                describe_io_error(&e)
            ),
        )
    })?;

    if let Err(e) = std::fs::rename(&tmp_path, &file_path) {
        let _ = std::fs::remove_file(&file_path);
        if let Err(e2) = std::fs::rename(&tmp_path, &file_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err((
                rpc::INTERNAL_ERROR,
                format!(
                    "{}: {} / {}",
                    pick("Atomik dosya yazma başarısız", "Atomic file write failed"),
                    describe_io_error(&e),
                    describe_io_error(&e2)
                ),
            ));
        }
    }

    Ok(serde_json::json!({
        "key": key,
        "value": value,
    }))
}

fn handle_ui_notify(
    host_call_tx: &tokio::sync::mpsc::UnboundedSender<HostCall>,
    plugin_id: &str,
    params: &Value,
) -> Result<Value, (i64, String)> {
    use lunar_core::lang::pick;
    let text = params.get("text").and_then(Value::as_str).ok_or_else(|| {
        (
            rpc::INVALID_PARAMS,
            pick(
                "Eksik veya geçersiz 'text' parametresi",
                "Missing or invalid 'text' parameter",
            )
            .to_string(),
        )
    })?;

    if text.chars().count() > 300 {
        return Err((
            rpc::INVALID_PARAMS,
            pick(
                "Bildirim metni 300 karakterden uzun olamaz",
                "Notification text cannot exceed 300 characters",
            )
            .to_string(),
        ));
    }

    let level = params
        .get("level")
        .and_then(Value::as_str)
        .unwrap_or("info");

    if level != "info" && level != "warning" && level != "error" {
        return Err((
            rpc::INVALID_PARAMS,
            pick(
                "Geçersiz 'level' parametresi (info, warning, error olmalı)",
                "Invalid 'level' parameter (must be info, warning, or error)",
            )
            .to_string(),
        ));
    }

    let _ = host_call_tx.send(HostCall::Notify {
        plugin_id: plugin_id.to_string(),
        level: level.to_string(),
        text: text.to_string(),
    });

    Ok(Value::Null)
}

async fn handle_param_get(
    host_call_tx: &tokio::sync::mpsc::UnboundedSender<HostCall>,
    plugin_id: &str,
    params: &Value,
) -> Result<Value, (i64, String)> {
    use lunar_core::lang::pick;
    let name = params.get("name").and_then(Value::as_str).ok_or_else(|| {
        (
            rpc::INVALID_PARAMS,
            pick(
                "Eksik veya geçersiz 'name' parametresi",
                "Missing or invalid 'name' parameter",
            )
            .to_string(),
        )
    })?;

    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    if host_call_tx
        .send(HostCall::ParamGet {
            plugin_id: plugin_id.to_string(),
            name: name.to_string(),
            reply: reply_tx,
        })
        .is_err()
    {
        return Err((
            rpc::INTERNAL_ERROR,
            pick("Host çağrı kanalı kapandı", "Host call channel closed").to_string(),
        ));
    }

    match tokio::time::timeout(Duration::from_secs(2), reply_rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err((
            rpc::INTERNAL_ERROR,
            pick("Host yanıt kanalı kapandı", "Host reply channel closed").to_string(),
        )),
        Err(_) => Err((
            rpc::TIMEOUT,
            pick("Zaman aşımı (2 sn)", "Timeout (2 s)").to_string(),
        )),
    }
}

async fn handle_vehicle_command(
    host_call_tx: &tokio::sync::mpsc::UnboundedSender<HostCall>,
    plugin_id: &str,
    params: &Value,
) -> Result<Value, (i64, String)> {
    use lunar_core::lang::{is_english, pick};
    let cmd = params.get("cmd").and_then(Value::as_str).ok_or_else(|| {
        (
            rpc::INVALID_PARAMS,
            pick(
                "Eksik veya geçersiz 'cmd' parametresi",
                "Missing or invalid 'cmd' parameter",
            )
            .to_string(),
        )
    })?;

    if !crate::api::plugin_command_allowed(cmd) {
        return Err((
            rpc::PERMISSION_DENIED,
            if is_english() {
                format!("Plugins cannot send this command: {cmd}")
            } else {
                format!("Eklentiler bu komutu gönderemez: {cmd}")
            },
        ));
    }

    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    if host_call_tx
        .send(HostCall::VehicleCommand {
            plugin_id: plugin_id.to_string(),
            cmd: cmd.to_string(),
            params: params.clone(),
            reply: reply_tx,
        })
        .is_err()
    {
        return Err((
            rpc::INTERNAL_ERROR,
            pick("Host çağrı kanalı kapandı", "Host call channel closed").to_string(),
        ));
    }

    match tokio::time::timeout(Duration::from_secs(10), reply_rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err((
            rpc::INTERNAL_ERROR,
            pick("Host yanıt kanalı kapandı", "Host reply channel closed").to_string(),
        )),
        Err(_) => Err((
            rpc::TIMEOUT,
            pick("Zaman aşımı (10 sn)", "Timeout (10 s)").to_string(),
        )),
    }
}

async fn handle_vehicle_goto(
    host_call_tx: &tokio::sync::mpsc::UnboundedSender<HostCall>,
    plugin_id: &str,
    params: &Value,
) -> Result<Value, (i64, String)> {
    use lunar_core::lang::pick;
    if !crate::api::plugin_command_allowed("goto") {
        return Err((
            rpc::PERMISSION_DENIED,
            pick(
                "Eklentiler bu komutu gönderemez: goto",
                "Plugins cannot send this command: goto",
            )
            .to_string(),
        ));
    }

    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    if host_call_tx
        .send(HostCall::VehicleCommand {
            plugin_id: plugin_id.to_string(),
            cmd: "goto".to_string(),
            params: params.clone(),
            reply: reply_tx,
        })
        .is_err()
    {
        return Err((
            rpc::INTERNAL_ERROR,
            pick("Host çağrı kanalı kapandı", "Host call channel closed").to_string(),
        ));
    }

    match tokio::time::timeout(Duration::from_secs(10), reply_rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err((
            rpc::INTERNAL_ERROR,
            pick("Host yanıt kanalı kapandı", "Host reply channel closed").to_string(),
        )),
        Err(_) => Err((
            rpc::TIMEOUT,
            pick("Zaman aşımı (10 sn)", "Timeout (10 s)").to_string(),
        )),
    }
}

async fn handle_param_set(
    host_call_tx: &tokio::sync::mpsc::UnboundedSender<HostCall>,
    plugin_id: &str,
    params: &Value,
) -> Result<Value, (i64, String)> {
    use lunar_core::lang::pick;
    let name = params.get("name").and_then(Value::as_str).ok_or_else(|| {
        (
            rpc::INVALID_PARAMS,
            pick(
                "Eksik veya geçersiz 'name' parametresi",
                "Missing or invalid 'name' parameter",
            )
            .to_string(),
        )
    })?;

    let value = params
        .get("value")
        .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
        .ok_or_else(|| {
            (
                rpc::INVALID_PARAMS,
                pick(
                    "Eksik veya geçersiz 'value' parametresi",
                    "Missing or invalid 'value' parameter",
                )
                .to_string(),
            )
        })?;

    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    if host_call_tx
        .send(HostCall::ParamSet {
            plugin_id: plugin_id.to_string(),
            name: name.to_string(),
            value,
            reply: reply_tx,
        })
        .is_err()
    {
        return Err((
            rpc::INTERNAL_ERROR,
            pick("Host çağrı kanalı kapandı", "Host call channel closed").to_string(),
        ));
    }

    match tokio::time::timeout(Duration::from_secs(10), reply_rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err((
            rpc::INTERNAL_ERROR,
            pick("Host yanıt kanalı kapandı", "Host reply channel closed").to_string(),
        )),
        Err(_) => Err((
            rpc::TIMEOUT,
            pick("Zaman aşımı (10 sn)", "Timeout (10 s)").to_string(),
        )),
    }
}

fn handle_bus_subscribe(
    host_call_tx: tokio::sync::mpsc::UnboundedSender<HostCall>,
    plugin_id: String,
    proc_arc: Arc<tokio::sync::Mutex<PluginProcess>>,
    stop_rx: tokio::sync::watch::Receiver<bool>,
    stopped: Arc<AtomicBool>,
    params: &Value,
) -> Result<Value, (i64, String)> {
    let topic = params
        .get("topic")
        .and_then(Value::as_str)
        .unwrap_or("telemetry");

    if topic != "telemetry" {
        return Err((
            rpc::INVALID_PARAMS,
            if lunar_core::lang::is_english() {
                format!("Unsupported topic: '{topic}' (only 'telemetry' is supported)")
            } else {
                format!("Desteklenmeyen konu: '{topic}' (yalnızca 'telemetry' destekleniyor)")
            },
        ));
    }

    let max_hz = params.get("max_hz").and_then(Value::as_f64).unwrap_or(1.0);

    let hz = max_hz.clamp(0.1, 10.0);
    let interval = Duration::from_secs_f64(1.0 / hz);

    let sub_id = plugin_id;
    tokio::spawn(async move {
        let mut stop_rx = stop_rx;
        let mut ticker = tokio::time::interval(interval);
        ticker.tick().await;

        loop {
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() || stopped.load(Ordering::SeqCst) {
                        break;
                    }
                }
                _ = ticker.tick() => {}
            }

            if *stop_rx.borrow() || stopped.load(Ordering::SeqCst) {
                break;
            }

            let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
            if host_call_tx
                .send(HostCall::Telemetry {
                    plugin_id: sub_id.clone(),
                    reply: reply_tx,
                })
                .is_err()
            {
                break;
            }

            if let Ok(Ok(Ok(telemetry_data))) =
                tokio::time::timeout(Duration::from_millis(500), reply_rx).await
            {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let notif_params = serde_json::json!({
                    "topic": "telemetry",
                    "data": telemetry_data,
                });
                let guard = proc_arc.lock().await;
                if guard.notify("bus.event", notif_params).await.is_err() {
                    break;
                }
            }
        }
    });

    Ok(serde_json::json!({
        "subscribed": true,
        "topic": "telemetry",
    }))
}

async fn heartbeat_loop(
    inner: Arc<PluginRuntimeInner>,
    id: String,
    proc: Arc<tokio::sync::Mutex<PluginProcess>>,
    mut stop_rx: tokio::sync::watch::Receiver<bool>,
    stopped: Arc<AtomicBool>,
) {
    let mut consecutive_misses = 0u32;

    loop {
        tokio::select! {
            _ = stop_rx.changed() => {
                if *stop_rx.borrow() || stopped.load(Ordering::SeqCst) {
                    return;
                }
            }
            _ = tokio::time::sleep(inner.config.ping_interval) => {}
        }

        if *stop_rx.borrow() || stopped.load(Ordering::SeqCst) {
            return;
        }

        let exited = {
            let mut guard = proc.lock().await;
            guard.try_exit_status().is_some()
        };

        let ping_failed = if exited {
            true
        } else {
            let res = {
                let guard = proc.lock().await;
                guard
                    .request("ping", Value::Null, inner.config.ping_timeout)
                    .await
            };
            res.is_err()
        };

        if stopped.load(Ordering::SeqCst) {
            return;
        }

        if ping_failed {
            consecutive_misses += 1;
            tracing::warn!(
                "Ping failed for plugin {id} ({consecutive_misses}/{})",
                inner.config.max_misses
            );

            if consecutive_misses >= inner.config.max_misses || exited {
                tracing::error!("Plugin {id} crashed; triggering crash recovery");
                inner.handle_crash(&id).await;
                return;
            }
        } else {
            consecutive_misses = 0;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use tempfile::tempdir;

    fn echo_plugin_bin() -> PathBuf {
        if let Ok(path) = std::env::var("CARGO_BIN_EXE_lunar-echo-plugin") {
            return PathBuf::from(path);
        }
        if let Some(path) = option_env!("CARGO_BIN_EXE_lunar-echo-plugin") {
            return PathBuf::from(path);
        }

        let mut p = std::env::current_exe().expect("current exe");
        p.pop();
        if p.file_name().map(|n| n == "deps").unwrap_or(false) {
            p.pop();
        }
        let bin_name = if cfg!(windows) {
            "lunar-echo-plugin.exe"
        } else {
            "lunar-echo-plugin"
        };
        let target = p.join(bin_name);
        if target.exists() {
            return target;
        }
        // Newer cargo may keep test binaries in a separate build dir, so also
        // look in the workspace's final artifact dir (target/debug).
        let target_dir = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("..")
                    .join("target")
            });
        let target = target_dir.join("debug").join(bin_name);
        if target.exists() {
            return target;
        }

        let status = std::process::Command::new("cargo")
            .args([
                "build",
                "-p",
                "lunar-plugin-host",
                "--bin",
                "lunar-echo-plugin",
            ])
            .status();
        if let Ok(st) = status
            && st.success()
            && target.exists()
        {
            return target;
        }
        target
    }

    fn setup_test_plugins(dir: &std::path::Path) -> (PathBuf, PathBuf) {
        let exe = echo_plugin_bin();
        assert!(
            exe.exists(),
            "lunar-echo-plugin binary must exist at {exe:?}"
        );

        let exe_name = if cfg!(windows) {
            "lunar-echo-plugin.exe"
        } else {
            "lunar-echo-plugin"
        };

        let plugin_a_dir = dir.join("plugin-a");
        let plugin_a_bin_dir = plugin_a_dir.join("bin");
        fs::create_dir_all(&plugin_a_bin_dir).expect("create plugin-a bin dir");
        let dest_a = plugin_a_bin_dir.join(exe_name);
        fs::copy(&exe, &dest_a).expect("copy echo binary to plugin-a");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&dest_a).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&dest_a, perms).unwrap();
        }

        let manifest_a = r#"
[plugin]
id = "plugin-a"
name = "Plugin A"
version = "1.0.0"
description = "Echo plugin A"
authors = ["Test Author"]

[entrypoint]
bin = "bin/lunar-echo-plugin"
"#;
        fs::write(plugin_a_dir.join("plugin.toml"), manifest_a).expect("write plugin-a manifest");

        let plugin_b_dir = dir.join("plugin-b");
        let plugin_b_bin_dir = plugin_b_dir.join("bin");
        fs::create_dir_all(&plugin_b_bin_dir).expect("create plugin-b bin dir");
        let dest_b = plugin_b_bin_dir.join(exe_name);
        fs::copy(&exe, &dest_b).expect("copy echo binary to plugin-b");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&dest_b).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&dest_b, perms).unwrap();
        }

        let manifest_b = r#"
[plugin]
id = "plugin-b"
name = "Plugin B"
version = "1.0.0"
description = "Echo plugin B depending on A"
authors = ["Test Author"]

[dependencies]
plugin-a = ">=1.0.0"

[entrypoint]
bin = "bin/lunar-echo-plugin"
"#;
        fs::write(plugin_b_dir.join("plugin.toml"), manifest_b).expect("write plugin-b manifest");

        (plugin_a_dir, plugin_b_dir)
    }

    #[tokio::test]
    async fn test_full_lifecycle_and_dependent_recovery() {
        let temp = tempdir().expect("tempdir");
        setup_test_plugins(temp.path());

        let mut host = PluginHost::new();
        host.add_search_path(temp.path());

        let list = host.list_plugins();
        assert_eq!(list.len(), 2);
        assert_eq!(
            host.last_resolution().start_order,
            vec!["plugin-a", "plugin-b"]
        );

        let config = RuntimeConfig {
            ping_interval: Duration::from_millis(80),
            ping_timeout: Duration::from_millis(50),
            max_misses: 2,
            init_timeout: Duration::from_secs(3),
            shutdown_grace: Duration::from_secs(1),
            restart_window: Duration::from_secs(300),
            max_restarts: 3,
            storage_dir: None,
        };

        let handle = tokio::runtime::Handle::current();
        let rt = PluginRuntime::with_config(handle, config);
        host.attach_runtime(rt.clone());

        // 1. Start all: starts in dependency order (plugin-a first, then plugin-b)
        rt.start_all(&host);

        let start = Instant::now();
        while Instant::now().duration_since(start) < Duration::from_secs(5) {
            let states = rt.states();
            if states.get("plugin-a") == Some(&PluginState::Running)
                && states.get("plugin-b") == Some(&PluginState::Running)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }

        assert_eq!(rt.states().get("plugin-a"), Some(&PluginState::Running));
        assert_eq!(rt.states().get("plugin-b"), Some(&PluginState::Running));

        // UI list_plugins() reflects Running states
        let details = host.list_plugins();
        let state_a = details
            .iter()
            .find(|p| p.id == "plugin-a")
            .unwrap()
            .state
            .clone();
        let state_b = details
            .iter()
            .find(|p| p.id == "plugin-b")
            .unwrap()
            .state
            .clone();
        assert_eq!(state_a, PluginState::Running);
        assert_eq!(state_b, PluginState::Running);

        // 2. Kill plugin-a: Crashed then restarted -> Running; dependent plugin-b goes Waiting
        rt.kill_for_test("plugin-a");

        let mut saw_waiting = false;
        let mut saw_crashed = false;
        let wait_start = Instant::now();

        while Instant::now().duration_since(wait_start) < Duration::from_secs(6) {
            let states = rt.states();
            if matches!(states.get("plugin-a"), Some(PluginState::Crashed(_))) {
                saw_crashed = true;
            }
            if matches!(states.get("plugin-b"), Some(PluginState::Waiting(_))) {
                saw_waiting = true;
            }
            if saw_waiting
                && states.get("plugin-a") == Some(&PluginState::Running)
                && states.get("plugin-b") == Some(&PluginState::Running)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        assert!(
            saw_crashed || saw_waiting,
            "plugin-a should crash and plugin-b should enter Waiting state"
        );
        assert!(saw_waiting, "dependent plugin-b must enter Waiting state");
        assert_eq!(rt.states().get("plugin-a"), Some(&PluginState::Running));
        assert_eq!(rt.states().get("plugin-b"), Some(&PluginState::Running));

        // Verify stderr tail is available
        let tail_a = rt.stderr_tail("plugin-a");
        assert!(
            !tail_a.is_empty(),
            "plugin-a should have captured stderr lines"
        );

        // 3. Stop all: stops both in reverse order
        rt.stop_all_async().await;

        let states_after_stop = rt.states();
        assert_eq!(states_after_stop.get("plugin-a"), Some(&PluginState::Ready));
        assert_eq!(states_after_stop.get("plugin-b"), Some(&PluginState::Ready));
    }

    #[tokio::test]
    async fn test_max_restarts_limit() {
        let temp = tempdir().expect("tempdir");
        setup_test_plugins(temp.path());

        let mut host = PluginHost::new();
        host.add_search_path(temp.path());

        let config = RuntimeConfig {
            ping_interval: Duration::from_millis(50),
            ping_timeout: Duration::from_millis(30),
            max_misses: 2,
            init_timeout: Duration::from_secs(3),
            shutdown_grace: Duration::from_secs(1),
            restart_window: Duration::from_secs(300),
            max_restarts: 1, // Only 1 restart allowed
            storage_dir: None,
        };

        let handle = tokio::runtime::Handle::current();
        let rt = PluginRuntime::with_config(handle, config);
        host.attach_runtime(rt.clone());

        rt.start_all_async(&host).await;

        let start = Instant::now();
        while Instant::now().duration_since(start) < Duration::from_secs(4) {
            if rt.states().get("plugin-a") == Some(&PluginState::Running) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(rt.states().get("plugin-a"), Some(&PluginState::Running));

        // First kill -> 1st restart allowed -> Running
        rt.kill_for_test("plugin-a");
        let start = Instant::now();
        while Instant::now().duration_since(start) < Duration::from_secs(4) {
            if rt.states().get("plugin-a") == Some(&PluginState::Running) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(rt.states().get("plugin-a"), Some(&PluginState::Running));

        // Second kill -> max restarts reached -> stays Crashed
        rt.kill_for_test("plugin-a");
        let start = Instant::now();
        while Instant::now().duration_since(start) < Duration::from_secs(4) {
            if matches!(rt.states().get("plugin-a"), Some(PluginState::Crashed(_))) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert!(matches!(
            rt.states().get("plugin-a"),
            Some(PluginState::Crashed(_))
        ));

        rt.stop_all_async().await;
    }

    #[test]
    fn test_host_without_runtime_returns_turkish_error() {
        let host = PluginHost::new();
        let res_start = host.start_plugin("dummy");
        assert_eq!(
            res_start,
            Err("Plugin çalıştırma Aşama 8b'de eklenecektir".to_string())
        );
        let res_stop = host.stop_plugin("dummy");
        assert_eq!(
            res_stop,
            Err("Plugin durdurma Aşama 8b'de eklenecektir".to_string())
        );
    }

    #[test]
    fn test_storage_round_trip() {
        let temp = tempdir().expect("tempdir");
        let storage_dir = temp.path().join("plugin-data");

        // 1. Initial get on empty storage -> returns null value
        let get_params = serde_json::json!({ "key": "threshold" });
        let res = handle_storage_get(&storage_dir, "test.plugin", &get_params).expect("get");
        assert_eq!(res["key"], "threshold");
        assert_eq!(res["value"], Value::Null);

        // 2. Set key to float 0.85
        let set_params = serde_json::json!({ "key": "threshold", "value": 0.85 });
        let set_res = handle_storage_set(&storage_dir, "test.plugin", &set_params).expect("set");
        assert_eq!(set_res["key"], "threshold");
        assert_eq!(set_res["value"], 0.85);

        // 3. Get key -> returns 0.85
        let get_res = handle_storage_get(&storage_dir, "test.plugin", &get_params).expect("get");
        assert_eq!(get_res["key"], "threshold");
        assert_eq!(get_res["value"], 0.85);

        // 4. Update key with another type (string)
        let set_params2 = serde_json::json!({ "key": "mode", "value": "auto" });
        handle_storage_set(&storage_dir, "test.plugin", &set_params2).expect("set 2");

        let get_mode = handle_storage_get(
            &storage_dir,
            "test.plugin",
            &serde_json::json!({ "key": "mode" }),
        )
        .expect("get mode");
        assert_eq!(get_mode["value"], "auto");

        // Old key still preserved
        let get_thresh =
            handle_storage_get(&storage_dir, "test.plugin", &get_params).expect("get thresh");
        assert_eq!(get_thresh["value"], 0.85);
    }

    #[test]
    fn test_storage_key_limit() {
        let temp = tempdir().expect("tempdir");
        let storage_dir = temp.path().join("plugin-data");

        // Exactly 64 chars -> Ok
        let key_64 = "a".repeat(64);
        let set_ok = handle_storage_set(
            &storage_dir,
            "test.plugin",
            &serde_json::json!({ "key": key_64, "value": 123 }),
        );
        assert!(set_ok.is_ok());

        // 65 chars -> INVALID_PARAMS
        let key_65 = "a".repeat(65);
        let set_err = handle_storage_set(
            &storage_dir,
            "test.plugin",
            &serde_json::json!({ "key": key_65, "value": 123 }),
        );
        assert!(matches!(set_err, Err((rpc::INVALID_PARAMS, _))));

        let get_err = handle_storage_get(
            &storage_dir,
            "test.plugin",
            &serde_json::json!({ "key": key_65 }),
        );
        assert!(matches!(get_err, Err((rpc::INVALID_PARAMS, _))));
    }

    #[test]
    fn test_storage_size_limit() {
        let temp = tempdir().expect("tempdir");
        let storage_dir = temp.path().join("plugin-data");

        // Value exceeding 1 MiB -> rejected with INVALID_PARAMS
        let big_str = "x".repeat(1024 * 1024 + 10);
        let set_err = handle_storage_set(
            &storage_dir,
            "test.plugin",
            &serde_json::json!({ "key": "big_key", "value": big_str }),
        );
        assert!(matches!(set_err, Err((rpc::INVALID_PARAMS, _))));
    }

    #[test]
    fn test_storage_atomic_write() {
        let temp = tempdir().expect("tempdir");
        let storage_dir = temp.path().join("plugin-data");

        let set_params = serde_json::json!({ "key": "saved_key", "value": true });
        handle_storage_set(&storage_dir, "atomic.plugin", &set_params).expect("set");

        let target_file = storage_dir.join("atomic.plugin.json");
        assert!(target_file.exists());
        let content = std::fs::read_to_string(target_file).expect("read");
        assert!(content.contains("saved_key"));
    }

    #[tokio::test]
    async fn test_plugin_missing_entrypoint_file_error() {
        let temp = tempdir().expect("tempdir");
        let plugin_dir = temp.path().join("missing-bin");
        fs::create_dir_all(&plugin_dir).expect("create dir");

        let manifest = r#"
[plugin]
id = "missing-bin"
name = "Missing Bin Plugin"
version = "1.0.0"

[entrypoint]
bin = "bin/nonexistent-binary"
"#;
        fs::write(plugin_dir.join("plugin.toml"), manifest).expect("write manifest");

        let mut host = PluginHost::new();
        host.add_search_path(temp.path());

        let handle = tokio::runtime::Handle::current();
        let rt = PluginRuntime::new(handle);
        host.attach_runtime(rt.clone());

        let res = rt.start_async("missing-bin", &host).await;
        assert_eq!(
            res,
            Err("Çalıştırılabilir dosya bulunamadı: bin/nonexistent-binary".to_string())
        );

        let states = rt.states();
        assert_eq!(
            states.get("missing-bin"),
            Some(&PluginState::Error(
                "Çalıştırılabilir dosya bulunamadı: bin/nonexistent-binary".to_string()
            ))
        );

        let details = host.list_plugins();
        let detail = details
            .iter()
            .find(|p| p.id == "missing-bin")
            .expect("detail");
        assert_eq!(
            detail.state,
            PluginState::Error(
                "Çalıştırılabilir dosya bulunamadı: bin/nonexistent-binary".to_string()
            )
        );
    }

    #[tokio::test]
    async fn test_plugin_no_entrypoint_error() {
        let temp = tempdir().expect("tempdir");
        let plugin_dir = temp.path().join("no-ep");
        fs::create_dir_all(&plugin_dir).expect("create dir");

        let manifest = r#"
[plugin]
id = "no-ep"
name = "No Entrypoint Plugin"
version = "1.0.0"
"#;
        fs::write(plugin_dir.join("plugin.toml"), manifest).expect("write manifest");

        let mut host = PluginHost::new();
        host.add_search_path(temp.path());

        let handle = tokio::runtime::Handle::current();
        let rt = PluginRuntime::new(handle);
        host.attach_runtime(rt.clone());

        let res = rt.start_async("no-ep", &host).await;
        assert_eq!(
            res,
            Err("Bu eklentinin çalıştırılabilir dosyası tanımlı değil".to_string())
        );

        let states = rt.states();
        assert_eq!(
            states.get("no-ep"),
            Some(&PluginState::Error(
                "Bu eklentinin çalıştırılabilir dosyası tanımlı değil".to_string()
            ))
        );
    }

    #[test]
    fn test_build_initialize_params_includes_data_dir_and_lang() {
        let temp = tempdir().expect("tempdir");
        let config = RuntimeConfig {
            storage_dir: Some(temp.path().to_path_buf()),
            ..Default::default()
        };
        let manifest = crate::manifest::PluginManifest::from_toml(
            r#"
            [plugin]
            id = "ornek.test"
            name = "Test"
            version = "1.0.0"
            permissions = ["telemetry_read"]
            "#,
        )
        .expect("manifest");
        let reg = PluginRegistration {
            discovered: DiscoveredPlugin {
                manifest,
                path: temp.path().to_path_buf(),
            },
            dependencies: HashMap::from([("dep-a".to_string(), "0.1.0".to_string())]),
            dependents: Vec::new(),
        };

        let tr_params = lunar_core::lang::with_language(false, || {
            build_initialize_params(&config, "ornek/test", &reg)
        });
        assert_eq!(tr_params["core_api"], "1");
        assert_eq!(tr_params["plugin_id"], "ornek/test");
        assert_eq!(tr_params["lang"], "tr");
        assert_eq!(
            tr_params["granted_permissions"],
            serde_json::json!(["telemetry_read"])
        );
        assert_eq!(
            tr_params["dependencies"],
            serde_json::json!({"dep-a": "0.1.0"})
        );
        let data_dir_str = tr_params["data_dir"].as_str().expect("data_dir string");
        let data_dir = PathBuf::from(data_dir_str);
        assert!(
            data_dir.is_absolute(),
            "data_dir must be absolute: {data_dir:?}"
        );
        assert_eq!(data_dir, temp.path().join("ornek_test").join("files"));
        assert!(data_dir.is_dir(), "data_dir should have been created");

        let en_params = lunar_core::lang::with_language(true, || {
            build_initialize_params(&config, "ornek/test", &reg)
        });
        assert_eq!(en_params["lang"], "en");

        let rt = PluginRuntime::with_config(
            tokio::runtime::Builder::new_current_thread()
                .build()
                .expect("rt")
                .handle()
                .clone(),
            config.clone(),
        );
        assert_eq!(rt.data_dir("ornek/test"), data_dir);
        assert_eq!(plugin_data_dir(&config, "ornek/test"), data_dir);
    }
}
