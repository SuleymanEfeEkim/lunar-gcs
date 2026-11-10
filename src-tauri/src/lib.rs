//! Tauri shell: bridges `lunar-core` to the React UI (commands + event channels).

mod bridge;

use serde::Serialize;

/// Static build information shown in the UI (no vehicle data here).
#[derive(Debug, Clone, Serialize)]
pub struct AppInfo {
    pub app_version: &'static str,
    pub core_version: &'static str,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        app_version: env!("CARGO_PKG_VERSION"),
        core_version: lunar_core::VERSION,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    tracing::info!(core = lunar_core::VERSION, "starting LunarUAV GCS");

    let result = tauri::Builder::default()
        .manage(bridge::BridgeState::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            bridge::connect,
            bridge::disconnect,
            bridge::list_signing_keys,
            bridge::list_serial_ports,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = result {
        tracing::error!(%err, "tauri application failed");
        std::process::exit(1);
    }
}
