//! Theme tokens, visuals, and font configuration according to DESIGN.md.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Visuals};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub const DEFAULT_PANEL_OPACITY: f32 = 0.78;
pub const MIN_PANEL_OPACITY: f32 = 0.40;
pub const MAX_PANEL_OPACITY: f32 = 1.00;

static PANEL_OPACITY_BITS: AtomicU32 = AtomicU32::new(DEFAULT_PANEL_OPACITY.to_bits());
static REDUCE_MOTION: AtomicBool = AtomicBool::new(false);

/// Updates whether UI animations and motion feedback are disabled.
pub fn set_reduce_motion(reduce: bool) {
    REDUCE_MOTION.store(reduce, Ordering::Relaxed);
}

/// Returns `true` when motion/animations should be skipped (`settings.reduce_motion` or `--screenshot`).
pub fn reduce_motion() -> bool {
    REDUCE_MOTION.load(Ordering::Relaxed)
}

/// Cubic ease-in-out curve (`0.0..=1.0`).
#[inline]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    if !t.is_finite() {
        return if t.is_sign_positive() && t.is_infinite() {
            1.0
        } else {
            0.0
        };
    }
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Cubic ease-out curve (`0.0..=1.0`).
#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    if !t.is_finite() {
        return if t.is_sign_positive() && t.is_infinite() {
            1.0
        } else {
            0.0
        };
    }
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Quintic ease-out curve (`0.0..=1.0`) for snappy, smooth deceleration.
#[inline]
pub fn ease_out_quint(t: f32) -> f32 {
    if !t.is_finite() {
        return if t.is_sign_positive() && t.is_infinite() {
            1.0
        } else {
            0.0
        };
    }
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(5)
}

/// Updates the process-wide opacity applied to floating panels above the map (clamped 0.40–1.00).
pub fn set_panel_opacity(opacity: f32) {
    let clamped = if opacity.is_finite() {
        opacity.clamp(MIN_PANEL_OPACITY, MAX_PANEL_OPACITY)
    } else {
        DEFAULT_PANEL_OPACITY
    };
    PANEL_OPACITY_BITS.store(clamped.to_bits(), Ordering::Relaxed);
}

/// Returns the current floating map panel opacity in `0.40..=1.00`.
pub fn panel_opacity() -> f32 {
    let v = f32::from_bits(PANEL_OPACITY_BITS.load(Ordering::Relaxed));
    if v.is_finite() {
        v.clamp(MIN_PANEL_OPACITY, MAX_PANEL_OPACITY)
    } else {
        DEFAULT_PANEL_OPACITY
    }
}

/// Returns the alpha byte (`0..=255`) corresponding to [`panel_opacity`].
pub fn panel_alpha() -> u8 {
    (panel_opacity() * 255.0).round().clamp(0.0, 255.0) as u8
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Dark,
    #[allow(dead_code)]
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeColors {
    pub bg: Color32,
    pub surface: Color32,
    pub surface2: Color32,
    pub surface_hover: Color32,
    pub border: Color32,
    pub fg: Color32,
    pub fg_muted: Color32,
    pub fg_on_solid: Color32,
    pub accent: Color32,
    pub accent_fg: Color32,
    pub moon: Color32,
    pub moon_soft: Color32,
    pub ok: Color32,
    pub ok_bg: Color32,
    pub warn: Color32,
    pub warn_bg: Color32,
    pub danger: Color32,
    pub danger_bg: Color32,
    pub danger_solid: Color32,
    pub info: Color32,
    pub info_bg: Color32,
    pub map_halo: Color32,
    pub attitude_sky: Color32,
    pub attitude_ground: Color32,
    pub attitude_symbol: Color32,
    pub plot_alt: Color32,
    pub plot_speed: Color32,
    pub plot_climb: Color32,
    pub plot_roll: Color32,
    pub plot_pitch: Color32,
    pub plot_battery: Color32,
    pub plot_loss: Color32,
}

pub const DARK_COLORS: ThemeColors = ThemeColors {
    bg: Color32::from_rgb(0x07, 0x09, 0x0F),
    surface: Color32::from_rgb(0x0F, 0x13, 0x1C),
    surface2: Color32::from_rgb(0x17, 0x1C, 0x28),
    surface_hover: Color32::from_rgb(0x14, 0x19, 0x24),
    border: Color32::from_rgb(0x23, 0x2A, 0x3A),
    fg: Color32::from_rgb(0xE8, 0xEC, 0xF4),
    fg_muted: Color32::from_rgb(0x8B, 0x93, 0xA7),
    fg_on_solid: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    accent: Color32::from_rgb(0xF9, 0x73, 0x16),
    accent_fg: Color32::from_rgb(0x07, 0x09, 0x0F),
    moon: Color32::from_rgb(0xC9, 0xD6, 0xF2),
    moon_soft: Color32::from_rgba_premultiplied(20, 22, 25, 26),
    ok: Color32::from_rgb(0x4A, 0xDE, 0x80),
    ok_bg: Color32::from_rgb(0x09, 0x29, 0x17),
    warn: Color32::from_rgb(0xFB, 0xBF, 0x24),
    warn_bg: Color32::from_rgb(0x3B, 0x1F, 0x06),
    danger: Color32::from_rgb(0xF8, 0x71, 0x71),
    danger_bg: Color32::from_rgb(0x2A, 0x12, 0x15),
    danger_solid: Color32::from_rgb(0xDC, 0x26, 0x26),
    info: Color32::from_rgb(0xC9, 0xD6, 0xF2),
    info_bg: Color32::from_rgb(0x16, 0x1E, 0x30),
    map_halo: Color32::from_rgb(0x07, 0x09, 0x0F),
    attitude_sky: Color32::from_rgb(0x2A, 0x5F, 0x86),
    attitude_ground: Color32::from_rgb(0x6B, 0x4A, 0x26),
    attitude_symbol: Color32::from_rgb(0xFB, 0xBF, 0x24),
    plot_alt: Color32::from_rgb(0xF9, 0x73, 0x16),
    plot_speed: Color32::from_rgb(0x4A, 0xDE, 0x80),
    plot_climb: Color32::from_rgb(0xA7, 0x8B, 0xFA),
    plot_roll: Color32::from_rgb(0x8B, 0x93, 0xA7),
    plot_pitch: Color32::from_rgb(0xF4, 0x72, 0xB6),
    plot_battery: Color32::from_rgb(0xFB, 0xBF, 0x24),
    plot_loss: Color32::from_rgb(0xF8, 0x71, 0x71),
};

pub const LIGHT_COLORS: ThemeColors = ThemeColors {
    bg: Color32::from_rgb(0xEE, 0xF0, 0xF4),
    surface: Color32::from_rgb(0xFA, 0xFB, 0xFC),
    surface2: Color32::from_rgb(0xE6, 0xE9, 0xEF),
    surface_hover: Color32::from_rgb(0xF1, 0xF3, 0xF7),
    border: Color32::from_rgb(0xD5, 0xDA, 0xE3),
    fg: Color32::from_rgb(0x14, 0x18, 0x21),
    fg_muted: Color32::from_rgb(0x5A, 0x62, 0x75),
    fg_on_solid: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    accent: Color32::from_rgb(0xEA, 0x58, 0x0C),
    accent_fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    moon: Color32::from_rgb(0x4A, 0x5A, 0x80),
    moon_soft: Color32::from_rgba_premultiplied(8, 9, 13, 26),
    ok: Color32::from_rgb(0x15, 0x80, 0x3D),
    ok_bg: Color32::from_rgb(0xDC, 0xFC, 0xE7),
    warn: Color32::from_rgb(0xB4, 0x53, 0x09),
    warn_bg: Color32::from_rgb(0xFE, 0xF3, 0xC7),
    danger: Color32::from_rgb(0xB9, 0x1C, 0x1C),
    danger_bg: Color32::from_rgb(0xFE, 0xE2, 0xE2),
    danger_solid: Color32::from_rgb(0xB9, 0x1C, 0x1C),
    info: Color32::from_rgb(0x4A, 0x5A, 0x80),
    info_bg: Color32::from_rgb(0xE4, 0xE9, 0xF5),
    map_halo: Color32::from_rgb(0xFA, 0xFB, 0xFC),
    attitude_sky: Color32::from_rgb(0x2B, 0x6C, 0xB0),
    attitude_ground: Color32::from_rgb(0x7B, 0x58, 0x2F),
    attitude_symbol: Color32::from_rgb(0xB4, 0x53, 0x09),
    plot_alt: Color32::from_rgb(0xEA, 0x58, 0x0C),
    plot_speed: Color32::from_rgb(0x15, 0x80, 0x3D),
    plot_climb: Color32::from_rgb(0x6D, 0x28, 0xD9),
    plot_roll: Color32::from_rgb(0x5A, 0x62, 0x75),
    plot_pitch: Color32::from_rgb(0xBE, 0x18, 0x5D),
    plot_battery: Color32::from_rgb(0xB4, 0x53, 0x09),
    plot_loss: Color32::from_rgb(0xB9, 0x1C, 0x1C),
};

impl Theme {
    pub fn colors(&self) -> &'static ThemeColors {
        match self {
            Self::Dark => &DARK_COLORS,
            Self::Light => &LIGHT_COLORS,
        }
    }
}

fn lerp_channel(a: u8, b: u8, t: f32) -> u8 {
    let v = (a as f32) + ((b as f32) - (a as f32)) * t;
    v.round().clamp(0.0, 255.0) as u8
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let [ar, ag, ab, aa] = a.to_array();
    let [br, bg, bb, ba] = b.to_array();
    Color32::from_rgba_premultiplied(
        lerp_channel(ar, br, t),
        lerp_channel(ag, bg, t),
        lerp_channel(ab, bb, t),
        lerp_channel(aa, ba, t),
    )
}

/// Darkens or brightens a button fill color by ~8 % for press feedback while preserving alpha.
pub fn adjust_fill_press(fill: Color32) -> Color32 {
    let a = fill.a();
    if a == 0 {
        return fill;
    }
    let af = a as f32;
    let r = (fill.r() as f32 / af).clamp(0.0, 1.0);
    let g = (fill.g() as f32 / af).clamp(0.0, 1.0);
    let b = (fill.b() as f32 / af).clamp(0.0, 1.0);
    let luma = 0.299 * r + 0.587 * g + 0.114 * b;
    let target = if luma < 0.25 {
        Color32::from_rgba_unmultiplied(255, 255, 255, a)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, a)
    };
    lerp_color(fill, target, 0.08)
}

/// Linearly interpolates every color token between `a` and `b` (`t` clamped to `0.0..=1.0`).
pub fn lerp_colors(a: &ThemeColors, b: &ThemeColors, t: f32) -> ThemeColors {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    ThemeColors {
        bg: lerp_color(a.bg, b.bg, t),
        surface: lerp_color(a.surface, b.surface, t),
        surface2: lerp_color(a.surface2, b.surface2, t),
        surface_hover: lerp_color(a.surface_hover, b.surface_hover, t),
        border: lerp_color(a.border, b.border, t),
        fg: lerp_color(a.fg, b.fg, t),
        fg_muted: lerp_color(a.fg_muted, b.fg_muted, t),
        fg_on_solid: lerp_color(a.fg_on_solid, b.fg_on_solid, t),
        accent: lerp_color(a.accent, b.accent, t),
        accent_fg: lerp_color(a.accent_fg, b.accent_fg, t),
        moon: lerp_color(a.moon, b.moon, t),
        moon_soft: lerp_color(a.moon_soft, b.moon_soft, t),
        ok: lerp_color(a.ok, b.ok, t),
        ok_bg: lerp_color(a.ok_bg, b.ok_bg, t),
        warn: lerp_color(a.warn, b.warn, t),
        warn_bg: lerp_color(a.warn_bg, b.warn_bg, t),
        danger: lerp_color(a.danger, b.danger, t),
        danger_bg: lerp_color(a.danger_bg, b.danger_bg, t),
        danger_solid: lerp_color(a.danger_solid, b.danger_solid, t),
        info: lerp_color(a.info, b.info, t),
        info_bg: lerp_color(a.info_bg, b.info_bg, t),
        map_halo: lerp_color(a.map_halo, b.map_halo, t),
        attitude_sky: lerp_color(a.attitude_sky, b.attitude_sky, t),
        attitude_ground: lerp_color(a.attitude_ground, b.attitude_ground, t),
        attitude_symbol: lerp_color(a.attitude_symbol, b.attitude_symbol, t),
        plot_alt: lerp_color(a.plot_alt, b.plot_alt, t),
        plot_speed: lerp_color(a.plot_speed, b.plot_speed, t),
        plot_climb: lerp_color(a.plot_climb, b.plot_climb, t),
        plot_roll: lerp_color(a.plot_roll, b.plot_roll, t),
        plot_pitch: lerp_color(a.plot_pitch, b.plot_pitch, t),
        plot_battery: lerp_color(a.plot_battery, b.plot_battery, t),
        plot_loss: lerp_color(a.plot_loss, b.plot_loss, t),
    }
}

/// Applies egui visuals from an arbitrary [`ThemeColors`] palette (used both at startup and during theme transitions).
pub fn apply_colors(ctx: &egui::Context, colors: &ThemeColors, dark: bool) {
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.override_text_color = Some(colors.fg);
    visuals.panel_fill = colors.bg;
    visuals.window_fill = colors.surface;
    visuals.extreme_bg_color = colors.surface2;
    visuals.faint_bg_color = colors.surface2;

    let r6 = CornerRadius::same(6);
    let r10 = CornerRadius::same(10);
    visuals.window_corner_radius = r10;
    visuals.menu_corner_radius = r10;

    visuals.widgets.noninteractive.corner_radius = r6;
    visuals.widgets.noninteractive.bg_fill = colors.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.widgets.inactive.corner_radius = r6;
    visuals.widgets.inactive.bg_fill = colors.surface2;
    visuals.widgets.inactive.weak_bg_fill = colors.surface2;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.widgets.hovered.corner_radius = r6;
    visuals.widgets.hovered.bg_fill = colors.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = colors.surface_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.widgets.active.corner_radius = r6;
    visuals.widgets.active.bg_fill = colors.accent;
    visuals.widgets.active.weak_bg_fill = colors.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, colors.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, colors.accent_fg);

    visuals.widgets.open.corner_radius = r6;
    visuals.widgets.open.bg_fill = colors.surface_hover;
    visuals.widgets.open.weak_bg_fill = colors.surface_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.selection.bg_fill =
        Color32::from_rgba_unmultiplied(colors.moon.r(), colors.moon.g(), colors.moon.b(), 56);
    visuals.selection.stroke = Stroke::new(1.0_f32, colors.moon);
    visuals.hyperlink_color = colors.info;
    visuals.window_stroke = Stroke::new(1.0_f32, colors.border);

    let shadow_alpha = if dark { 40 } else { 18 };
    visuals.window_shadow = egui::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(shadow_alpha),
    };
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(shadow_alpha),
    };
    visuals.striped = false;

    let motion = !reduce_motion();
    visuals.widgets.hovered.expansion = if motion { 0.5 } else { 0.0 };
    visuals.widgets.active.expansion = if motion { -1.0 } else { 0.0 };

    ctx.set_visuals(visuals);
}

/// Synchronizes global egui animation timing and widget expansion with the reduce-motion flag.
pub fn sync_motion_style(ctx: &egui::Context, reduce: bool) {
    set_reduce_motion(reduce);
    let desired_anim = if reduce { 0.0 } else { 0.12 };
    let desired_hover_exp = if reduce { 0.0 } else { 0.5 };
    let desired_active_exp = if reduce { 0.0 } else { -1.0 };

    let s = ctx.style();
    let needs_update = (s.animation_time - desired_anim).abs() > 1e-4
        || (s.visuals.widgets.hovered.expansion - desired_hover_exp).abs() > 1e-4
        || (s.visuals.widgets.active.expansion - desired_active_exp).abs() > 1e-4;
    if needs_update {
        ctx.style_mut(|s| {
            s.animation_time = desired_anim;
            s.visuals.widgets.hovered.expansion = desired_hover_exp;
            s.visuals.widgets.active.expansion = desired_active_exp;
        });
    }
}

/// Applies theme styling, visuals, spacing, text styles, and loads bundled Plus Jakarta Sans and JetBrains Mono fonts.
pub fn apply(ctx: &egui::Context, theme: Theme) {
    // 1. Configure bundled Plus Jakarta Sans & JetBrains Mono fonts
    load_fonts(ctx);

    // 2. Configure egui Visuals
    apply_colors(ctx, theme.colors(), theme == Theme::Dark);

    // 3. Configure text sizes and styles (DESIGN.md v3: body 13, meta 11.5, title 18, value 16 mono, instrument 24 mono)
    let mut style = (*ctx.style()).clone();
    #[cfg(target_os = "android")]
    let (small_sz, body_sz, heading_sz, value_sz, instr_sz) = (12.5, 14.5, 19.5, 17.5, 26.0);
    #[cfg(not(target_os = "android"))]
    let (small_sz, body_sz, heading_sz, value_sz, instr_sz) = (11.5, 13.0, 18.0, 16.0, 24.0);

    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(small_sz, FontFamily::Proportional),
        ),
        (
            TextStyle::Body,
            FontId::new(body_sz, FontFamily::Proportional),
        ),
        (
            TextStyle::Button,
            FontId::new(body_sz, FontFamily::Proportional),
        ),
        (TextStyle::Heading, FontId::new(heading_sz, semibold())),
        (
            TextStyle::Monospace,
            FontId::new(body_sz, FontFamily::Monospace),
        ),
        (
            TextStyle::Name("Value".into()),
            FontId::new(value_sz, FontFamily::Monospace),
        ),
        (
            TextStyle::Name("Instrument".into()),
            FontId::new(instr_sz, FontFamily::Monospace),
        ),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    #[cfg(target_os = "android")]
    {
        style.spacing.button_padding = egui::vec2(14.0, 8.0);
        style.spacing.interact_size = egui::vec2(44.0, 44.0);
    }
    #[cfg(not(target_os = "android"))]
    {
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size = egui::vec2(40.0, 30.0);
    }
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;
    style.interaction.selectable_labels = false;
    style.animation_time = if reduce_motion() { 0.0 } else { 0.12 };

    ctx.set_style(style);
}

/// Font family for emphasised text (values, titles). egui's `.strong()` only changes colour,
/// so real weight comes from a semibold face.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Monospace font family (JetBrains Mono SemiBold).
#[allow(dead_code)]
pub fn mono() -> FontFamily {
    FontFamily::Monospace
}

/// Small / meta font: 11.5 px proportional (DESIGN.md v3).
pub fn font_meta() -> FontId {
    FontId::new(11.5, FontFamily::Proportional)
}

/// Body font: 13 px proportional (DESIGN.md v3).
pub fn font_body() -> FontId {
    FontId::new(13.0, FontFamily::Proportional)
}

/// Body semibold font: 13 px semibold (DESIGN.md v3).
pub fn font_body_semibold() -> FontId {
    FontId::new(13.0, semibold())
}

/// Card title font: 13 px semibold (used with `fg_muted` for calm hierarchy).
#[allow(dead_code)]
pub fn font_card_title() -> FontId {
    FontId::new(13.0, semibold())
}

/// Page title font: 18 px semibold (DESIGN.md v3).
#[allow(dead_code)]
pub fn font_page_title() -> FontId {
    FontId::new(18.0, semibold())
}

/// Value font: 16 px Monospace (JetBrains Mono) (DESIGN.md v3). Fixed-width digits prevent live number jitter.
pub fn font_value() -> FontId {
    FontId::new(16.0, FontFamily::Monospace)
}

/// Small value font for table numbers: 13 px Monospace (JetBrains Mono) (DESIGN.md v3).
#[allow(dead_code)]
pub fn font_value_small() -> FontId {
    FontId::new(13.0, FontFamily::Monospace)
}

/// Primary flight display instrument font: 24 px Monospace (JetBrains Mono) (DESIGN.md v3).
#[allow(dead_code)]
pub fn font_instrument() -> FontId {
    FontId::new(24.0, FontFamily::Monospace)
}

fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Icon font first so it is available as a fallback in every family.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    // Bundled Plus Jakarta Sans & JetBrains Mono fonts (OFL)
    fonts.font_data.insert(
        "plus-jakarta-sans".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/PlusJakartaSans-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "plus-jakarta-sans-semibold".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/PlusJakartaSans-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "jetbrains-mono".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono-SemiBold.ttf"
        ))),
    );

    // Proportional: plus-jakarta-sans first, then existing chain (phosphor + egui defaults)
    let existing_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut prop_chain = vec!["plus-jakarta-sans".to_owned()];
    prop_chain.extend(existing_prop.clone());
    fonts.families.insert(FontFamily::Proportional, prop_chain);

    // semibold: plus-jakarta-sans-semibold, plus-jakarta-sans, then proportional chain
    let mut semibold_chain = vec![
        "plus-jakarta-sans-semibold".to_owned(),
        "plus-jakarta-sans".to_owned(),
    ];
    semibold_chain.extend(existing_prop);
    fonts.families.insert(semibold(), semibold_chain);

    // Monospace: jetbrains-mono first, then egui's existing monospace chain
    let existing_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let mut mono_chain = vec!["jetbrains-mono".to_owned()];
    for f in existing_mono {
        if f != "jetbrains-mono" {
            mono_chain.push(f);
        }
    }
    fonts.families.insert(FontFamily::Monospace, mono_chain);

    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_theme_colors() {
        let dark = DARK_COLORS;
        assert_eq!(dark.bg, Color32::from_rgb(0x07, 0x09, 0x0F));
        assert_eq!(dark.surface, Color32::from_rgb(0x0F, 0x13, 0x1C));
        assert_eq!(dark.surface2, Color32::from_rgb(0x17, 0x1C, 0x28));
        assert_eq!(dark.surface_hover, Color32::from_rgb(0x14, 0x19, 0x24));
        assert_eq!(dark.border, Color32::from_rgb(0x23, 0x2A, 0x3A));
        assert_eq!(dark.fg, Color32::from_rgb(0xE8, 0xEC, 0xF4));
        assert_eq!(dark.fg_muted, Color32::from_rgb(0x8B, 0x93, 0xA7));
        assert_eq!(dark.accent, Color32::from_rgb(0xF9, 0x73, 0x16));
        assert_eq!(dark.accent_fg, Color32::from_rgb(0x07, 0x09, 0x0F));
        assert_eq!(dark.moon, Color32::from_rgb(0xC9, 0xD6, 0xF2));
        assert_eq!(
            dark.moon_soft,
            Color32::from_rgba_unmultiplied(0xC9, 0xD6, 0xF2, 26)
        );
        assert_eq!(dark.info, Color32::from_rgb(0xC9, 0xD6, 0xF2));

        let light = LIGHT_COLORS;
        assert_eq!(light.bg, Color32::from_rgb(0xEE, 0xF0, 0xF4));
        assert_eq!(light.surface, Color32::from_rgb(0xFA, 0xFB, 0xFC));
        assert_eq!(light.surface2, Color32::from_rgb(0xE6, 0xE9, 0xEF));
        assert_eq!(light.surface_hover, Color32::from_rgb(0xF1, 0xF3, 0xF7));
        assert_eq!(light.border, Color32::from_rgb(0xD5, 0xDA, 0xE3));
        assert_eq!(light.fg, Color32::from_rgb(0x14, 0x18, 0x21));
        assert_eq!(light.fg_muted, Color32::from_rgb(0x5A, 0x62, 0x75));
        assert_eq!(light.accent, Color32::from_rgb(0xEA, 0x58, 0x0C));
        assert_eq!(light.accent_fg, Color32::from_rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(light.moon, Color32::from_rgb(0x4A, 0x5A, 0x80));
        assert_eq!(
            light.moon_soft,
            Color32::from_rgba_unmultiplied(0x4A, 0x5A, 0x80, 26)
        );
        assert_eq!(light.info, Color32::from_rgb(0x4A, 0x5A, 0x80));
    }

    #[test]
    fn test_font_helpers() {
        assert_eq!(font_meta().size, 11.5);
        assert_eq!(font_meta().family, FontFamily::Proportional);

        assert_eq!(font_body().size, 13.0);
        assert_eq!(font_body().family, FontFamily::Proportional);

        assert_eq!(font_body_semibold().size, 13.0);
        assert_eq!(font_body_semibold().family, semibold());

        assert_eq!(font_card_title().size, 13.0);
        assert_eq!(font_card_title().family, semibold());

        assert_eq!(font_page_title().size, 18.0);
        assert_eq!(font_page_title().family, semibold());

        assert_eq!(font_value().size, 16.0);
        assert_eq!(font_value().family, FontFamily::Monospace);

        assert_eq!(font_value_small().size, 13.0);
        assert_eq!(font_value_small().family, FontFamily::Monospace);

        assert_eq!(font_instrument().size, 24.0);
        assert_eq!(font_instrument().family, FontFamily::Monospace);

        assert_eq!(mono(), FontFamily::Monospace);
    }

    #[test]
    fn test_lerp_colors() {
        let a = DARK_COLORS;
        let b = LIGHT_COLORS;

        assert_eq!(lerp_colors(&a, &b, 0.0), a);
        assert_eq!(lerp_colors(&a, &b, -0.5), a);
        assert_eq!(lerp_colors(&a, &b, 1.0), b);
        assert_eq!(lerp_colors(&a, &b, 1.5), b);

        let mid = lerp_colors(&a, &b, 0.5);
        assert_eq!(mid.bg, Color32::from_rgb(123, 125, 130));
        assert_eq!(mid.accent, Color32::from_rgb(242, 102, 17));
        assert_eq!(mid.moon, Color32::from_rgb(138, 152, 185));
        assert_eq!(mid.fg_on_solid, Color32::from_rgb(0xFF, 0xFF, 0xFF));
    }

    #[test]
    fn test_panel_opacity_store() {
        set_panel_opacity(0.78);
        assert!((panel_opacity() - 0.78).abs() < 1e-6);
        assert_eq!(panel_alpha(), 199);

        set_panel_opacity(0.10);
        assert!((panel_opacity() - MIN_PANEL_OPACITY).abs() < 1e-6);

        set_panel_opacity(1.80);
        assert!((panel_opacity() - MAX_PANEL_OPACITY).abs() < 1e-6);
        assert_eq!(panel_alpha(), 255);

        set_panel_opacity(f32::NAN);
        assert!((panel_opacity() - DEFAULT_PANEL_OPACITY).abs() < 1e-6);
    }

    #[test]
    fn test_easing_and_press_fill() {
        assert_eq!(ease_out_quint(-0.5), 0.0);
        assert_eq!(ease_out_quint(0.0), 0.0);
        assert!((ease_out_quint(0.5) - 0.96875).abs() < 1e-6);
        assert_eq!(ease_out_quint(1.0), 1.0);
        assert_eq!(ease_out_quint(1.5), 1.0);
        assert_eq!(ease_out_quint(f32::NAN), 0.0);
        assert!(ease_out_quint(0.25) > ease_out_cubic(0.25));

        let dark_press = adjust_fill_press(DARK_COLORS.surface2);
        assert!(dark_press.r() > DARK_COLORS.surface2.r());
        let accent_press = adjust_fill_press(DARK_COLORS.accent);
        assert!(accent_press.r() < DARK_COLORS.accent.r());
        assert_eq!(
            adjust_fill_press(Color32::TRANSPARENT),
            Color32::TRANSPARENT
        );
    }
}
