# 038a — Setup page: footer must never cover step content

Small, single-file task. Do it in one pass; do not read other files except `crates/lunar-gcs/src/pages/setup.rs`.

## File you MAY edit
`crates/lunar-gcs/src/pages/setup.rs` only.

## Problem
In `render_setup_page` (around lines 211–294) the body height is computed as `ui.available_height() - 44.0` and the bottom bar (`render_bottom_nav_bar`) is drawn after it inside `ui.vertical`. At 1024x600 the footer is drawn on top of the step content, so the "Firmware yükle" button is half hidden.

## Change (exactly this)
1. Replace the `let avail_h = ...; ui.vertical(|ui| { ... render_bottom_nav_bar(...) });` block with:
   - FIRST `egui::TopBottomPanel::bottom("setup_bottom_nav").show_inside(ui, |ui| render_bottom_nav_bar(ui, state, colors));`
   - THEN, if not narrow, `egui::SidePanel::left("setup_wizard_sidebar").resizable(false).exact_width(220.0).show_inside(ui, |ui| render_wizard_sidebar(ui, state, snapshot, colors));`
   - THEN `egui::CentralPanel::default().show_inside(ui, |ui| { ... })` containing the narrow step selector (if narrow) and the existing `egui::ScrollArea::vertical().id_salt("setup_step_scroll")` block unchanged.
2. Remove the `ui.set_height(non_neg(avail_h))` calls and the `ui.separator()` between sidebar and content (the SidePanel draws its own edge). If `non_neg` becomes unused, delete it.
3. Do not change anything inside the step functions.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo build -p lunar-gcs'. Then stop.
