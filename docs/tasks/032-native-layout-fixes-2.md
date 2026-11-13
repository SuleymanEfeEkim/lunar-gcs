# 032 — Native app: remaining layout bugs (second pass)

After task 031 the Fly, Parameters and Settings pages look right. Three pages are still broken in real screenshots (window 1920x1200). Fix them. No new features.

## Files you MAY edit
`crates/lunar-gcs/src/pages/plan.rs`, `crates/lunar-gcs/src/pages/analysis.rs`, `crates/lunar-gcs/src/pages/plugins.rs`, `crates/lunar-gcs/src/widgets/shared.rs`. Forbidden: everything else.

## Rule that causes all three bugs
Inside `ui.horizontal(...)` egui gives every child the remaining width, so a child that asks for `available_width()` eats the whole row and pushes the next child off screen or squeezes it to ~10 px (text then wraps one letter per line). Never put two "fill the rest" children in one horizontal row. For side-by-side columns use `egui::SidePanel::left(id).exact_width(w).show_inside(ui, …)` followed by `egui::CentralPanel::default().show_inside(ui, …)`, or `ui.columns(n, …)`, or `ui.allocate_ui_with_layout(vec2(fixed_w, h), …)` for the fixed column and then the rest. Labels inside narrow places use `.truncate()` instead of wrapping.

## Plan page
- The waypoint list column is ~40 px wide and its empty-state text "Henüz waypoint eklenmedi. Haritaya tıklayarak…" is rendered one letter per line. The "Görev özeti" card floats in the vertical middle of an empty area, and the label "Waypoint Listesi" sits beside it.
- Wanted layout under the toolbar: left column exactly 380 px wide, full remaining height: "Görev özeti" card at the top (items, Mesafe, Tahmini süre), then the heading "Waypoint listesi", then a vertical ScrollArea with one row per item (or the empty-state text, wrapped normally across the 380 px). The map fills everything to the right of that column.

## Analysis page (MAVLink inspector)
- The table header is correct, but every row is drawn far to the right: only the first digit of each row is visible at the window's right edge (x ≈ 1915). Rows must start at the left edge under the "ID" header, with the same column widths as the header. Build header and rows with one `egui_extras::TableBuilder` (column widths: ID 70, Mesaj adı remainder, Oran (Hz) 110, Toplam 110, Son alınan 120), or one `egui::Grid` with an id_salt. The last column header "Son alınan" must not be cut.
- Clicking a row opens the last message as pretty text in a panel below or to the right, inside the window.

## Plugins page
- The plugin list shows the cards side by side in one horizontal row: the first card is 630 px wide and 500 px tall, the second is squeezed to 200 px and its title is overlapped by its own badges. Wanted: the left column (~460 px) holds a vertical list of cards, full column width, each card only as tall as its content (title + version on one line, state badge and toggle right-aligned, description below). The detail panel on the right stays as it is.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
