# 049 — v3 follow-up: compact KPI strip off the fly page, plan page like fly, vehicle card fix

## Why
048 brought the reference look (orange accent, soft cards, pill nav, KPI strip, fly cards).
Screenshot review at 1024x600 found: the 6-card KPI strip eats ~90 px on every page; the plan
page still uses the old outlined toolbar and old blue map overlay buttons; the fly vehicle
card's bottom border is clipped by its scroll area. Functionality must not change.

## Files you may touch
- `crates/lunar-gcs/src/app.rs` (only the `render_kpi_strip` call: pass a compact flag)
- `crates/lunar-gcs/src/widgets/top_bar.rs` (KPI strip only)
- `crates/lunar-gcs/src/pages/fly.rs`, `crates/lunar-gcs/src/widgets/fly_tools.rs` (vehicle card only)
- `crates/lunar-gcs/src/pages/plan.rs`
- `crates/lunar-gcs/src/widgets/map_view.rs` (overlay controls only)
Read first: `theme.rs`, `widgets/shared.rs` (card_frame, float_card_frame, primary/secondary
buttons, tab_bar, status_badge), `docs/design/DESIGN.md`. Do not edit them.

## Changes
1. **Compact KPI strip** on every page except Fly: `render_kpi_strip(..., compact: bool)`;
   app.rs passes `compact = current_page != Page::Fly`. Compact = same 6 cards, same data,
   same tones and tooltips, but one line each: label (11.5 fg_muted) then value (mono 13, tone
   colored when warn/danger) side by side, card radius 10, inner margin 10x6, height ~32, no
   icon tile, no sub line. Fly page keeps the current full strip.
2. **Vehicle card clipping** (fly): the frame must not be cut. Draw the card frame outside;
   inside it only the action-button grid scrolls when the map is short
   (max height = map height − 72 − header/facts height, min 80). Same actions, same order.
3. **Plan page**
   - Toolbar: mission tabs (Görev / Geofence / Rally) as the shared segmented `tab_bar` pill;
     "Varsayılan irtifa" field as a `surface2` rounded input; Aç/Kaydet as `secondary_button`;
     İndir / Yükle: Yükle = `primary_button` (accent), İndir = secondary; Temizle =
     `danger_button`. Disabled states and every callback exactly as now.
   - Summary/waypoint list on the left inside `card_frame` (title 14 semibold, meta mono).
   - Map inside a `card_frame` with radius-10 clip, like the fly page. Overlay controls use the
     same floating style as fly: bottom-left rounded group [− | + | Ortala] and the
     Uydu/Sokak segmented control (active = accent fill). Remove the old blue "Aracı göster"
     and top-right map toggle (Ortala replaces "Aracı göster" — it must do the same thing).
   - Waypoint markers: dark circle with white number (mono), path accent dashed; selected
     waypoint ring accent.
4. No `info` (blue) color for buttons or selection anywhere in these files; accent instead.

## Rules
- AGENTS.md. No unwrap/expect. No change to mission upload/download/geofence/rally logic or
  any vehicle command. No fake data.
- Must fit 1024x600.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative paths.
- Edit in place; do not rewrite whole files.
