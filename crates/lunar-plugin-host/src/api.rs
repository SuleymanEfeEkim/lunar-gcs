//! Host API definitions, host call requests, and permission checking for LunarUAV plugins (041e).

use serde_json::Value;
use tokio::sync::oneshot;

use crate::rpc;

/// A host call request initiated by a plugin that requires host handling.
#[derive(Debug)]
pub enum HostCall {
    /// A UI notification request from a plugin.
    Notify {
        plugin_id: String,
        level: String,
        text: String,
    },
    /// A parameter query request from a plugin.
    ParamGet {
        plugin_id: String,
        name: String,
        reply: oneshot::Sender<Result<Value, (i64, String)>>,
    },
    /// A telemetry snapshot request from a plugin.
    Telemetry {
        plugin_id: String,
        reply: oneshot::Sender<Result<Value, (i64, String)>>,
    },
    /// A vehicle command request from a plugin.
    VehicleCommand {
        plugin_id: String,
        cmd: String,
        params: Value,
        reply: oneshot::Sender<Result<Value, (i64, String)>>,
    },
    /// A parameter write request from a plugin.
    ParamSet {
        plugin_id: String,
        name: String,
        value: f64,
        reply: oneshot::Sender<Result<Value, (i64, String)>>,
    },
}

/// Checks whether the granted permissions satisfy the required permission for `method`.
///
/// Rules:
/// - `ui.notify`, `storage.get`, `storage.set`, `bus.publish` -> no permission required (always Ok)
/// - `bus.subscribe`, telemetry topics -> requires `telemetry_read`
/// - `param.get` -> requires `param_read`
/// - `vehicle.command`, `vehicle.goto` -> requires `vehicle_command`
/// - `param.set` -> requires `param_write`
/// - unknown methods -> METHOD_NOT_FOUND
pub fn check_permission(granted: &[String], method: &str) -> Result<(), (i64, String)> {
    use lunar_core::lang::{is_english, pick};
    match method {
        "ui.notify" | "storage.get" | "storage.set" | "bus.publish" => Ok(()),
        "bus.subscribe" | "telemetry" => {
            if granted.iter().any(|p| p == "telemetry_read") {
                Ok(())
            } else {
                Err((
                    rpc::PERMISSION_DENIED,
                    pick(
                        "Bu işlem için 'telemetry_read' izni gereklidir",
                        "This action requires 'telemetry_read' permission",
                    )
                    .to_string(),
                ))
            }
        }
        "param.get" => {
            if granted.iter().any(|p| p == "param_read") {
                Ok(())
            } else {
                Err((
                    rpc::PERMISSION_DENIED,
                    pick(
                        "Bu işlem için 'param_read' izni gereklidir",
                        "This action requires 'param_read' permission",
                    )
                    .to_string(),
                ))
            }
        }
        "vehicle.command" | "vehicle.goto" => {
            if granted.iter().any(|p| p == "vehicle_command") {
                Ok(())
            } else {
                Err((
                    rpc::PERMISSION_DENIED,
                    pick(
                        "Bu eklentinin vehicle_command izni yok",
                        "This plugin does not have vehicle_command permission",
                    )
                    .to_string(),
                ))
            }
        }
        "param.set" => {
            if granted.iter().any(|p| p == "param_write") {
                Ok(())
            } else {
                Err((
                    rpc::PERMISSION_DENIED,
                    pick(
                        "Bu eklentinin param_write izni yok",
                        "This plugin does not have param_write permission",
                    )
                    .to_string(),
                ))
            }
        }
        _ => Err((
            rpc::METHOD_NOT_FOUND,
            if is_english() {
                format!("Unknown method: {method}")
            } else {
                format!("Bilinmeyen metot: {method}")
            },
        )),
    }
}

/// Returns whether a vehicle command name is allowed for plugins.
///
/// Only `"set_mode"`, `"rtl"`, `"land"`, `"pause"`, and `"goto"` are allowed.
pub fn plugin_command_allowed(cmd: &str) -> bool {
    matches!(cmd, "set_mode" | "rtl" | "land" | "pause" | "goto")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn test_permission_table_unrestricted_methods() {
        let no_perms: Vec<String> = Vec::new();
        assert!(check_permission(&no_perms, "ui.notify").is_ok());
        assert!(check_permission(&no_perms, "storage.get").is_ok());
        assert!(check_permission(&no_perms, "storage.set").is_ok());
        assert!(check_permission(&no_perms, "bus.publish").is_ok());
    }

    #[test]
    fn test_permission_table_telemetry_read() {
        let no_perms: Vec<String> = Vec::new();
        let with_perm = vec!["telemetry_read".to_string()];

        let err_sub = check_permission(&no_perms, "bus.subscribe");
        assert_eq!(
            err_sub,
            Err((
                rpc::PERMISSION_DENIED,
                "Bu işlem için 'telemetry_read' izni gereklidir".to_string()
            ))
        );
        assert!(check_permission(&with_perm, "bus.subscribe").is_ok());

        let err_tel = check_permission(&no_perms, "telemetry");
        assert_eq!(
            err_tel,
            Err((
                rpc::PERMISSION_DENIED,
                "Bu işlem için 'telemetry_read' izni gereklidir".to_string()
            ))
        );
        assert!(check_permission(&with_perm, "telemetry").is_ok());
    }

    #[test]
    fn test_permission_table_param_read() {
        let no_perms: Vec<String> = Vec::new();
        let with_perm = vec!["param_read".to_string()];

        let err = check_permission(&no_perms, "param.get");
        assert_eq!(
            err,
            Err((
                rpc::PERMISSION_DENIED,
                "Bu işlem için 'param_read' izni gereklidir".to_string()
            ))
        );
        assert!(check_permission(&with_perm, "param.get").is_ok());
    }

    #[test]
    fn test_permission_table_vehicle_and_param_set() {
        let no_perms: Vec<String> = Vec::new();
        let with_vehicle = vec!["vehicle_command".to_string()];
        let with_param_write = vec!["param_write".to_string()];

        assert_eq!(
            check_permission(&no_perms, "vehicle.command"),
            Err((
                rpc::PERMISSION_DENIED,
                "Bu eklentinin vehicle_command izni yok".to_string()
            ))
        );
        assert!(check_permission(&with_vehicle, "vehicle.command").is_ok());

        assert_eq!(
            check_permission(&no_perms, "vehicle.goto"),
            Err((
                rpc::PERMISSION_DENIED,
                "Bu eklentinin vehicle_command izni yok".to_string()
            ))
        );
        assert!(check_permission(&with_vehicle, "vehicle.goto").is_ok());

        assert_eq!(
            check_permission(&no_perms, "param.set"),
            Err((
                rpc::PERMISSION_DENIED,
                "Bu eklentinin param_write izni yok".to_string()
            ))
        );
        assert!(check_permission(&with_param_write, "param.set").is_ok());
    }

    #[test]
    fn test_plugin_command_allow_list() {
        assert!(plugin_command_allowed("set_mode"));
        assert!(plugin_command_allowed("rtl"));
        assert!(plugin_command_allowed("land"));
        assert!(plugin_command_allowed("pause"));
        assert!(plugin_command_allowed("goto"));

        assert!(!plugin_command_allowed("arm"));
        assert!(!plugin_command_allowed("disarm"));
        assert!(!plugin_command_allowed("takeoff"));
        assert!(!plugin_command_allowed("motor_test"));
        assert!(!plugin_command_allowed("esc_cal"));
        assert!(!plugin_command_allowed("reboot"));
        assert!(!plugin_command_allowed("firmware"));
        assert!(!plugin_command_allowed("unknown_command"));
    }

    #[test]
    fn test_permission_table_unknown_methods() {
        let all_perms = vec!["telemetry_read".to_string()];
        let res = check_permission(&all_perms, "unknown.custom_method");
        assert!(matches!(res, Err((rpc::METHOD_NOT_FOUND, _))));
    }
}
