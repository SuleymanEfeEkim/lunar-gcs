//! Rounded window corners for the frameless window on Windows 11.
//!
//! With `with_decorations(false)` Windows draws square corners. DWM can round them for us
//! (and keeps its native border/shadow) via `DWMWA_WINDOW_CORNER_PREFERENCE`. On Windows 10
//! and other platforms this is a no-op.

#[cfg(windows)]
pub fn apply_rounded_corners(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };

    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    let preference = DWMWCP_ROUND;
    #[allow(unsafe_code)]
    // SAFETY: `hwnd` is the live top-level window owned by this process (taken from eframe
    // during `update`), and we pass a pointer to a local value with exactly the size DWM
    // expects for this attribute. DWM only reads from the pointer during the call.
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&preference as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    if hr != 0 {
        tracing::debug!(hr, "DWM rounded corners not applied (pre-Windows 11?)");
    }
}

#[cfg(not(windows))]
pub fn apply_rounded_corners(_frame: &eframe::Frame) {}
