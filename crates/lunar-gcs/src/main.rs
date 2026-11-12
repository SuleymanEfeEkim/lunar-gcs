#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod pages;
mod theme;
mod widgets;

fn main() -> eframe::Result {
    let _ = tracing_subscriber::fmt::try_init();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LunarUAV GCS")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([1024.0, 600.0])
            .with_maximized(true),
        ..Default::default()
    };

    eframe::run_native(
        "LunarUAV GCS",
        native_options,
        Box::new(|cc| Ok(Box::new(app::LunarGcsApp::new(cc)))),
    )
}
