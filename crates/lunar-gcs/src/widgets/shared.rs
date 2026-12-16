#![allow(dead_code)]
//! Shared reusable UI widgets adhering to DESIGN.md.
//!
//! Standard heights:
//! - Buttons and inputs: 32 px (min height)
//! - Table rows: 32 px
//! - Corner radius: 10 px for cards/modals, 8 px for map overlays, 6 px for controls, 4 px for chips, full for nav/status pills
//! - Borders: 1 px token borders

use crate::icons;
use crate::theme::{self, ThemeColors};
use egui::{
    Align, Align2, Area, Color32, CornerRadius, FontId, Id, Key, Layout, Margin, Order, Pos2,
    Response, RichText, Sense, Stroke, Ui, vec2,
};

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

/// Icon button: 32x32 px control (radius 6), `colors.surface` fill, 1 px `colors.border` stroke, single Phosphor icon.
pub fn icon_button(ui: &mut Ui, colors: &ThemeColors, icon: &str) -> Response {
    icon_button_with_fill(ui, colors, icon, colors.surface)
}

/// Floating icon button above the map: same geometry as [`icon_button`] with translucent surface fill.
pub fn float_icon_button(ui: &mut Ui, colors: &ThemeColors, icon: &str) -> Response {
    icon_button_with_fill(ui, colors, icon, float_fill(colors.surface))
}

fn icon_button_with_fill(ui: &mut Ui, colors: &ThemeColors, icon: &str, fill: Color32) -> Response {
    let button = egui::Button::new(
        RichText::new(icon)
            .color(colors.fg)
            .font(FontId::new(16.0, egui::FontFamily::Proportional)),
    )
    .fill(fill)
    .stroke(Stroke::new(1.0_f32, colors.border))
    .corner_radius(CornerRadius::same(6))
    .min_size(vec2(32.0, 32.0));
    ui.add(button)
}

/// Status badge: full-radius pill, height 20, tone background + tone text, 6 px dot before text.
pub fn status_badge(ui: &mut Ui, colors: &ThemeColors, tone: BadgeTone, text: &str) -> Response {
    status_badge_h(ui, colors, tone, text, 20.0)
}

/// Status badge with an explicit height (e.g. 32 to line up with header buttons).
pub fn status_badge_h(
    ui: &mut Ui,
    colors: &ThemeColors,
    tone: BadgeTone,
    text: &str,
    height: f32,
) -> Response {
    let (fg, bg) = tone.colors(colors);
    let font = theme::font_meta();
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let dot_diameter = 6.0;
    let dot_gap = 6.0;
    let padding_x = 8.0;
    let size = vec2(
        padding_x * 2.0 + dot_diameter + dot_gap + galley.size().x,
        height,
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

/// Standard card frame: `surface` fill, 1 px `border` stroke, 10 px corner radius, 12 px inner margin.
pub fn card_frame(colors: &ThemeColors) -> egui::Frame {
    egui::Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
}

/// Applies the current floating map panel opacity to an opaque theme background color.
pub fn float_fill(color: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), theme::panel_alpha())
}

/// Applies a lighter translucent alpha for inner sub-boxes inside floating map cards
/// (remains opaque when `panel_opacity` is 100%).
pub fn float_sub_fill(color: Color32) -> Color32 {
    let op = theme::panel_opacity();
    let alpha = if op >= 0.999 {
        255
    } else {
        (op * 0.55 * 255.0).round().clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Floating card frame for overlays above the map: translucent `surface` (`panel_opacity * 255`),
/// 1 px `border`, 10 px corner radius, and a soft drop shadow.
pub fn float_card_frame(colors: &ThemeColors) -> egui::Frame {
    let is_dark = colors.bg.r() < 128;
    let fill = float_fill(colors.surface);
    let shadow_alpha = if is_dark { 40 } else { 18 };
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(shadow_alpha),
        })
}

/// Draws a subtle 1 px moonlit inner top highlight on cards and overlays in dark mode.
pub fn paint_overlay_top_highlight(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: f32,
    colors: &ThemeColors,
) {
    if colors.bg.r() >= 128 {
        return;
    }
    let inset = radius.max(4.0);
    let x0 = rect.min.x + inset;
    let x1 = rect.max.x - inset;
    if x1 > x0 {
        let y = rect.min.y + 1.5;
        let highlight =
            Color32::from_rgba_unmultiplied(colors.moon.r(), colors.moon.g(), colors.moon.b(), 20);
        painter.line_segment(
            [Pos2::new(x0, y), Pos2::new(x1, y)],
            Stroke::new(1.0_f32, highlight),
        );
    }
}

/// Pill-shaped navigation item (rounded-full): active uses `moon_soft` fill, `moon` text,
/// and a moonlight underline glow; inactive uses transparent fill and `fg_muted` text
/// (with `surface2` fill on hover). `pad_x` is the padding on each side (12 normally, less when
/// the header is short of room).
pub fn pill_nav_item(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    label: &str,
    active: bool,
    pad_x: f32,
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
    // The icon-to-label gap only exists when there is a label, so icon-only tabs stay centered.
    let icon_gap = if label.is_empty() { 0.0 } else { 6.0 };
    let icon_w = icon_galley.as_ref().map_or(0.0, |g| g.size().x + icon_gap);

    let total_w = pad_x * 2.0 + icon_w + measure_label;
    let (rect, response) = ui.allocate_exact_size(vec2(total_w, 32.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if active {
            colors.moon_soft
        } else if hovered {
            colors.surface2
        } else {
            Color32::TRANSPARENT
        };
        let fg = if active {
            colors.moon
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
            x += ic_w + icon_gap;
        }

        let lbl_g = ui
            .painter()
            .layout_no_wrap(label.to_string(), label_font, fg);
        let lbl_pos = Pos2::new(x, rect.center().y - lbl_g.size().y * 0.5);
        ui.painter().galley(lbl_pos, lbl_g, fg);

        if active {
            let ul_inset = (pad_x - 2.0).min(rect.width() * 0.25);
            let ul_x0 = rect.min.x + ul_inset;
            let ul_x1 = rect.max.x - ul_inset;
            if ul_x1 > ul_x0 {
                let glow_rect = egui::Rect::from_min_max(
                    Pos2::new(ul_x0 - 2.0, rect.max.y - 5.0),
                    Pos2::new(ul_x1 + 2.0, rect.max.y - 1.0),
                );
                ui.painter()
                    .rect_filled(glow_rect, CornerRadius::same(2), colors.moon_soft);
                let ul_rect = egui::Rect::from_min_max(
                    Pos2::new(ul_x0, rect.max.y - 4.0),
                    Pos2::new(ul_x1, rect.max.y - 2.2),
                );
                ui.painter()
                    .rect_filled(ul_rect, CornerRadius::same(1), colors.moon);
            }
        }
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
                            .rect_filled(tile_rect, CornerRadius::same(6), icon_bg);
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

    paint_overlay_top_highlight(ui.painter(), frame_resp.response.rect, 10.0, colors);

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

/// Section card with optional title (13 semibold, `fg_muted`) and optional right-aligned meta text
/// (mono 11.5, `fg_muted`), no divider.
pub fn section_card_with_meta<R>(
    ui: &mut Ui,
    colors: &ThemeColors,
    title: Option<&str>,
    meta: Option<&str>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let frame_resp = card_frame(colors).show(ui, |ui| {
        if title.is_some() || meta.is_some() {
            ui.horizontal(|ui| {
                if let Some(t) = title {
                    ui.label(
                        RichText::new(t)
                            .color(colors.fg_muted)
                            .font(theme::font_card_title()),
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
            ui.add_space(8.0);
        }
        add_contents(ui)
    });
    paint_overlay_top_highlight(ui.painter(), frame_resp.response.rect, 10.0, colors);
    ui.add_space(12.0);
    frame_resp.inner
}

/// Segmented control tab bar: 6 px radius container with 3 px padding;
/// active tab uses raised surface (`surface2` dark / `surface` light) with 1 px `border` and `fg` text;
/// inactive tabs use `fg_muted`.
pub fn tab_bar<T: Copy + PartialEq>(
    ui: &mut Ui,
    colors: &ThemeColors,
    current: &mut T,
    tabs: &[(T, &str)],
) {
    let is_dark = colors.bg.r() < 128;
    let (track_fill, track_stroke, active_fill) = if is_dark {
        (
            colors.surface,
            Stroke::new(1.0_f32, colors.border),
            colors.surface2,
        )
    } else {
        (colors.surface2, Stroke::NONE, colors.surface)
    };

    let container = egui::Frame::NONE
        .fill(track_fill)
        .stroke(track_stroke)
        .corner_radius(CornerRadius::same(6))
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
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(4),
                        active_fill,
                        Stroke::new(1.0_f32, colors.border),
                        egui::StrokeKind::Inside,
                    );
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

/// Visual tone for [`modal_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModalTone {
    #[default]
    Neutral,
    Danger,
}

/// Outcome returned by [`modal`] and [`modal_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalResult {
    Open,
    Confirmed,
    Cancelled,
}

/// Configuration for [`modal_with`].
pub struct ModalSpec<'a> {
    pub id: Id,
    pub title: &'a str,
    pub width: f32,
    pub tone: ModalTone,
    /// Footer primary/danger action label. When `None`, the caller renders custom controls
    /// (for example slide-to-confirm) inside the modal body.
    pub action_label: Option<&'a str>,
    pub action_enabled: bool,
    /// When `true` (and `tone == ModalTone::Neutral` with an enabled `action_label`), pressing
    /// Enter confirms the modal. Dangerous modals never confirm on Enter.
    pub allow_enter_confirm: bool,
}

/// Returns the dim scrim alpha for modals (45% black on dark theme, 30% black on light theme).
pub fn modal_scrim_alpha(colors: &ThemeColors) -> u8 {
    if colors.bg.r() < 128 { 115 } else { 77 }
}

/// Computes the clamped inner content width for a modal given its outer target width and viewport width.
pub fn modal_inner_width(target_width: f32, viewport_width: f32) -> f32 {
    let outer = target_width.min((viewport_width - 32.0).max(240.0));
    non_neg(outer - 40.0)
}

/// Marks a modal as open for the current frame so background drawers/overlays can defer to it.
pub fn mark_modal_open(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(Id::new("lunar_active_modal_time"), now));
}

/// Returns `true` if a modal rendered via [`modal_with`] is active in the current frame.
pub fn is_modal_open(ctx: &egui::Context) -> bool {
    let now = ctx.input(|i| i.time);
    ctx.data(|d| d.get_temp::<f64>(Id::new("lunar_active_modal_time")))
        .is_some_and(|t| (now - t).abs() < 1e-9)
}

/// Records whether the right-side messages drawer is currently open.
pub fn set_drawer_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new("lunar_messages_drawer_open"), open));
}

/// Returns `true` while the messages drawer is open.
pub fn is_drawer_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::new("lunar_messages_drawer_open")))
        .unwrap_or(false)
}

/// Records the bottom Y coordinate of the top header/KPI area for docked drawers.
pub fn set_header_bottom(ctx: &egui::Context, y: f32) {
    ctx.data_mut(|d| d.insert_temp(Id::new("lunar_header_bottom_y"), y));
}

/// Returns the last recorded header bottom Y coordinate, if available.
pub fn header_bottom(ctx: &egui::Context) -> Option<f32> {
    ctx.data(|d| d.get_temp::<f32>(Id::new("lunar_header_bottom_y")))
}

/// 28x28 ghost close (X) icon button used in modal and drawer headers.
pub fn ghost_close_button(ui: &mut Ui, colors: &ThemeColors) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if hovered {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), colors.surface2);
        }
        let fg = if hovered { colors.fg } else { colors.fg_muted };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            icons::CLOSE,
            FontId::new(14.0, egui::FontFamily::Proportional),
            fg,
        );
    }
    response.on_hover_text("Kapat")
}

/// Standard popup container frame: radius 10, `surface` fill, 1 px `border`, soft shadow.
pub fn popup_frame(colors: &ThemeColors) -> egui::Frame {
    let shadow_alpha = if colors.bg.r() < 128 { 40 } else { 18 };
    egui::Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(8))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(shadow_alpha),
        })
}

/// Popup menu row: 32 px height, `surface2` hover/selected fill, `fg` semibold + check icon when selected.
pub fn popup_menu_item(ui: &mut Ui, colors: &ThemeColors, label: &str, selected: bool) -> Response {
    let text_color = colors.fg;
    let text_font = if selected {
        theme::font_body_semibold()
    } else {
        theme::font_body()
    };
    let pad_x = 8.0_f32;
    let icon_slot = 18.0_f32;
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), text_font, text_color);
    let desired_w = pad_x * 2.0 + icon_slot + galley.size().x;
    let w = ui.available_width().max(desired_w);
    let (rect, response) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        if response.hovered() || selected {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), colors.surface2);
        }
        if selected {
            let ic_pos = Pos2::new(rect.min.x + pad_x, rect.center().y);
            ui.painter().text(
                ic_pos,
                Align2::LEFT_CENTER,
                icons::CHECK,
                FontId::new(13.0, egui::FontFamily::Proportional),
                colors.fg,
            );
        }
        let text_pos = Pos2::new(
            rect.min.x + pad_x + icon_slot,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter()
            .with_clip_rect(rect.shrink2(vec2(pad_x, 0.0)))
            .galley(text_pos, galley, text_color);
    }

    response
}

/// Renders a standard neutral confirmation/tool modal dialog centered over a dim scrim.
pub fn modal(
    ctx: &egui::Context,
    colors: &ThemeColors,
    id: Id,
    title: &str,
    width: f32,
    body: impl FnOnce(&mut Ui),
) -> ModalResult {
    modal_with(
        ctx,
        colors,
        &ModalSpec {
            id,
            title,
            width,
            tone: ModalTone::Neutral,
            action_label: Some("Onayla"),
            action_enabled: true,
            allow_enter_confirm: true,
        },
        body,
    )
}

/// Renders a modal dialog with configurable tone, footer action, and keyboard behavior.
pub fn modal_with(
    ctx: &egui::Context,
    colors: &ThemeColors,
    spec: &ModalSpec<'_>,
    body: impl FnOnce(&mut Ui),
) -> ModalResult {
    mark_modal_open(ctx);

    let mut result = ModalResult::Open;
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        return ModalResult::Cancelled;
    }

    if spec.tone == ModalTone::Neutral
        && spec.allow_enter_confirm
        && spec.action_enabled
        && spec.action_label.is_some()
        && ctx.input(|i| i.key_pressed(Key::Enter))
    {
        return ModalResult::Confirmed;
    }

    let screen_rect = ctx.content_rect();
    let scrim_alpha = modal_scrim_alpha(colors);

    Area::new(spec.id.with("scrim"))
        .order(Order::Foreground)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            let (rect, _) =
                ui.allocate_exact_size(non_neg_vec2(screen_rect.size()), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_black_alpha(scrim_alpha),
            );
        });

    let inner_w = modal_inner_width(spec.width, screen_rect.width());
    let shadow_alpha = if colors.bg.r() < 128 { 48 } else { 20 };

    Area::new(spec.id)
        .order(Order::Tooltip)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(screen_rect.center())
        .show(ctx, |ui| {
            let modal_resp = egui::Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(16))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(shadow_alpha),
                })
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.set_max_width(inner_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                    // Header: optional danger icon + 16 semibold title left, 28x28 ghost X right
                    ui.horizontal(|ui| {
                        ui.set_width(inner_w);
                        let left_max = non_neg(inner_w - 36.0);
                        ui.allocate_ui_with_layout(
                            vec2(left_max, 28.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                if spec.tone == ModalTone::Danger {
                                    ui.label(
                                        RichText::new(icons::WARNING)
                                            .size(16.0)
                                            .color(colors.danger),
                                    );
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(spec.title)
                                            .font(FontId::new(16.0, theme::semibold()))
                                            .color(colors.fg),
                                    )
                                    .wrap(),
                                );
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ghost_close_button(ui, colors).clicked() {
                                result = ModalResult::Cancelled;
                            }
                        });
                    });

                    ui.add_space(8.0);
                    body(ui);

                    if let Some(action_label) = spec.action_label {
                        ui.add_space(16.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                            let (btn_fill, btn_fg) = if spec.action_enabled {
                                match spec.tone {
                                    ModalTone::Danger => (colors.danger_solid, colors.fg_on_solid),
                                    ModalTone::Neutral => (colors.accent, colors.accent_fg),
                                }
                            } else {
                                match spec.tone {
                                    ModalTone::Danger => (
                                        colors.danger_solid.gamma_multiply(0.35),
                                        colors.fg_on_solid.gamma_multiply(0.55),
                                    ),
                                    ModalTone::Neutral => (
                                        colors.accent.gamma_multiply(0.35),
                                        colors.accent_fg.gamma_multiply(0.55),
                                    ),
                                }
                            };

                            let action_btn = egui::Button::new(
                                RichText::new(action_label)
                                    .font(theme::font_body_semibold())
                                    .color(btn_fg),
                            )
                            .fill(btn_fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(0.0, 32.0));

                            if ui.add_enabled(spec.action_enabled, action_btn).clicked() {
                                result = ModalResult::Confirmed;
                            }

                            if secondary_button(ui, colors, "Vazgeç").clicked() {
                                result = ModalResult::Cancelled;
                            }
                        });
                    }
                });
            paint_overlay_top_highlight(ui.painter(), modal_resp.response.rect, 10.0, colors);
        });

    result
}

/// Ghost button: 32 px min height, transparent fill at rest (`surface_hover` + 1 px `border` on hover),
/// optional leading Phosphor icon, `fg` text (`fg_muted` when disabled), 6 px corners.
pub fn ghost_button(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    text: impl Into<String>,
) -> Response {
    ghost_button_enabled(ui, colors, icon, text, true)
}

/// Ghost button with explicit enabled flag.
pub fn ghost_button_enabled(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    text: impl Into<String>,
    enabled: bool,
) -> Response {
    let text_str = text.into();
    let fg = if enabled {
        colors.fg
    } else {
        colors.fg_muted.gamma_multiply(0.55)
    };
    let icon_fg = if enabled {
        colors.fg_muted
    } else {
        colors.fg_muted.gamma_multiply(0.45)
    };
    let font = theme::font_body();
    let label_galley = ui.painter().layout_no_wrap(text_str, font, fg);
    let icon_font = FontId::new(14.0, egui::FontFamily::Proportional);
    let icon_galley = (!icon.is_empty()).then(|| {
        ui.painter()
            .layout_no_wrap(icon.to_string(), icon_font, icon_fg)
    });

    let pad_x = 10.0;
    let icon_gap = if icon_galley.is_some() { 6.0 } else { 0.0 };
    let icon_w = icon_galley.as_ref().map_or(0.0, |g| g.size().x);
    let total_w = pad_x * 2.0 + icon_w + icon_gap + label_galley.size().x;

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(total_w, 32.0), sense);
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    if ui.is_rect_visible(rect) {
        if enabled && response.hovered() {
            ui.painter().rect(
                rect,
                CornerRadius::same(6),
                colors.surface_hover,
                Stroke::new(1.0_f32, colors.border),
                egui::StrokeKind::Inside,
            );
        }
        let mut x = rect.min.x + pad_x;
        if let Some(ic) = icon_galley {
            let ic_w = ic.size().x;
            let ic_pos = Pos2::new(x, rect.center().y - ic.size().y * 0.5);
            ui.painter().galley(ic_pos, ic, icon_fg);
            x += ic_w + icon_gap;
        }
        let lbl_pos = Pos2::new(x, rect.center().y - label_galley.size().y * 0.5);
        ui.painter().galley(lbl_pos, label_galley, fg);
    }

    response
}

/// Computes the 10 alternating outer/inner vertices of a 5-point star centered at `center`.
pub fn star_vertices(center: Pos2, outer_r: f32) -> [Pos2; 10] {
    let inner_r = outer_r * 0.44;
    let mut pts = [Pos2::ZERO; 10];
    for (i, pt) in pts.iter_mut().enumerate() {
        let angle = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { outer_r } else { inner_r };
        *pt = Pos2::new(center.x + r * angle.cos(), center.y + r * angle.sin());
    }
    pts
}

/// Paints a crisp 5-point vector star (filled when active, stroked outline otherwise).
pub fn paint_star(
    painter: &egui::Painter,
    center: Pos2,
    outer_r: f32,
    filled: bool,
    color: Color32,
) {
    let pts = star_vertices(center, outer_r);
    if filled {
        for i in 0..10 {
            let next = (i + 1) % 10;
            painter.add(egui::Shape::convex_polygon(
                vec![center, pts[i], pts[next]],
                color,
                Stroke::NONE,
            ));
        }
    } else {
        painter.add(egui::Shape::closed_line(
            pts.to_vec(),
            Stroke::new(1.25_f32, color),
        ));
    }
}

/// Maps finite samples into screen-space polyline points inside `rect` for a rate sparkline.
pub fn sparkline_points(rect: egui::Rect, samples: &[f32]) -> Vec<Pos2> {
    let finite: Vec<f32> = samples.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() || rect.width() <= 1.0 || rect.height() <= 1.0 {
        return Vec::new();
    }

    let inner = rect.shrink2(vec2(1.0, 2.0));
    if finite.len() == 1 {
        let y = if finite[0] > 0.0 {
            inner.center().y
        } else {
            inner.max.y
        };
        return vec![Pos2::new(inner.min.x, y), Pos2::new(inner.max.x, y)];
    }

    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &v in &finite {
        if v < min_v {
            min_v = v;
        }
        if v > max_v {
            max_v = v;
        }
    }

    let span = max_v - min_v;
    let denom = (finite.len() - 1) as f32;
    finite
        .iter()
        .enumerate()
        .map(|(idx, &v)| {
            let x = inner.min.x + inner.width() * (idx as f32 / denom);
            let norm = if span.abs() < 1e-6 {
                if max_v > 0.0 { 0.5 } else { 0.0 }
            } else {
                ((v - min_v) / span).clamp(0.0, 1.0)
            };
            let y = inner.max.y - norm * inner.height();
            Pos2::new(x, y)
        })
        .collect()
}

/// Paints a compact line sparkline inside `rect`.
pub fn paint_sparkline(painter: &egui::Painter, rect: egui::Rect, samples: &[f32], color: Color32) {
    let pts = sparkline_points(rect, samples);
    if pts.len() >= 2 {
        painter.add(egui::Shape::line(pts, Stroke::new(1.5_f32, color)));
    }
}

/// Width-bounded segmented control wrapper around [`tab_bar`] so it aligns cleanly inside
/// right-to-left layouts without expanding to the full remaining width.
pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    colors: &ThemeColors,
    current: &mut T,
    tabs: &[(T, &str)],
) {
    let mut tabs_w = 0.0_f32;
    for &(_, label) in tabs {
        let text_w = ui
            .painter()
            .layout_no_wrap(label.to_string(), theme::font_body_semibold(), colors.fg)
            .size()
            .x;
        tabs_w += text_w + 24.0;
    }
    let gaps = 2.0 * (tabs.len().saturating_sub(1) as f32);
    let total_w = tabs_w + gaps + 6.0;
    ui.allocate_ui(vec2(total_w, 36.0), |ui| {
        tab_bar(ui, colors, current, tabs);
    });
}

/// Compact pill toggle switch (38x22 px) using theme tokens.
pub fn toggle_switch(ui: &mut Ui, colors: &ThemeColors, value: &mut bool) -> Response {
    let size = vec2(38.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let (fill, stroke, knob_color) = if *value {
            (colors.accent, Stroke::NONE, colors.accent_fg)
        } else {
            (
                colors.surface2,
                Stroke::new(1.0_f32, colors.border),
                colors.fg_muted,
            )
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(255),
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        let knob_r = 7.0_f32;
        let knob_x = if *value {
            rect.max.x - 4.0 - knob_r
        } else {
            rect.min.x + 4.0 + knob_r
        };
        ui.painter()
            .circle_filled(Pos2::new(knob_x, rect.center().y), knob_r, knob_color);
    }

    response
}

/// Small 11.5 px uppercase-free group label used above setting rows.
pub fn setting_group_label(ui: &mut Ui, colors: &ThemeColors, label: &str) {
    ui.label(
        RichText::new(label)
            .font(FontId::new(11.5, theme::semibold()))
            .color(colors.fg_muted),
    );
}

/// Full-width 1 px hairline divider in `colors.border`.
pub fn hairline_divider(ui: &mut Ui, colors: &ThemeColors) {
    let w = non_neg(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let y = rect.center().y;
        ui.painter().line_segment(
            [Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)],
            Stroke::new(1.0_f32, colors.border),
        );
    }
}

/// Clean setting row: title (13 semibold) + description (12 `fg_muted`) on the left,
/// control right-aligned, followed by a 1 px hairline divider.
pub fn setting_row<R>(
    ui: &mut Ui,
    colors: &ThemeColors,
    title: &str,
    description: &str,
    add_control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let row_w = non_neg(ui.available_width());
    let left_max_w = (row_w * 0.54).clamp(160.0, 440.0);

    ui.add_space(10.0);
    let ctrl_res = ui
        .horizontal(|ui| {
            ui.set_width(row_w);
            ui.vertical(|ui| {
                ui.set_max_width(left_max_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .font(theme::font_body_semibold())
                            .color(colors.fg),
                    )
                    .wrap(),
                );
                if !description.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(description)
                                .font(FontId::new(12.0, egui::FontFamily::Proportional))
                                .color(colors.fg_muted),
                        )
                        .wrap(),
                    );
                }
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                add_control(ui)
            })
            .inner
        })
        .inner;
    ui.add_space(10.0);
    hairline_divider(ui, colors);
    ctrl_res
}

/// Key-value definition row with a fixed-width muted label on the left, custom value UI on the right,
/// and a 1 px bottom hairline divider.
pub fn definition_row<R>(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    label_width: f32,
    add_value: impl FnOnce(&mut Ui) -> R,
) -> R {
    let row_w = non_neg(ui.available_width());
    ui.add_space(8.0);
    let out = ui
        .horizontal(|ui| {
            ui.set_width(row_w);
            ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
            ui.allocate_ui_with_layout(
                vec2(label_width, 20.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(label)
                            .font(FontId::new(12.5, egui::FontFamily::Proportional))
                            .color(colors.fg_muted),
                    );
                },
            );
            ui.vertical(|ui| {
                ui.set_width(non_neg(row_w - label_width - 12.0));
                add_value(ui)
            })
            .inner
        })
        .inner;
    ui.add_space(8.0);
    hairline_divider(ui, colors);
    out
}

/// Extracts up to 2 uppercase initials from a plugin display name (falling back to `id`).
pub fn plugin_initials(name: &str, id: &str) -> String {
    let source = if name.trim().is_empty() { id } else { name };
    let words: Vec<&str> = source
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();

    if words.len() >= 2 {
        let first = words[0].chars().next();
        let last = words[words.len() - 1].chars().next();
        if let (Some(a), Some(b)) = (first, last) {
            return format!(
                "{}{}",
                a.to_uppercase().collect::<String>(),
                b.to_uppercase().collect::<String>()
            );
        }
    }

    let chars: String = words
        .first()
        .copied()
        .unwrap_or(source.trim())
        .chars()
        .take(2)
        .flat_map(|c| c.to_uppercase())
        .collect();
    if chars.is_empty() {
        "?".to_string()
    } else {
        chars
    }
}

/// Deterministic index into the 6 muted tile tones derived from a plugin ID.
pub fn plugin_tone_index(id: &str) -> usize {
    let mut hash: u32 = 2_166_136_261;
    for b in id.as_bytes() {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    (hash as usize) % 6
}

fn mix_color(base: Color32, tint: Color32, alpha_ratio: f32) -> Color32 {
    let t = alpha_ratio.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let r = (base.r() as f32 * inv + tint.r() as f32 * t)
        .round()
        .clamp(0.0, 255.0) as u8;
    let g = (base.g() as f32 * inv + tint.g() as f32 * t)
        .round()
        .clamp(0.0, 255.0) as u8;
    let b = (base.b() as f32 * inv + tint.b() as f32 * t)
        .round()
        .clamp(0.0, 255.0) as u8;
    Color32::from_rgb(r, g, b)
}

/// Returns `(fg, bg)` from 6 muted theme-derived tones for plugin icon tiles.
pub fn plugin_tile_colors(id: &str, colors: &ThemeColors) -> (Color32, Color32) {
    let fg = match plugin_tone_index(id) {
        0 => colors.info,
        1 => colors.ok,
        2 => colors.warn,
        3 => colors.plot_climb,
        4 => colors.plot_pitch,
        _ => colors.accent,
    };
    let bg = mix_color(colors.surface2, fg, 0.16);
    (fg, bg)
}

/// Rounded square icon tile showing a plugin's initials in a hash-derived muted tone.
pub fn initials_tile(
    ui: &mut Ui,
    colors: &ThemeColors,
    id: &str,
    name: &str,
    size: f32,
    radius: u8,
) {
    let (fg, bg) = plugin_tile_colors(id, colors);
    let initials = plugin_initials(name, id);
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect(
            rect,
            CornerRadius::same(radius),
            bg,
            Stroke::new(1.0_f32, mix_color(colors.border, fg, 0.22)),
            egui::StrokeKind::Inside,
        );
        let font_size = (size * 0.36).clamp(12.0, 18.0);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            initials,
            FontId::new(font_size, theme::semibold()),
            fg,
        );
    }
}

/// Round icon button with an exact square size (the glyph's line height can't stretch it),
/// so it lines up with 32 px header pills.
pub fn round_icon_button(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    icon_color: Color32,
    fill: Color32,
    size: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let stroke_color = if response.hovered() {
            colors.fg_muted
        } else {
            colors.border
        };
        let painter = ui.painter();
        painter.circle(
            rect.center(),
            size / 2.0 - 0.5,
            fill,
            Stroke::new(1.0_f32, stroke_color),
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            icon,
            FontId::new(15.0, egui::FontFamily::Proportional),
            icon_color,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Borderless close "×" for solid-colored toasts: transparent at rest, a soft
/// translucent circle on hover, so no gray default-button box appears on the toast.
pub fn toast_close_button(ui: &mut Ui, fg: Color32) -> Response {
    close_x_button(ui, fg, Color32::from_white_alpha(46), 20.0, 12.0)
}

/// Borderless close "×" for dialog headers: transparent at rest, `surface_hover` circle on hover.
pub fn dialog_close_button(ui: &mut Ui, colors: &ThemeColors) -> Response {
    close_x_button(ui, colors.fg_muted, colors.surface_hover, 28.0, 14.0)
}

fn close_x_button(
    ui: &mut Ui,
    fg: Color32,
    hover_fill: Color32,
    size: f32,
    glyph: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if response.hovered() {
            painter.circle_filled(rect.center(), size / 2.0, hover_fill);
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            icons::CLOSE,
            FontId::new(glyph, egui::FontFamily::Proportional),
            fg,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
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

    #[test]
    fn test_modal_helpers() {
        assert_eq!(modal_scrim_alpha(&theme::DARK_COLORS), 115);
        assert_eq!(modal_scrim_alpha(&theme::LIGHT_COLORS), 77);
        assert_eq!(modal_inner_width(360.0, 1280.0), 320.0);
        assert_eq!(modal_inner_width(480.0, 400.0), 328.0);
    }

    #[test]
    fn test_star_vertices_and_sparkline_points() {
        let pts = star_vertices(Pos2::new(10.0, 10.0), 6.0);
        assert!((pts[0].x - 10.0).abs() < 1e-4);
        assert!((pts[0].y - 4.0).abs() < 1e-4);

        let rect = egui::Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(40.0, 20.0));
        assert!(sparkline_points(rect, &[]).is_empty());

        let flat = sparkline_points(rect, &[0.0, 0.0, 0.0]);
        assert_eq!(flat.len(), 3);
        assert!((flat[0].y - flat[2].y).abs() < 1e-4);

        let rising = sparkline_points(rect, &[0.0, 5.0, 10.0]);
        assert_eq!(rising.len(), 3);
        assert!(rising[0].y > rising[1].y);
        assert!(rising[1].y > rising[2].y);

        let single = sparkline_points(rect, &[4.0]);
        assert_eq!(single.len(), 2);
    }

    #[test]
    fn test_plugin_initials_and_tones() {
        assert_eq!(plugin_initials("Örnek Eklenti A", "ornek-a"), "ÖA");
        assert_eq!(plugin_initials("Uzaktan erişim", "remote"), "UE");
        assert_eq!(plugin_initials("Telemetry", "telemetry"), "TE");
        assert_eq!(plugin_initials("", "ornek-b"), "OB");
        assert_eq!(plugin_initials("", ""), "?");

        let idx_a = plugin_tone_index("ornek-a");
        assert!(idx_a < 6);
        assert_eq!(idx_a, plugin_tone_index("ornek-a"));
    }
}
