//! Plugin management wrapper for `lunar_plugin_host`.
//!
//! Exposes thread-safe listing of installed plugins, dependency analysis,
//! persistent enabling/disabling, process lifecycle control, and host call draining (041e).

use std::collections::HashMap;
use std::sync::Mutex;

use lunar_plugin_host::api::plugin_command_allowed;

/// ArduCopter modes a plugin may switch to: AUTO, GUIDED, LOITER, RTL, LAND,
/// POSHOLD, BRAKE.
const PLUGIN_ALLOWED_MODES: [u32; 7] = [3, 4, 5, 6, 9, 16, 17];
use lunar_plugin_host::rpc;
pub use lunar_plugin_host::{
    DiscoveredPlugin, HostCall, PluginDetail, PluginHost, PluginRuntime, PluginState,
    RuntimeConfig, check_permission,
};
use serde_json::Value;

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
        if !session.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Eklenti aç/kapat", "Enable/disable plugin"),
        ) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }
        let mut host = self
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(host.enable_plugin(id, enable))
    }

    /// Starts an installed plugin process.
    pub fn start(&self, session: &Session, id: &str) -> Result<(), String> {
        if !session.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Eklenti başlat", "Start plugin"),
        ) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
        }
        let host = self
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.runtime.start(id, &host).map_err(|e| e.to_string())
    }

    /// Stops a running plugin process.
    pub fn stop(&self, session: &Session, id: &str) -> Result<(), String> {
        if !session.authorize(
            Permission::AppAdmin,
            lunar_core::lang::pick("Eklenti durdur", "Stop plugin"),
        ) {
            return Err(lunar_core::lang::pick(
                "Bu işlem için yetkiniz yok",
                "You do not have permission for this action",
            )
            .to_string());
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
        let calls: Vec<HostCall> = {
            let mut rx_guard = self
                .host_calls_rx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(rx) = rx_guard.as_mut() else {
                return;
            };
            let mut calls = Vec::new();
            while let Ok(call) = rx.try_recv() {
                calls.push(call);
            }
            calls
        };

        for call in calls {
            self.handle_host_call(session, call);
        }
    }

    /// Handles a single host call against the active Session.
    pub fn handle_host_call(&self, session: &Session, call: HostCall) {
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
                    let _ = reply.send(Err((
                        rpc::NOT_CONNECTED,
                        lunar_core::lang::pick("Araç bağlı değil", "Vehicle not connected")
                            .to_string(),
                    )));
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
                        lunar_core::lang::pick("Parametre bulunamadı", "Parameter not found")
                            .to_string(),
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
            HostCall::VehicleCommand {
                plugin_id,
                cmd,
                params,
                reply,
            } => {
                if !plugin_command_allowed(&cmd) {
                    session.audit_plugin(&plugin_id, &cmd, false);
                    let msg = if lunar_core::lang::is_english() {
                        format!("Plugins cannot send this command: {cmd}")
                    } else {
                        format!("Eklentiler bu komutu gönderemez: {cmd}")
                    };
                    let _ = reply.send(Err((rpc::PERMISSION_DENIED, msg)));
                    return;
                }

                session.audit_plugin(&plugin_id, &cmd, true);

                if cmd == "goto" {
                    let is_guided = session
                        .snapshot()
                        .telemetry
                        .mode_name
                        .map(|m| m.eq_ignore_ascii_case("GUIDED"))
                        .unwrap_or(false);
                    if !is_guided {
                        let _ = reply.send(Err((
                            rpc::INVALID_REQUEST,
                            lunar_core::lang::pick(
                                "Buraya git sadece GUIDED modda",
                                "Fly to here is only available in GUIDED mode",
                            )
                            .to_string(),
                        )));
                        return;
                    }
                }

                let client = session.raw_command_client();
                if client.is_none() {
                    let _ = reply.send(Err((
                        rpc::NOT_CONNECTED,
                        lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected")
                            .to_string(),
                    )));
                    return;
                }

                let handle_opt = session
                    .runtime_handle()
                    .or_else(|| tokio::runtime::Handle::try_current().ok());
                if let Some(handle) = handle_opt {
                    handle.spawn(async move {
                        let res = match cmd.as_str() {
                            "rtl" => crate::commands::rtl(client.as_ref()).await,
                            "land" => crate::commands::land(client.as_ref()).await,
                            "pause" => crate::commands::set_mode(client.as_ref(), 17).await,
                            "set_mode" => {
                                let mode = params
                                    .get("mode")
                                    .and_then(|v| v.as_u64())
                                    .or_else(|| {
                                        params
                                            .get("params")
                                            .and_then(|p| p.get("mode"))
                                            .and_then(|v| v.as_u64())
                                    })
                                    .and_then(|v| u32::try_from(v).ok());
                                match mode {
                                    // Plugins may only select autonomous / safe modes;
                                    // pilot-flown modes (STABILIZE, ACRO, FLIP...) need a human.
                                    Some(m) if PLUGIN_ALLOWED_MODES.contains(&m) => {
                                        crate::commands::set_mode(client.as_ref(), m).await
                                    }
                                    Some(m) => {
                                        let msg = if lunar_core::lang::is_english() {
                                            format!("Plugins cannot switch to this mode: {m}")
                                        } else {
                                            format!("Eklentiler bu moda geçemez: {m}")
                                        };
                                        Err(crate::commands::UiError::new(
                                            msg,
                                            "mode not allowed for plugins",
                                        ))
                                    }
                                    None => Err(crate::commands::UiError::new(
                                        lunar_core::lang::pick(
                                            "Eksik mod parametresi",
                                            "Missing mode parameter",
                                        ),
                                        "missing mode param",
                                    )),
                                }
                            }
                            "goto" => {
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
                                    (Some(lat), Some(lon), Some(alt)) => {
                                        crate::commands::goto(client.as_ref(), lat, lon, alt).await
                                    }
                                    _ => Err(crate::commands::UiError::new(
                                        lunar_core::lang::pick(
                                            "Eksik lat, lon veya alt parametresi",
                                            "Missing lat, lon, or alt parameter",
                                        ),
                                        "missing goto coordinate params",
                                    )),
                                }
                            }
                            _ => Err(crate::commands::UiError::new(
                                lunar_core::lang::pick(
                                    "Desteklenmeyen komut",
                                    "Unsupported command",
                                ),
                                "unsupported command",
                            )),
                        };

                        match res {
                            Ok(()) => {
                                let _ = reply.send(Ok(Value::Null));
                            }
                            Err(e) => {
                                let _ = reply.send(Err((rpc::INTERNAL_ERROR, e.message_tr)));
                            }
                        }
                    });
                } else {
                    let _ = reply.send(Err((
                        rpc::INTERNAL_ERROR,
                        lunar_core::lang::pick("Runtime mevcut değil", "Runtime not available")
                            .to_string(),
                    )));
                }
            }
            HostCall::ParamSet {
                plugin_id,
                name,
                value,
                reply,
            } => {
                if lunar_core::params::protocol::is_protected(&name) {
                    session.audit_plugin(&plugin_id, &format!("param.set:{name}"), false);
                    let msg = if lunar_core::lang::is_english() {
                        format!("Protected parameter cannot be written from a plugin: {name}")
                    } else {
                        format!("Korunan parametre eklentiden yazılamaz: {name}")
                    };
                    let _ = reply.send(Err((rpc::PROTECTED_PARAM, msg)));
                    return;
                }

                session.audit_plugin(&plugin_id, &format!("param.set:{name}"), true);

                let client = session.raw_param_client();
                let Some(pc) = client else {
                    let _ = reply.send(Err((
                        rpc::NOT_CONNECTED,
                        lunar_core::lang::pick("Araç bağlı değil", "Vehicle not connected")
                            .to_string(),
                    )));
                    return;
                };

                let handle_opt = session
                    .runtime_handle()
                    .or_else(|| tokio::runtime::Handle::try_current().ok());
                if let Some(handle) = handle_opt {
                    handle.spawn(async move {
                        match pc.set(&name, value, false).await {
                            Ok(confirmed) => {
                                let _ = reply.send(Ok(serde_json::json!({
                                    "name": name,
                                    "value": confirmed,
                                    "status": "ACCEPTED",
                                })));
                            }
                            Err(e) => {
                                let _ = reply.send(Err((rpc::INTERNAL_ERROR, e.to_string())));
                            }
                        }
                    });
                } else {
                    let _ = reply.send(Err((
                        rpc::INTERNAL_ERROR,
                        lunar_core::lang::pick("Runtime mevcut değil", "Runtime not available")
                            .to_string(),
                    )));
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

    #[test]
    fn test_protected_param_refused_without_vehicle() {
        let session = Session::new(|| ());
        let manager = PluginManager::new();

        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let call = HostCall::ParamSet {
            plugin_id: "test.plugin".to_string(),
            name: "FS_THR_ENABLE".to_string(),
            value: 1.0,
            reply: reply_tx,
        };

        manager.handle_host_call(&session, call);
        let res = reply_rx.blocking_recv().expect("recv reply");
        assert_eq!(
            res,
            Err((
                rpc::PROTECTED_PARAM,
                "Korunan parametre eklentiden yazılamaz: FS_THR_ENABLE".to_string()
            ))
        );

        // Test another protected prefix: FENCE_
        let (reply_tx2, reply_rx2) = tokio::sync::oneshot::channel();
        let call2 = HostCall::ParamSet {
            plugin_id: "test.plugin".to_string(),
            name: "FENCE_ACTION".to_string(),
            value: 0.0,
            reply: reply_tx2,
        };

        manager.handle_host_call(&session, call2);
        let res2 = reply_rx2.blocking_recv().expect("recv reply2");
        assert_eq!(
            res2,
            Err((
                rpc::PROTECTED_PARAM,
                "Korunan parametre eklentiden yazılamaz: FENCE_ACTION".to_string()
            ))
        );

        // Test ARMING_ prefix
        let (reply_tx3, reply_rx3) = tokio::sync::oneshot::channel();
        let call3 = HostCall::ParamSet {
            plugin_id: "test.plugin".to_string(),
            name: "ARMING_CHECK".to_string(),
            value: 0.0,
            reply: reply_tx3,
        };

        manager.handle_host_call(&session, call3);
        let res3 = reply_rx3.blocking_recv().expect("recv reply3");
        assert_eq!(
            res3,
            Err((
                rpc::PROTECTED_PARAM,
                "Korunan parametre eklentiden yazılamaz: ARMING_CHECK".to_string()
            ))
        );
    }

    #[test]
    fn test_unprotected_param_without_vehicle_not_connected() {
        let session = Session::new(|| ());
        let manager = PluginManager::new();

        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let call = HostCall::ParamSet {
            plugin_id: "test.plugin".to_string(),
            name: "WPNAV_SPEED".to_string(),
            value: 500.0,
            reply: reply_tx,
        };

        manager.handle_host_call(&session, call);
        let res = reply_rx.blocking_recv().expect("recv reply");
        assert_eq!(
            res,
            Err((rpc::NOT_CONNECTED, "Araç bağlı değil".to_string()))
        );
    }

    #[test]
    fn test_vehicle_command_arm_refused() {
        let session = Session::new(|| ());
        let manager = PluginManager::new();

        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let call = HostCall::VehicleCommand {
            plugin_id: "test.plugin".to_string(),
            cmd: "arm".to_string(),
            params: serde_json::Value::Null,
            reply: reply_tx,
        };

        manager.handle_host_call(&session, call);
        let res = reply_rx.blocking_recv().expect("recv reply");
        assert_eq!(
            res,
            Err((
                rpc::PERMISSION_DENIED,
                "Eklentiler bu komutu gönderemez: arm".to_string()
            ))
        );

        for cmd in ["takeoff", "disarm", "reboot", "motor_test"] {
            let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
            let call = HostCall::VehicleCommand {
                plugin_id: "test.plugin".to_string(),
                cmd: cmd.to_string(),
                params: serde_json::Value::Null,
                reply: reply_tx,
            };
            manager.handle_host_call(&session, call);
            let res = reply_rx.blocking_recv().expect("recv reply");
            assert_eq!(
                res,
                Err((
                    rpc::PERMISSION_DENIED,
                    format!("Eklentiler bu komutu gönderemez: {cmd}")
                ))
            );
        }
    }

    #[test]
    fn test_vehicle_command_rtl_without_vehicle_not_connected() {
        let session = Session::new(|| ());
        let manager = PluginManager::new();

        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let call = HostCall::VehicleCommand {
            plugin_id: "test.plugin".to_string(),
            cmd: "rtl".to_string(),
            params: serde_json::Value::Null,
            reply: reply_tx,
        };

        manager.handle_host_call(&session, call);
        let res = reply_rx.blocking_recv().expect("recv reply");
        assert_eq!(res, Err((rpc::NOT_CONNECTED, "Bağlı araç yok".to_string())));

        for cmd in ["land", "pause"] {
            let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
            let call = HostCall::VehicleCommand {
                plugin_id: "test.plugin".to_string(),
                cmd: cmd.to_string(),
                params: serde_json::Value::Null,
                reply: reply_tx,
            };
            manager.handle_host_call(&session, call);
            let res = reply_rx.blocking_recv().expect("recv reply");
            assert_eq!(res, Err((rpc::NOT_CONNECTED, "Bağlı araç yok".to_string())));
        }
    }

    #[test]
    fn test_plugin_without_vehicle_command_permission_denied() {
        let no_perms: Vec<String> = Vec::new();

        let res_cmd = check_permission(&no_perms, "vehicle.command");
        assert_eq!(
            res_cmd,
            Err((
                rpc::PERMISSION_DENIED,
                "Bu eklentinin vehicle_command izni yok".to_string()
            ))
        );

        let res_goto = check_permission(&no_perms, "vehicle.goto");
        assert_eq!(
            res_goto,
            Err((
                rpc::PERMISSION_DENIED,
                "Bu eklentinin vehicle_command izni yok".to_string()
            ))
        );

        let res_param = check_permission(&no_perms, "param.set");
        assert_eq!(
            res_param,
            Err((
                rpc::PERMISSION_DENIED,
                "Bu eklentinin param_write izni yok".to_string()
            ))
        );
    }

    #[test]
    fn test_vehicle_goto_not_guided_error() {
        let session = Session::new(|| ());
        let manager = PluginManager::new();

        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let call = HostCall::VehicleCommand {
            plugin_id: "test.plugin".to_string(),
            cmd: "goto".to_string(),
            params: serde_json::json!({
                "lat": 41.0,
                "lon": 29.0,
                "alt": 20.0,
            }),
            reply: reply_tx,
        };

        manager.handle_host_call(&session, call);
        let res = reply_rx.blocking_recv().expect("recv reply");
        assert_eq!(
            res,
            Err((
                rpc::INVALID_REQUEST,
                "Buraya git sadece GUIDED modda".to_string()
            ))
        );
    }

    #[test]
    fn test_plugin_audit_logging() {
        let session = Session::new(|| ());
        let audit_file = std::env::temp_dir().join(format!(
            "lunar_audit_test_{}.jsonl",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        session.set_audit_path(Some(audit_file.clone()));

        session.audit_plugin("test.plugin", "rtl", true);
        session.audit_plugin("test.plugin", "param.set:FS_THR_ENABLE", false);

        let content = std::fs::read_to_string(&audit_file).expect("read audit file");
        let _ = std::fs::remove_file(&audit_file);
        let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 2);

        let entry1: serde_json::Value = serde_json::from_str(lines[0]).expect("parse json 1");
        assert_eq!(entry1["user"], "eklenti:test.plugin");
        assert_eq!(entry1["role"], serde_json::Value::Null);
        assert_eq!(entry1["action"], "rtl");
        assert_eq!(entry1["allowed"], true);

        let entry2: serde_json::Value = serde_json::from_str(lines[1]).expect("parse json 2");
        assert_eq!(entry2["user"], "eklenti:test.plugin");
        assert_eq!(entry2["role"], serde_json::Value::Null);
        assert_eq!(entry2["action"], "param.set:FS_THR_ENABLE");
        assert_eq!(entry2["allowed"], false);

        // Also verify GCS events were pushed
        let snapshot = session.snapshot();
        let event_texts: Vec<String> = snapshot.events.iter().map(|e| e.text.clone()).collect();
        assert!(
            event_texts
                .iter()
                .any(|t| t == "test.plugin eklentisi: rtl")
        );
        assert!(
            event_texts
                .iter()
                .any(|t| t == "test.plugin eklentisi: param.set:FS_THR_ENABLE")
        );
    }
}
