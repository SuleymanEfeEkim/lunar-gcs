#![allow(dead_code)]
//! Shared reusable UI widgets adhering to DESIGN.md.
//!
//! Standard heights:
//! - Buttons and inputs: 32 px (min height)
//! - Table rows: 32 px
//! - Corner radius: 10 px for cards/modals, 8 px for map overlays, 6 px for controls, 4 px for chips, full for nav/status pills
//! - Borders: 1 px token borders

use std::time::Instant;

use crate::icons;
use crate::theme::{self, ThemeColors};
use egui::{
    Align, Align2, Area, Color32, CornerRadius, FontId, Frame, Id, Key, Layout, Margin, Mesh,
    Order, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, emath::TSTransform, vec2,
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

/// Increments the per-frame sequence counter used to detect freshly opened popups/modals/toasts.
pub fn begin_frame(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        let id = Id::new("lunar_frame_seq");
        let next = d.get_temp::<u64>(id).unwrap_or(0).wrapping_add(1);
        d.insert_temp(id, next);
    });
}

/// Returns the current frame sequence counter (0 if `begin_frame` has not run).
pub fn current_frame_seq(ctx: &egui::Context) -> u64 {
    ctx.data(|d| d.get_temp::<u64>(Id::new("lunar_frame_seq")))
        .unwrap_or(0)
}

#[derive(Clone, Copy, Default)]
struct OpenAnimState {
    opened_at: f64,
    last_seen_frame: u64,
}

/// Returns `0.0..=1.0` (eased with `ease_out_quint`) for an element that animates on open over `duration_secs`.
/// Returns `1.0` immediately when `theme::reduce_motion()` is active.
pub fn open_anim_progress(ctx: &egui::Context, id: Id, duration_secs: f64) -> f32 {
    if theme::reduce_motion() || duration_secs <= 0.0 {
        ctx.data_mut(|d| d.remove_temp::<OpenAnimState>(id));
        return 1.0;
    }
    let frame = current_frame_seq(ctx);
    let now = ctx.input(|i| i.time);
    let state = ctx.data_mut(|d| {
        let prev = d.get_temp::<OpenAnimState>(id);
        let mut next = match prev {
            Some(s) if s.last_seen_frame == frame || s.last_seen_frame.wrapping_add(1) == frame => {
                s
            }
            _ => OpenAnimState {
                opened_at: now,
                last_seen_frame: frame,
            },
        };
        next.last_seen_frame = frame;
        d.insert_temp(id, next);
        next
    });
    let elapsed = (now - state.opened_at).max(0.0);
    if elapsed < duration_secs {
        ctx.request_repaint();
        theme::ease_out_quint((elapsed / duration_secs) as f32)
    } else {
        1.0
    }
}

/// Animates a popup container (`popup_frame` user) on open: 140 ms fade + 6 px drop-in.
pub fn animate_popup_open<R>(ui: &mut Ui, id: Id, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let t = open_anim_progress(ui.ctx(), id, 0.140);
    if t >= 0.9999 {
        return add_contents(ui);
    }
    let dy = -6.0 * (1.0 - t);
    ui.multiply_opacity(t);
    ui.with_visual_transform(TSTransform::from_translation(vec2(0.0, dy)), add_contents)
        .inner
}

/// Animates popup content inside an outer `ComboBox` / `menu_button` frame (140 ms fade-in).
pub fn animate_combo_open<R>(ui: &mut Ui, id: Id, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let t = open_anim_progress(ui.ctx(), id, 0.140);
    if t < 0.9999 {
        ui.multiply_opacity(t);
    }
    add_contents(ui)
}

/// Per-frame hover and press animation factors for custom buttons.
#[derive(Debug, Clone, Copy)]
pub struct ButtonMotion {
    pub hover_t: f32,
    pub press_t: f32,
    pub scale: f32,
}

/// Computes smooth hover (120 ms) and press (90 ms in / 160 ms out) factors for a button response.
pub fn button_motion(ui: &Ui, response: &Response, enabled: bool) -> ButtonMotion {
    button_motion_with_scale(ui, response, enabled, 0.96)
}

/// Computes hover/press factors with a configurable press scale target (e.g. `0.94` for nav pills).
pub fn button_motion_with_scale(
    ui: &Ui,
    response: &Response,
    enabled: bool,
    press_scale: f32,
) -> ButtonMotion {
    if !enabled {
        return ButtonMotion {
            hover_t: 0.0,
            press_t: 0.0,
            scale: 1.0,
        };
    }
    if theme::reduce_motion() {
        return ButtonMotion {
            hover_t: if response.hovered() { 1.0 } else { 0.0 },
            press_t: if response.is_pointer_button_down_on() {
                1.0
            } else {
                0.0
            },
            scale: 1.0,
        };
    }
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(response.id.with("btn_hover"), response.hovered(), 0.12);
    let pressed = response.is_pointer_button_down_on();
    let press_t = ui.ctx().animate_bool_with_time(
        response.id.with("btn_press"),
        pressed,
        if pressed { 0.09 } else { 0.16 },
    );
    let scale = 1.0 - (1.0 - press_scale) * theme::ease_out_cubic(press_t);
    ButtonMotion {
        hover_t,
        press_t,
        scale,
    }
}

/// Applies a visual scale transform around `center` without shifting layout or hit-testing.
pub fn paint_with_scale<R>(
    ui: &mut Ui,
    center: Pos2,
    scale: f32,
    paint_fn: impl FnOnce(&mut Ui) -> R,
) -> R {
    if (scale - 1.0).abs() <= 1e-4 {
        paint_fn(ui)
    } else {
        let tr = TSTransform::new(center.to_vec2() * (1.0 - scale), scale);
        ui.with_visual_transform(tr, paint_fn).inner
    }
}

#[derive(Clone, Copy, Default)]
struct RippleState {
    origin: Pos2,
    started_at: f64,
}

fn clamp_point_to_rounded_rect(p: Pos2, rect: Rect, radius: f32) -> Pos2 {
    let r = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let inner = rect.shrink(r);
    let q = Pos2::new(
        p.x.clamp(inner.min.x, inner.max.x),
        p.y.clamp(inner.min.y, inner.max.y),
    );
    let delta = p - q;
    let len = delta.length();
    if len > r && len > 1e-5 {
        q + delta * (r / len)
    } else {
        p
    }
}

/// Emits and renders a click ripple clipped to the button's rounded rectangle (or circle).
pub fn press_feedback(
    ui: &mut Ui,
    response: &Response,
    rect: Rect,
    corner_radius_px: f32,
    ripple_color: Color32,
    enabled: bool,
) {
    let ripple_id = response.id.with("btn_ripple");
    if !enabled || theme::reduce_motion() {
        ui.ctx()
            .data_mut(|d| d.remove_temp::<RippleState>(ripple_id));
        return;
    }

    let now = ui.ctx().input(|i| i.time);
    if response.clicked() {
        let origin = ui
            .ctx()
            .input(|i| i.pointer.interact_pos())
            .filter(|p| rect.contains(*p))
            .unwrap_or_else(|| rect.center());
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                ripple_id,
                RippleState {
                    origin,
                    started_at: now,
                },
            );
        });
    }

    let Some(state) = ui.ctx().data(|d| d.get_temp::<RippleState>(ripple_id)) else {
        return;
    };

    const RIPPLE_SECS: f64 = 0.260;
    let elapsed = (now - state.started_at).max(0.0);
    if elapsed >= RIPPLE_SECS {
        ui.ctx()
            .data_mut(|d| d.remove_temp::<RippleState>(ripple_id));
        return;
    }

    ui.ctx().request_repaint();
    let raw_t = (elapsed / RIPPLE_SECS) as f32;
    let eased = theme::ease_out_cubic(raw_t);
    let origin = clamp_point_to_rounded_rect(state.origin, rect, corner_radius_px);

    let max_r = [
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    ]
    .into_iter()
    .map(|c| c.distance(origin))
    .fold(0.0_f32, f32::max)
    .max(6.0);

    let radius = max_r * (0.15 + 0.85 * eased);
    let is_small = rect.width() <= 34.0 && rect.height() <= 34.0;
    let base_alpha = if is_small { 0.14 } else { 0.22 };
    let alpha = base_alpha * (1.0 - raw_t).powi(2);
    let fill = ripple_color.gamma_multiply(alpha);
    if fill.a() == 0 {
        return;
    }

    const SEGMENTS: usize = 24;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(origin, fill);
    for i in 0..=SEGMENTS {
        let angle = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
        let raw_pt = origin + vec2(angle.cos() * radius, angle.sin() * radius);
        let pt = clamp_point_to_rounded_rect(raw_pt, rect, corner_radius_px);
        mesh.colored_vertex(pt, fill);
    }
    for i in 0..SEGMENTS as u32 {
        mesh.add_triangle(0, 1 + i, 1 + i + 1);
    }
    ui.painter().add(Shape::mesh(mesh));
}

/// Visual configuration for [`animated_button`].
pub struct AnimatedButtonStyle {
    pub fill: Color32,
    pub hover_fill: Color32,
    pub stroke: Stroke,
    pub hover_stroke: Stroke,
    pub fg: Color32,
    pub hover_fg: Color32,
    pub ripple_color: Color32,
    pub font: FontId,
    pub corner_radius_px: f32,
    pub min_size: egui::Vec2,
    pub padding: egui::Vec2,
    pub enabled: bool,
}

/// Renders a custom button with smooth 120 ms hover blend, 90/160 ms press scale (0.96) + ~8% fill
/// shift, and a clipped click ripple (disabled buttons skip all hover/press motion).
pub fn animated_button(
    ui: &mut Ui,
    text: impl Into<String>,
    style: AnimatedButtonStyle,
) -> Response {
    let enabled = style.enabled && ui.is_enabled();
    let text_str = text.into();
    let fg_rest = style.fg;
    let galley = ui
        .painter()
        .layout_no_wrap(text_str.clone(), style.font.clone(), fg_rest);

    let size = vec2(
        (galley.size().x + style.padding.x * 2.0).max(style.min_size.x),
        (galley.size().y + style.padding.y * 2.0).max(style.min_size.y),
    );
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    if ui.is_rect_visible(rect) {
        let motion = button_motion(ui, &response, enabled);
        let mut fill = if enabled {
            theme::lerp_color(style.fill, style.hover_fill, motion.hover_t)
        } else {
            style.fill
        };
        if enabled && motion.press_t > 0.001 {
            let press_target = if fill.a() == 0 {
                theme::adjust_fill_press(style.hover_fill)
            } else {
                theme::adjust_fill_press(fill)
            };
            fill = theme::lerp_color(fill, press_target, motion.press_t);
        }

        let stroke = if enabled {
            let sw = style.stroke.width
                + (style.hover_stroke.width - style.stroke.width) * motion.hover_t;
            let sc =
                theme::lerp_color(style.stroke.color, style.hover_stroke.color, motion.hover_t);
            if sw > 0.01 && sc.a() > 0 {
                Stroke::new(sw, sc)
            } else {
                Stroke::NONE
            }
        } else {
            style.stroke
        };

        let fg = if enabled {
            theme::lerp_color(style.fg, style.hover_fg, motion.hover_t)
        } else {
            style.fg
        };
        let cr_u8 = style.corner_radius_px.round().clamp(0.0, 255.0) as u8;
        let corner_radius = CornerRadius::same(cr_u8);

        paint_with_scale(ui, rect.center(), motion.scale, |ui| {
            ui.painter()
                .rect(rect, corner_radius, fill, stroke, egui::StrokeKind::Inside);
            press_feedback(
                ui,
                &response,
                rect,
                style.corner_radius_px,
                style.ripple_color,
                enabled,
            );
            let fg_galley = ui.painter().layout_no_wrap(text_str, style.font, fg);
            let text_pos = Pos2::new(
                rect.center().x - fg_galley.size().x * 0.5,
                rect.center().y - fg_galley.size().y * 0.5,
            );
            ui.painter().galley(text_pos, fg_galley, fg);
        });
    }

    response
}

/// Pill-shaped action button (full-radius) with animated hover, press, and ripple.
pub fn pill_button(
    ui: &mut Ui,
    text: impl Into<String>,
    fill: Color32,
    hover_fill: Color32,
    stroke: Stroke,
    fg: Color32,
    font: FontId,
) -> Response {
    animated_button(
        ui,
        text,
        AnimatedButtonStyle {
            fill,
            hover_fill,
            stroke,
            hover_stroke: stroke,
            fg,
            hover_fg: fg,
            ripple_color: fg,
            font,
            corner_radius_px: 255.0,
            min_size: vec2(0.0, 32.0),
            padding: ui.spacing().button_padding,
            enabled: true,
        },
    )
}

/// Primary button: 32 px min height, `colors.accent` fill, `colors.accent_fg` text, semibold, 6 px corners.
pub fn primary_button(ui: &mut Ui, colors: &ThemeColors, text: impl Into<String>) -> Response {
    let enabled = ui.is_enabled();
    let (fill, fg) = if enabled {
        (colors.accent, colors.accent_fg)
    } else {
        (
            colors.accent.gamma_multiply(0.35),
            colors.accent_fg.gamma_multiply(0.55),
        )
    };
    let hover_fill = theme::lerp_color(colors.accent, Color32::WHITE, 0.08);
    animated_button(
        ui,
        text,
        AnimatedButtonStyle {
            fill,
            hover_fill,
            stroke: Stroke::NONE,
            hover_stroke: Stroke::NONE,
            fg,
            hover_fg: fg,
            ripple_color: colors.accent_fg,
            font: theme::font_body_semibold(),
            corner_radius_px: 6.0,
            min_size: vec2(0.0, 32.0),
            padding: ui.spacing().button_padding,
            enabled,
        },
    )
}

/// Secondary button: 32 px min height, `colors.surface2` fill, no stroke at rest (`surface_hover` + `border` on hover), `colors.fg` text, 6 px corners.
pub fn secondary_button(ui: &mut Ui, colors: &ThemeColors, text: impl Into<String>) -> Response {
    let enabled = ui.is_enabled();
    let (fill, fg) = if enabled {
        (colors.surface2, colors.fg)
    } else {
        (
            colors.surface2.gamma_multiply(0.60),
            colors.fg_muted.gamma_multiply(0.55),
        )
    };
    animated_button(
        ui,
        text,
        AnimatedButtonStyle {
            fill,
            hover_fill: colors.surface_hover,
            stroke: Stroke::new(0.0_f32, colors.border.gamma_multiply(0.0)),
            hover_stroke: Stroke::new(1.0_f32, colors.border),
            fg,
            hover_fg: colors.fg,
            ripple_color: colors.fg,
            font: theme::font_body(),
            corner_radius_px: 6.0,
            min_size: vec2(0.0, 32.0),
            padding: ui.spacing().button_padding,
            enabled,
        },
    )
}

/// Danger button: 32 px min height, `colors.danger_bg` fill, `colors.danger` text, 6 px corners.
/// (Solid red `danger_solid` is reserved for confirmation dialogs.)
pub fn danger_button(ui: &mut Ui, colors: &ThemeColors, text: impl Into<String>) -> Response {
    let enabled = ui.is_enabled();
    let (fill, fg) = if enabled {
        (colors.danger_bg, colors.danger)
    } else {
        (
            colors.danger_bg.gamma_multiply(0.50),
            colors.danger.gamma_multiply(0.45),
        )
    };
    let hover_fill = theme::lerp_color(colors.danger_bg, colors.danger, 0.10);
    let hover_border = colors.danger.gamma_multiply(0.35);
    animated_button(
        ui,
        text,
        AnimatedButtonStyle {
            fill,
            hover_fill,
            stroke: Stroke::new(0.0_f32, hover_border.gamma_multiply(0.0)),
            hover_stroke: Stroke::new(1.0_f32, hover_border),
            fg,
            hover_fg: colors.danger,
            ripple_color: colors.danger,
            font: theme::font_body_semibold(),
            corner_radius_px: 6.0,
            min_size: vec2(0.0, 32.0),
            padding: ui.spacing().button_padding,
            enabled,
        },
    )
}

/// Icon button: 32x32 px control (radius 6), `colors.surface` fill, 1 px `colors.border` stroke, single Phosphor icon.
pub fn icon_button(ui: &mut Ui, colors: &ThemeColors, icon: &str) -> Response {
    icon_button_with_fill(ui, colors, icon, colors.surface, colors.surface_hover)
}

/// Floating icon button above the map: same geometry as [`icon_button`] with translucent surface fill.
pub fn float_icon_button(ui: &mut Ui, colors: &ThemeColors, icon: &str) -> Response {
    icon_button_with_fill(
        ui,
        colors,
        icon,
        float_fill(colors.surface),
        float_fill(colors.surface_hover),
    )
}

fn icon_button_with_fill(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    fill: Color32,
    hover_fill: Color32,
) -> Response {
    let enabled = ui.is_enabled();
    let (rest_fill, rest_stroke, fg) = if enabled {
        (fill, Stroke::new(1.0_f32, colors.border), colors.fg)
    } else {
        (
            fill.gamma_multiply(0.55),
            Stroke::new(1.0_f32, colors.border.gamma_multiply(0.55)),
            colors.fg_muted.gamma_multiply(0.45),
        )
    };
    let hover_stroke = Stroke::new(
        1.0_f32,
        theme::lerp_color(colors.border, colors.fg_muted, 0.35),
    );
    animated_button(
        ui,
        icon,
        AnimatedButtonStyle {
            fill: rest_fill,
            hover_fill,
            stroke: rest_stroke,
            hover_stroke,
            fg,
            hover_fg: colors.fg,
            ripple_color: colors.fg,
            font: FontId::new(16.0, egui::FontFamily::Proportional),
            corner_radius_px: 6.0,
            min_size: vec2(32.0, 32.0),
            padding: vec2(6.0, 6.0),
            enabled,
        },
    )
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

/// Pill-shaped navigation item (rounded-full): items draw hover background (120 ms fade),
/// icon (1 px lift on hover), label, and 0.94 press scale. The active background pill and
/// underline glow are drawn once behind the items in `nav_rail.rs`.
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
        let motion = button_motion_with_scale(ui, &response, true, 0.94);
        let hover_bg_t = if active { 0.0 } else { motion.hover_t };
        let fg = if active {
            colors.moon
        } else {
            theme::lerp_color(colors.fg_muted, colors.fg, motion.hover_t)
        };
        let icon_lift = if theme::reduce_motion() {
            if response.hovered() { 1.0 } else { 0.0 }
        } else {
            theme::ease_out_cubic(motion.hover_t)
        };

        paint_with_scale(ui, rect.center(), motion.scale, |ui| {
            if hover_bg_t > 0.001 {
                let bg = colors.surface2.gamma_multiply(hover_bg_t);
                ui.painter().rect_filled(rect, CornerRadius::same(255), bg);
            }

            let mut x = rect.min.x + pad_x;
            if !icon.is_empty() {
                let ic_g = ui.painter().layout_no_wrap(icon.to_string(), icon_font, fg);
                let ic_w = ic_g.size().x;
                let ic_pos = Pos2::new(x, rect.center().y - ic_g.size().y * 0.5 - icon_lift);
                ui.painter().galley(ic_pos, ic_g, fg);
                x += ic_w + icon_gap;
            }

            let lbl_g = ui
                .painter()
                .layout_no_wrap(label.to_string(), label_font, fg);
            let lbl_pos = Pos2::new(x, rect.center().y - lbl_g.size().y * 0.5);
            ui.painter().galley(lbl_pos, lbl_g, fg);
        });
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

#[derive(Clone, Copy, Default)]
struct TabSlideState {
    last_idx: usize,
    from_rel_x: f32,
    from_w: f32,
    cur_rel_x: f32,
    cur_w: f32,
    target_rel_x: f32,
    target_w: f32,
    started_at: Option<f64>,
    tab_count: usize,
}

/// Segmented control tab bar: 6 px radius container with 3 px padding;
/// active tab slides smoothly between options using raised surface (`surface2` dark / `surface` light)
/// with 1 px `border` and `fg` text; inactive tabs use `fg_muted` with hover/press feedback.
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
            let bar_id = ui.id().with("tab_bar_slide");
            let highlight_idx = ui.painter().add(Shape::Noop);
            let mut tab_rects: Vec<Rect> = Vec::with_capacity(tabs.len());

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
                tab_rects.push(rect);

                if ui.is_rect_visible(rect) {
                    let motion = button_motion(ui, &response, true);
                    let fg_t = if is_selected { 1.0 } else { motion.hover_t };
                    let text_color = theme::lerp_color(colors.fg_muted, colors.fg, fg_t);
                    let font = if is_selected {
                        theme::font_body_semibold()
                    } else {
                        theme::font_body()
                    };

                    paint_with_scale(ui, rect.center(), motion.scale, |ui| {
                        press_feedback(ui, &response, rect, 4.0, colors.fg, true);
                        let galley =
                            ui.painter()
                                .layout_no_wrap(label.to_string(), font, text_color);
                        let text_pos = Pos2::new(
                            rect.center().x - galley.size().x * 0.5,
                            rect.center().y - galley.size().y * 0.5,
                        );
                        ui.painter().galley(text_pos, galley, text_color);
                    });
                }
            }

            if let Some(sel_idx) = tabs.iter().position(|(v, _)| *v == *current)
                && let Some(&target_rect) = tab_rects.get(sel_idx)
                && let Some(first_rect) = tab_rects.first()
            {
                let base_x = first_rect.min.x;
                let target_rel_x = target_rect.min.x - base_x;
                let target_w = target_rect.width();
                let now = ui.ctx().input(|i| i.time);
                const TAB_SLIDE_SECS: f64 = 0.200;

                let (draw_rel_x, draw_w) = if theme::reduce_motion() {
                    ui.ctx()
                        .data_mut(|d| d.remove_temp::<TabSlideState>(bar_id));
                    (target_rel_x, target_w)
                } else {
                    let mut st = ui
                        .ctx()
                        .data(|d| d.get_temp::<TabSlideState>(bar_id))
                        .filter(|s| s.tab_count == tabs.len())
                        .unwrap_or(TabSlideState {
                            last_idx: sel_idx,
                            from_rel_x: target_rel_x,
                            from_w: target_w,
                            cur_rel_x: target_rel_x,
                            cur_w: target_w,
                            target_rel_x,
                            target_w,
                            started_at: None,
                            tab_count: tabs.len(),
                        });

                    if st.last_idx != sel_idx {
                        st.last_idx = sel_idx;
                        st.from_rel_x = st.cur_rel_x;
                        st.from_w = st.cur_w;
                        st.target_rel_x = target_rel_x;
                        st.target_w = target_w;
                        st.started_at = Some(now);
                    } else if st.started_at.is_some() {
                        st.target_rel_x = target_rel_x;
                        st.target_w = target_w;
                    }

                    if let Some(started) = st.started_at {
                        let elapsed = (now - started).max(0.0);
                        if elapsed < TAB_SLIDE_SECS {
                            let raw_t = (elapsed / TAB_SLIDE_SECS) as f32;
                            let eased = theme::ease_out_quint(raw_t);
                            st.cur_rel_x = egui::lerp(st.from_rel_x..=st.target_rel_x, eased);
                            st.cur_w = egui::lerp(st.from_w..=st.target_w, eased);
                            ui.ctx().request_repaint();
                        } else {
                            st.started_at = None;
                            st.cur_rel_x = target_rel_x;
                            st.cur_w = target_w;
                        }
                    } else {
                        st.cur_rel_x = target_rel_x;
                        st.cur_w = target_w;
                    }

                    let out = (st.cur_rel_x, st.cur_w);
                    ui.ctx().data_mut(|d| d.insert_temp(bar_id, st));
                    out
                };

                let slide_rect = Rect::from_min_size(
                    Pos2::new(base_x + draw_rel_x, target_rect.min.y),
                    vec2(draw_w, target_rect.height()),
                );
                if ui.is_rect_visible(slide_rect) {
                    ui.painter().set(
                        highlight_idx,
                        Shape::Vec(vec![
                            Shape::rect_filled(slide_rect, CornerRadius::same(4), active_fill),
                            Shape::rect_stroke(
                                slide_rect,
                                CornerRadius::same(4),
                                Stroke::new(1.0_f32, colors.border),
                                egui::StrokeKind::Inside,
                            ),
                        ]),
                    );
                }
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

pub const TOAST_SUCCESS_DURATION_S: f32 = 4.0;
pub const TOAST_WARNING_DURATION_S: f32 = 6.0;
pub const TOAST_ERROR_DURATION_S: f32 = 8.0;
pub const TOAST_MAX_VISIBLE: usize = 3;

/// Visual severity variant for a [`ToastItem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Warning,
    Error,
}

/// Single toast notification entry stored in [`ToastQueue`].
#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub kind: ToastKind,
    pub is_error: bool,
    pub message: String,
    pub count: u32,
    pub created_at: Instant,
    pub duration_s: f32,
}

/// Deduplicated, bounded queue of toast notifications (newest at the end, max 3).
#[derive(Debug, Clone)]
pub struct ToastQueue {
    items: Vec<ToastItem>,
    next_id: u64,
}

impl Default for ToastQueue {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
        }
    }
}

impl ToastQueue {
    /// Adds a toast at the current instant, deduplicating matching `(is_error, message)` items
    /// and capping the queue to [`TOAST_MAX_VISIBLE`].
    pub fn push(&mut self, is_error: bool, message: impl Into<String>) {
        self.push_at(is_error, message, Instant::now());
    }

    /// Deterministic variant of [`ToastQueue::push`] for testing.
    pub fn push_at(&mut self, is_error: bool, message: impl Into<String>, now: Instant) {
        let kind = if is_error {
            ToastKind::Error
        } else {
            ToastKind::Success
        };
        self.push_kind_at(kind, message, now);
    }

    /// Adds a toast with an explicit [`ToastKind`] at the current instant, deduplicating
    /// matching `(kind, message)` items and capping the queue to [`TOAST_MAX_VISIBLE`].
    pub fn push_kind(&mut self, kind: ToastKind, message: impl Into<String>) {
        self.push_kind_at(kind, message, Instant::now());
    }

    /// Deterministic variant of [`ToastQueue::push_kind`] for testing.
    pub fn push_kind_at(&mut self, kind: ToastKind, message: impl Into<String>, now: Instant) {
        self.prune_at(now);
        let message = message.into();
        let duration_s = match kind {
            ToastKind::Success => TOAST_SUCCESS_DURATION_S,
            ToastKind::Warning => TOAST_WARNING_DURATION_S,
            ToastKind::Error => TOAST_ERROR_DURATION_S,
        };

        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|t| t.kind == kind && t.message == message)
        {
            existing.count = existing.count.saturating_add(1);
            existing.created_at = now;
            existing.duration_s = duration_s;
            return;
        }

        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.items.push(ToastItem {
            id,
            kind,
            is_error: kind == ToastKind::Error,
            message,
            count: 1,
            created_at: now,
            duration_s,
        });

        while self.items.len() > TOAST_MAX_VISIBLE {
            self.items.remove(0);
        }
    }

    /// Removes expired toasts relative to [`Instant::now`].
    pub fn prune(&mut self) {
        self.prune_at(Instant::now());
    }

    /// Deterministic variant of [`ToastQueue::prune`] for testing.
    pub fn prune_at(&mut self, now: Instant) {
        self.items
            .retain(|t| now.saturating_duration_since(t.created_at).as_secs_f32() < t.duration_s);
    }

    /// Dismisses a single toast by id.
    pub fn dismiss(&mut self, id: u64) {
        self.items.retain(|t| t.id != id);
    }

    pub fn items(&self) -> &[ToastItem] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }
}

/// Renders active toasts bottom-centre over `map_rect` (above the bottom map toolbar),
/// newest at the bottom, with compact surface cards, left accent stripe, dedupe counter,
/// hover-only close button, and smooth fade in/out.
pub fn render_toasts(
    ctx: &egui::Context,
    layer_id: Id,
    queue: &mut ToastQueue,
    map_rect: Rect,
    colors: &ThemeColors,
) {
    queue.prune();
    if queue.is_empty() {
        return;
    }

    let anchor_rect = if map_rect.width() > 1.0 && map_rect.height() > 1.0 {
        map_rect
    } else {
        ctx.content_rect()
    };
    let max_card_w = (anchor_rect.width() - 24.0).clamp(160.0, 360.0);
    let bottom_y = (anchor_rect.max.y - 56.0).max(anchor_rect.min.y + 40.0);
    let anchor_pos = Pos2::new(anchor_rect.center().x, bottom_y);
    let shadow_alpha = if colors.bg.r() < 128 { 36 } else { 16 };
    let reduce_motion = theme::reduce_motion();

    let mut dismiss_id: Option<u64> = None;

    Area::new(layer_id)
        .order(Order::Foreground)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(anchor_pos)
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

                for toast in queue.items() {
                    let remaining =
                        (toast.duration_s - toast.created_at.elapsed().as_secs_f32()).max(0.0);
                    let opacity = if reduce_motion {
                        if remaining > 0.0 {
                            ctx.request_repaint_after(std::time::Duration::from_secs_f32(
                                remaining.max(0.016),
                            ));
                        }
                        1.0
                    } else {
                        const FADE_IN_SECS: f32 = 0.16;
                        const FADE_OUT_SECS: f32 = 0.22;
                        let anim_id = Id::new(("toast_fade_anim", toast.id));
                        let seed_id = Id::new(("toast_fade_seed", toast.id));
                        let seeded = ctx.data(|d| d.get_temp::<bool>(seed_id)).unwrap_or(false);
                        if !seeded {
                            ctx.data_mut(|d| d.insert_temp(seed_id, true));
                            ctx.animate_value_with_time(anim_id, 0.0, 0.0);
                        }
                        let target = if remaining <= FADE_OUT_SECS { 0.0 } else { 1.0 };
                        let dur = if target < 0.5 {
                            FADE_OUT_SECS
                        } else {
                            FADE_IN_SECS
                        };
                        let val = ctx
                            .animate_value_with_time(anim_id, target, dur)
                            .clamp(0.0, 1.0);
                        if (val - target).abs() > 0.005 || remaining <= FADE_OUT_SECS {
                            ctx.request_repaint();
                        } else {
                            let wake = (remaining - FADE_OUT_SECS).max(0.016);
                            ctx.request_repaint_after(std::time::Duration::from_secs_f32(wake));
                        }
                        val
                    };

                    let rect_id = Id::new(("toast_card_rect", toast.id));
                    let prev_rect = ctx.data(|d| d.get_temp::<Rect>(rect_id));
                    let is_hovered = prev_rect.is_some_and(|r| ui.rect_contains_pointer(r));

                    let (accent_color, icon) = match toast.kind {
                        ToastKind::Error => (colors.danger, icons::WARNING),
                        ToastKind::Warning => (colors.warn, icons::WARNING),
                        ToastKind::Success => (colors.ok, icons::CHECK),
                    };

                    let count_str = (toast.count > 1).then(|| format!("×{}", toast.count));
                    let count_w = count_str.as_ref().map_or(0.0, |s| {
                        ui.painter()
                            .layout_no_wrap(s.clone(), theme::font_meta(), colors.fg_muted)
                            .size()
                            .x
                            + 6.0
                    });
                    let max_text_w = (max_card_w - 20.0 - 22.0 - count_w - 26.0).max(80.0);

                    ui.scope(|ui| {
                        if opacity < 0.999 {
                            ui.multiply_opacity(opacity);
                        }

                        let frame_resp = Frame::NONE
                            .fill(colors.surface)
                            .stroke(Stroke::new(1.0_f32, colors.border))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin {
                                left: 12,
                                right: 8,
                                top: 8,
                                bottom: 8,
                            })
                            .shadow(egui::Shadow {
                                offset: [0, 2],
                                blur: 10,
                                spread: 0,
                                color: Color32::from_black_alpha(shadow_alpha),
                            })
                            .show(ui, |ui| {
                                ui.set_max_width(max_card_w - 20.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                    ui.label(RichText::new(icon).size(14.0).color(accent_color));
                                    ui.scope(|ui| {
                                        ui.set_max_width(max_text_w);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&toast.message)
                                                    .font(theme::font_body())
                                                    .color(colors.fg),
                                            )
                                            .wrap(),
                                        );
                                    });
                                    if let Some(ref c_str) = count_str {
                                        ui.label(
                                            RichText::new(c_str)
                                                .font(theme::font_meta())
                                                .color(colors.fg_muted),
                                        );
                                    }
                                    if is_hovered {
                                        if close_x_button(
                                            ui,
                                            colors.fg_muted,
                                            colors.surface2,
                                            20.0,
                                            12.0,
                                        )
                                        .clicked()
                                        {
                                            dismiss_id = Some(toast.id);
                                        }
                                    } else {
                                        ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                                    }
                                });
                            });

                        let card_rect = frame_resp.response.rect;
                        let stripe_rect = Rect::from_min_max(
                            Pos2::new(card_rect.min.x + 1.0, card_rect.min.y + 4.0),
                            Pos2::new(card_rect.min.x + 4.0, card_rect.max.y - 4.0),
                        );
                        ui.painter()
                            .rect_filled(stripe_rect, CornerRadius::same(1), accent_color);
                        ctx.data_mut(|d| d.insert_temp(rect_id, card_rect));
                    });
                }
            });
        });

    if let Some(did) = dismiss_id {
        queue.dismiss(did);
    }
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

/// Per-frame joystick enable-gate & active state shared with Fly toolbar widgets.
#[derive(Debug, Clone, Default)]
pub struct JoystickUiState {
    pub active: bool,
    pub gate_blocker: Option<String>,
}

/// Stores the current frame's joystick UI state on `ctx`.
pub fn set_joystick_ui_state(ctx: &egui::Context, state: JoystickUiState) {
    ctx.data_mut(|d| d.insert_temp(Id::new("lunar_joystick_ui_state"), state));
}

/// Reads the current frame's joystick UI state from `ctx`.
pub fn joystick_ui_state(ctx: &egui::Context) -> JoystickUiState {
    ctx.data(|d| d.get_temp::<JoystickUiState>(Id::new("lunar_joystick_ui_state")))
        .unwrap_or_default()
}

/// Per-frame map traffic display preferences synced from `AppSettings` for Fly & Plan maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapTrafficPrefs {
    pub show_traffic: bool,
    pub alt_unit: lunar_app::settings::AltUnit,
    pub speed_unit: lunar_app::settings::SpeedUnit,
}

impl Default for MapTrafficPrefs {
    fn default() -> Self {
        Self {
            show_traffic: true,
            alt_unit: lunar_app::settings::AltUnit::Meters,
            speed_unit: lunar_app::settings::SpeedUnit::MetersPerSecond,
        }
    }
}

/// Stores map traffic display preferences on `ctx`.
pub fn set_map_traffic_prefs(ctx: &egui::Context, prefs: MapTrafficPrefs) {
    ctx.data_mut(|d| d.insert_temp(Id::new("lunar_map_traffic_prefs"), prefs));
}

/// Reads map traffic display preferences from `ctx`, initializing once from disk if needed.
pub fn map_traffic_prefs(ctx: &egui::Context) -> MapTrafficPrefs {
    if let Some(prefs) =
        ctx.data(|d| d.get_temp::<MapTrafficPrefs>(Id::new("lunar_map_traffic_prefs")))
    {
        return prefs;
    }
    let loaded = lunar_app::settings::AppSettings::load();
    let prefs = MapTrafficPrefs {
        show_traffic: loaded.map_show_traffic,
        alt_unit: loaded.alt_unit,
        speed_unit: loaded.speed_unit,
    };
    set_map_traffic_prefs(ctx, prefs);
    prefs
}

/// 28x28 ghost close (X) icon button used in modal and drawer headers.
pub fn ghost_close_button(ui: &mut Ui, colors: &ThemeColors) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let motion = button_motion(ui, &response, true);
        let mut fill = colors.surface2.gamma_multiply(motion.hover_t);
        if motion.press_t > 0.001 {
            fill = theme::lerp_color(
                fill,
                theme::adjust_fill_press(colors.surface2),
                motion.press_t,
            );
        }
        let fg = theme::lerp_color(colors.fg_muted, colors.fg, motion.hover_t);

        paint_with_scale(ui, rect.center(), motion.scale, |ui| {
            if fill.a() > 0 {
                ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
            }
            press_feedback(ui, &response, rect, 6.0, colors.fg, true);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                icons::CLOSE,
                FontId::new(14.0, egui::FontFamily::Proportional),
                fg,
            );
        });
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
        .layout_no_wrap(label.to_string(), text_font.clone(), text_color);
    let desired_w = pad_x * 2.0 + icon_slot + galley.size().x;
    let w = ui.available_width().max(desired_w);
    let (rect, response) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let motion = button_motion(ui, &response, true);
        let bg_t = if selected { 1.0 } else { motion.hover_t };
        let mut fill = colors.surface2.gamma_multiply(bg_t);
        if motion.press_t > 0.001 {
            fill = theme::lerp_color(
                fill,
                theme::adjust_fill_press(colors.surface2),
                motion.press_t,
            );
        }

        paint_with_scale(ui, rect.center(), motion.scale, |ui| {
            if fill.a() > 0 {
                ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
            }
            press_feedback(ui, &response, rect, 6.0, colors.fg, true);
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
        });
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
    let anim_t = open_anim_progress(ctx, spec.id.with("open_anim"), 0.180);
    let scrim_alpha = ((modal_scrim_alpha(colors) as f32) * anim_t)
        .round()
        .clamp(0.0, 255.0) as u8;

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
    let dialog_scale = 0.96 + 0.04 * anim_t;

    Area::new(spec.id)
        .order(Order::Tooltip)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(screen_rect.center())
        .show(ctx, |ui| {
            if anim_t < 0.9999 {
                ui.multiply_opacity(anim_t);
            }
            let render_dialog = |ui: &mut Ui| {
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

                                let (base_fill, btn_fg) = match spec.tone {
                                    ModalTone::Danger => (colors.danger_solid, colors.fg_on_solid),
                                    ModalTone::Neutral => (colors.accent, colors.accent_fg),
                                };
                                let (btn_fill, btn_fg) = if spec.action_enabled {
                                    (base_fill, btn_fg)
                                } else {
                                    (base_fill.gamma_multiply(0.35), btn_fg.gamma_multiply(0.55))
                                };
                                let hover_fill = theme::lerp_color(base_fill, Color32::WHITE, 0.08);
                                let action_resp = animated_button(
                                    ui,
                                    action_label,
                                    AnimatedButtonStyle {
                                        fill: btn_fill,
                                        hover_fill,
                                        stroke: Stroke::NONE,
                                        hover_stroke: Stroke::NONE,
                                        fg: btn_fg,
                                        hover_fg: btn_fg,
                                        ripple_color: btn_fg,
                                        font: theme::font_body_semibold(),
                                        corner_radius_px: 6.0,
                                        min_size: vec2(0.0, 32.0),
                                        padding: ui.spacing().button_padding,
                                        enabled: spec.action_enabled,
                                    },
                                );
                                if action_resp.clicked() {
                                    result = ModalResult::Confirmed;
                                }

                                if secondary_button(ui, colors, "Vazgeç").clicked() {
                                    result = ModalResult::Cancelled;
                                }
                            });
                        }
                    });
                paint_overlay_top_highlight(ui.painter(), modal_resp.response.rect, 10.0, colors);
            };
            paint_with_scale(ui, screen_rect.center(), dialog_scale, render_dialog);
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
    let enabled = enabled && ui.is_enabled();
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
        let motion = button_motion(ui, &response, enabled);
        paint_with_scale(ui, rect.center(), motion.scale, |ui| {
            if enabled && (motion.hover_t > 0.001 || motion.press_t > 0.001) {
                let mut fill = colors.surface_hover.gamma_multiply(motion.hover_t);
                if motion.press_t > 0.001 {
                    fill = theme::lerp_color(
                        fill,
                        theme::adjust_fill_press(colors.surface_hover),
                        motion.press_t,
                    );
                }
                let stroke = Stroke::new(1.0_f32, colors.border.gamma_multiply(motion.hover_t));
                ui.painter().rect(
                    rect,
                    CornerRadius::same(6),
                    fill,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
            press_feedback(ui, &response, rect, 6.0, colors.fg, enabled);
            let mut x = rect.min.x + pad_x;
            if let Some(ic) = icon_galley {
                let ic_w = ic.size().x;
                let ic_pos = Pos2::new(x, rect.center().y - ic.size().y * 0.5);
                ui.painter().galley(ic_pos, ic, icon_fg);
                x += ic_w + icon_gap;
            }
            let lbl_pos = Pos2::new(x, rect.center().y - label_galley.size().y * 0.5);
            ui.painter().galley(lbl_pos, label_galley, fg);
        });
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

/// Compact pill toggle switch (38x22 px) using theme tokens with smooth 160 ms knob slide and track blend.
pub fn toggle_switch(ui: &mut Ui, colors: &ThemeColors, value: &mut bool) -> Response {
    let enabled = ui.is_enabled();
    let size = vec2(38.0, 22.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    if enabled {
        response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            *value = !*value;
            response.mark_changed();
        }
    }

    if ui.is_rect_visible(rect) {
        let motion = button_motion(ui, &response, enabled);
        let pos_t = if theme::reduce_motion() {
            if *value { 1.0 } else { 0.0 }
        } else {
            let raw =
                ui.ctx()
                    .animate_bool_with_time(response.id.with("toggle_slide"), *value, 0.16);
            if *value {
                theme::ease_out_cubic(raw)
            } else {
                1.0 - theme::ease_out_cubic(1.0 - raw)
            }
        };

        let mut fill = theme::lerp_color(colors.surface2, colors.accent, pos_t);
        if enabled && motion.hover_t > 0.001 && !*value {
            fill = theme::lerp_color(fill, colors.surface_hover, motion.hover_t * 0.6);
        }
        if enabled && motion.press_t > 0.001 {
            fill = theme::lerp_color(fill, theme::adjust_fill_press(fill), motion.press_t);
        }
        let rest_border = theme::lerp_color(colors.border, colors.fg_muted, motion.hover_t * 0.5);
        let stroke_color = theme::lerp_color(rest_border, colors.accent, pos_t);
        let stroke = Stroke::new(1.0_f32, stroke_color);
        let knob_color = theme::lerp_color(colors.fg_muted, colors.accent_fg, pos_t);

        let (fill, stroke, knob_color) = if enabled {
            (fill, stroke, knob_color)
        } else {
            (
                fill.gamma_multiply(0.55),
                Stroke::new(1.0_f32, stroke_color.gamma_multiply(0.55)),
                knob_color.gamma_multiply(0.55),
            )
        };

        paint_with_scale(ui, rect.center(), motion.scale, |ui| {
            ui.painter().rect(
                rect,
                CornerRadius::same(255),
                fill,
                stroke,
                egui::StrokeKind::Inside,
            );
            press_feedback(ui, &response, rect, 11.0, knob_color, enabled);
            let knob_r = 7.0_f32;
            let off_x = rect.min.x + 4.0 + knob_r;
            let on_x = rect.max.x - 4.0 - knob_r;
            let knob_x = egui::lerp(off_x..=on_x, pos_t);
            ui.painter()
                .circle_filled(Pos2::new(knob_x, rect.center().y), knob_r, knob_color);
        });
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
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), sense);
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    if ui.is_rect_visible(rect) {
        let motion = button_motion(ui, &response, enabled);
        let hover_fill = theme::lerp_color(fill, colors.surface_hover, 0.35);
        let mut cur_fill = if enabled {
            theme::lerp_color(fill, hover_fill, motion.hover_t)
        } else {
            fill.gamma_multiply(0.55)
        };
        if enabled && motion.press_t > 0.001 {
            cur_fill =
                theme::lerp_color(cur_fill, theme::adjust_fill_press(cur_fill), motion.press_t);
        }
        let stroke_color = if enabled {
            theme::lerp_color(colors.border, colors.fg_muted, motion.hover_t)
        } else {
            colors.border.gamma_multiply(0.55)
        };
        let fg = if enabled {
            icon_color
        } else {
            icon_color.gamma_multiply(0.55)
        };

        paint_with_scale(ui, rect.center(), motion.scale, |ui| {
            let painter = ui.painter();
            painter.circle(
                rect.center(),
                size / 2.0 - 0.5,
                cur_fill,
                Stroke::new(1.0_f32, stroke_color),
            );
            press_feedback(ui, &response, rect, size * 0.5, icon_color, enabled);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                icon,
                FontId::new(15.0, egui::FontFamily::Proportional),
                fg,
            );
        });
    }
    response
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
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), sense);
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    if ui.is_rect_visible(rect) {
        let motion = button_motion(ui, &response, enabled);
        let mut cur_fill = hover_fill.gamma_multiply(motion.hover_t);
        if enabled && motion.press_t > 0.001 {
            cur_fill = theme::lerp_color(
                cur_fill,
                theme::adjust_fill_press(hover_fill),
                motion.press_t,
            );
        }
        paint_with_scale(ui, rect.center(), motion.scale, |ui| {
            if cur_fill.a() > 0 {
                ui.painter()
                    .circle_filled(rect.center(), size / 2.0, cur_fill);
            }
            press_feedback(ui, &response, rect, size * 0.5, fg, enabled);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                icons::CLOSE,
                FontId::new(glyph, egui::FontFamily::Proportional),
                fg,
            );
        });
    }
    response
}

/// Validates that `url` uses an `http://` or `https://` scheme before passing it to the OS opener.
pub fn validate_external_url(url: &str) -> Result<&str, String> {
    let trimmed = url.trim();
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        Ok(trimmed)
    } else {
        Err("Desteklenmeyen bağlantı adresi".to_string())
    }
}

/// Opens a validated `http://` or `https://` URL in the user's default browser.
pub fn open_external_url(url: &str) -> Result<(), String> {
    let valid = validate_external_url(url)?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(valid)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(valid)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(valid)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = valid;
        Err("Tarayıcı başlatma bu platformda desteklenmiyor".to_string())
    }
}

/// Current state of the application update checker.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateCheckState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(lunar_app::updates::UpdateInfo),
    Error(String),
}

struct UpdateCheckEvent {
    seq: u64,
    is_manual: bool,
    result: Result<Option<lunar_app::updates::UpdateInfo>, String>,
}

/// UI state and background result channel for the GitHub release update checker.
pub struct UpdateUiState {
    pub state: UpdateCheckState,
    pub banner_dismissed: bool,
    pub modal_open: bool,
    pub queued_modal: bool,
    pub browser_error: Option<String>,
    check_seq: u64,
    tx: tokio::sync::mpsc::UnboundedSender<UpdateCheckEvent>,
    rx: tokio::sync::mpsc::UnboundedReceiver<UpdateCheckEvent>,
}

impl Default for UpdateUiState {
    fn default() -> Self {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        Self {
            state: UpdateCheckState::Idle,
            banner_dismissed: false,
            modal_open: false,
            queued_modal: false,
            browser_error: None,
            check_seq: 0,
            tx,
            rx,
        }
    }
}

impl UpdateUiState {
    /// Returns the discovered release if a newer version is available.
    pub fn available_info(&self) -> Option<&lunar_app::updates::UpdateInfo> {
        match &self.state {
            UpdateCheckState::Available(info) => Some(info),
            _ => None,
        }
    }

    /// Starts an asynchronous update check on the given runtime handle (or a fallback thread).
    pub fn start_check(
        &mut self,
        rt_handle: Option<tokio::runtime::Handle>,
        include_prereleases: bool,
        is_manual: bool,
        ctx: &egui::Context,
    ) {
        self.check_seq = self.check_seq.wrapping_add(1);
        let seq = self.check_seq;
        self.state = UpdateCheckState::Checking;
        self.browser_error = None;
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let current = env!("CARGO_PKG_VERSION");

        if let Some(rt) = rt_handle {
            rt.spawn(async move {
                let result =
                    lunar_app::updates::check_latest_with_prereleases(current, include_prereleases)
                        .await
                        .map_err(|e| e.to_string());
                let _ = tx.send(UpdateCheckEvent {
                    seq,
                    is_manual,
                    result,
                });
                ctx_clone.request_repaint();
            });
        } else {
            std::thread::spawn(move || {
                let result = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt
                        .block_on(lunar_app::updates::check_latest_with_prereleases(
                            current,
                            include_prereleases,
                        ))
                        .map_err(|e| e.to_string()),
                    Err(e) => Err(e.to_string()),
                };
                let _ = tx.send(UpdateCheckEvent {
                    seq,
                    is_manual,
                    result,
                });
                ctx_clone.request_repaint();
            });
        }
    }

    /// Polls background check results and keeps the update modal deferred while armed.
    pub fn poll(&mut self, settings: &mut lunar_app::settings::AppSettings, is_armed: bool) {
        while let Ok(ev) = self.rx.try_recv() {
            if ev.seq != self.check_seq {
                continue;
            }
            settings.last_update_check = Some(lunar_app::updates::current_epoch_secs());
            let _ = settings.save();

            match ev.result {
                Ok(Some(info)) => {
                    let is_skipped =
                        settings.skipped_update_version.as_deref() == Some(info.version.as_str());
                    if !ev.is_manual && is_skipped {
                        self.state = UpdateCheckState::Idle;
                        self.banner_dismissed = true;
                    } else {
                        self.state = UpdateCheckState::Available(info);
                        self.banner_dismissed = false;
                    }
                }
                Ok(None) => {
                    self.state = if ev.is_manual {
                        UpdateCheckState::UpToDate
                    } else {
                        UpdateCheckState::Idle
                    };
                }
                Err(err) => {
                    if ev.is_manual {
                        self.state = UpdateCheckState::Error(err);
                    } else {
                        tracing::debug!(error = %err, "Automatic update check failed silently");
                        self.state = UpdateCheckState::Idle;
                    }
                }
            }
        }

        if is_armed {
            if self.modal_open {
                self.modal_open = false;
                self.queued_modal = true;
            }
        } else if self.queued_modal {
            self.queued_modal = false;
            if matches!(self.state, UpdateCheckState::Available(_)) {
                self.modal_open = true;
            }
        }
    }

    /// Requests opening the update modal, deferring it until disarming if the vehicle is armed.
    pub fn request_open_modal(&mut self, is_armed: bool, toasts: &mut ToastQueue) {
        self.browser_error = None;
        if is_armed {
            self.queued_modal = true;
            toasts.push(
                false,
                crate::i18n::t(crate::i18n::Key::UpdateQueuedArmedToast),
            );
        } else {
            self.modal_open = true;
            self.queued_modal = false;
        }
    }
}

/// Stores active vehicle sysid in frame context when `> 1` vehicle is tracked, or `None` for single/idle.
pub fn set_multi_vehicle_active_sysid(ctx: &egui::Context, sysid: Option<u8>) {
    ctx.data_mut(|d| d.insert_temp(Id::new("lunar_multi_vehicle_active_sysid"), sysid));
}

/// Reads the active vehicle sysid when `> 1` vehicle is tracked, or `None` otherwise.
pub fn multi_vehicle_active_sysid(ctx: &egui::Context) -> Option<u8> {
    ctx.data(|d| {
        d.get_temp::<Option<u8>>(Id::new("lunar_multi_vehicle_active_sysid"))
            .flatten()
    })
}

/// Queues a UI toast notification from shell widgets (`top_bar`) to be drained by `app`.
pub fn push_pending_toast(ctx: &egui::Context, is_error: bool, message: impl Into<String>) {
    let msg = message.into();
    ctx.data_mut(|d| {
        let mut queue = d
            .get_temp::<Vec<(bool, String)>>(Id::new("lunar_pending_toasts"))
            .unwrap_or_default();
        queue.push((is_error, msg));
        d.insert_temp(Id::new("lunar_pending_toasts"), queue);
    });
}

/// Drains queued shell toast notifications pushed during the current/previous frame.
pub fn take_pending_toasts(ctx: &egui::Context) -> Vec<(bool, String)> {
    ctx.data_mut(|d| {
        let queue = d
            .get_temp::<Vec<(bool, String)>>(Id::new("lunar_pending_toasts"))
            .unwrap_or_default();
        if !queue.is_empty() {
            d.insert_temp(
                Id::new("lunar_pending_toasts"),
                Vec::<(bool, String)>::new(),
            );
        }
        queue
    })
}

/// Returns the connected vehicle's valid 3D GPS position `(lat, lon, alt_msl_m)` or `None`.
/// Never falls back to map centre or disconnected/non-3D telemetry.
pub fn connected_vehicle_fix(
    snapshot: &lunar_app::session::SessionSnapshot,
) -> Option<(f64, f64, f32)> {
    if snapshot.status != lunar_app::session::SessionStatus::Connected {
        return None;
    }
    if lunar_app::health::gps_fix_3d(snapshot.telemetry.gps_fix.as_deref()) != Some(true) {
        return None;
    }
    let lat = snapshot.telemetry.lat?;
    let lon = snapshot.telemetry.lon?;
    if !lunar_app::telemetry::valid_position(lat, lon) {
        return None;
    }
    let alt_m = snapshot.telemetry.msl_alt_m().unwrap_or(0.0);
    Some((lat, lon, alt_m))
}

/// Returns the vehicle's ground elevation in meters MSL from `home_alt_m`, or
/// `alt_msl_m - alt_rel_m` when `HOME_POSITION` has not been received yet.
pub fn vehicle_ground_msl_m(snapshot: &lunar_app::session::SessionSnapshot) -> Option<f64> {
    telemetry_ground_msl_m(&snapshot.telemetry)
}

/// Returns the ground elevation in meters MSL from a [`lunar_app::telemetry::Telemetry`] snapshot.
pub fn telemetry_ground_msl_m(telemetry: &lunar_app::telemetry::Telemetry) -> Option<f64> {
    telemetry
        .home_alt_m
        .map(f64::from)
        .filter(|a| a.is_finite())
        .or_else(|| {
            telemetry
                .alt_msl_m
                .zip(telemetry.alt_rel_m)
                .map(|(msl, rel)| f64::from(msl - rel))
                .filter(|a| a.is_finite())
        })
}

/// Current Unix timestamp in seconds.
pub fn current_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Formats a Unix timestamp as `HH:MM` after applying `utc_offset_secs`.
pub fn format_hhmm_local(unix_secs: i64, utc_offset_secs: i32) -> String {
    let local = unix_secs + i64::from(utc_offset_secs);
    let secs_of_day = local.rem_euclid(86_400);
    let hour = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    format!("{hour:02}:{min:02}")
}

/// Formats a Unix timestamp as `YYYY-MM-DD` (UTC or shifted by `utc_offset_secs`).
pub fn format_ymd_local(unix_secs: i64, utc_offset_secs: i32) -> String {
    let days = (unix_secs + i64::from(utc_offset_secs)).div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

const WX_REFRESH_INTERVAL_SECS: u64 = 30 * 60;
const WX_OFFLINE_RETRY_SECS: u64 = 60;
const WX_MOVE_THRESHOLD_M: f64 = 5000.0;
const AIRSPACE_NEARBY_RADIUS_KM: f64 = 50.0;

struct WxFetchEvent {
    seq: u64,
    lat: f64,
    lon: f64,
    forecast: Result<lunar_app::wx::WxForecast, String>,
    kp: Result<Vec<lunar_app::wx::KpPoint>, String>,
    tle: Option<Result<lunar_app::wx::CachedGnssTle, String>>,
    kp_fetched_at: i64,
}

struct AirspaceSyncEvent {
    seq: u64,
    outcomes: Result<Vec<lunar_app::airspace::CountrySyncOutcome>, String>,
}

/// Shared background state for flight weather, geomagnetic Kp, GNSS visibility, and airspace zones.
pub struct WxUiState {
    pub forecast: Option<lunar_app::wx::WxForecast>,
    pub kp_points: Vec<lunar_app::wx::KpPoint>,
    pub kp_fetched_at_unix: Option<i64>,
    pub gnss_sats: Option<Vec<lunar_app::wx::GnssSat>>,
    pub tle_fetched_at_unix: Option<i64>,
    pub airspace_store: lunar_app::airspace::AirspaceStore,
    pub loading_wx: bool,
    pub loading_airspace: bool,
    pub offline: bool,
    pub last_error: Option<String>,
    pub last_fix: Option<(f64, f64, f32)>,
    pub nearby_countries: Vec<String>,
    pub country_sync_outcomes:
        std::collections::BTreeMap<String, lunar_app::airspace::CountrySyncStatus>,
    ensured_countries: std::collections::BTreeSet<String>,
    last_wx_fetch_pos: Option<(f64, f64)>,
    last_wx_fetch_at: Option<Instant>,
    last_retry_at: Option<Instant>,
    last_airspace_retry_at: Option<Instant>,
    wx_seq: u64,
    airspace_seq: u64,
    http: Option<reqwest::Client>,
    wx_tx: tokio::sync::mpsc::UnboundedSender<WxFetchEvent>,
    wx_rx: tokio::sync::mpsc::UnboundedReceiver<WxFetchEvent>,
    airspace_tx: tokio::sync::mpsc::UnboundedSender<AirspaceSyncEvent>,
    airspace_rx: tokio::sync::mpsc::UnboundedReceiver<AirspaceSyncEvent>,
    cached_now_minute: Option<i64>,
    cached_now_pos: Option<(i32, i32)>,
    cached_now_tle: Option<i64>,
    cached_now_counts: Option<lunar_app::wx::GnssCounts>,
    cached_hourly_forecast_at: Option<i64>,
    cached_hourly_tle: Option<i64>,
    cached_hourly_pos: Option<(i32, i32)>,
    cached_hourly_counts: std::collections::BTreeMap<i64, lunar_app::wx::GnssCounts>,
}

impl Default for WxUiState {
    fn default() -> Self {
        let (wx_tx, wx_rx) = tokio::sync::mpsc::unbounded_channel();
        let (airspace_tx, airspace_rx) = tokio::sync::mpsc::unbounded_channel();
        Self {
            forecast: None,
            kp_points: Vec::new(),
            kp_fetched_at_unix: None,
            gnss_sats: None,
            tle_fetched_at_unix: None,
            airspace_store: lunar_app::airspace::AirspaceStore::new(),
            loading_wx: false,
            loading_airspace: false,
            offline: false,
            last_error: None,
            last_fix: None,
            nearby_countries: Vec::new(),
            country_sync_outcomes: std::collections::BTreeMap::new(),
            ensured_countries: std::collections::BTreeSet::new(),
            last_wx_fetch_pos: None,
            last_wx_fetch_at: None,
            last_retry_at: None,
            last_airspace_retry_at: None,
            wx_seq: 0,
            airspace_seq: 0,
            http: None,
            wx_tx,
            wx_rx,
            airspace_tx,
            airspace_rx,
            cached_now_minute: None,
            cached_now_pos: None,
            cached_now_tle: None,
            cached_now_counts: None,
            cached_hourly_forecast_at: None,
            cached_hourly_tle: None,
            cached_hourly_pos: None,
            cached_hourly_counts: std::collections::BTreeMap::new(),
        }
    }
}

impl WxUiState {
    /// Returns the active [`lunar_app::wx::WxLimits`] for the selected preset or custom values.
    pub fn effective_limits(
        settings: &lunar_app::settings::AppSettings,
    ) -> lunar_app::wx::WxLimits {
        if settings.wx_limits_preset.eq_ignore_ascii_case("custom") {
            settings
                .wx_limits
                .unwrap_or_else(lunar_app::wx::WxLimits::teknofest)
        } else {
            lunar_app::wx::WxLimits::from_preset_name(&settings.wx_limits_preset)
        }
    }

    /// Clears transient network state when the feature is disabled in settings.
    fn clear_when_disabled(&mut self) {
        self.wx_seq = self.wx_seq.wrapping_add(1);
        self.airspace_seq = self.airspace_seq.wrapping_add(1);
        self.forecast = None;
        self.kp_points.clear();
        self.kp_fetched_at_unix = None;
        self.loading_wx = false;
        self.loading_airspace = false;
        self.offline = false;
        self.last_error = None;
        self.last_wx_fetch_pos = None;
        self.last_wx_fetch_at = None;
        self.last_retry_at = None;
        self.last_airspace_retry_at = None;
        self.ensured_countries.clear();
        self.country_sync_outcomes.clear();
        self.nearby_countries.clear();
        self.cached_hourly_counts.clear();
        self.cached_hourly_forecast_at = None;
    }

    /// Returns `true` when the active connected vehicle currently has a valid 3D GPS fix.
    pub fn has_fix(&self) -> bool {
        self.last_fix.is_some()
    }

    fn ensure_http_client(&mut self) -> Result<reqwest::Client, String> {
        if let Some(c) = &self.http {
            return Ok(c.clone());
        }
        let client = lunar_app::wx::build_http_client().map_err(|e| e.to_string())?;
        self.http = Some(client.clone());
        Ok(client)
    }

    /// Polls background results and triggers fetches when `wx_enabled` and a vehicle 3D fix exist.
    pub fn poll_and_maybe_refresh(
        &mut self,
        settings: &lunar_app::settings::AppSettings,
        snapshot: &lunar_app::session::SessionSnapshot,
        rt_handle: Option<tokio::runtime::Handle>,
        ctx: &egui::Context,
    ) {
        while let Ok(ev) = self.wx_rx.try_recv() {
            if ev.seq != self.wx_seq || !settings.wx_enabled {
                continue;
            }
            self.loading_wx = false;
            match ev.forecast {
                Ok(fc) => {
                    self.forecast = Some(fc);
                    self.offline = false;
                    self.last_error = None;
                    self.last_wx_fetch_at = Some(Instant::now());
                    self.last_wx_fetch_pos = Some((ev.lat, ev.lon));
                    if let Ok(kp) = ev.kp {
                        self.kp_points = kp;
                        self.kp_fetched_at_unix = Some(ev.kp_fetched_at);
                    }
                    if let Some(Ok(tle)) = ev.tle {
                        self.gnss_sats = Some(tle.sats);
                        self.tle_fetched_at_unix = Some(tle.fetched_at_unix);
                    }
                    self.cached_now_minute = None;
                    self.cached_hourly_forecast_at = None;
                }
                Err(err) => {
                    // Never show stale weather as current when offline.
                    self.forecast = None;
                    self.kp_points.clear();
                    self.offline = true;
                    self.last_error = Some(err);
                    self.last_retry_at = Some(Instant::now());
                }
            }
        }

        while let Ok(ev) = self.airspace_rx.try_recv() {
            if ev.seq != self.airspace_seq || !settings.wx_enabled || !settings.airspace_enabled {
                continue;
            }
            self.loading_airspace = false;
            match ev.outcomes {
                Ok(list) => {
                    let mut any_failed = false;
                    for item in list {
                        if matches!(
                            item.status,
                            lunar_app::airspace::CountrySyncStatus::Failed(_)
                        ) {
                            any_failed = true;
                            self.ensured_countries.remove(&item.cc);
                        }
                        self.country_sync_outcomes.insert(item.cc, item.status);
                    }
                    if any_failed {
                        self.last_airspace_retry_at = Some(Instant::now());
                    }
                }
                Err(err) => {
                    tracing::warn!(error = %err, "Airspace sync failed");
                    self.last_airspace_retry_at = Some(Instant::now());
                }
            }
        }

        let fix = connected_vehicle_fix(snapshot);
        self.last_fix = fix;

        if !settings.wx_enabled {
            self.clear_when_disabled();
            return;
        }

        let Some((lat, lon, _alt_m)) = fix else {
            self.nearby_countries.clear();
            return;
        };

        self.nearby_countries =
            lunar_app::airspace::countries_near(lat, lon, AIRSPACE_NEARBY_RADIUS_KM);

        let moved_far = self.last_wx_fetch_pos.is_some_and(|(plat, plon)| {
            lunar_core::mission::geo::haversine_distance(plat, plon, lat, lon) > WX_MOVE_THRESHOLD_M
        });
        let should_fetch_wx = if self.loading_wx {
            false
        } else if self.offline {
            self.last_retry_at
                .is_none_or(|t| t.elapsed().as_secs() >= WX_OFFLINE_RETRY_SECS)
        } else {
            self.last_wx_fetch_at.is_none()
                || moved_far
                || self
                    .last_wx_fetch_at
                    .is_some_and(|t| t.elapsed().as_secs() >= WX_REFRESH_INTERVAL_SECS)
        };

        if should_fetch_wx {
            self.spawn_wx_fetch(lat, lon, false, rt_handle.clone(), ctx);
        }

        if settings.airspace_enabled && !self.loading_airspace {
            let retry_due = self
                .last_airspace_retry_at
                .is_some_and(|t| t.elapsed().as_secs() >= WX_OFFLINE_RETRY_SECS);
            if retry_due {
                self.last_airspace_retry_at = None;
            }
            let missing: Vec<String> = self
                .nearby_countries
                .iter()
                .filter(|cc| !self.ensured_countries.contains(*cc))
                .cloned()
                .collect();
            if !missing.is_empty() {
                self.trigger_airspace_sync(
                    missing,
                    settings.airspace_auto_download,
                    false,
                    rt_handle,
                    ctx,
                );
            }
        }
    }

    /// Triggers an immediate manual weather, Kp, TLE, and airspace refresh when enabled and fixed.
    pub fn trigger_manual_refresh(
        &mut self,
        settings: &lunar_app::settings::AppSettings,
        snapshot: &lunar_app::session::SessionSnapshot,
        rt_handle: Option<tokio::runtime::Handle>,
        ctx: &egui::Context,
    ) {
        if !settings.wx_enabled {
            return;
        }
        let Some((lat, lon, _)) = connected_vehicle_fix(snapshot) else {
            return;
        };
        self.last_fix = connected_vehicle_fix(snapshot);
        self.nearby_countries =
            lunar_app::airspace::countries_near(lat, lon, AIRSPACE_NEARBY_RADIUS_KM);
        self.spawn_wx_fetch(lat, lon, true, rt_handle.clone(), ctx);
        if settings.airspace_enabled && !self.nearby_countries.is_empty() {
            let ccs = self.nearby_countries.clone();
            self.trigger_airspace_sync(ccs, settings.airspace_auto_download, false, rt_handle, ctx);
        }
    }

    fn spawn_wx_fetch(
        &mut self,
        lat: f64,
        lon: f64,
        manual: bool,
        rt_handle: Option<tokio::runtime::Handle>,
        ctx: &egui::Context,
    ) {
        let client = match self.ensure_http_client() {
            Ok(c) => c,
            Err(err) => {
                self.offline = true;
                self.last_error = Some(err);
                self.last_retry_at = Some(Instant::now());
                return;
            }
        };

        self.wx_seq = self.wx_seq.wrapping_add(1);
        let seq = self.wx_seq;
        self.loading_wx = true;
        let now_unix = current_unix_secs();
        let need_tle = self.gnss_sats.is_none()
            || self.tle_fetched_at_unix.is_none_or(|t| {
                now_unix.saturating_sub(t) >= lunar_app::wx::TLE_REFRESH_INTERVAL_SECS
            })
            || (manual && self.gnss_sats.is_none());

        let tx = self.wx_tx.clone();
        let ctx_clone = ctx.clone();

        let fut = async move {
            let forecast_fut = lunar_app::wx::fetch_forecast(&client, lat, lon);
            let kp_fut = lunar_app::wx::fetch_kp(&client);
            let tle_fut = async {
                if need_tle {
                    Some(
                        lunar_app::wx::fetch_gnss_tle_cached(&client, false)
                            .await
                            .map_err(|e| e.to_string()),
                    )
                } else {
                    None
                }
            };
            let (fc_res, kp_res, tle_res) = tokio::join!(forecast_fut, kp_fut, tle_fut);
            let _ = tx.send(WxFetchEvent {
                seq,
                lat,
                lon,
                forecast: fc_res.map_err(|e| e.to_string()),
                kp: kp_res.map_err(|e| e.to_string()),
                tle: tle_res,
                kp_fetched_at: current_unix_secs(),
            });
            ctx_clone.request_repaint();
        };

        if let Some(rt) = rt_handle {
            rt.spawn(fut);
        } else {
            std::thread::spawn(move || {
                if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    rt.block_on(fut);
                }
            });
        }
    }

    fn trigger_airspace_sync(
        &mut self,
        ccs: Vec<String>,
        auto_download: bool,
        force: bool,
        rt_handle: Option<tokio::runtime::Handle>,
        ctx: &egui::Context,
    ) {
        if ccs.is_empty() {
            return;
        }
        if !auto_download {
            for cc in ccs {
                let _ = self.airspace_store.load_cached_country(&cc);
                self.ensured_countries.insert(cc);
            }
            return;
        }

        let client = match self.ensure_http_client() {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!(error = %err, "Failed to build HTTP client for airspace");
                self.last_airspace_retry_at = Some(Instant::now());
                return;
            }
        };

        for cc in &ccs {
            self.ensured_countries.insert(cc.clone());
        }
        self.airspace_seq = self.airspace_seq.wrapping_add(1);
        let seq = self.airspace_seq;
        self.loading_airspace = true;
        let store = self.airspace_store.clone();
        let tx = self.airspace_tx.clone();
        let ctx_clone = ctx.clone();

        let fut = async move {
            let outcomes = lunar_app::airspace::ensure_countries(&client, &store, &ccs, force)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AirspaceSyncEvent { seq, outcomes });
            ctx_clone.request_repaint();
        };

        if let Some(rt) = rt_handle {
            rt.spawn(fut);
        } else {
            std::thread::spawn(move || {
                if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    rt.block_on(fut);
                }
            });
        }
    }

    /// Returns memoized visible GNSS satellite counts for the current minute and vehicle fix.
    pub fn current_gnss_counts(&mut self) -> Option<lunar_app::wx::GnssCounts> {
        let (lat, lon, alt_m) = self.last_fix?;
        let sats = self.gnss_sats.as_deref()?;
        let now_unix = current_unix_secs();
        let minute_bucket = now_unix / 60;
        let pos_key = ((lat * 100.0).round() as i32, (lon * 100.0).round() as i32);
        let tle_key = self.tle_fetched_at_unix.unwrap_or(0);

        if self.cached_now_minute == Some(minute_bucket)
            && self.cached_now_pos == Some(pos_key)
            && self.cached_now_tle == Some(tle_key)
            && let Some(c) = self.cached_now_counts
        {
            return Some(c);
        }

        let counts = lunar_app::wx::visible_counts(
            sats,
            lat,
            lon,
            f64::from(alt_m),
            now_unix,
            lunar_app::wx::DEFAULT_GNSS_MIN_ELEV_DEG,
        );
        self.cached_now_minute = Some(minute_bucket);
        self.cached_now_pos = Some(pos_key);
        self.cached_now_tle = Some(tle_key);
        self.cached_now_counts = Some(counts);
        Some(counts)
    }

    /// Returns memoized hourly GNSS satellite counts keyed by forecast hour `time_unix`.
    pub fn hourly_gnss_counts(
        &mut self,
    ) -> &std::collections::BTreeMap<i64, lunar_app::wx::GnssCounts> {
        let (Some((lat, lon, alt_m)), Some(fc), Some(sats)) = (
            self.last_fix,
            self.forecast.as_ref(),
            self.gnss_sats.as_deref(),
        ) else {
            self.cached_hourly_counts.clear();
            return &self.cached_hourly_counts;
        };

        let pos_key = ((lat * 100.0).round() as i32, (lon * 100.0).round() as i32);
        let tle_key = self.tle_fetched_at_unix.unwrap_or(0);
        if self.cached_hourly_forecast_at == Some(fc.fetched_at_unix)
            && self.cached_hourly_tle == Some(tle_key)
            && self.cached_hourly_pos == Some(pos_key)
        {
            return &self.cached_hourly_counts;
        }

        let times: Vec<i64> = fc.hours.iter().take(48).map(|h| h.time_unix).collect();
        let computed = lunar_app::wx::hourly_counts(
            sats,
            lat,
            lon,
            f64::from(alt_m),
            &times,
            lunar_app::wx::DEFAULT_GNSS_MIN_ELEV_DEG,
        );
        self.cached_hourly_counts.clear();
        for (t, c) in computed {
            self.cached_hourly_counts.insert(t, c);
        }
        self.cached_hourly_forecast_at = Some(fc.fetched_at_unix);
        self.cached_hourly_tle = Some(tle_key);
        self.cached_hourly_pos = Some(pos_key);
        &self.cached_hourly_counts
    }

    /// Selects the forecast hour closest to `now_unix` and evaluates it against `settings`.
    pub fn current_assessment(
        &mut self,
        settings: &lunar_app::settings::AppSettings,
    ) -> Option<(
        lunar_app::wx::WxHour,
        Option<f32>,
        Option<lunar_app::wx::GnssCounts>,
        lunar_app::wx::Assessment,
    )> {
        if !settings.wx_enabled || self.offline || self.last_fix.is_none() {
            return None;
        }
        let now_unix = current_unix_secs();
        let hour = {
            let fc = self.forecast.as_ref()?;
            fc.hours
                .iter()
                .min_by_key(|h| (h.time_unix - now_unix).abs())?
                .clone()
        };
        let kp = lunar_app::wx::kp_for_timestamp(&self.kp_points, hour.time_unix);
        let counts = self.current_gnss_counts();
        let limits = Self::effective_limits(settings);
        let assessment = lunar_app::wx::assess(
            &hour,
            kp,
            counts.map(|c| c.total),
            &limits,
            settings.wx_flight_alt_m,
        );
        Some((hour, kp, counts, assessment))
    }

    /// Returns the most recent cache date (`YYYY-MM-DD`) among nearby airspace files.
    pub fn nearby_airspace_date(&self) -> Option<String> {
        let cached = self.airspace_store.cached_countries();
        let newest = cached
            .into_iter()
            .filter(|(cc, _, _)| self.nearby_countries.contains(cc))
            .map(|(_, ts, _)| ts)
            .filter(|&ts| ts > 0)
            .max()?;
        Some(format_ymd_local(newest, 0))
    }

    /// Returns `true` when at least one nearby country has usable loaded airspace zones
    /// (or confirmed empty zones without failing).
    pub fn has_airspace_data_for_nearby(&self) -> bool {
        if self.nearby_countries.is_empty() {
            return false;
        }
        let guard = self.airspace_store.read();
        let loaded = guard.loaded_countries();
        self.nearby_countries
            .iter()
            .any(|cc| loaded.contains(cc) && !guard.country_has_no_data(cc))
    }

    /// Returns `true` if every nearby country is explicitly marked as having no openAIP export.
    pub fn all_nearby_no_data(&self) -> bool {
        if self.nearby_countries.is_empty() {
            return false;
        }
        let guard = self.airspace_store.read();
        self.nearby_countries
            .iter()
            .all(|cc| guard.country_has_no_data(cc))
    }
}

/// Per-frame airspace state shared with Fly & Plan `walkers` map plugins without changing `dashboard.rs`.
#[derive(Clone)]
pub struct MapAirspaceContext {
    pub store: lunar_app::airspace::AirspaceStore,
    pub wx_enabled: bool,
    pub airspace_enabled: bool,
    pub has_fix: bool,
    pub offline: bool,
}

/// Stores the current frame's airspace map context on `ctx`.
pub fn set_map_airspace_context(ctx: &egui::Context, state: MapAirspaceContext) {
    ctx.data_mut(|d| d.insert_temp(Id::new("lunar_map_airspace_ctx"), state));
}

/// Reads the current frame's airspace map context from `ctx`.
pub fn map_airspace_context(ctx: &egui::Context) -> Option<MapAirspaceContext> {
    ctx.data(|d| d.get_temp::<MapAirspaceContext>(Id::new("lunar_map_airspace_ctx")))
}

/// Requests toggling `settings.airspace_enabled` from a map overlay chip.
pub fn push_airspace_toggle_request(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(Id::new("lunar_airspace_toggle_req"), true));
}

/// Consumes a pending airspace toggle request if one was pushed this frame.
pub fn take_airspace_toggle_request(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| {
        let req = d
            .get_temp::<bool>(Id::new("lunar_airspace_toggle_req"))
            .unwrap_or(false);
        if req {
            d.insert_temp(Id::new("lunar_airspace_toggle_req"), false);
        }
        req
    })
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

    #[test]
    fn test_clamp_point_to_rounded_rect() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), vec2(100.0, 40.0));
        let inside = Pos2::new(50.0, 40.0);
        assert_eq!(clamp_point_to_rounded_rect(inside, rect, 6.0), inside);

        let far_corner = Pos2::new(150.0, 90.0);
        let clamped = clamp_point_to_rounded_rect(far_corner, rect, 6.0);
        assert!(rect.contains(clamped));
        // Distance from inner corner (104, 54) must not exceed corner radius 6.
        let inner_corner = Pos2::new(104.0, 54.0);
        assert!(clamped.distance(inner_corner) <= 6.001);

        let circle_rect = Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(32.0, 32.0));
        let clamped_c = clamp_point_to_rounded_rect(Pos2::new(32.0, 32.0), circle_rect, 16.0);
        assert!(clamped_c.distance(circle_rect.center()) <= 16.001);
    }

    #[test]
    fn test_toast_queue_dedupe_bumps_count_and_restarts_timer() {
        use std::time::Duration;

        let t0 = Instant::now();
        let mut q = ToastQueue::default();

        q.push_at(false, "Arm · kabul edildi", t0);
        assert_eq!(q.len(), 1);
        assert_eq!(q.items()[0].count, 1);

        let t1 = t0 + Duration::from_secs(3);
        q.push_at(false, "Arm · kabul edildi", t1);
        assert_eq!(q.len(), 1);
        assert_eq!(q.items()[0].count, 2);

        // Would have expired at t0 + 4s, but timer restarted at t1 (t1 + 4s = t0 + 7s)
        q.prune_at(t0 + Duration::from_secs(5));
        assert_eq!(q.len(), 1);
        assert_eq!(q.items()[0].count, 2);

        // Different error flag does not dedupe with success
        q.push_at(true, "Arm · kabul edildi", t0 + Duration::from_secs(5));
        assert_eq!(q.len(), 2);

        // First toast expires at t1 + 4s = t0 + 7s
        q.prune_at(t0 + Duration::from_secs(7));
        assert_eq!(q.len(), 1);
        assert!(q.items()[0].is_error);
    }

    #[test]
    fn test_toast_queue_expiry_4s_ok_8s_error() {
        use std::time::Duration;

        let t0 = Instant::now();
        let mut q = ToastQueue::default();

        q.push_at(false, "RTL · kabul edildi", t0);
        q.push_at(true, "Bağlantı koptu", t0);

        q.prune_at(t0 + Duration::from_millis(3900));
        assert_eq!(q.len(), 2);

        // Success expires at 4.0s
        q.prune_at(t0 + Duration::from_secs(4));
        assert_eq!(q.len(), 1);
        assert!(q.items()[0].is_error);

        q.prune_at(t0 + Duration::from_millis(7900));
        assert_eq!(q.len(), 1);

        // Error expires at 8.0s
        q.prune_at(t0 + Duration::from_secs(8));
        assert!(q.is_empty());
    }

    #[test]
    fn test_toast_queue_max_3_visible_newest_at_bottom() {
        let t0 = Instant::now();
        let mut q = ToastQueue::default();

        q.push_at(false, "one", t0);
        q.push_at(false, "two", t0);
        q.push_at(false, "three", t0);
        q.push_at(true, "four", t0);

        assert_eq!(q.len(), 3);
        let msgs: Vec<&str> = q.items().iter().map(|t| t.message.as_str()).collect();
        assert_eq!(msgs, vec!["two", "three", "four"]);
    }

    #[test]
    fn test_toast_queue_warning_kind_expiry_and_dedupe() {
        use std::time::Duration;

        let t0 = Instant::now();
        let mut q = ToastQueue::default();

        q.push_kind_at(ToastKind::Warning, "Uyarı Kuralları: 120 m aşıldı", t0);
        assert_eq!(q.len(), 1);
        assert_eq!(q.items()[0].kind, ToastKind::Warning);
        assert!(!q.items()[0].is_error);

        // Warning does not dedupe with Success or Error for the same message.
        q.push_kind_at(ToastKind::Success, "Uyarı Kuralları: 120 m aşıldı", t0);
        assert_eq!(q.len(), 2);

        // Success expires at 4s, Warning remains until 6s.
        q.prune_at(t0 + Duration::from_secs(4));
        assert_eq!(q.len(), 1);
        assert_eq!(q.items()[0].kind, ToastKind::Warning);

        q.prune_at(t0 + Duration::from_secs(6));
        assert!(q.is_empty());
    }

    #[test]
    fn test_validate_external_url() {
        assert_eq!(
            validate_external_url("https://github.com/SuleymanEfeEkim/lunar-gcs/releases"),
            Ok("https://github.com/SuleymanEfeEkim/lunar-gcs/releases")
        );
        assert_eq!(
            validate_external_url("  http://example.com  "),
            Ok("http://example.com")
        );
        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("").is_err());
    }

    #[test]
    fn test_update_modal_deferred_while_armed() {
        let mut update_ui = UpdateUiState {
            state: UpdateCheckState::Available(lunar_app::updates::UpdateInfo {
                version: "0.2.0".to_string(),
                notes_md: "Notes".to_string(),
                html_url: "https://example.invalid/r".to_string(),
                assets: Vec::new(),
            }),
            ..UpdateUiState::default()
        };
        let mut toasts = ToastQueue::default();
        let mut settings = lunar_app::settings::AppSettings::default();

        // Request while armed: queues modal and keeps it closed
        update_ui.request_open_modal(true, &mut toasts);
        assert!(!update_ui.modal_open);
        assert!(update_ui.queued_modal);
        assert_eq!(toasts.len(), 1);

        // Still armed on poll: stays closed
        update_ui.poll(&mut settings, true);
        assert!(!update_ui.modal_open);
        assert!(update_ui.queued_modal);

        // Disarmed on poll: opens queued modal
        update_ui.poll(&mut settings, false);
        assert!(update_ui.modal_open);
        assert!(!update_ui.queued_modal);

        // If vehicle arms again while modal is open: hides and re-queues
        update_ui.poll(&mut settings, true);
        assert!(!update_ui.modal_open);
        assert!(update_ui.queued_modal);
    }

    #[test]
    fn test_connected_vehicle_fix_requires_connected_and_3d_fix() {
        let mut snap = lunar_app::session::SessionSnapshot::default();
        assert_eq!(connected_vehicle_fix(&snap), None);

        snap.status = lunar_app::session::SessionStatus::Connected;
        snap.telemetry.lat = Some(39.93);
        snap.telemetry.lon = Some(32.86);
        snap.telemetry.gps_fix = Some("2D_FIX".to_string());
        assert_eq!(connected_vehicle_fix(&snap), None);

        snap.telemetry.gps_fix = Some("3D_FIX".to_string());
        assert_eq!(connected_vehicle_fix(&snap), Some((39.93, 32.86, 0.0)));

        snap.status = lunar_app::session::SessionStatus::Lost;
        assert_eq!(connected_vehicle_fix(&snap), None);
    }

    #[test]
    fn test_wx_ui_state_disabled_does_no_network_and_formats_dates() {
        assert_eq!(format_hhmm_local(1_797_500_000, 10_800), "12:33");
        assert_eq!(format_ymd_local(1_797_500_000, 0), "2026-12-17");

        let settings = lunar_app::settings::AppSettings::default();
        assert!(!settings.wx_enabled);
        assert!(!settings.airspace_enabled);
        let limits = WxUiState::effective_limits(&settings);
        assert_eq!(limits, lunar_app::wx::WxLimits::teknofest());
    }

    #[test]
    fn test_vehicle_ground_msl_m() {
        let mut snap = lunar_app::session::SessionSnapshot::default();
        assert_eq!(vehicle_ground_msl_m(&snap), None);

        snap.telemetry.alt_msl_m = Some(940.0);
        snap.telemetry.alt_rel_m = Some(40.0);
        assert_eq!(vehicle_ground_msl_m(&snap), Some(900.0));

        snap.telemetry.home_alt_m = Some(895.0);
        assert_eq!(vehicle_ground_msl_m(&snap), Some(895.0));
    }
}
