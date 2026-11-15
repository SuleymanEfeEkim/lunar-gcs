#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod pages;
mod theme;
mod video;
mod widgets;

fn main() -> eframe::Result {
    let _ = tracing_subscriber::fmt::try_init();

    let args = app::parse_cli_args(std::env::args().skip(1));

    let (inner_size, min_size, maximized) = match args.size {
        Some((w, h)) => ([w, h], [w.min(1024.0), h.min(600.0)], false),
        None => ([1280.0, 800.0], [1024.0, 600.0], true),
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LunarUAV GCS")
            .with_inner_size(inner_size)
            .with_min_inner_size(min_size)
            .with_maximized(maximized),
        ..Default::default()
    };

    eframe::run_native(
        "LunarUAV GCS",
        native_options,
        Box::new(move |cc| Ok(Box::new(app::LunarGcsApp::new(cc, args)))),
    )
}
