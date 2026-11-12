//! Theme tokens, visuals, and font configuration according to DESIGN.md.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Visuals};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Dark,
    #[allow(dead_code)]
    Light,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemeColors {
    pub bg: Color32,
    pub surface: Color32,
    pub surface2: Color32,
    pub border: Color32,
    pub fg: Color32,
    pub fg_muted: Color32,
    pub fg_on_solid: Color32,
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
    bg: Color32::from_rgb(0x0E, 0x11, 0x14),
    surface: Color32::from_rgb(0x16, 0x1A, 0x1E),
    surface2: Color32::from_rgb(0x1F, 0x24, 0x29),
    border: Color32::from_rgb(0x2F, 0x36, 0x3D),
    fg: Color32::from_rgb(0xE9, 0xED, 0xF0),
    fg_muted: Color32::from_rgb(0x98, 0xA2, 0xAD),
    fg_on_solid: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    ok: Color32::from_rgb(0x3D, 0xCB, 0x6C),
    ok_bg: Color32::from_rgb(0x12, 0x30, 0x1C),
    warn: Color32::from_rgb(0xF2, 0xB3, 0x3D),
    warn_bg: Color32::from_rgb(0x3A, 0x2C, 0x0E),
    danger: Color32::from_rgb(0xFF, 0x5A, 0x5F),
    danger_bg: Color32::from_rgb(0x3D, 0x14, 0x16),
    danger_solid: Color32::from_rgb(0xD7, 0x26, 0x2D),
    info: Color32::from_rgb(0x4F, 0xA3, 0xFF),
    info_bg: Color32::from_rgb(0x13, 0x25, 0x3D),
    map_halo: Color32::from_rgb(0x0E, 0x11, 0x14),
    attitude_sky: Color32::from_rgb(0x1F, 0x5C, 0x99),
    attitude_ground: Color32::from_rgb(0x66, 0x47, 0x24),
    attitude_symbol: Color32::from_rgb(0xF2, 0xB3, 0x3D),
    plot_alt: Color32::from_rgb(0x4F, 0xA3, 0xFF),
    plot_speed: Color32::from_rgb(0x3D, 0xCB, 0x6C),
    plot_climb: Color32::from_rgb(0xA7, 0x8B, 0xFA),
    plot_roll: Color32::from_rgb(0x94, 0xA3, 0xB8),
    plot_pitch: Color32::from_rgb(0xE8, 0x79, 0xF9),
    plot_battery: Color32::from_rgb(0xF2, 0xB3, 0x3D),
    plot_loss: Color32::from_rgb(0xFF, 0x5A, 0x5F),
};

pub const LIGHT_COLORS: ThemeColors = ThemeColors {
    bg: Color32::from_rgb(0xF2, 0xF3, 0xF5),
    surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    surface2: Color32::from_rgb(0xE9, 0xEC, 0xEF),
    border: Color32::from_rgb(0xBC, 0xC3, 0xCA),
    fg: Color32::from_rgb(0x0A, 0x0D, 0x10),
    fg_muted: Color32::from_rgb(0x4A, 0x54, 0x61),
    fg_on_solid: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    ok: Color32::from_rgb(0x0B, 0x7A, 0x2C),
    ok_bg: Color32::from_rgb(0xE1, 0xF3, 0xE6),
    warn: Color32::from_rgb(0x8A, 0x53, 0x00),
    warn_bg: Color32::from_rgb(0xFF, 0xEF, 0xCF),
    danger: Color32::from_rgb(0xB0, 0x12, 0x1A),
    danger_bg: Color32::from_rgb(0xFC, 0xE2, 0xE3),
    danger_solid: Color32::from_rgb(0xB0, 0x12, 0x1A),
    info: Color32::from_rgb(0x00, 0x55, 0xC0),
    info_bg: Color32::from_rgb(0xE1, 0xEB, 0xFA),
    map_halo: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    attitude_sky: Color32::from_rgb(0x2B, 0x6C, 0xB0),
    attitude_ground: Color32::from_rgb(0x7B, 0x58, 0x2F),
    attitude_symbol: Color32::from_rgb(0x8A, 0x53, 0x00),
    plot_alt: Color32::from_rgb(0x00, 0x55, 0xC0),
    plot_speed: Color32::from_rgb(0x0B, 0x7A, 0x2C),
    plot_climb: Color32::from_rgb(0x6D, 0x28, 0xD9),
    plot_roll: Color32::from_rgb(0x47, 0x55, 0x69),
    plot_pitch: Color32::from_rgb(0x93, 0x33, 0xEA),
    plot_battery: Color32::from_rgb(0x8A, 0x53, 0x00),
    plot_loss: Color32::from_rgb(0xB0, 0x12, 0x1A),
};

impl Theme {
    pub fn colors(&self) -> &'static ThemeColors {
        match self {
            Self::Dark => &DARK_COLORS,
            Self::Light => &LIGHT_COLORS,
        }
    }
}

/// Applies theme styling, visuals, spacing, text styles, and loads system Segoe UI fonts if present.
pub fn apply(ctx: &egui::Context, theme: Theme) {
    let colors = theme.colors();

    // 1. Configure system font for Turkish characters if present
    load_system_fonts(ctx);

    // 2. Configure egui Visuals
    let mut visuals = match theme {
        Theme::Dark => Visuals::dark(),
        Theme::Light => Visuals::light(),
    };

    visuals.override_text_color = Some(colors.fg);
    visuals.panel_fill = colors.surface;
    visuals.window_fill = colors.surface;
    visuals.extreme_bg_color = colors.bg;
    visuals.faint_bg_color = colors.surface2;

    let r4 = CornerRadius::same(4);
    visuals.window_corner_radius = r4;
    visuals.menu_corner_radius = r4;

    visuals.widgets.noninteractive.corner_radius = r4;
    visuals.widgets.noninteractive.bg_fill = colors.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.widgets.inactive.corner_radius = r4;
    visuals.widgets.inactive.bg_fill = colors.surface2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.widgets.hovered.corner_radius = r4;
    visuals.widgets.hovered.bg_fill = colors.surface2;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, colors.fg_muted);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.widgets.active.corner_radius = r4;
    visuals.widgets.active.bg_fill = colors.info_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, colors.info);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, colors.info);

    visuals.widgets.open.corner_radius = r4;
    visuals.widgets.open.bg_fill = colors.surface2;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.selection.bg_fill = colors.info_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, colors.info);
    visuals.hyperlink_color = colors.info;
    visuals.window_stroke = Stroke::new(1.0_f32, colors.border);
    // One depth strategy (DESIGN.md §4): borders, plus one soft shadow for floating blocks.
    visuals.window_shadow = egui::Shadow {
        offset: [0, 2],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(90),
    };
    visuals.popup_shadow = visuals.window_shadow;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.striped = false;

    ctx.set_visuals(visuals);

    // 3. Configure text sizes and styles (DESIGN.md: body 14, value 18, instrument 28, small 12)
    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Heading,
            FontId::new(18.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(14.0, FontFamily::Monospace),
        ),
        (
            TextStyle::Name("Value".into()),
            FontId::new(18.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Name("Instrument".into()),
            FontId::new(28.0, FontFamily::Proportional),
        ),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.interact_size = egui::vec2(40.0, 32.0);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;
    style.interaction.selectable_labels = false;

    ctx.set_style(style);
}

/// Font family for emphasised text (values, titles). egui's `.strong()` only changes colour,
/// so real weight comes from a semibold face when the system has one.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Small / meta font: 12 px proportional (DESIGN.md).
pub fn font_meta() -> FontId {
    FontId::new(12.0, FontFamily::Proportional)
}

/// Body font: 14 px proportional (DESIGN.md).
pub fn font_body() -> FontId {
    FontId::new(14.0, FontFamily::Proportional)
}

/// Body semibold font: 14 px semibold (DESIGN.md).
pub fn font_body_semibold() -> FontId {
    FontId::new(14.0, semibold())
}

/// Value font: 18 px semibold (DESIGN.md).
pub fn font_value() -> FontId {
    FontId::new(18.0, semibold())
}

/// Page title font: 20 px semibold (DESIGN.md).
#[allow(dead_code)]
pub fn font_page_title() -> FontId {
    FontId::new(20.0, semibold())
}

/// Primary flight display instrument font: 28 px semibold (DESIGN.md).
#[allow(dead_code)]
pub fn font_instrument() -> FontId {
    FontId::new(28.0, semibold())
}

fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Icon font first so it is available as a fallback in every family.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    // UI text face (Turkish glyphs); egui's bundled font stays as the fallback elsewhere.
    for (name, path) in [
        ("ui-regular", "C:\\Windows\\Fonts\\segoeui.ttf"),
        ("ui-semibold", "C:\\Windows\\Fonts\\seguisb.ttf"),
    ] {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(egui::FontData::from_owned(data)));
        }
    }

    let proportional: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    if fonts.font_data.contains_key("ui-regular")
        && let Some(family) = fonts.families.get_mut(&FontFamily::Proportional)
    {
        family.insert(0, "ui-regular".to_owned());
    }

    // "semibold" = semibold face (if present) followed by the normal proportional chain
    // (which includes the icon font and the bundled fallback).
    let mut semibold_chain = Vec::new();
    if fonts.font_data.contains_key("ui-semibold") {
        semibold_chain.push("ui-semibold".to_owned());
    }
    if fonts.font_data.contains_key("ui-regular") {
        semibold_chain.push("ui-regular".to_owned());
    }
    semibold_chain.extend(proportional);
    fonts.families.insert(semibold(), semibold_chain);

    ctx.set_fonts(fonts);
}
