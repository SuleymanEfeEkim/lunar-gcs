//! Library root and platform entrypoints for Lunar GCS.
// Desktop-only features (CLI args, firmware flashing, SITL, file dialogs) are compiled out
// on Android, which leaves their helpers unused there.
#![cfg_attr(target_os = "android", allow(dead_code, unused_imports))]

#[cfg(target_os = "android")]
mod android_bridge;
mod app;
mod demo;
mod i18n;
mod icons;
mod joystick;
mod offline_tiles;
mod pages;
mod theme;
mod video;
mod widgets;
mod window_corners;

/// Desktop entrypoint used by the `lunaruav-gcs-native` binary.
#[cfg(not(target_os = "android"))]
pub fn run_desktop() -> eframe::Result {
    let _ = tracing_subscriber::fmt::try_init();

    let args = app::parse_cli_args(std::env::args().skip(1));

    let (inner_size, min_size, maximized) = match args.size {
        Some((w, h)) => ([w, h], [w.min(1024.0), h.min(600.0)], false),
        None => ([1280.0, 800.0], [1024.0, 600.0], true),
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Lunar GCS")
        .with_decorations(false)
        .with_inner_size(inner_size)
        .with_min_inner_size(min_size)
        .with_maximized(maximized);
    // Taskbar / title-bar icon (otherwise eframe shows its default "e" icon).
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    // Screenshot and record runs are unattended: keep the window off-screen, out of the
    // taskbar and unfocused so it never pops up over the user's work.
    if args.screenshot.is_some() || args.record.is_some() {
        viewport = viewport
            .with_position(egui::pos2(-10000.0, -10000.0))
            .with_taskbar(false)
            .with_active(false);
    }
    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Lunar GCS",
        native_options,
        Box::new(move |cc| Ok(Box::new(app::LunarGcsApp::new(cc, args)))),
    )
}

/// The LUNAR UAV mark, embedded in the binary.
#[cfg(not(target_os = "android"))]
fn app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon-256.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

/// Android NativeActivity entrypoint invoked by `android-activity`.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let _ = tracing_subscriber::fmt().with_ansi(false).try_init();

    let data_root = app
        .internal_data_path()
        .or_else(|| app.external_data_path())
        .map(|p| p.join("lunaruav"))
        .unwrap_or_else(|| std::path::PathBuf::from("./.lunaruav"));
    lunar_core::paths::set_home_override(data_root);
    android_bridge::register_android_bridges();

    let native_options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };

    if let Err(err) = eframe::run_native(
        "Lunar GCS",
        native_options,
        Box::new(|cc| Ok(Box::new(app::LunarGcsApp::new(cc, app::CliArgs::default())))),
    ) {
        tracing::error!(?err, "Android eframe::run_native exited with error");
    }
}
