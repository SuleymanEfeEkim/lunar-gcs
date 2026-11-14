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
}

/// Checks whether the granted permissions satisfy the required permission for `method`.
///
/// Rules:
/// - `ui.notify`, `storage.get`, `storage.set`, `bus.publish` -> no permission required (always Ok)
/// - `bus.subscribe`, telemetry topics -> requires `telemetry_read`
/// - `param.get` -> requires `param_read`
/// - `vehicle.command`, `vehicle.goto`, `param.set` -> always PERMISSION_DENIED "Eklentiden araç komutu henüz desteklenmiyor"
/// - unknown methods -> METHOD_NOT_FOUND
pub fn check_permission(granted: &[String], method: &str) -> Result<(), (i64, String)> {
    match method {
        "ui.notify" | "storage.get" | "storage.set" | "bus.publish" => Ok(()),
        "bus.subscribe" | "telemetry" => {
            if granted.iter().any(|p| p == "telemetry_read") {
                Ok(())
            } else {
                Err((
                    rpc::PERMISSION_DENIED,
                    "Bu işlem için 'telemetry_read' izni gereklidir".to_string(),
                ))
            }
        }
        "param.get" => {
            if granted.iter().any(|p| p == "param_read") {
                Ok(())
            } else {
                Err((
                    rpc::PERMISSION_DENIED,
                    "Bu işlem için 'param_read' izni gereklidir".to_string(),
                ))
            }
        }
        "vehicle.command" | "vehicle.goto" | "param.set" => Err((
            rpc::PERMISSION_DENIED,
            "Eklentiden araç komutu henüz desteklenmiyor".to_string(),
        )),
        _ => Err((rpc::METHOD_NOT_FOUND, format!("Bilinmeyen metot: {method}"))),
    }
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
    fn test_permission_table_vehicle_and_param_set_always_denied() {
        let all_perms = vec![
            "vehicle_command".to_string(),
            "telemetry_read".to_string(),
            "param_read".to_string(),
            "param_write".to_string(),
        ];

        let methods = ["vehicle.command", "vehicle.goto", "param.set"];
        for m in methods {
            let res = check_permission(&all_perms, m);
            assert_eq!(
                res,
                Err((
                    rpc::PERMISSION_DENIED,
                    "Eklentiden araç komutu henüz desteklenmiyor".to_string()
                ))
            );
        }
    }

    #[test]
    fn test_permission_table_unknown_methods() {
        let all_perms = vec!["telemetry_read".to_string()];
        let res = check_permission(&all_perms, "unknown.custom_method");
        assert!(matches!(res, Err((rpc::METHOD_NOT_FOUND, _))));
    }
}
