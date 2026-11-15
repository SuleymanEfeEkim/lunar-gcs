# 046 — Apply design system v2 across the screens + calibration buttons need a connection

Task 045 changed `theme.rs` and `widgets/shared.rs` (Plex fonts, graphite palette, ghost
secondary buttons, flat `section_card`, new `shared::callout`, `theme::font_value()` and
`font_instrument()` are now Plex Mono, new `theme::font_value_small()`). Read both files first
and `docs/design/DESIGN.md`. Now make every screen use them consistently.

## Files you may touch
- `crates/lunar-gcs/src/pages/*.rs`
- `crates/lunar-gcs/src/widgets/*.rs` except `shared.rs` and `map_view.rs`
- Not `theme.rs`, not any other crate.

## Changes
1. **Outlined warning boxes → callouts.** Every hand-made `egui::Frame` that draws a full
   1 px outline in `colors.warn` / `colors.danger` / `colors.info` / `colors.ok` around a message
   (e.g. setup "Firmware yükleme donanım bekliyor…", "Dikkat: Pervaneleri mutlaka sökün!",
   the parameters "Failsafe durumu bilinmiyor" box, similar boxes in plan, plugins, settings,
   login, confirm dialog) becomes `shared::callout(ui, colors, tone, icon, text)`.
   If a box contains buttons or several lines, keep a Frame but give it the callout look:
   tone bg fill, no outline, 3 px tone bar on the left (paint it with `ui.painter().rect_filled`
   on the frame response rect). Text inside is `colors.fg`, only the icon is tone colored.
   The propeller warning stays `BadgeTone::Danger`.
2. **Boxes inside boxes.** Where a page wraps groups in bordered frames with `colors.surface`
   fill + `colors.border` stroke just for grouping (setup step content panel, parameters toolbar
   frame, settings tab content, plugins cards list), drop the outline and fill and group with
   spacing and one thin divider instead. Keep frames that are real surfaces: floating windows,
   popups, the Fly screen overlays (instrument panel, tool strip, video PiP), dialogs, table rows.
3. **Numbers in mono.** Live numeric readouts use `theme::font_value()` / `font_instrument()` /
   `font_value_small()`: instrument panel values, top bar telemetry values (battery %, voltage,
   satellites, link quality), parameters table value column, analysis readouts, plan waypoint
   altitude/distance columns. Units stay in proportional 12 px `fg_muted` next to the number.
   Labels stay proportional.
4. **Filter chips → segmented text.** Parameters filter row ("Tümü (0)", "Değişenler (0)", …)
   and any similar chip rows: plain text items, active one in `fg` semibold with a 2 px `accent`
   underline, inactive `fg_muted`, no boxes. Same height as now.
5. **Top bar** (`widgets/top_bar.rs`): at 1024x600 the last telemetry item is cut off (a lone "("
   glyph shows before the port combo). Telemetry items get fixed-width slots (icon + value),
   left-aligned after the connection badge with 16 px gaps; items that do not fit are hidden
   from the right instead of being clipped. "—" when no data stays.
6. **Calibration buttons need a connection** (`pages/setup.rs`): every button that sends a command
   or param to the vehicle (compass start/accept/cancel, radio calibration start/save, level
   calibration, gyro, ESC calibration, motor test, flight-mode save, failsafe save, any other
   "Başlat"/"Kaydet"/"Yaz" on this page) is wrapped like the accel one:
   `ui.add_enabled(connected && <existing condition>, btn).on_disabled_hover_text("Önce araca bağlanın")`.
   Do not change what the buttons send.
7. Primary action per screen: only ONE `primary_button` visible per screen/step; others become
   `secondary_button`. Danger actions keep `danger_button`.

## Rules
- AGENTS.md rules. No unwrap/expect outside tests. Turkish UI text unchanged unless stated.
- Do not change any vehicle command, confirmation dialog logic, or safety check.
- Must fit 1024x600.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Done when
clippy clean, tests green; Claude's 1024x600 screenshots of all 7 pages show no outlined
warning boxes, no nested boxes, mono numbers, an uncut top bar, and disabled calibration
buttons when not connected.
