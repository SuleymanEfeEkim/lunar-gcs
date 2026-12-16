# 060 — Page transition animation, translucent map panels, clearer screen editor

UI-only polish in `lunar-gcs` (plus one settings field in `lunar-app`). No vehicle logic.

## A. Page transition animation
`crates/lunar-gcs/src/app.rs` routes pages in `CentralPanel::default()...show(ctx, |ui| match self.current_page {...})`.
- Remember the previous page and the time of the last page change (`ctx.input(|i| i.time)`).
  Any page change counts (nav pill click, keyboard, code).
- For ~180 ms after a change, draw the new page with:
  - opacity eased 0 → 1 (`ui.multiply_opacity(t)`; ease-out cubic),
  - a small slide: content offset 14 px in the direction of travel (new page index > old → comes from
    the right, else from the left), eased to 0. Do it by rendering inside
    `ui.scope_builder(UiBuilder::new().max_rect(rect.translate(vec2(dx, 0.0))), ...)` with a clip rect
    equal to the original rect, so nothing draws outside the central area.
- `ctx.request_repaint()` while the animation runs; no repaint loop after it ends.
- New setting `reduce_motion: bool` (default false). When true: no animation at all.
- The `--screenshot` flag must not catch a half-faded page: skip the animation when the app was
  started with `--screenshot` (or the delay already covers it — verify).

## B. Translucent panels over the map
Today `widgets/shared.rs::float_card_frame` uses a fixed ~89 % fill, so the Fly page right
column (Flight display, System health) and the Vehicle card look solid.
- New setting `panel_opacity: f32` in `crates/lunar-app/src/settings.rs::AppSettings`
  (`#[serde(default = "default_panel_opacity")]`, default **0.78**, clamp 0.40–1.00 on load and in the UI).
- Store the current value in a process-wide place readable by `float_card_frame` without changing its
  signature (e.g. an `AtomicU32` holding `f32::to_bits` in `theme.rs` with `set_panel_opacity()` /
  `panel_opacity()`), updated by the app when settings load/change.
- `float_card_frame` fill alpha = `panel_opacity * 255`. Keep border and shadow.
- Apply the same opacity to every overlay that sits on the map on the Fly page: all dashboard
  widget cards (Vehicle, Flight values / Flight display, System health, Messages, Attitude, Compass,
  Teknofest mission, Test flight telemetry/log), the map control groups at the bottom-left
  (`widgets/map_view.rs` g1/g2/g3 frames and the attribution chip), and the top-right chips in
  `pages/fly.rs` ("Vehicle mission unknown", edit button). Use `float_card_frame` or the same helper.
- Inner sub-boxes that are currently opaque blocks inside those cards (e.g. the "No data" attitude /
  compass placeholders in `instrument_panel.rs`) must use a translucent fill too, otherwise the
  card still looks solid.
- **Readability rule:** text, numbers and status pills stay fully opaque; only backgrounds change.
  The attitude indicator sky/ground drawing stays opaque.
- Settings page, appearance section (next to the theme switch): slider "Panel saydamlığı / Panel
  opacity" 40–100 % and a checkbox "Animasyonları azalt / Reduce motion". Save like the other settings.
- Do NOT make translucent: page cards on non-map pages, dialogs, confirm dialogs, toasts, menus.

## C. Clearer screen editor (Fly page → pencil → "Ekranı düzenle")
`widgets/dashboard_editor.rs` (`render_editor_panel`, `render_edit_canvas_overlay`). Current problems
seen by the user:
1. Widget list rows have a centered name and two unlabeled icons (eye looks like a diamond, trash);
   it is unclear what they do or which widget is which on the canvas.
2. On the canvas the orange name tag overlaps the widget's own title (e.g. "Uçuş göstergesi" drawn
   on top of "Uçuş Göstergesi"), which looks broken.
3. The panel clips text on the right ("İçe aktar" cut off) and there is no hint how to move/resize.
4. "Varsayılana dön" resets instantly.

Do:
- Panel structure with numbered section headers and one short help line each:
  1. "Görünüm" / "View" — view selector + New / Duplicate / Rename / Delete / Export / Import buttons in a
     wrapping layout that never clips (use `ui.horizontal_wrapped`, full button labels, tooltips).
  2. "Bu görünümdeki paneller" / "Panels in this view" — help: "Göz: göster/gizle · Çöp: kaldır".
  3. "Panel ekle" / "Add panel" — help: "Tıkla, haritanın ortasına eklenir".
- Widget list rows: left-aligned `[type icon] Name` and on the right an eye toggle using
  `icons::EYE` / `icons::EYE_SLASH` (add them to `icons.rs` from the same Phosphor font if missing) and the
  trash icon; both with tooltips ("Gizle"/"Göster", "Kaldır"). Hidden widgets show a muted name.
  Map and Vehicle cannot be removed: trash disabled with tooltip "Bu panel zorunlu" / "This panel is required".
- Hovering a row highlights that widget on the canvas (thicker accent outline); hovering a widget on the
  canvas highlights its row. Clicking a row selects it (same selection as clicking on the canvas).
- Canvas: draw the name tag **outside** the widget's top-left corner (just above the border, or inside a
  dimmed overlay that covers the widget content) so it never overlaps the widget title. In edit mode draw a
  translucent dim layer over each widget's content so the tag and the resize handle read clearly.
- A thin hint bar at the top of the canvas: "Sürükle: taşı · Sağ alt köşe: boyutlandır · Bitti: kaydet" /
  "Drag: move · Bottom-right corner: resize · Done: save".
- "Varsayılana dön" asks for confirmation (small inline confirm or the existing confirm dialog) before resetting.
- Footer stays pinned: "Varsayılana dön" (left, secondary) and "Bitti" (right, accent).
- Must fit at 1024x600 (editor panel visible, nothing clipped) and at 1280x720.

## i18n
Every new string in both `crates/lunar-gcs/src/i18n/tr.rs` and `en.rs` with a new `Key` in `i18n/mod.rs`.
Turkish text must be correct UTF-8 (copy existing Turkish characters; no mojibake).

## Files you may touch
- `crates/lunar-gcs/src/app.rs`, `theme.rs`, `icons.rs`
- `crates/lunar-gcs/src/widgets/{shared,dashboard,dashboard_editor,instrument_panel,fly_tools,map_view}.rs`
- `crates/lunar-gcs/src/pages/{fly,settings}.rs`
- `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
- `crates/lunar-app/src/settings.rs` (only the two new fields, their defaults and a load-time clamp + unit test)
Nothing else.

## Rules
- AGENTS.md. No unwrap/expect outside tests. No new dependencies.
- No change to commands, arming, the confirm dialogs' logic, or anything sent to the vehicle.
- Keep existing layouts loadable (`~/.lunaruav/layouts.json` format unchanged).
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.

## Done when
- Switching pages fades/slides in ~180 ms; none with "Reduce motion".
- Fly page right column and Vehicle card show the map through them at the default 78 %; slider changes it live.
- Editor: no tag overlapping titles, no clipped buttons, row↔canvas highlight works, reset asks first.
- Settings JSON without the new fields still loads (unit test).
- fmt, clippy (-D warnings) and workspace tests pass.
