# 048c — Fly page like the reference: map card, floating vehicle card, right avionics column

## Why
Third step of the v3 redesign (048 palette/helpers, 048b shell). The reference fly screen:
the map lives inside a rounded card; a floating "Araç" card over the map's top-left holds
vehicle facts and the flight action buttons in a 2-column grid; map controls float bottom-left
as small rounded groups; instruments live in a right column of cards. Same functions and
same safety flow — only layout and looks change.

## Files you may touch
- `crates/lunar-gcs/src/pages/fly.rs`
- `crates/lunar-gcs/src/widgets/fly_tools.rs`, `widgets/tools_strip.rs`
- `crates/lunar-gcs/src/widgets/instrument_panel.rs`
- `crates/lunar-gcs/src/widgets/map_view.rs` (overlay controls/colors only; no projection,
  tile or click-handling changes)
Read first: `theme.rs`, `widgets/shared.rs` (`card_frame`, `float_card_frame`, buttons),
`docs/design/DESIGN.md`. Do not edit them.

## Changes
1. **Layout**: content area split into map card (left, flexible) and right column (width 272;
   240 when window < 1200 px). 8 px gap.
2. **Map card**: `card_frame` with 6 px inner margin; map clipped to a radius-10 rect inside.
3. **Floating vehicle card** (`float_card_frame`, top-left of the map, 12 px inset, width 240):
   - Header row: accent icon + "Araç" 14 semibold, right: system id in mono ("#1"), 1 px
     divider under it.
   - 2-col facts: Profil, Durum (Arm/Disarm colored), and full-width "Konum" lat/lon in mono
     — real values, "—" when unknown.
   - Then the existing fly actions (the ones in `render_fly_tools_strip`: arm/disarm, takeoff,
     land, RTL, mode, mission start/pause, etc.) as a 2-column grid of buttons, height 32,
     radius 6, icon + label. Primary action (Arm) = accent fill; others `surface2`; disabled =
     faded. Each button must emit exactly the same `FlyToolAction` as today; the existing
     confirm/slide dialogs still run. Remove the old left action strip.
   - Card collapsible via a small chevron in the header (state in the page struct) so the map
     is usable on 1024x600.
4. **Map controls** bottom-left, floating rounded (radius 10) `surface`-at-94 % groups with 1 px
   border: [− | + | Ortala] group, the Uydu/Sokak segmented control (active = accent fill), and
   a scale/info chip in mono if that info already exists. Attribution stays bottom-right as a
   small rounded chip. Remove any duplicate controls this replaces.
5. **Right column** — instrument panel content split into cards (`card_frame`, title 14
   semibold, meta right in mono 11.5):
   - "Uçuş Göstergesi": attitude indicator + compass + the 4 big readouts (same data).
   - "Sistem Sağlığı": EKF/GPS/battery/link rows as label + mono value + small pill status,
     using the existing health levels.
   - "Mesajlar": last 5 STATUSTEXT/alert lines (real, from the existing message store),
     mono time stamp, tone dot. "Tümü" link opens the existing messages window.
   Column scrolls vertically if it doesn't fit.
6. **Video PiP** (if shown): rounded radius 10 card floating bottom-right of the map.
7. **UAV marker**: accent-colored arrow with white outline; mission path in accent dashed.

## Rules
- AGENTS.md. No unwrap/expect. Do not change any command, confirmation or safety logic;
  arm/takeoff/land/RTL still go through the existing confirm/slide dialogs. No fake data.
- Must fit 1024x600 (Claude checks with screenshots).
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.
- Edit in place; do not rewrite whole files.
