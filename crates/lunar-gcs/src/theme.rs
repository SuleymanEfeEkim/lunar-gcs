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
    pub accent: Color32,
    pub accent_fg: Color32,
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
    bg: Color32::from_rgb(0x0F, 0x12, 0x11),
    surface: Color32::from_rgb(0x15, 0x19, 0x17),
    surface2: Color32::from_rgb(0x1C, 0x21, 0x1F),
    border: Color32::from_rgb(0x2A, 0x30, 0x2D),
    fg: Color32::from_rgb(0xE4, 0xE7, 0xE2),
    fg_muted: Color32::from_rgb(0x94, 0x9C, 0x96),
    fg_on_solid: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    accent: Color32::from_rgb(0x57, 0xC7, 0xD4),
    accent_fg: Color32::from_rgb(0x07, 0x19, 0x1C),
    ok: Color32::from_rgb(0x45, 0xCC, 0x7E),
    ok_bg: Color32::from_rgb(0x11, 0x2A, 0x1C),
    warn: Color32::from_rgb(0xF0, 0xB4, 0x3C),
    warn_bg: Color32::from_rgb(0x33, 0x27, 0x0E),
    danger: Color32::from_rgb(0xFF, 0x5B, 0x57),
    danger_bg: Color32::from_rgb(0x36, 0x16, 0x15),
    danger_solid: Color32::from_rgb(0xC4, 0x2F, 0x2B),
    info: Color32::from_rgb(0x57, 0xC7, 0xD4),
    info_bg: Color32::from_rgb(0x11, 0x27, 0x2A),
    map_halo: Color32::from_rgb(0x0F, 0x12, 0x11),
    attitude_sky: Color32::from_rgb(0x2A, 0x5F, 0x86),
    attitude_ground: Color32::from_rgb(0x6B, 0x4A, 0x26),
    attitude_symbol: Color32::from_rgb(0xF0, 0xB4, 0x3C),
    plot_alt: Color32::from_rgb(0x57, 0xC7, 0xD4),
    plot_speed: Color32::from_rgb(0x45, 0xCC, 0x7E),
    plot_climb: Color32::from_rgb(0xC9, 0xA0, 0xFF),
    plot_roll: Color32::from_rgb(0xA3, 0xAC, 0xA5),
    plot_pitch: Color32::from_rgb(0xE8, 0x79, 0xF9),
    plot_battery: Color32::from_rgb(0xF0, 0xB4, 0x3C),
    plot_loss: Color32::from_rgb(0xFF, 0x5B, 0x57),
};

pub const LIGHT_COLORS: ThemeColors = ThemeColors {
    bg: Color32::from_rgb(0xF1, 0xF2, 0xEF),
    surface: Color32::from_rgb(0xFA, 0xFA, 0xF8),
    surface2: Color32::from_rgb(0xE7, 0xE9, 0xE5),
    border: Color32::from_rgb(0xC5, 0xCA, 0xC4),
    fg: Color32::from_rgb(0x12, 0x15, 0x13),
    fg_muted: Color32::from_rgb(0x4B, 0x53, 0x4D),
    fg_on_solid: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    accent: Color32::from_rgb(0x00, 0x70, 0x7D),
    accent_fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    ok: Color32::from_rgb(0x0B, 0x7A, 0x3A),
    ok_bg: Color32::from_rgb(0xE0, 0xF2, 0xE6),
    warn: Color32::from_rgb(0x8A, 0x53, 0x00),
    warn_bg: Color32::from_rgb(0xFB, 0xEF, 0xD2),
    danger: Color32::from_rgb(0xB0, 0x12, 0x1A),
    danger_bg: Color32::from_rgb(0xFB, 0xE3, 0xE2),
    danger_solid: Color32::from_rgb(0xB0, 0x12, 0x1A),
    info: Color32::from_rgb(0x00, 0x70, 0x7D),
    info_bg: Color32::from_rgb(0xDD, 0xEF, 0xF1),
    map_halo: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    attitude_sky: Color32::from_rgb(0x2B, 0x6C, 0xB0),
    attitude_ground: Color32::from_rgb(0x7B, 0x58, 0x2F),
    attitude_symbol: Color32::from_rgb(0x8A, 0x53, 0x00),
    plot_alt: Color32::from_rgb(0x00, 0x70, 0x7D),
    plot_speed: Color32::from_rgb(0x0B, 0x7A, 0x3A),
    plot_climb: Color32::from_rgb(0x6D, 0x28, 0xD9),
    plot_roll: Color32::from_rgb(0x4B, 0x53, 0x4D),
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

/// Applies theme styling, visuals, spacing, text styles, and loads bundled IBM Plex fonts.
pub fn apply(ctx: &egui::Context, theme: Theme) {
    let colors = theme.colors();

    // 1. Configure bundled IBM Plex fonts
    load_fonts(ctx);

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

    let r3 = CornerRadius::same(3);
    let r4 = CornerRadius::same(4);
    visuals.window_corner_radius = r4;
    visuals.menu_corner_radius = r4;

    visuals.widgets.noninteractive.corner_radius = r3;
    visuals.widgets.noninteractive.bg_fill = colors.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.widgets.inactive.corner_radius = r3;
    visuals.widgets.inactive.bg_fill = colors.surface;
    visuals.widgets.inactive.weak_bg_fill = colors.surface;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.widgets.hovered.corner_radius = r3;
    visuals.widgets.hovered.bg_fill = colors.surface2;
    visuals.widgets.hovered.weak_bg_fill = colors.surface2;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, colors.fg_muted);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.widgets.active.corner_radius = r3;
    visuals.widgets.active.bg_fill = colors.info_bg;
    visuals.widgets.active.weak_bg_fill = colors.info_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, colors.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, colors.accent);

    visuals.widgets.open.corner_radius = r3;
    visuals.widgets.open.bg_fill = colors.surface2;
    visuals.widgets.open.weak_bg_fill = colors.surface2;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, colors.fg_muted);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, colors.fg);

    visuals.selection.bg_fill = colors.info_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, colors.accent);
    visuals.hyperlink_color = colors.accent;
    visuals.window_stroke = Stroke::new(1.0_f32, colors.border);

    // One depth strategy (DESIGN.md §4): borders instead of heavy shadows.
    visuals.window_shadow = egui::Shadow {
        offset: [0, 0],
        blur: 0,
        spread: 0,
        color: Color32::TRANSPARENT,
    };
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(60),
    };
    visuals.striped = false;

    ctx.set_visuals(visuals);

    // 3. Configure text sizes and styles (DESIGN.md: body 14, value 18 mono, instrument 28 mono, small 12)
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
        (TextStyle::Heading, FontId::new(18.0, semibold())),
        (
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        ),
        (
            TextStyle::Name("Value".into()),
            FontId::new(18.0, FontFamily::Monospace),
        ),
        (
            TextStyle::Name("Instrument".into()),
            FontId::new(28.0, FontFamily::Monospace),
        ),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size = egui::vec2(40.0, 30.0);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;
    style.interaction.selectable_labels = false;

    ctx.set_style(style);
}

/// Font family for emphasised text (values, titles). egui's `.strong()` only changes colour,
/// so real weight comes from a semibold face.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Monospace font family (Plex Mono).
#[allow(dead_code)]
pub fn mono() -> FontFamily {
    FontFamily::Monospace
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

/// Page title font: 20 px semibold (DESIGN.md).
#[allow(dead_code)]
pub fn font_page_title() -> FontId {
    FontId::new(20.0, semibold())
}

/// Value font: 18 px Monospace (Plex Mono) (DESIGN.md). Fixed-width digits prevent live number jitter.
pub fn font_value() -> FontId {
    FontId::new(18.0, FontFamily::Monospace)
}

/// Small value font for table numbers: 14 px Monospace (Plex Mono) (DESIGN.md).
#[allow(dead_code)]
pub fn font_value_small() -> FontId {
    FontId::new(14.0, FontFamily::Monospace)
}

/// Primary flight display instrument font: 28 px Monospace (Plex Mono) (DESIGN.md).
#[allow(dead_code)]
pub fn font_instrument() -> FontId {
    FontId::new(28.0, FontFamily::Monospace)
}

fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Icon font first so it is available as a fallback in every family.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    // Bundled IBM Plex fonts (OFL 1.1)
    fonts.font_data.insert(
        "plex-sans".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexSans-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "plex-sans-semibold".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexSans-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "plex-mono".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexMono-Medium.ttf"
        ))),
    );

    // Proportional: plex-sans first, then existing chain (phosphor + egui defaults)
    let existing_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut prop_chain = vec!["plex-sans".to_owned()];
    prop_chain.extend(existing_prop.clone());
    fonts.families.insert(FontFamily::Proportional, prop_chain);

    // semibold: plex-sans-semibold, plex-sans, then proportional chain
    let mut semibold_chain = vec!["plex-sans-semibold".to_owned(), "plex-sans".to_owned()];
    semibold_chain.extend(existing_prop);
    fonts.families.insert(semibold(), semibold_chain);

    // Monospace: plex-mono first, then egui's existing monospace chain, then phosphor
    let existing_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let mut mono_chain = vec!["plex-mono".to_owned()];
    for f in existing_mono {
        if f != "plex-mono" {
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
        assert_eq!(dark.accent, Color32::from_rgb(0x57, 0xC7, 0xD4));
        assert_eq!(dark.accent_fg, Color32::from_rgb(0x07, 0x19, 0x1C));
        assert_eq!(dark.info, dark.accent);

        let light = LIGHT_COLORS;
        assert_eq!(light.accent, Color32::from_rgb(0x00, 0x70, 0x7D));
        assert_eq!(light.accent_fg, Color32::from_rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(light.info, light.accent);
    }

    #[test]
    fn test_font_helpers() {
        assert_eq!(font_meta().size, 12.0);
        assert_eq!(font_meta().family, FontFamily::Proportional);

        assert_eq!(font_body().size, 14.0);
        assert_eq!(font_body().family, FontFamily::Proportional);

        assert_eq!(font_body_semibold().size, 14.0);
        assert_eq!(font_body_semibold().family, semibold());

        assert_eq!(font_page_title().size, 20.0);
        assert_eq!(font_page_title().family, semibold());

        assert_eq!(font_value().size, 18.0);
        assert_eq!(font_value().family, FontFamily::Monospace);

        assert_eq!(font_value_small().size, 14.0);
        assert_eq!(font_value_small().family, FontFamily::Monospace);

        assert_eq!(font_instrument().size, 28.0);
        assert_eq!(font_instrument().family, FontFamily::Monospace);

        assert_eq!(mono(), FontFamily::Monospace);
    }
}
