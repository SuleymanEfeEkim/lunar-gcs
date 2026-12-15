# 050b — Customizable fly screen, part 2: edit mode, catalog, views, KPI strip choice

## Why
Part 1 (050) made the fly page render from `lunar_app::layout::LayoutStore`. Now the user can
edit it, like Cockpit's edit mode (behavior only, our own code).

## Files you may touch
- `crates/lunar-gcs/src/widgets/dashboard.rs`
- NEW `crates/lunar-gcs/src/widgets/dashboard_editor.rs` (+ `widgets/mod.rs`)
- `crates/lunar-gcs/src/pages/fly.rs` (edit button + editor hookup only)
- `crates/lunar-gcs/src/widgets/top_bar.rs` (KPI strip reads `kpi_cards` order)
- `crates/lunar-gcs/src/app.rs` (pass the store / save on exit)
- `crates/lunar-app/src/layout.rs` (only if a helper is missing; keep tests passing, add tests)
- `crates/lunar-gcs/src/icons.rs` (new icon constants only)
Read first: AGENTS.md, `docs/design/DESIGN.md`, `widgets/shared.rs`, task 050.

## Behavior
1. **Enter/exit**: a small pencil `icon_button` "Ekranı düzenle" at the fly page's top-right
   (over the map, under the KPI strip). Edit mode is blocked while the vehicle is armed
   (button disabled, hover text "Araç arm durumundayken düzenlenemez"); if the vehicle arms
   while editing, exit edit mode automatically and save.
2. **Edit canvas**: widgets stay live (real data) but do not receive clicks; each gets an
   accent 1 px outline, its name chip top-left, a drag handle (whole widget body) and a
   resize grip bottom-right. Snap to an 8 px grid; show a faint dotted grid over the content
   area. Rects are stored normalized (050 model), min size enforced by `validate`.
   Double-click a widget = bring to front.
3. **Editor side panel** (left, width 260, `surface` card, scrolls):
   - "Görünümler": list of views, active one highlighted (accent soft); buttons: yeni,
     çoğalt, yeniden adlandır (inline text edit), sil (confirm), dışa aktar (save JSON file via
     the existing file-dialog crate already used for .plan/.param), içe aktar (validated; show
     a callout on error).
   - "Bu görünümdeki widget'lar": rows with name, "öne getir", "sil" (disabled with hover
     text for Harita and Araç — they can't be removed).
   - "Ekle": catalog grid of the addable kinds with icon + Turkish name (Harita is not
     addable again; Araç not addable again). Click adds at a free spot (top-left cascade).
   - "Üst şerit kartları": checkboxes/order for the 6 KPI cards (Mod, Batarya, GPS, EKF,
     Link, İrtifa·Hız), at least 1; up/down buttons to reorder.
   - Bottom: "Varsayılana dön" (confirm) and primary "Bitti" (save + exit).
4. Save with `LayoutStore::save()`; on error show a danger toast, keep editing.
5. Turkish names: Harita, Araç, Yapay ufuk, Pusula, Uçuş göstergesi, Sistem sağlığı, Mesajlar,
   Video, Teknofest görevi, Test uçuşu telemetrisi, Test uçuşu günlüğü.

## Rules
- AGENTS.md. No unwrap/expect outside tests. No fake data. Safety/command logic unchanged;
  in edit mode no vehicle command can be triggered.
- Must fit 1024x600 (editor panel + canvas).
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`, `cargo test -p lunar-app`.
  Write only inside the repo, relative paths. Edit existing files in place.
