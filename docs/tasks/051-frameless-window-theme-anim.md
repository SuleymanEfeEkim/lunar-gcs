# 051 — Frameless window with our own window controls + animated theme switch

## Why
User: the OS title bar ("e LunarUAV GCS  _ □ X") must go; minimize/maximize/close must live
inside our own header. Switching dark <-> light must animate instead of snapping.

## Files you may touch
- `crates/lunar-gcs/src/main.rs` (viewport builder)
- `crates/lunar-gcs/src/app.rs` (header drag/resize handling, theme animation state, close guard)
- `crates/lunar-gcs/src/widgets/top_bar.rs` (window control buttons in the header)
- `crates/lunar-gcs/src/theme.rs` (color lerp + apply from a ThemeColors value)
- `crates/lunar-gcs/src/icons.rs` (new icon constants only)
Read first: AGENTS.md, `docs/design/DESIGN.md`, `widgets/shared.rs`.

## 1. Frameless window
- `ViewportBuilder::with_decorations(false)` (keep resizable, min size, maximized logic,
  title for the taskbar, and the existing off-screen screenshot branch unchanged).
- Header row = title bar: dragging on any empty header area (not on a widget) sends
  `ViewportCommand::StartDrag`; double-click on empty header area toggles
  `ViewportCommand::Maximized`. Implement by allocating the whole header rect with
  `Sense::click_and_drag()` first (behind the other header widgets).
- Window controls at the far right of the header, after the bell: three 32x32 ghost buttons
  (minimize, maximize/restore — icon changes with state, close). Hover: `surface2`; close hover
  = `danger_solid` fill with white icon. Tooltips: "Küçült", "Ekranı kapla"/"Önceki boyut", "Kapat".
  Thin 1 px `border` vertical divider before them. Must still fit 1024 px (other header items
  already shrink to icons below 1180 px; shrink them further if needed — never overlap).
- Resize: when not maximized, 6 px invisible edge/corner zones around the window send
  `ViewportCommand::BeginResize(direction)` on drag start and show the matching resize cursor.
- 1 px `border` outline around the whole window when not maximized (so it doesn't melt into
  the desktop), radius 0.
- **Close guard (safety):** if connected and the vehicle is armed, the close button (and
  `ctx.input(|i| i.viewport().close_requested())`) opens the existing confirm dialog:
  title "Araç arm durumda", body "Yer istasyonu kapanırsa telemetri ve komut bağlantısı
  kesilir. Yine de kapatılsın mı?", danger confirm "Kapat". Use `ViewportCommand::CancelClose`
  until confirmed. Otherwise close immediately.

## 2. Animated theme switch
- `theme::lerp_colors(a: &ThemeColors, b: &ThemeColors, t: f32) -> ThemeColors` (per-channel
  linear, t clamped 0..1) with a unit test (t=0 → a, t=1 → b, t=0.5 midpoint).
- `theme::apply_colors(ctx, colors: &ThemeColors, dark: bool)`: same visuals setup as `apply`
  but from a value (refactor `apply` to call it).
- App keeps `current_colors: ThemeColors` (owned). On theme change start a 280 ms ease-in-out
  transition from the current colors to the target palette; each frame lerp, call
  `apply_colors`, request repaint until done. All page/widget renderers receive
  `&self.current_colors` instead of the static palette (they already take `&ThemeColors`).
  `dark` flag flips at t >= 0.5. No transition on app start or in screenshot mode.

## Rules
- AGENTS.md. No unwrap/expect outside tests. No change to vehicle commands. Must fit 1024x600.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative
  paths. Edit in place.
