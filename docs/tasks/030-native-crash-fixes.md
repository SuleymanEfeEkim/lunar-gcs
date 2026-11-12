# 030 — Native app: crash fixes after review

## Files you MAY edit
`crates/lunar-gcs/**`, `crates/lunar-app/src/conn_state.rs`. Forbidden: everything else. No new features, no restyling.

## 1. Crash on the Setup page (must fix)
Starting the app with `--page setup` panics in egui: `Negative desired size: [220.0 -18.0]` at `crates/lunar-gcs/src/pages/setup.rs` line 297 (`render_wizard_sidebar`: `vec2(220.0, ui.available_height() - 50.0)`). On the first frames the window is tiny, so the subtraction goes negative.

Fix it there, then audit EVERY file in `crates/lunar-gcs/src` for the same class of bug: any size, width, height or rect computed by subtracting from `available_width()`, `available_height()`, `available_size()`, `max_rect()`, `screen_rect()`/`content_rect()` and then passed to `allocate_ui*`, `allocate_exact_size`, `allocate_space`, `set_width`, `set_height`, `set_min_*`, `set_max_*`, `min_size`, `max_height`, `max_width`, `desired_width`, `Rect::from_min_size`, `ScrollArea::max_height`, `add_sized`, `egui_extras` column/table sizes or plot sizes. Clamp each with `.max(0.0)` (or a sensible minimum). The app must never panic when the window is 1x1 px or very small.

Also check: division by a width/height that can be zero, `clamp(min, max)` calls where `min` can exceed `max` at small sizes (that panics in Rust), and slice indexing with an index taken from UI state (use `.get()`).

Add a small helper (for example `widgets::shared::non_neg(v: f32) -> f32` / a `safe_size` function) with a unit test, and use it.

## 2. Symbol character
`crates/lunar-app/src/conn_state.rs` line 40 contains "›" in a UI string ("Ayarlar › İmza anahtarları"). Replace with "Ayarlar > İmza anahtarları" written as words: "Ayarlar sayfası, İmza anahtarları bölümü". Fix any test that asserts the old text.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
