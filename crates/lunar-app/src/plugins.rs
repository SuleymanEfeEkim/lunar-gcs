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
use crate::session::{EventSeverity, Session, SessionSnapshot, SessionStatus, SnapshotSource};

/// Builds the JSON telemetry object delivered to plugins for `telemetry` and `bus.event`.
pub(crate) fn plugin_telemetry_json(snapshot: &SessionSnapshot) -> Value {
    let t = &snapshot.telemetry;
    let connected = snapshot.status == SessionStatus::Connected;
    let dist_home_m = match (t.lat, t.lon, t.home_lat, t.home_lon) {
        (Some(lat), Some(lon), Some(hlat), Some(hlon)) => {
            let d = lunar_core::mission::geo::haversine_distance(lat, lon, hlat, hlon);
            d.is_finite().then_some(d)
        }
        _ => None,
    };
    let time_unix_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0);

    serde_json::json!({
        "armed": t.armed,
        "mode": t.mode_name,
        "lat": t.lat,
        "lon": t.lon,
        "alt": t.alt_rel_m,
        "battery_voltage": t.battery_voltage_v,
        "battery_percent": t.battery_remaining_pct,
        "gps_fix": t.gps_fix,
        "connected": connected,
        "sysid": t.system_id,
        "alt_msl": t.alt_msl_m,
        "heading": t.heading_deg,
        "groundspeed": t.groundspeed_ms,
        "climb": t.climb_ms,
        "roll": t.roll_deg,
        "pitch": t.pitch_deg,
        "satellites": t.satellites,
        "hdop": t.hdop,
        "battery_current": t.battery_current_a,
        "home_lat": t.home_lat,
        "home_lon": t.home_lon,
        "dist_home_m": dist_home_m,
        "ekf_variance_max": t.ekf_variance_max,
        "time_unix_ms": time_unix_ms,
    })
}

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

    /// Answers plugin telemetry requests on a background thread so they never wait for a UI frame
    /// (the subscription loop gives each request 500 ms; an idle or minimised window repaints far less
    /// often). Every other host call is forwarded unchanged to [`Self::drain_host_calls`].
    /// Call once after creating the manager; later calls do nothing.
    pub fn start_telemetry_pump(&self, source: SnapshotSource) {
        let mut rx_guard = self
            .host_calls_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(mut upstream) = rx_guard.take() else {
            return;
        };
        let (ui_tx, ui_rx) = tokio::sync::mpsc::unbounded_channel();
        let spawned = std::thread::Builder::new()
            .name("plugin-telemetry".to_string())
            .spawn(move || {
                while let Some(call) = upstream.blocking_recv() {
                    match call {
                        HostCall::Telemetry { reply, .. } => {
                            let _ = reply.send(Ok(plugin_telemetry_json(&source.snapshot())));
                        }
                        other => {
                            if ui_tx.send(other).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        match spawned {
            Ok(_) => *rx_guard = Some(ui_rx),
            Err(e) => {
                tracing::error!(error = %e, "plugin telemetry thread could not start");
                // The original receiver moved into the failed closure; plugins keep running
                // but get no host-call answers. Logged above; nothing else to do.
            }
        }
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
                let telemetry_obj = plugin_telemetry_json(&snapshot);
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

    #[test]
    fn test_telemetry_pump_answers_without_ui_drain() {
        let session = Session::new(|| {});
        let manager = PluginManager::new();
        let (injected_tx, injected_rx) = tokio::sync::mpsc::unbounded_channel();
        *manager.host_calls_rx.lock().unwrap() = Some(injected_rx);
        manager.start_telemetry_pump(session.snapshot_source());

        let (tel_tx, tel_rx) = tokio::sync::oneshot::channel();
        injected_tx
            .send(HostCall::Telemetry {
                plugin_id: "p".to_string(),
                reply: tel_tx,
            })
            .unwrap();
        // No drain_host_calls call: the pump thread must answer on its own.
        let tel = tel_rx
            .blocking_recv()
            .expect("telemetry reply")
            .expect("ok");
        assert_eq!(tel["connected"], serde_json::json!(false));

        injected_tx
            .send(HostCall::Notify {
                plugin_id: "p".to_string(),
                level: "info".to_string(),
                text: "x".to_string(),
            })
            .unwrap();
        let mut forwarded = false;
        for _ in 0..100 {
            let mut guard = manager.host_calls_rx.lock().unwrap();
            if let Some(rx) = guard.as_mut()
                && let Ok(HostCall::Notify { text, .. }) = rx.try_recv()
            {
                assert_eq!(text, "x");
                forwarded = true;
                break;
            }
            drop(guard);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(forwarded, "non-telemetry calls must reach the UI drain");
    }

    #[test]
    fn test_plugin_telemetry_json_empty_and_filled() {
        let mut snapshot = SessionSnapshot::default();
        let empty = plugin_telemetry_json(&snapshot);
        assert_eq!(empty["connected"], serde_json::json!(false));
        assert!(empty["time_unix_ms"].as_u64().is_some());
        for key in [
            "armed",
            "mode",
            "lat",
            "lon",
            "alt",
            "battery_voltage",
            "battery_percent",
            "gps_fix",
            "sysid",
            "alt_msl",
            "heading",
            "groundspeed",
            "climb",
            "roll",
            "pitch",
            "satellites",
            "hdop",
            "battery_current",
            "home_lat",
            "home_lon",
            "dist_home_m",
            "ekf_variance_max",
        ] {
            assert_eq!(empty[key], Value::Null, "expected null for {key}");
        }

        snapshot.status = SessionStatus::Connected;
        snapshot.telemetry.system_id = Some(1);
        snapshot.telemetry.armed = Some(true);
        snapshot.telemetry.mode_name = Some("GUIDED");
        snapshot.telemetry.lat = Some(41.001);
        snapshot.telemetry.lon = Some(29.0);
        snapshot.telemetry.alt_rel_m = Some(25.5);
        snapshot.telemetry.alt_msl_m = Some(125.5);
        snapshot.telemetry.heading_deg = Some(90.0);
        snapshot.telemetry.groundspeed_ms = Some(6.2);
        snapshot.telemetry.climb_ms = Some(1.5);
        snapshot.telemetry.roll_deg = Some(2.0);
        snapshot.telemetry.pitch_deg = Some(-3.0);
        snapshot.telemetry.gps_fix = Some("3D_FIX".to_string());
        snapshot.telemetry.satellites = Some(14);
        snapshot.telemetry.hdop = Some(0.9);
        snapshot.telemetry.battery_voltage_v = Some(22.4);
        snapshot.telemetry.battery_current_a = Some(12.3);
        snapshot.telemetry.battery_remaining_pct = Some(78);
        snapshot.telemetry.home_lat = Some(41.0);
        snapshot.telemetry.home_lon = Some(29.0);
        snapshot.telemetry.ekf_variance_max = Some(0.12);

        let filled = plugin_telemetry_json(&snapshot);
        assert_eq!(filled["connected"], serde_json::json!(true));
        assert_eq!(filled["sysid"], serde_json::json!(1));
        assert_eq!(filled["armed"], serde_json::json!(true));
        assert_eq!(filled["mode"], serde_json::json!("GUIDED"));
        assert!((filled["alt"].as_f64().unwrap() - 25.5).abs() < 1e-4);
        assert!((filled["alt_msl"].as_f64().unwrap() - 125.5).abs() < 1e-4);
        assert!((filled["heading"].as_f64().unwrap() - 90.0).abs() < 1e-4);
        assert!((filled["groundspeed"].as_f64().unwrap() - 6.2).abs() < 1e-4);
        assert!((filled["climb"].as_f64().unwrap() - 1.5).abs() < 1e-4);
        assert!((filled["roll"].as_f64().unwrap() - 2.0).abs() < 1e-4);
        assert!((filled["pitch"].as_f64().unwrap() - (-3.0)).abs() < 1e-4);
        assert_eq!(filled["gps_fix"], serde_json::json!("3D_FIX"));
        assert_eq!(filled["satellites"], serde_json::json!(14));
        assert!((filled["hdop"].as_f64().unwrap() - 0.9).abs() < 1e-4);
        assert!((filled["battery_voltage"].as_f64().unwrap() - 22.4).abs() < 1e-4);
        assert!((filled["battery_current"].as_f64().unwrap() - 12.3).abs() < 1e-4);
        assert_eq!(filled["battery_percent"], serde_json::json!(78));
        assert!((filled["ekf_variance_max"].as_f64().unwrap() - 0.12).abs() < 1e-4);

        // ~0.001 deg latitude is ~111.19 m
        let expected_dist = lunar_core::mission::geo::haversine_distance(41.001, 29.0, 41.0, 29.0);
        let dist = filled["dist_home_m"].as_f64().unwrap();
        assert!((dist - expected_dist).abs() < 1.0, "dist={dist}");
        assert!((dist - 111.19).abs() < 1.0, "dist={dist}");
    }
}
