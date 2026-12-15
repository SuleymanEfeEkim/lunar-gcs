//! Centered floating pill navigation bar for switching top-level pages.

use egui::{CornerRadius, FontId, Stroke, Ui, vec2};
use lunar_app::auth::Role;

use crate::icons;
use crate::pages::Page;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::pill_nav_item;

const PAGES: [(Page, &str, &str, &str); 8] = [
    (Page::Fly, icons::FLY, "Uçuş", "Uçuş ekranı ve harita"),
    (Page::Plan, icons::PLAN, "Plan", "Görev ve rota planlama"),
    (
        Page::Setup,
        icons::SETUP,
        "Kurulum",
        "Araç kalibrasyonu ve donanım kurulumu",
    ),
    (
        Page::Parameters,
        icons::PARAMS,
        "Param.",
        "Araç parametreleri",
    ),
    (
        Page::Analysis,
        icons::ANALYSIS,
        "Analiz",
        "MAVLink mesaj inceleyici ve grafik",
    ),
    (
        Page::Simulation,
        icons::SIMULATION,
        "Simülasyon",
        "Yerleşik ArduPilot SITL simülasyonu",
    ),
    (Page::Plugins, icons::PLUGINS, "Eklenti", "Yüklü eklentiler"),
    (
        Page::Settings,
        icons::SETTINGS,
        "Ayarlar",
        "Uygulama ayarları",
    ),
];

fn is_hidden(page: Page, role: Option<Role>) -> bool {
    match role {
        Some(Role::Moderator | Role::Viewer) => {
            matches!(
                page,
                Page::Setup | Page::Parameters | Page::Simulation | Page::Plugins
            )
        }
        _ => false,
    }
}

/// Computes the exact pixel width of the pill navigation bar for centering/layout.
pub fn pill_nav_width(ui: &Ui, role: Option<Role>, icons_only: bool, colors: &ThemeColors) -> f32 {
    let icon_font = FontId::new(15.0, egui::FontFamily::Proportional);
    let mut items_w = 0.0_f32;
    let mut count = 0_usize;

    for (page, icon, label, _) in PAGES {
        if is_hidden(page, role) {
            continue;
        }
        count += 1;
        let display_label = if icons_only { "" } else { label };
        let measure_label = ui
            .painter()
            .layout_no_wrap(
                display_label.to_string(),
                theme::font_body_semibold(),
                colors.fg,
            )
            .size()
            .x;
        let icon_w = if !icon.is_empty() {
            ui.painter()
                .layout_no_wrap(icon.to_string(), icon_font.clone(), colors.fg)
                .size()
                .x
                + 6.0
        } else {
            0.0
        };
        items_w += 24.0 + icon_w + measure_label;
    }

    let gaps = if count > 1 {
        (count - 1) as f32 * 2.0
    } else {
        0.0
    };
    // 4 px inner margin each side + 1 px stroke each side
    items_w + gaps + 8.0 + 2.0
}

pub fn render_pill_nav(
    ui: &mut Ui,
    current_page: &mut Page,
    role: Option<Role>,
    icons_only: bool,
    colors: &ThemeColors,
) {
    if is_hidden(*current_page, role) {
        *current_page = Page::Fly;
    }

    egui::Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);

                for (page, icon, label, hint) in PAGES {
                    if is_hidden(page, role) {
                        continue;
                    }
                    let is_selected = *current_page == page;
                    let item_label = if icons_only { "" } else { label };
                    let tooltip = if icons_only {
                        format!("{label} — {hint}")
                    } else {
                        hint.to_string()
                    };

                    if pill_nav_item(ui, colors, icon, item_label, is_selected)
                        .on_hover_text(tooltip)
                        .clicked()
                    {
                        *current_page = page;
                    }
                }
            });
        });
}
