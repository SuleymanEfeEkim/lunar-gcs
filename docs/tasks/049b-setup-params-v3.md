# 049b — v3 sweep: Setup and Parameters pages

## Why
Bring Setup and Parameters to the v3 look from 048 (orange accent, soft cards, pills).
Screenshot review: Setup "İleri" button is old blue, step content is flat on the canvas;
Parameters table and toolbar float without cards, failsafe warning has the old left-bar style.
Looks only — no behavior change.

## Files you may touch
- `crates/lunar-gcs/src/pages/setup.rs`
- `crates/lunar-gcs/src/pages/parameters.rs`
Read first: `theme.rs`, `widgets/shared.rs`, `docs/design/DESIGN.md`. Do not edit them.
setup.rs is large: make small targeted edits; do not reformat or rewrite blocks you don't change.

## Changes
1. Buttons: every primary action (İleri, Başlat, Kaydet, Yaz…) = `primary_button` (accent);
   secondary = `secondary_button`; destructive = `danger_button`. No `info` color on buttons.
   Keep every `add_enabled(..)` condition and every click handler exactly as is.
2. Setup: step selector as a rounded `surface2` combo; the step body (title, subtitle,
   callouts, detected board, step widgets) inside one `card_frame` that scrolls; bottom nav
   bar (Geri / "Adım x/11" / İleri) on `bg` with İleri accent. Callouts use shared `callout`.
3. Parameters: header title + subtitle stays; failsafe warning = shared `callout`
   (danger tone, collapsible chevron kept); toolbar buttons pill/secondary; search as a
   `surface2` rounded input with icon; "Yaz (n)" = primary (accent) when n>0; filter tabs =
   shared `tab_bar` segmented pill with counts; the table inside `card_frame`, header row
   11.5 semibold `fg_muted`, rows 32 px, hover `surface_hover`, changed rows accent left
   marker + value in accent, values mono right-aligned.
4. Keep all Turkish strings exactly (UTF-8!). Never re-encode files.

## Rules
- AGENTS.md. No unwrap/expect. No change to calibration, param write, protection or safety
  logic; confirm dialogs unchanged. Must fit 1024x600.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative paths.
