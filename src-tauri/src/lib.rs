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

/// WebView2 treats a touchpad pinch as page zoom and never forwards it to the page.
/// Turning that off makes Chromium deliver the pinch as `ctrl + wheel`, which the map handles.
#[cfg(windows)]
#[allow(unsafe_code)]
fn disable_webview_pinch_zoom(window: &tauri::WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings5;
    use windows_core::Interface;

    let result = window.with_webview(|webview| {
        // SAFETY: plain WebView2 COM getters/setters on the controller Tauri hands us, called on
        // the UI thread inside `with_webview`; no pointers escape this closure.
        let outcome = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.Settings())
                .and_then(|settings| settings.cast::<ICoreWebView2Settings5>())
                .and_then(|settings| settings.SetIsPinchZoomEnabled(false))
        };
        if let Err(err) = outcome {
            tracing::warn!(%err, "could not disable WebView2 pinch zoom");
        }
    });
    if let Err(err) = result {
        tracing::warn!(%err, "with_webview failed");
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
        .setup(|app| {
            #[cfg(windows)]
            if let Some(window) = tauri::Manager::get_webview_window(app, "main") {
                disable_webview_pinch_zoom(&window);
            }
            #[cfg(not(windows))]
            let _ = app;
            Ok(())
        })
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
