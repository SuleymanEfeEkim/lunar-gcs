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

/// Touchpad pinch must stay enabled: Chromium then delivers it to the page as `ctrl + wheel`
/// (the map handles it and calls preventDefault). Measured on Windows 11: with pinch disabled
/// WebView2 swallows the gesture entirely. Browser zoom (ctrl+wheel / hotkeys) stays off so
/// the UI itself never scales.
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
                .and_then(|settings| {
                    settings.SetIsPinchZoomEnabled(true)?;
                    settings.SetIsZoomControlEnabled(false)
                })
        };
        if let Err(err) = outcome {
            tracing::warn!(%err, "could not configure WebView2 zoom");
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
            bridge::create_signing_key,
            bridge::delete_signing_key,
            bridge::list_serial_ports,
            bridge::cmd_arm,
            bridge::cmd_disarm,
            bridge::cmd_set_mode,
            bridge::cmd_takeoff,
            bridge::cmd_land,
            bridge::cmd_rtl,
            bridge::cmd_goto,
            bridge::set_allow_blocked_arm,
            bridge::get_allow_blocked_arm,
            bridge::get_arm_blockers,
            bridge::params_pull,
            bridge::params_get_all,
            bridge::params_set,
            bridge::params_failsafe_issues,
            bridge::params_status,
            bridge::params_diff,
            bridge::params_diff_cache,
            bridge::params_export_param_file,
            bridge::mission_upload,
            bridge::mission_download,
            bridge::mission_clear,
            bridge::mission_start,
            bridge::mission_validate,
            bridge::calib_start,
            bridge::calib_accel_pos,
            bridge::calib_cancel_accel,
            bridge::calib_accept_compass,
            bridge::calib_cancel_compass,
            bridge::calib_set_rc_stream,
            bridge::calib_start_rc,
            bridge::calib_save_rc_trim,
            bridge::calib_stop_rc,
            bridge::cmd_motor_test,
            bridge::cmd_reboot_autopilot,
            bridge::inspector_stats,
            bridge::logs_list,
            bridge::logs_download,
            bridge::logs_cancel,
            bridge::logs_progress,
            bridge::plugins_list,
            bridge::plugin_enable,
            bridge::video_start,
            bridge::video_stop,
            bridge::firmware_list,
            bridge::firmware_detect_board,
            bridge::firmware_flash,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = result {
        tracing::error!(%err, "tauri application failed");
        std::process::exit(1);
    }
}
