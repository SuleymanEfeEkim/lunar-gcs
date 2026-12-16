#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "android"))]
fn main() -> eframe::Result {
    lunar_gcs::run_desktop()
}

/// On Android the app starts from `android_main` in the library (NativeActivity).
#[cfg(target_os = "android")]
fn main() {}
