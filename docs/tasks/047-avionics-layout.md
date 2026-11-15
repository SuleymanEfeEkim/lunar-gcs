# 047 — Avionics layout: annunciator top bar, docked panels, no floating cards

## Why
The user: new fonts/colors are fine but the app "still looks AI-made". The cause is layout,
not color: floating rounded cards with uniform padding, icon-over-label tiles, pill chips in the
top bar, a floating rounded alert card. Real avionics / EFB tools (think a glass-cockpit MFD)
are flush, docked, dense, ruled with thin lines, numbers dominate, labels are tiny.

Character: **glass-cockpit MFD — docked panels, hairline rules, tiny labels, big mono numbers.**

## Files you may touch
- `crates/lunar-gcs/src/widgets/top_bar.rs`
- `crates/lunar-gcs/src/widgets/nav_rail.rs`
- `crates/lunar-gcs/src/widgets/fly_tools.rs`, `tools_strip.rs`
- `crates/lunar-gcs/src/widgets/instrument_panel.rs`
- `crates/lunar-gcs/src/pages/fly.rs`
- `crates/lunar-gcs/src/app.rs` (only the alert banner placement and panel layout calls)
Read `theme.rs`, `widgets/shared.rs`, `docs/design/DESIGN.md` first. Do not edit them.

## Changes
1. **Top bar = annunciator strip.** Height 44. No chips/pills/rounded boxes for telemetry.
   Each item is a cell: tiny label on top (11 px proportional, `fg_muted`; labels: `MOD`, `ARM`,
   `BAT`, `GPS`, `EKF`, `LİNK`), value under it (15 px `theme::mono()` family, `fg`).
   Cells are separated by 1 px vertical `border` rules, 12 px horizontal padding, left-aligned.
   Warning/critical state: the whole cell gets the tone bg fill (no radius) and the value turns
   the tone color — no other decoration. Connection status at far left: an 8x8 square dot in the
   tone color + plain text ("Bağlı · korumasız"), no outlined pill. Right-side controls (port,
   baud, connect, notifications) stay but use `secondary_button`/`icon_button` looks, radius 2.
   Bottom edge: 1 px `border` rule. Must fit 1024 px; drop cells from the right when narrow.
2. **Nav rail.** Width 64. Item = 20 px icon + 11 px label below, no filled tile for the active
   item: active = 2 px `accent` bar on the left edge + icon/label in `fg`; inactive `fg_muted`;
   hover = `surface2` fill. 1 px right `border` rule.
3. **Fly action strip** flush to the left edge of the map: no gap, no outer radius, `surface`
   fill, 1 px right border; buttons 56 px tall, icon 20 + 11 px label, hairline dividers between
   groups. Disabled items stay `fg_muted` at reduced alpha.
4. **Instrument panel docked** to the bottom-right corner of the map: touches the right and bottom
   edges (no margin, no radius, no shadow), 1 px top + left `border`. Inside: no nested boxes
   around the attitude indicator and compass — separate them with a 1 px rule. Labels 11 px
   `fg_muted`, values `theme::font_instrument()` (mono) for the 4 big readouts, units 12 px muted.
   Keep the same size budget so it fits 1024x600.
5. **Alert banner**: not a floating rounded card. A full-width bar directly under the top bar
   (over the map, flush left/right), height 32, tone bg, 3 px tone bar on the left, icon in tone
   color, text `fg`, "Kapat" as a plain text button on the right. Same messages, same logic.
6. **Map type toggle (Uydu/Sokak)**: a small flush segmented control at the map's top-right
   corner, radius 0, 1 px border, active segment `surface2` + `fg`, inactive `fg_muted`.
7. **Video PiP** (`fly.rs`): docked to the bottom-left of the map next to the action strip, radius 0,
   1 px border; corner label in mono 11 px.
8. Radius everywhere in these files: 0 for docked things, 2 max for buttons.

## Rules
- AGENTS.md. No unwrap/expect. Do not change any command, confirmation or safety logic;
  arm/takeoff/land/RTL still go through the existing confirm/slide dialogs.
- Must fit 1024x600 (Claude checks with screenshots).
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Edit expressions in place; do not rewrite whole files.
