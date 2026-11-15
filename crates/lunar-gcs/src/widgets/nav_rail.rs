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
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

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

    // 1 px right border rule
    let right_x = ui.max_rect().max.x - 1.0;
    ui.painter().line_segment(
        [
            egui::pos2(right_x, ui.max_rect().min.y),
            egui::pos2(right_x, ui.max_rect().max.y),
        ],
        Stroke::new(1.0_f32, colors.border),
    );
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

    // Hover: surface2 fill
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::ZERO, colors.surface2);
    }

    // Active: 2 px accent bar on the left edge (no filled tile)
    if is_selected {
        let bar = egui::Rect::from_min_size(rect.min, vec2(2.0, rect.height().max(0.0)));
        painter.rect_filled(bar, CornerRadius::ZERO, colors.accent);
    }

    let (icon_color, label_color) = if is_selected || response.hovered() {
        (colors.fg, colors.fg)
    } else {
        (colors.fg_muted, colors.fg_muted)
    };

    painter.text(
        rect.center() - vec2(0.0, 8.0),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::new(20.0, egui::FontFamily::Proportional),
        icon_color,
    );
    painter.text(
        rect.center() + vec2(0.0, 14.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::new(11.0, egui::FontFamily::Proportional),
        label_color,
    );

    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(2.0),
            CornerRadius::ZERO,
            Stroke::new(2.0_f32, colors.accent),
            egui::StrokeKind::Inside,
        );
    }

    response.clicked()
}
