# 046c — Design sweep, part 3: parameters, plan, plugins, settings, analysis

Read `docs/tasks/046-design-sweep.md` for the full design intent. Widgets and setup are done.
This part covers ONLY these files:
- `crates/lunar-gcs/src/pages/parameters.rs`
- `crates/lunar-gcs/src/pages/plan.rs`
- `crates/lunar-gcs/src/pages/plugins.rs`
- `crates/lunar-gcs/src/pages/settings.rs`
- `crates/lunar-gcs/src/pages/analysis.rs`

Apply 046 items 1 (outlined boxes → `shared::callout`), 2 (no boxes-inside-boxes; group by
spacing + thin divider), 3 (numbers in `theme::font_value_small()` / `font_value()`, units muted
12 px proportional), 4 (parameters filter chips → segmented text with 2 px accent underline,
no boxes), 7 (one primary button per screen).

## IMPORTANT: small, targeted edits
Do not rewrite whole functions; edit only the specific Frame / RichText / button expressions.
Run clippy after each file.

## Rules
AGENTS.md. No unwrap/expect. Must fit 1024x600. Do not change behavior.
Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
