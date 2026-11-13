# 038c — Top bar: responsive, groups never overlap

Two files only. Do not read other files except these two and `crates/lunar-gcs/src/icons.rs` (icon names).

## Files you MAY edit
`crates/lunar-gcs/src/widgets/top_bar.rs`, `crates/lunar-gcs/src/widgets/connection_bar.rs`.

## Problem
At 1024 px width "Bağlantıyı kes" (connection_bar.rs ~line 147) is drawn on top of the "Varsayılan" profile combo (top_bar.rs ~line 113–161). Cause: `render_top_bar` draws the left group, then a `right_to_left` layout whose inner `ui.scope(left_to_right)` for the connection bar ignores the remaining width.

## Change
1. In `top_bar.rs` add `#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)] pub enum BarDensity { Full, Compact, Tight }` and compute it at the top of `render_top_bar` from `ui.available_width()`: `>= 1400` Full, `>= 1100` Compact, else Tight.
2. Pass `density` to `render_indicators` and to `render_connection_bar` (add a parameter; update the one caller in each file — `render_connection_bar` is only called from top_bar.rs; if `cargo build` reports another caller, update it the same way).
3. Compact (and Tight):
   - profile combo shows only `icons::PENCIL` (selected text), tooltip "Uçuş ekranı düzeni: <name>";
   - connection bar port selector shows only its icon, full text ("Otomatik bağlantı" / port name) as tooltip.
4. Tight additionally:
   - `render_indicators`: drop the HDOP chip; link chip shows "NN%" without the word "kayıp" (line ~355);
   - "Bağlantıyı kes" becomes an icon-only button `icons::DISCONNECT` (if that constant is missing use the closest existing one from icons.rs, e.g. `PLUGS`), red text, tooltip "Bağlantıyı kes".
5. Layout: draw the RIGHT group first. Replace the current structure with: `ui.horizontal(|ui| { let full = ui.available_rect_before_wrap(); ... })` where you first draw the right group in `ui.allocate_ui_at_rect`/`ui.scope_builder(UiBuilder::new().max_rect(full).layout(Layout::right_to_left(Align::Center)))`, read its used width `right_w`, then draw the left group in a child ui whose max_rect is `full` with width `full.width() - right_w - 12.0` (clamped with `.max(0.0)`) and `Layout::left_to_right(Align::Center)` plus `ui.set_clip_rect(...)` to that rect so it can never paint over the right group. Inside the connection bar remove the nested `ui.scope(left_to_right)` so it lays out right-to-left with its parent (reverse the order of its widgets so it still reads left-to-right on screen).
6. Keep all existing behaviour, tooltips, colors and popups.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo build -p lunar-gcs'. Then stop.
