#![allow(dead_code)]
//! Shared reusable UI widgets adhering to DESIGN.md and 029-native-polish.
//!
//! Standard heights:
//! - Buttons and inputs: 36 px
//! - Table rows: 32 px
//! - Corner radius: 4 px
//! - Borders: 1 px token borders

use crate::theme::{self, ThemeColors};
use egui::{Color32, CornerRadius, FontId, Pos2, Response, RichText, Sense, Stroke, Ui, vec2};

/// Clamps a scalar dimension to be non-negative (>= 0.0). Returns 0.0 for negative numbers or non-finite floats.
#[inline]
pub fn non_neg(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// Clamps both components of a 2D size vector to be non-negative.
#[inline]
pub fn non_neg_vec2(v: egui::Vec2) -> egui::Vec2 {
    vec2(non_neg(v.x), non_neg(v.y))
}

/// Clamps a size vector to have a minimum component size (each >= min).
#[inline]
pub fn safe_size(size: egui::Vec2, min: f32) -> egui::Vec2 {
    vec2(size.x.max(min), size.y.max(min))
}

/// Formats a float to 1 decimal place, preventing negative zero ("-0.0" -> "0.0").
pub fn format_1dec(val: f32) -> String {
    let rounded = (val * 10.0).round() / 10.0;
    if rounded.abs() < 1e-6 {
        "0.0".to_string()
    } else {
        format!("{rounded:.1}")
    }
}

/// Formats a signed float with explicit + / - sign to 1 decimal place, preventing "-0.0".
pub fn format_signed_1dec(val: f32) -> String {
    let rounded = (val * 10.0).round() / 10.0;
    if rounded.abs() < 1e-6 {
        "+0.0".to_string()
    } else {
        format!("{rounded:+.1}")
    }
}

/// Badge tone variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Ok,
    Warn,
    Danger,
    Info,
    Muted,
}

impl BadgeTone {
    pub fn colors(&self, colors: &ThemeColors) -> (Color32, Color32) {
        match self {
            BadgeTone::Ok => (colors.ok, colors.ok_bg),
            BadgeTone::Warn => (colors.warn, colors.warn_bg),
            BadgeTone::Danger => (colors.danger, colors.danger_bg),
            BadgeTone::Info => (colors.info, colors.info_bg),
            BadgeTone::Muted => (colors.fg_muted, colors.surface2),
        }
    }
}

/// Primary button: 36 px height, `colors.info` fill, `colors.fg_on_solid` text, 4 px corners.
pub fn primary_button(ui: &mut Ui, colors: &ThemeColors, text: impl Into<String>) -> Response {
    let button = egui::Button::new(
        RichText::new(text.into())
            .color(colors.fg_on_solid)
            .font(theme::font_body_semibold()),
    )
    .fill(colors.info)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(4))
    .min_size(vec2(0.0, 36.0));
    ui.add(button)
}

/// Secondary button: 36 px height, `colors.surface2` fill, `colors.border` stroke, `colors.fg` text.
pub fn secondary_button(ui: &mut Ui, colors: &ThemeColors, text: impl Into<String>) -> Response {
    let button = egui::Button::new(
        RichText::new(text.into())
            .color(colors.fg)
            .font(theme::font_body()),
    )
    .fill(colors.surface2)
    .stroke(Stroke::new(1.0_f32, colors.border))
    .corner_radius(CornerRadius::same(4))
    .min_size(vec2(0.0, 36.0));
    ui.add(button)
}

/// Danger button: 36 px height, `colors.danger_solid` fill, `colors.fg_on_solid` text.
pub fn danger_button(ui: &mut Ui, colors: &ThemeColors, text: impl Into<String>) -> Response {
    let button = egui::Button::new(
        RichText::new(text.into())
            .color(colors.fg_on_solid)
            .font(theme::font_body_semibold()),
    )
    .fill(colors.danger_solid)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(4))
    .min_size(vec2(0.0, 36.0));
    ui.add(button)
}

/// Icon button: 36x36 px, `colors.surface2`, `colors.border`, single Phosphor icon.
pub fn icon_button(ui: &mut Ui, colors: &ThemeColors, icon: &str) -> Response {
    let button = egui::Button::new(
        RichText::new(icon)
            .color(colors.fg)
            .font(FontId::new(16.0, egui::FontFamily::Proportional)),
    )
    .fill(colors.surface2)
    .stroke(Stroke::new(1.0_f32, colors.border))
    .corner_radius(CornerRadius::same(4))
    .min_size(vec2(36.0, 36.0));
    ui.add(button)
}

/// Status badge: 4 px corner radius, 12 px font, tone background + tone text.
pub fn status_badge(ui: &mut Ui, colors: &ThemeColors, tone: BadgeTone, text: &str) -> Response {
    let (fg, bg) = tone.colors(colors);
    let font = theme::font_meta();
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let padding = vec2(8.0, 4.0);
    let size = vec2(galley.size().x + padding.x * 2.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect(
            rect,
            CornerRadius::same(4),
            bg,
            Stroke::new(1.0_f32, fg.linear_multiply(0.4)),
            egui::StrokeKind::Inside,
        );
        let text_pos = Pos2::new(
            rect.min.x + padding.x,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }
    response
}

/// Empty state widget: centered in available space or in current ui.
/// Shows icon, main message (18 px), optional subtitle (14 px), and optional button.
pub fn empty_state(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: Option<&str>,
    title: &str,
    description: Option<&str>,
    action_label: Option<&str>,
) -> Option<Response> {
    let mut clicked = None;
    ui.vertical_centered(|ui| {
        ui.add_space(32.0);
        if let Some(ic) = icon {
            ui.label(
                RichText::new(ic)
                    .color(colors.fg_muted)
                    .font(FontId::new(32.0, egui::FontFamily::Proportional)),
            );
            ui.add_space(8.0);
        }
        ui.label(
            RichText::new(title)
                .color(colors.fg)
                .font(theme::font_value()),
        );
        if let Some(desc) = description {
            ui.add_space(4.0);
            ui.label(
                RichText::new(desc)
                    .color(colors.fg_muted)
                    .font(theme::font_body()),
            );
        }
        if let Some(btn_text) = action_label {
            ui.add_space(16.0);
            let res = primary_button(ui, colors, btn_text);
            clicked = Some(res);
        }
        ui.add_space(32.0);
    });
    clicked
}

/// Section card frame helper: runs closure inside a standard card (surface fill, 1 px border, 4 px corner, 16 px padding).
pub fn section_card<R>(
    ui: &mut Ui,
    colors: &ThemeColors,
    title: Option<&str>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let frame = egui::Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::same(16));

    frame
        .show(ui, |ui| {
            if let Some(t) = title {
                ui.label(RichText::new(t).color(colors.fg).font(theme::font_value()));
                ui.add_space(8.0);
                let (sep_rect, _) = ui
                    .allocate_exact_size(vec2(non_neg(ui.available_width()), 1.0), Sense::hover());
                ui.painter().line_segment(
                    [sep_rect.left_top(), sep_rect.right_top()],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.add_space(12.0);
            }
            add_contents(ui)
        })
        .inner
}

/// Tab bar: 36 px height, horizontal strip of tab buttons with 2 px active bottom border.
pub fn tab_bar<T: Copy + PartialEq>(
    ui: &mut Ui,
    colors: &ThemeColors,
    current: &mut T,
    tabs: &[(T, &str)],
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        for &(tab_val, label) in tabs {
            let is_selected = *current == tab_val;
            let text_size = ui
                .painter()
                .layout_no_wrap(label.to_string(), theme::font_body_semibold(), colors.fg)
                .size()
                .x;
            let (rect, response) =
                ui.allocate_exact_size(vec2(text_size + 24.0, 36.0), Sense::click());
            if response.clicked() {
                *current = tab_val;
            }

            let hovered = response.hovered();
            let bg = if hovered {
                colors.surface2
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, CornerRadius::same(4), bg);

            let text_color = if is_selected || hovered {
                colors.fg
            } else {
                colors.fg_muted
            };

            let galley = ui.painter().layout_no_wrap(
                label.to_string(),
                if is_selected {
                    theme::font_body_semibold()
                } else {
                    theme::font_body()
                },
                text_color,
            );
            let text_pos = Pos2::new(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            );
            ui.painter().galley(text_pos, galley, text_color);

            if is_selected {
                let line_y = rect.max.y - 1.0;
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x + 4.0, line_y),
                        Pos2::new(rect.max.x - 4.0, line_y),
                    ],
                    Stroke::new(2.0_f32, colors.info),
                );
            }
        }
    });
}

/// Toast banner: surface fill, 1 px border, 4 px corner, left 3 px colored accent line, close button.
pub fn toast_banner(
    ui: &mut Ui,
    colors: &ThemeColors,
    tone: BadgeTone,
    message: &str,
    on_close: impl FnOnce(),
) {
    let (accent_color, _) = tone.colors(colors);
    let frame = egui::Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(12, 8));

    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(3.0, 20.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(2), accent_color);
            ui.add_space(8.0);
            ui.label(
                RichText::new(message)
                    .color(colors.fg)
                    .font(theme::font_body()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let close_btn = egui::Button::new(
                    RichText::new(crate::icons::CLOSE)
                        .color(colors.fg_muted)
                        .font(theme::font_body()),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE);
                if ui.add(close_btn).clicked() {
                    on_close();
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_non_neg() {
        assert_eq!(non_neg(-18.0), 0.0);
        assert_eq!(non_neg(0.0), 0.0);
        assert_eq!(non_neg(100.0), 100.0);
        assert_eq!(non_neg(f32::NAN), 0.0);
        assert_eq!(non_neg(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn test_non_neg_vec2() {
        assert_eq!(non_neg_vec2(vec2(-10.0, 50.0)), vec2(0.0, 50.0));
    }

    #[test]
    fn test_safe_size() {
        assert_eq!(safe_size(vec2(-5.0, 10.0), 0.0), vec2(0.0, 10.0));
    }

    #[test]
    fn test_format_no_negative_zero() {
        assert_eq!(format_1dec(-0.0), "0.0");
        assert_eq!(format_1dec(-0.04), "0.0");
        assert_eq!(format_1dec(0.0), "0.0");
        assert_eq!(format_1dec(-0.1), "-0.1");
        assert_eq!(format_1dec(12.34), "12.3");

        assert_eq!(format_signed_1dec(-0.0), "+0.0");
        assert_eq!(format_signed_1dec(-0.04), "+0.0");
        assert_eq!(format_signed_1dec(0.0), "+0.0");
        assert_eq!(format_signed_1dec(-1.2), "-1.2");
        assert_eq!(format_signed_1dec(1.2), "+1.2");
    }
}
