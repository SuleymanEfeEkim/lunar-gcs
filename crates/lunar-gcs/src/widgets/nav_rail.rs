//! Left navigation rail (64 px wide, icon + small label, selected state).

use egui::{CornerRadius, Stroke, Ui, vec2};

use crate::pages::Page;
use crate::theme::ThemeColors;

pub fn render_nav_rail(ui: &mut Ui, current_page: &mut Page, colors: &ThemeColors) {
    let pages = [
        (Page::Fly, "✈", "Uçuş"),
        (Page::Plan, "🗺", "Plan"),
        (Page::Setup, "🔧", "Kurulum"),
        (Page::Parameters, "☰", "Param."),
        (Page::Analysis, "📊", "Analiz"),
        (Page::Plugins, "🧩", "Eklenti"),
        (Page::Settings, "⚙", "Ayarlar"),
    ];

    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
        ui.add_space(4.0);

        for (page, icon, label) in pages {
            let is_selected = *current_page == page;
            if render_rail_button(ui, icon, label, is_selected, colors) {
                *current_page = page;
            }
        }
    });
}

fn render_rail_button(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    is_selected: bool,
    colors: &ThemeColors,
) -> bool {
    let size = vec2(56.0, 50.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let painter = ui.painter();
    let bg_color = if is_selected || response.hovered() {
        colors.surface2
    } else {
        egui::Color32::TRANSPARENT
    };

    painter.rect_filled(rect, CornerRadius::same(4), bg_color);

    if is_selected {
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, colors.info),
            egui::StrokeKind::Outside,
        );
    }

    let text_color = if is_selected { colors.info } else { colors.fg };

    // Draw Icon (top center)
    painter.text(
        rect.center() - vec2(0.0, 8.0),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::new(18.0, egui::FontFamily::Proportional),
        text_color,
    );

    // Draw Label (bottom center)
    painter.text(
        rect.center() + vec2(0.0, 12.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::new(11.0, egui::FontFamily::Proportional),
        if is_selected {
            colors.info
        } else {
            colors.fg_muted
        },
    );

    response.clicked()
}
