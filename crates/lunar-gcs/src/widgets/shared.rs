#![allow(dead_code)]
//! Shared reusable UI widgets adhering to DESIGN.md (v3).
//!
//! Standard heights:
//! - Buttons and inputs: 32 px (min height)
//! - Table rows: 32 px
//! - Corner radius: 6 px for controls, 10 px for windows/callouts, 14 px for cards, full for pills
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

/// Primary button: 32 px min height, `colors.accent` fill, `colors.accent_fg` text, semibold, 6 px corners.
pub fn primary_button(ui: &mut Ui, colors: &ThemeColors, text: impl Into<String>) -> Response {
    let button = egui::Button::new(
        RichText::new(text.into())
            .color(colors.accent_fg)
            .font(theme::font_body_semibold()),
    )
    .fill(colors.accent)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(6))
    .min_size(vec2(0.0, 32.0));
    ui.add(button)
}

/// Secondary button: 32 px min height, `colors.surface2` fill, no stroke, `colors.fg` text, 6 px corners.
pub fn secondary_button(ui: &mut Ui, colors: &ThemeColors, text: impl Into<String>) -> Response {
    let button = egui::Button::new(
        RichText::new(text.into())
            .color(colors.fg)
            .font(theme::font_body()),
    )
    .fill(colors.surface2)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(6))
    .min_size(vec2(0.0, 32.0));
    ui.add(button)
}

/// Danger button: 32 px min height, `colors.danger_bg` fill, `colors.danger` text, 6 px corners.
/// (Solid red `danger_solid` is reserved for confirmation dialogs.)
pub fn danger_button(ui: &mut Ui, colors: &ThemeColors, text: impl Into<String>) -> Response {
    let button = egui::Button::new(
        RichText::new(text.into())
            .color(colors.danger)
            .font(theme::font_body_semibold()),
    )
    .fill(colors.danger_bg)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(6))
    .min_size(vec2(0.0, 32.0));
    ui.add(button)
}

/// Icon button: 32x32 px circle (radius 16), `colors.surface` fill, 1 px `colors.border` stroke, single Phosphor icon.
pub fn icon_button(ui: &mut Ui, colors: &ThemeColors, icon: &str) -> Response {
    let button = egui::Button::new(
        RichText::new(icon)
            .color(colors.fg)
            .font(FontId::new(16.0, egui::FontFamily::Proportional)),
    )
    .fill(colors.surface)
    .stroke(Stroke::new(1.0_f32, colors.border))
    .corner_radius(CornerRadius::same(16))
    .min_size(vec2(32.0, 32.0));
    ui.add(button)
}

/// Status badge: full-radius pill, height 20, tone background + tone text, 6 px dot before text.
pub fn status_badge(ui: &mut Ui, colors: &ThemeColors, tone: BadgeTone, text: &str) -> Response {
    let (fg, bg) = tone.colors(colors);
    let font = theme::font_meta();
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let dot_diameter = 6.0;
    let dot_gap = 6.0;
    let padding_x = 8.0;
    let size = vec2(
        padding_x * 2.0 + dot_diameter + dot_gap + galley.size().x,
        20.0,
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect(
            rect,
            CornerRadius::same(255),
            bg,
            Stroke::NONE,
            egui::StrokeKind::Inside,
        );
        let dot_center = Pos2::new(rect.min.x + padding_x + dot_diameter * 0.5, rect.center().y);
        ui.painter()
            .circle_filled(dot_center, dot_diameter * 0.5, fg);
        let text_pos = Pos2::new(
            rect.min.x + padding_x + dot_diameter + dot_gap,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }
    response
}

/// Empty state widget: centered in available space or in current ui.
/// Shows icon, main message (body semibold 14 px), optional subtitle (14 px), and optional button.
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
                .font(theme::font_body_semibold()),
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

/// Standard card frame: `surface` fill, 1 px `border` stroke, 14 px corner radius, 12 px inner margin.
pub fn card_frame(colors: &ThemeColors) -> egui::Frame {
    egui::Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::same(12))
}

/// Floating card frame for overlays above the map: like [`card_frame`] with 94% fill alpha
/// and a soft drop shadow.
pub fn float_card_frame(colors: &ThemeColors) -> egui::Frame {
    let fill = Color32::from_rgba_unmultiplied(
        colors.surface.r(),
        colors.surface.g(),
        colors.surface.b(),
        240,
    );
    let shadow_alpha = if colors.bg.r() < 128 { 40 } else { 18 };
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::same(12))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(shadow_alpha),
        })
}

/// Pill-shaped navigation item (rounded-full): active uses `accent` fill and `accent_fg` text;
/// inactive uses transparent fill and `fg_muted` text (with `surface2` fill on hover).
pub fn pill_nav_item(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    label: &str,
    active: bool,
) -> Response {
    let label_font = if active {
        theme::font_body_semibold()
    } else {
        theme::font_body()
    };
    let icon_font = FontId::new(15.0, egui::FontFamily::Proportional);

    let measure_label = ui
        .painter()
        .layout_no_wrap(label.to_string(), theme::font_body_semibold(), colors.fg)
        .size()
        .x;
    let icon_galley = (!icon.is_empty()).then(|| {
        ui.painter()
            .layout_no_wrap(icon.to_string(), icon_font.clone(), colors.fg)
    });
    let icon_w = icon_galley.as_ref().map_or(0.0, |g| g.size().x + 6.0);

    let pad_x = 12.0;
    let total_w = pad_x * 2.0 + icon_w + measure_label;
    let (rect, response) = ui.allocate_exact_size(vec2(total_w, 32.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if active {
            colors.accent
        } else if hovered {
            colors.surface2
        } else {
            Color32::TRANSPARENT
        };
        let fg = if active {
            colors.accent_fg
        } else if hovered {
            colors.fg
        } else {
            colors.fg_muted
        };

        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(255), bg);
        }

        let mut x = rect.min.x + pad_x;
        if !icon.is_empty() {
            let ic_g = ui.painter().layout_no_wrap(icon.to_string(), icon_font, fg);
            let ic_w = ic_g.size().x;
            let ic_pos = Pos2::new(x, rect.center().y - ic_g.size().y * 0.5);
            ui.painter().galley(ic_pos, ic_g, fg);
            x += ic_w + 6.0;
        }

        let lbl_g = ui
            .painter()
            .layout_no_wrap(label.to_string(), label_font, fg);
        let lbl_pos = Pos2::new(x, rect.center().y - lbl_g.size().y * 0.5);
        ui.painter().galley(lbl_pos, lbl_g, fg);
    }

    response
}

/// KPI summary card with label (11.5 `fg_muted`), value (mono 16, or 20 when width >= 180; "—" when unknown),
/// optional sub line (mono 11.5 tinted by `sub_tone`), and a 32x32 rounded (radius 10) icon tile on the right
/// filled with `icon_tone` background (or `surface2` when `BadgeTone::Muted`).
#[allow(clippy::too_many_arguments)]
pub fn kpi_card(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    value: &str,
    sub: Option<&str>,
    sub_tone: BadgeTone,
    icon: &str,
    icon_tone: BadgeTone,
) -> Response {
    let card_width = ui.available_width();
    let value_size = if card_width >= 180.0 { 20.0 } else { 16.0 };
    let display_value = if value.is_empty() { "—" } else { value };
    let (sub_fg, _) = sub_tone.colors(colors);
    let (icon_fg, icon_bg) = icon_tone.colors(colors);

    let frame_resp = card_frame(colors)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    ui.label(
                        RichText::new(label)
                            .color(colors.fg_muted)
                            .font(theme::font_meta()),
                    );
                    ui.label(
                        RichText::new(display_value)
                            .color(colors.fg)
                            .font(FontId::new(value_size, theme::mono())),
                    );
                    if let Some(sub_text) = sub.filter(|s| !s.is_empty()) {
                        ui.label(
                            RichText::new(sub_text)
                                .color(sub_fg)
                                .font(FontId::new(11.5, theme::mono())),
                        );
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (tile_rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                    if ui.is_rect_visible(tile_rect) {
                        ui.painter()
                            .rect_filled(tile_rect, CornerRadius::same(10), icon_bg);
                        if !icon.is_empty() {
                            ui.painter().text(
                                tile_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                icon,
                                FontId::new(16.0, egui::FontFamily::Proportional),
                                icon_fg,
                            );
                        }
                    }
                });
            });
        });

    ui.interact(
        frame_resp.response.rect,
        frame_resp.response.id,
        Sense::click(),
    )
}

/// Section card: `surface` fill, 1 px `border`, 14 px corner radius, 12 px inner margin,
/// optional title (14 semibold, `fg`), no divider, and 12 px space after card.
pub fn section_card<R>(
    ui: &mut Ui,
    colors: &ThemeColors,
    title: Option<&str>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    section_card_with_meta(ui, colors, title, None, add_contents)
}

/// Section card with optional title (14 semibold, `fg`) and optional right-aligned meta text
/// (mono 11.5, `fg_muted`), no divider.
pub fn section_card_with_meta<R>(
    ui: &mut Ui,
    colors: &ThemeColors,
    title: Option<&str>,
    meta: Option<&str>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let res = card_frame(colors)
        .show(ui, |ui| {
            if title.is_some() || meta.is_some() {
                ui.horizontal(|ui| {
                    if let Some(t) = title {
                        ui.label(
                            RichText::new(t)
                                .color(colors.fg)
                                .font(FontId::new(14.0, theme::semibold())),
                        );
                    }
                    if let Some(m) = meta {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(m)
                                    .color(colors.fg_muted)
                                    .font(FontId::new(11.5, theme::mono())),
                            );
                        });
                    }
                });
                ui.add_space(10.0);
            }
            add_contents(ui)
        })
        .inner;
    ui.add_space(12.0);
    res
}

/// Segmented pill tab bar: `surface2` full-radius container with 3 px padding;
/// active tab has `surface` (light) / `surface_hover` (dark) fill and `fg` text; inactive tabs use `fg_muted`.
pub fn tab_bar<T: Copy + PartialEq>(
    ui: &mut Ui,
    colors: &ThemeColors,
    current: &mut T,
    tabs: &[(T, &str)],
) {
    let is_dark = colors.bg.r() < 128;
    let active_fill = if is_dark {
        colors.surface_hover
    } else {
        colors.surface
    };

    let container = egui::Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(egui::Margin::same(3));

    container.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
            for &(tab_val, label) in tabs {
                let is_selected = *current == tab_val;
                let text_size = ui
                    .painter()
                    .layout_no_wrap(label.to_string(), theme::font_body_semibold(), colors.fg)
                    .size()
                    .x;
                let (rect, response) =
                    ui.allocate_exact_size(vec2(text_size + 24.0, 30.0), Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    *current = tab_val;
                }

                let hovered = response.hovered();
                if is_selected {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(255), active_fill);
                }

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
            }
        });
    });
}

/// Callout notification: full width, fill = tone bg, radius 10, no outline or left bar,
/// inner margin (12, 8), icon in tone color, text in `fg` (body 13, wraps).
pub fn callout(ui: &mut Ui, colors: &ThemeColors, tone: BadgeTone, icon: &str, text: &str) {
    let (tone_color, tone_bg) = tone.colors(colors);
    let frame = egui::Frame::NONE
        .fill(tone_bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 8));

    frame.show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.horizontal(|ui| {
            if !icon.is_empty() {
                ui.label(
                    RichText::new(icon)
                        .color(tone_color)
                        .font(theme::font_body()),
                );
                ui.add_space(4.0);
            }
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .color(colors.fg)
                        .font(theme::font_body()),
                )
                .wrap(),
            );
        });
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

    #[test]
    fn test_badge_tone_colors() {
        let colors = &theme::DARK_COLORS;
        let (fg, bg) = BadgeTone::Ok.colors(colors);
        assert_eq!(fg, colors.ok);
        assert_eq!(bg, colors.ok_bg);

        let (fg, bg) = BadgeTone::Info.colors(colors);
        assert_eq!(fg, colors.info);
        assert_eq!(bg, colors.info_bg);
    }
}
