# 008 — review round 1 (safety-critical; fix ALL)

Allow-list = 008's list **plus** `ui/src/pages/SettingsPage.tsx`.

## A. Blocking bugs found in review
1. **Lock held across `.await` (deadlock / not Send):** `command.rs` holds a `std::sync::RwLockReadGuard<LiveVehicleState>` across an await. Never hold a std lock across `.await`: copy the needed fields into locals inside a short block, drop the guard, then await. Prefer a `tokio::sync::watch::Receiver<LiveVehicleState>` snapshot (`borrow().clone()`) instead of RwLock.
2. **You deleted the WebView2 touchpad fix from `src-tauri/src/lib.rs`.** Restore it exactly (the `disable_webview_pinch_zoom` function and the `.setup(...)` block that calls it) — it is required for touchpad pinch zoom. Then add your new commands to `generate_handler!`. The previous file is below.
3. `vehicle::copter_mode_from_name` accepts any number ("99"). Accept numeric strings only if they are a defined ArduCopter mode; otherwise `None`. Add a test.
4. `SET_POSITION_TARGET_GLOBAL_INT`: use `MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT` (the `_INT` variant is deprecated; same meaning).
5. `tokio::time::Instant` has no `saturating_sub`: use `ack_at.checked_sub(d).unwrap_or(ack_at)` (no unwrap!) → write `ack_at.checked_sub(d).unwrap_or(ack_at)` is fine because `unwrap_or` is not `unwrap`.
6. `VehicleIdentity` cannot derive `Eq` (MavType/MavAutopilot are only PartialEq) — keep `PartialEq` only.
7. STATUSTEXT `text` is `mavlink::types::CharArray<50>` in tests: build it with `CharArray::from(bytes)` / `.into()`.
8. Remove unused imports; no new warnings.
9. **Settings page:** add the "Geliştirici" section with the `allowBlockedArm` toggle yourself (red warning, default off) — it was in the spec.

## B. Previous `src-tauri/src/lib.rs` (restore its WebView2 parts)
```rust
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
            bridge::list_serial_ports,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = result {
        tracing::error!(%err, "tauri application failed");
        std::process::exit(1);
    }
}
```

## C. Compiler / clippy output
```
error: use of deprecated unit variant `mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT_INT`: Use MAV_FRAME_GLOBAL_RELATIVE_ALT in COMMAND_INT (and elsewhere) as a synonymous replacement. See `MAV_FRAME_GLOBAL_RELATIVE_ALT` (Superseded since 2024-03)
   --> crates\lunar-core\src\command.rs:297:41
error: unused imports: `Frame`, `LinkOptions`, and `MavlinkVersion`
   --> crates\lunar-core\src\command.rs:362:9
error: unused import: `SigningKey`
   --> crates\lunar-core\src\command.rs:364:35
error: use of deprecated unit variant `mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT_INT`: Use MAV_FRAME_GLOBAL_RELATIVE_ALT in COMMAND_INT (and elsewhere) as a synonymous replacement. See `MAV_FRAME_GLOBAL_RELATIVE_ALT` (Superseded since 2024-03)
   --> crates\lunar-core\src\command.rs:919:23
error[E0599]: no method named `saturating_sub` found for struct `tokio::time::Instant` in the current scope
   --> crates\lunar-core\src\connection.rs:569:55
error[E0277]: the trait bound `mavlink::dialects::ardupilotmega::MavType: std::cmp::Eq` is not satisfied
  --> crates\lunar-core\src\connection.rs:72:5
  --> /rustc/58cf8f9c35b355199727627d07ae34a4e2846d67/library\core\src\cmp.rs:392:0
error[E0277]: the trait bound `mavlink::dialects::ardupilotmega::MavAutopilot: std::cmp::Eq` is not satisfied
  --> crates\lunar-core\src\connection.rs:73:5
  --> /rustc/58cf8f9c35b355199727627d07ae34a4e2846d67/library\core\src\cmp.rs:392:0
error[E0308]: mismatched types
   --> crates\lunar-core\src\command.rs:416:19
error: could not compile `lunar-core` (lib) due to 4 previous errors
warning: build failed, waiting for other jobs to finish...
error: future cannot be sent between threads safely
   --> crates\lunar-core\src\command.rs:777:25
   --> crates\lunar-core\src\command.rs:217:14
   --> C:\Users\suley\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\tokio-1.54.1\src\task\spawn.rs:176:21
error: could not compile `lunar-core` (lib test) due to 9 previous errors
```
