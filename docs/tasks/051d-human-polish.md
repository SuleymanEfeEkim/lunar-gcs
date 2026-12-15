# 051d — Make it look designed by a person, not generated

## Why
User: it still looks a bit "AI". Read `.agents/skills/human-made-design/SKILL.md` first and
apply it. Concrete problems seen in screenshots:
- every element is the same rounded card with the same padding → no hierarchy;
- six identical KPI boxes with a label + big number + tiny line (dashboard template look);
- radius is the same (14) on everything, pills everywhere;
- orange used for too many things (nav, buttons, chips, map controls, toggles);
- headers like "Uçuş Göstergesi  STABILIZE" repeat info shown elsewhere.

## Files you may touch
- `crates/lunar-gcs/src/theme.rs`, `widgets/shared.rs` (keep pub signatures)
- `crates/lunar-gcs/src/widgets/top_bar.rs`, `widgets/instrument_panel.rs`,
  `widgets/fly_tools.rs`, `widgets/dashboard.rs`, `widgets/map_view.rs`
- `docs/design/DESIGN.md` (update to match)

## Direction ("calm instrument, made by a pilot")
1. **Radius scale**: cards 10, controls 6, chips 4, pills only for the nav + status. Map
   overlay controls 8.
2. **Accent discipline**: orange only for (a) the active nav item, (b) the single primary
   action in a view (Arm / Yükle / İleri / Bağlan), (c) the vehicle marker + path. Toggles'
   active segment = `surface` raised with `fg` text, not orange. Map controls neutral.
3. **KPI strip → one instrument bar**: a single `surface` bar with 6 cells separated by 1 px
   dividers (no 6 separate boxes), label 11 `fg_muted` above, value mono, sub inline after the
   value in `fg_muted`; tone only colors the value (+ 3 px left tick when warn/danger). Keeps
   tooltips/popups/data/thresholds and the compact variant.
4. **Hierarchy**: card titles 13 semibold `fg_muted` (not 16 white); the most important number
   of each card big, the rest small; remove duplicate meta (e.g. mode shown in KPI and again in
   card header). Use 4/8/12/16 spacing steps only.
5. **Texture**: map overlay cards slightly translucent with 1 px light inner top highlight in
   dark mode (subtle, like hardware glass). Thin hairline dividers instead of extra boxes.
6. Vehicle card: facts as a tight 2-col definition list; action buttons 36 px tall with clear
   grouping — top row Arm (primary) full width; then Kalkış / İniş / RTL; then Görev / Duraklat;
   mode selector last as a select field. Same actions and gating.

## Rules
- AGENTS.md. No unwrap/expect. No behavior/command changes. Must fit 1024x600, both themes.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative paths.
