# 046b — Design sweep, part 2: setup page only

Read `docs/tasks/046-design-sweep.md` for the full design intent (it timed out; widgets are done).
This part covers ONLY `crates/lunar-gcs/src/pages/setup.rs`.

## IMPORTANT: small, targeted edits
`setup.rs` is ~2400 lines. A previous attempt rewrote large blocks and broke the brace
structure. Do NOT rewrite functions. Edit only the specific `Frame`/button expressions.
After every few edits run `cargo clippy --workspace --all-targets -- -D warnings` to catch breakage early.

## Changes (046 items 1, 6, 7 applied to setup.rs)
1. Outlined warning/danger/info boxes (full 1 px tone-colored stroke) → `crate::widgets::shared::callout(ui, colors, tone, icon, text)`
   (look up its exact signature in `widgets/shared.rs`). Text-only boxes only; boxes with buttons
   keep their Frame but lose the outline: tone bg fill, `Stroke::NONE`.
2. Every button that sends a command or param to the vehicle gets
   `ui.add_enabled(connected && <existing condition>, btn).on_disabled_hover_text("Önce araca bağlanın")`
   (accel start at ~line 1034 is the example). Do not change what they send.
3. Only one primary-colored button visible per step; others secondary.

## Files you may touch
- `crates/lunar-gcs/src/pages/setup.rs` only.

## Rules
AGENTS.md. No unwrap/expect. Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
