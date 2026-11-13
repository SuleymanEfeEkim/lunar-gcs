//! Left navigation rail (64 px wide, icon + small label, selected state).

use egui::{CornerRadius, Stroke, Ui, vec2};
use lunar_app::auth::Role;

use crate::icons;
use crate::pages::Page;
use crate::theme::ThemeColors;

pub fn render_nav_rail(
    ui: &mut Ui,
    current_page: &mut Page,
    role: Option<Role>,
    colors: &ThemeColors,
) {
    let is_hidden = |page: Page| match role {
        Some(Role::Moderator | Role::Viewer) => {
            matches!(page, Page::Setup | Page::Parameters | Page::Plugins)
        }
        _ => false,
    };

    if is_hidden(*current_page) {
        *current_page = Page::Fly;
    }

    let pages = [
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
        (Page::Plugins, icons::PLUGINS, "Eklenti", "Yüklü eklentiler"),
        (
            Page::Settings,
            icons::SETTINGS,
            "Ayarlar",
            "Uygulama ayarları",
        ),
    ];

    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        ui.add_space(8.0);

        for (page, icon, label, hint) in pages {
            if is_hidden(page) {
                continue;
            }
            let is_selected = *current_page == page;
            if render_rail_button(ui, icon, label, hint, is_selected, colors) {
                *current_page = page;
            }
        }
    });
}

fn render_rail_button(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    hint: &str,
    is_selected: bool,
    colors: &ThemeColors,
) -> bool {
    let size = vec2(ui.available_width().max(0.0), 56.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hint);
    let painter = ui.painter();

    // Selected: tinted background + 3 px accent bar on the left edge (no outline box).
    if is_selected {
        painter.rect_filled(rect, CornerRadius::ZERO, colors.info_bg);
        let bar = egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height().max(0.0)));
        painter.rect_filled(bar, CornerRadius::ZERO, colors.info);
    } else if response.hovered() {
        painter.rect_filled(rect, CornerRadius::ZERO, colors.surface2);
    }

    let (icon_color, label_color) = if is_selected {
        (colors.info, colors.fg)
    } else if response.hovered() {
        (colors.fg, colors.fg)
    } else {
        (colors.fg_muted, colors.fg_muted)
    };

    painter.text(
        rect.center() - vec2(0.0, 9.0),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::new(24.0, egui::FontFamily::Proportional),
        icon_color,
    );
    painter.text(
        rect.center() + vec2(0.0, 15.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::new(12.0, egui::FontFamily::Proportional),
        label_color,
    );

    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(2.0),
            CornerRadius::same(4),
            Stroke::new(2.0_f32, colors.info),
            egui::StrokeKind::Inside,
        );
    }

    response.clicked()
}
