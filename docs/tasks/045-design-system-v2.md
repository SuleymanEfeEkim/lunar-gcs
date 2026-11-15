# 045 — Design system v2: bundled IBM Plex fonts, avionics palette, quieter widgets

## Goal
The user says the fonts look bad and the theme "looks AI-made". Replace the system
Segoe UI loading with bundled IBM Plex fonts and retune the tokens and shared widgets
so the app reads like an avionics tool, not a generic slate+blue dashboard.

Character sentence: **calm, precise, avionics instrument — graphite surfaces, one cyan
accent, numbers in a mono face, borders instead of shadows, few boxes.**

## Files you may touch
- `crates/lunar-gcs/src/theme.rs`
- `crates/lunar-gcs/src/widgets/shared.rs`
- `docs/design/DESIGN.md` (update sections 1–4 to match this file)
- Font files are ALREADY in `crates/lunar-gcs/assets/fonts/` (do not add or change them):
  `IBMPlexSans-Regular.ttf`, `IBMPlexSans-SemiBold.ttf`, `IBMPlexMono-Medium.ttf`, `LICENSE.txt` (OFL 1.1).

## 1. Fonts (theme.rs)
- Delete the `C:\Windows\Fonts\...` loading. Embed with
  `include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf")` etc. and
  `egui::FontData::from_static(..)`. Rename `load_system_fonts` to `load_fonts`.
- Keep `egui_phosphor::add_to_fonts` (icons) as before.
- Families:
  - `Proportional`: `plex-sans` first, then the existing chain (phosphor + egui defaults).
  - `semibold()` (`FontFamily::Name("semibold")`): `plex-sans-semibold`, `plex-sans`, then the proportional chain.
  - `Monospace`: `plex-mono` first, then egui's existing monospace chain, then phosphor.
  - New `pub fn mono() -> FontFamily { FontFamily::Monospace }`.
- Font helpers: `font_meta()` 12 Proportional, `font_body()` 14 Proportional,
  `font_body_semibold()` 14 semibold, `font_page_title()` 20 semibold (remove its `allow(dead_code)` only if it is used),
  **`font_value()` = 18 Monospace (Plex Mono)**, **`font_instrument()` = 28 Monospace**,
  new `pub fn font_value_small() -> FontId` = 14 Monospace (for table numbers).
  Plex Mono gives fixed-width digits so live numbers no longer jitter.
- Text styles: Small 12, Body 14, Button 14, Heading 18 semibold family, Monospace 13 Monospace,
  "Value" 18 Monospace, "Instrument" 28 Monospace.

## 2. Colors (theme.rs)
Add two fields to `ThemeColors`: `accent: Color32` and `accent_fg: Color32` (text on an accent fill).
`info` stays (used for info badges/selection) and equals the accent.

Dark ("graphite"):
bg 0F1211, surface 151917, surface2 1C211F, border 2A302D, fg E4E7E2, fg_muted 949C96,
fg_on_solid FFFFFF, accent 57C7D4, accent_fg 07191C,
ok 45CC7E, ok_bg 112A1C, warn F0B43C, warn_bg 33270E, danger FF5B57, danger_bg 361615, danger_solid C42F2B,
info 57C7D4, info_bg 11272A, map_halo 0F1211,
attitude_sky 2A5F86, attitude_ground 6B4A26, attitude_symbol F0B43C,
plot_alt 57C7D4, plot_speed 45CC7E, plot_climb C9A0FF, plot_roll A3ACA5, plot_pitch E879F9, plot_battery F0B43C, plot_loss FF5B57.

Light ("paper"):
bg F1F2EF, surface FAFAF8, surface2 E7E9E5, border C5CAC4, fg 121513, fg_muted 4B534D,
fg_on_solid FFFFFF, accent 00707D, accent_fg FFFFFF,
ok 0B7A3A, ok_bg E0F2E6, warn 8A5300, warn_bg FBEFD2, danger B0121A, danger_bg FBE3E2, danger_solid B0121A,
info 00707D, info_bg DDEFF1, map_halo FFFFFF,
attitude_sky 2B6CB0, attitude_ground 7B582F, attitude_symbol 8A5300,
plot_alt 00707D, plot_speed 0B7A3A, plot_climb 6D28D9, plot_roll 4B534D, plot_pitch 9333EA, plot_battery 8A5300, plot_loss B0121A.

## 3. Visuals (theme.rs `apply`)
- One radius strategy: controls (buttons, inputs, combo boxes) radius 3; windows/menus radius 4.
- One depth strategy: borders. `window_shadow` = NONE-like (offset 0, blur 0, alpha 0);
  `popup_shadow` = offset [0,2], blur 6, alpha 60 (menus only need a hint).
- Widgets: `inactive.bg_fill` and `inactive.weak_bg_fill` = surface (ghost look, not grey blocks),
  stroke border; `hovered` bg surface2, stroke fg_muted; `active` bg accent at low alpha
  (`info_bg`), stroke accent; `open` like hovered.
- `selection.bg_fill` = info_bg, `selection.stroke` = accent. `hyperlink_color` = accent.
- Spacing: item_spacing (8, 6), button_padding (12, 6), interact_size (40, 30). Keep the rest.

## 4. Shared widgets (shared.rs) — keep every public signature, change looks only
- `primary_button`: fill `accent`, text `accent_fg`, semibold, radius 3, min height 32.
- `secondary_button`: **no fill** (transparent), 1 px `border` stroke, text `fg`, radius 3, min height 32.
- `danger_button`: fill `danger_solid`, text `fg_on_solid`, radius 3, min height 32.
- `icon_button`: transparent fill, 1 px `border` stroke, 32x32, radius 3.
- `status_badge`: radius 2, height 20, tone bg, no outline stroke.
- `section_card`: **not a boxed card any more**. Draw: optional title (14 semibold, `fg`), 6 px gap,
  1 px `border` divider across the width, 10 px gap, then contents; 0 fill, 0 stroke, 0 inner margin,
  and 20 px space after the section. Grouping by spacing and thin dividers, not boxes.
- `tab_bar`: keep the 2 px accent underline for the active tab; inactive tabs plain muted text, no fill.
- NEW `pub fn callout(ui: &mut Ui, colors: &ThemeColors, tone: BadgeTone, icon: &str, text: &str)`:
  full available width, fill = tone bg, **no outline**, a 3 px solid bar in the tone color on the
  left edge, inner margin (12, 8), icon in the tone color, text in `fg` (body 14, wraps). Radius 2.
  It replaces the outlined yellow/red boxes in a later task (046) — just add it now.
- `empty_state`: unchanged except the title uses `font_body_semibold()` instead of `font_value()`
  (value font is mono now).

## Rules
- AGENTS.md rules. No unwrap/expect outside tests. Do not touch any other file.
- Everything must still compile: other files call these helpers with the same signatures,
  and they use `colors.info` etc. — keep all existing fields.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Done when
clippy clean, tests green; screenshots (taken by Claude) show Plex fonts, graphite palette,
ghost secondary buttons, and no boxed section cards.
