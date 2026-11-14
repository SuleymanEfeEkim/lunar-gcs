//! Plugin management wrapper for `lunar_plugin_host`.
//!
//! Exposes thread-safe listing of installed plugins, dependency analysis,
//! persistent enabling/disabling, process lifecycle control, and host call draining (041e).

use std::collections::HashMap;
use std::sync::Mutex;

use lunar_plugin_host::rpc;
pub use lunar_plugin_host::{
    DiscoveredPlugin, HostCall, PluginDetail, PluginHost, PluginRuntime, PluginState,
    RuntimeConfig, check_permission,
};

use crate::auth::Permission;
use crate::session::{EventSeverity, Session, SessionStatus};

/// Thread-safe manager for plugins installed on the system and their running processes.
pub struct PluginManager {
    host: Mutex<PluginHost>,
    runtime: PluginRuntime,
    host_calls_rx: Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<HostCall>>>,
}

impl Default for PluginManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginManager {
    /// Creates a new plugin manager and discovers available plugins with current tokio handle if available.
    pub fn new() -> Self {
        let handle = tokio::runtime::Handle::try_current().ok();
        Self::with_handle_opt(handle)
    }

    /// Creates a new plugin manager with an explicit tokio runtime handle.
    pub fn with_handle(handle: tokio::runtime::Handle) -> Self {
        Self::with_handle_opt(Some(handle))
    }

    fn with_handle_opt(handle_opt: Option<tokio::runtime::Handle>) -> Self {
        let handle = match handle_opt {
            Some(h) => h,
            None => match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => {
                    let h = rt.handle().clone();
                    std::mem::forget(rt);
                    h
                }
                Err(_) => tokio::runtime::Handle::current(),
            },
        };

        let runtime = PluginRuntime::new(handle);
        let host_calls_rx = runtime.take_host_calls();
        let mut host = PluginHost::new();
        host.attach_runtime(runtime.clone());

        Self {
            host: Mutex::new(host),
            runtime,
            host_calls_rx: Mutex::new(host_calls_rx),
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
    pub fn toggle_enable(
        &self,
        session: &Session,
        id: &str,
        enable: bool,
    ) -> Result<Vec<String>, String> {
        if !session.authorize(Permission::AppAdmin, "Eklenti aç/kapat") {
            return Err("Bu işlem için yetkiniz yok".to_string());
        }
        let mut host = self
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(host.enable_plugin(id, enable))
    }

    /// Starts an installed plugin process.
    pub fn start(&self, session: &Session, id: &str) -> Result<(), String> {
        if !session.authorize(Permission::AppAdmin, "Eklenti başlat") {
            return Err("Bu işlem için yetkiniz yok".to_string());
        }
        let host = self
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.runtime.start(id, &host).map_err(|e| e.to_string())
    }

    /// Stops a running plugin process.
    pub fn stop(&self, session: &Session, id: &str) -> Result<(), String> {
        if !session.authorize(Permission::AppAdmin, "Eklenti durdur") {
            return Err("Bu işlem için yetkiniz yok".to_string());
        }
        self.runtime.stop(id).map_err(|e| e.to_string())
    }

    /// Returns active plugins that depend on `id`.
    pub fn active_dependents_of(&self, id: &str) -> Vec<String> {
        let host = self
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        host.active_dependents_of(id)
    }

    /// Starts all ready plugins in topological order.
    pub fn start_all(&self) {
        let host = self
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.runtime.start_all(&host);
    }

    /// Stops all running plugins in reverse topological order.
    pub fn stop_all(&self) {
        self.runtime.stop_all();
    }

    /// Returns the current state map of all discovered plugins.
    pub fn states(&self) -> HashMap<String, PluginState> {
        let mut map = {
            let host = self
                .host
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut m = HashMap::new();
            for p in host.list_plugins() {
                m.insert(p.id, p.state);
            }
            m
        };
        let rt_states = self.runtime.states();
        for (id, rt_state) in rt_states {
            if let Some(entry) = map.get_mut(&id) {
                if *entry == PluginState::Ready {
                    *entry = rt_state;
                }
            } else {
                map.insert(id, rt_state);
            }
        }
        map
    }

    /// Returns the tail of stderr output for the specified plugin.
    pub fn stderr_tail(&self, plugin_id: &str) -> Vec<String> {
        self.runtime.stderr_tail(plugin_id)
    }

    /// Drains pending host calls from running plugins and handles them against the active Session.
    pub fn drain_host_calls(&self, session: &Session) {
        let mut rx_guard = self
            .host_calls_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(rx) = rx_guard.as_mut() else {
            return;
        };

        while let Ok(call) = rx.try_recv() {
            match call {
                HostCall::Notify {
                    plugin_id,
                    level,
                    text,
                } => {
                    let severity = match level.as_str() {
                        "error" => EventSeverity::Error,
                        "warning" => EventSeverity::Warning,
                        _ => EventSeverity::Info,
                    };
                    let event_text = format!("{plugin_id}: {text}");
                    tracing::info!(
                        plugin = %plugin_id,
                        level = %level,
                        severity = ?severity,
                        text = %text,
                        "GCS Plugin Event: {event_text}"
                    );
                }
                HostCall::ParamGet {
                    plugin_id: _,
                    name,
                    reply,
                } => {
                    let snapshot = session.snapshot();
                    if snapshot.status != SessionStatus::Connected {
                        let _ =
                            reply.send(Err((rpc::NOT_CONNECTED, "Araç bağlı değil".to_string())));
                    } else if let Some(p) = snapshot
                        .params
                        .iter()
                        .find(|p| p.name.eq_ignore_ascii_case(&name))
                    {
                        let _ = reply.send(Ok(serde_json::json!({
                            "name": p.name,
                            "value": p.value,
                        })));
                    } else {
                        let _ = reply.send(Err((
                            rpc::INVALID_PARAMS,
                            "Parametre bulunamadı".to_string(),
                        )));
                    }
                }
                HostCall::Telemetry {
                    plugin_id: _,
                    reply,
                } => {
                    let snapshot = session.snapshot();
                    let t = &snapshot.telemetry;
                    let telemetry_obj = serde_json::json!({
                        "armed": t.armed,
                        "mode": t.mode_name,
                        "lat": t.lat,
                        "lon": t.lon,
                        "alt": t.alt_rel_m,
                        "battery_voltage": t.battery_voltage_v,
                        "battery_percent": t.battery_remaining_pct,
                        "gps_fix": t.gps_fix,
                    });
                    let _ = reply.send(Ok(telemetry_obj));
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_manager_creation_and_list() {
        let manager = PluginManager::new();
        let list = manager.list();
        let _ = list;
    }

    #[test]
    fn test_plugin_manager_lifecycle_methods() {
        let manager = PluginManager::new();
        manager.start_all();
        let states = manager.states();
        let _ = states;
        let tail = manager.stderr_tail("nonexistent");
        assert!(tail.is_empty());
        manager.stop_all();
    }

    #[test]
    fn test_drain_host_calls_disconnected_param_and_telemetry() {
        let session = Session::new(|| ());
        let manager = PluginManager::new();

        // 1. ParamGet when disconnected
        let (param_tx, param_rx) = tokio::sync::oneshot::channel();
        let call_param = HostCall::ParamGet {
            plugin_id: "test.plugin".to_string(),
            name: "WPNAV_SPEED".to_string(),
            reply: param_tx,
        };

        let (injected_tx, injected_rx) = tokio::sync::mpsc::unbounded_channel();
        injected_tx.send(call_param).unwrap();
        *manager.host_calls_rx.lock().unwrap() = Some(injected_rx);

        manager.drain_host_calls(&session);
        let param_res = param_rx.blocking_recv().expect("param reply");
        assert_eq!(
            param_res,
            Err((rpc::NOT_CONNECTED, "Araç bağlı değil".to_string()))
        );

        // 2. Telemetry call
        let (tel_tx, tel_rx) = tokio::sync::oneshot::channel();
        let call_tel = HostCall::Telemetry {
            plugin_id: "test.plugin".to_string(),
            reply: tel_tx,
        };
        let (injected_tx, injected_rx) = tokio::sync::mpsc::unbounded_channel();
        injected_tx.send(call_tel).unwrap();
        *manager.host_calls_rx.lock().unwrap() = Some(injected_rx);

        manager.drain_host_calls(&session);
        let tel_res = tel_rx
            .blocking_recv()
            .expect("telemetry reply")
            .expect("ok");
        assert_eq!(tel_res["armed"], serde_json::Value::Null);
        assert_eq!(tel_res["mode"], serde_json::Value::Null);
    }

    #[test]
    fn test_plugin_manager_permissions() {
        let session = Session::new(|| ());
        let manager = PluginManager::new();
        let _ = manager.toggle_enable(&session, "dummy", true);
        let _ = manager.start(&session, "dummy");
        let _ = manager.stop(&session, "dummy");
    }
}
