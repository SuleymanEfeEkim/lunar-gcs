# 047b — Fixes after 047 (seen in Claude's 1024x600 screenshots)

## Files you may touch
- `crates/lunar-gcs/src/widgets/top_bar.rs`
- `crates/lunar-gcs/src/widgets/map_view.rs`
- `crates/lunar-gcs/src/pages/parameters.rs`
- `crates/lunar-gcs/src/app.rs` (top bar panel call only, if needed)

## Bugs
1. **Top bar values are cut in half.** Every annunciator cell shows its 11 px label fine, but the
   15 px mono value under it is cut horizontally about 30 px from the top of the bar: a dark
   band (looks like `colors.bg`) from y≈30 to y≈44 covers the lower half of all cells, across the
   whole bar width. The connection cell text ("Bağlı · korumasız") is fine. Find what paints over or
   clips that band (candidates: the `ui.horizontal` row height = `interact_size.y` 30 and a child
   ui clip rect, the right-to-left `scope_builder`, the panel frame / `exact_height(44.0)`,
   something painting `bg` under the panel). Fix it so label and value are fully visible inside
   the 44 px bar. Vertically: label at top+5, value baseline so the value ends ~5 px above the bottom.
2. **Uydu/Sokak toggle is drawn twice** on the Fly screen: the new flush segmented control in
   `fly.rs` and the old framed one in `map_view.rs` (block "2. Uydu / Sokak toggle"). Delete the
   old one in `map_view.rs`. Move the "Aracı izle" button so it sits just left of the new
   segmented control (map top-right, same top y, flush style: radius 0, 1 px border, surface fill).
3. **Parameters table:** enum/bitmask combo boxes in the value column ("Medium", "0 (listede yok)")
   now render in the mono font. Only plain numbers in text fields should be mono; combo box
   selected text and dropdown items use `theme::font_body()` (proportional).

## Rules
AGENTS.md. No unwrap/expect. Do not change behavior.
Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
