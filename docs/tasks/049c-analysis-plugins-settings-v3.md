# 049c — v3 sweep: Analysis, Plugins, Settings pages and dialogs

## Why
Finish the v3 look from 048 on the remaining pages. Screenshot review: Settings left menu
active item is old blue; Analysis tabs/table and Plugins lists sit flat on the canvas.
Looks only — no behavior change.

## Files you may touch
- `crates/lunar-gcs/src/pages/analysis.rs`, `pages/plugins.rs`, `pages/settings.rs`
- `crates/lunar-gcs/src/widgets/confirm_dialog.rs`, `widgets/messages_window.rs`,
  `widgets/mode_menu.rs`, `widgets/login_screen.rs`, `widgets/remote_access.rs`
Read first: `theme.rs`, `widgets/shared.rs`, `docs/design/DESIGN.md`. Do not edit them.

## Changes
1. Buttons via shared helpers: primary = accent, secondary, danger. No `info` blue on buttons,
   selections or active items anywhere in these files.
2. Analysis: sub-tabs as shared `tab_bar` pill; search input `surface2` rounded; tables and
   plots inside `card_frame`; numbers mono, Hz values `fg` (not blue).
3. Plugins: each plugin as a `card_frame` row/card with name 14 semibold, version mono meta,
   capability chips as `status_badge` pills, actions as secondary/danger buttons.
4. Settings: left menu inside a card; active item = accent text on accent-at-15%-alpha fill,
   radius 8; option groups (theme, units, sound…) as shared `tab_bar` segmented pills inside
   `card_frame` sections.
5. Dialogs/windows: radius 14, `surface` fill, 1 px border, soft shadow; title 16 semibold;
   confirm buttons: dangerous confirm stays `danger_solid` red; propeller warnings unchanged.
   Login screen: centered card on `bg`, accent primary button.
6. Keep all Turkish strings exactly (UTF-8). Never re-encode files.

## Rules
- AGENTS.md. No unwrap/expect. No change to plugin permission checks, user/auth logic,
  signing keys or any confirm/safety logic. Must fit 1024x600.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative paths.
