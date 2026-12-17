//! Page modules and high-level routing enum.

pub mod analysis;
pub mod files;
pub mod fly;
pub mod logbook;
pub mod parameters;
pub mod plan;
pub mod plugin_settings;
pub mod plugins;
pub mod settings;
pub mod setup;
pub mod simulation;
pub mod tuning;
pub mod weather;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Fly,
    Plan,
    Weather,
    Setup,
    Parameters,
    Analysis,
    Simulation,
    Plugins,
    Settings,
}

impl Page {
    #[allow(dead_code)]
    pub fn title(&self) -> &'static str {
        match self {
            Page::Fly => "Uçuş",
            Page::Plan => "Plan",
            Page::Weather => "Hava",
            Page::Setup => "Kurulum",
            Page::Parameters => "Parametreler",
            Page::Analysis => "Analiz",
            Page::Simulation => "Simülasyon",
            Page::Plugins => "Eklentiler",
            Page::Settings => "Ayarlar",
        }
    }
}
