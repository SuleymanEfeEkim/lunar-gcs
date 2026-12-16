# 067 — Compact toasts + startup splash

Two UI tasks the user asked for after the Cube Orange+ bench test (16 Dec 2026).
Read `AGENTS.md` first. Pure Rust egui; no new dependencies.

## A. Toasts (the user called the current ones "horrible")

Today (`pages/fly.rs` `add_toast` / `prune_toasts`, rendered at `fly.rs` ~line 850 through
`widgets/shared.rs` `toast_banner` / `toast_banner_with_expiry`): large, solid green or red
blocks, top-centre, stacked on top of the instrument strip. A successful command just says
"Kabul edildi" with no command name. Two of the same are stacked.

Wanted:
1. **Look:** compact card (max width ~360 px, height ~36 px per line), `colors.surface`
   fill, 1 px `colors.border` stroke, small shadow, 3 px coloured accent stripe on the left
   (ok = `colors.ok`, error = `colors.danger`), a small icon (`icons::CHECK` / `icons::WARNING`),
   `theme::font_body()` text in `colors.fg`, close "×" on hover only. No solid green/red block.
2. **Position:** **bottom-centre** of the map area, above the bottom flight toolbar / any
   bottom panel, so it never covers the instrument strip or the alert banners at the top.
   Must fit 1024x600 and not cover the bottom toolbar buttons. Newest at the bottom, max 3.
3. **Content:** a successful command names the command: `outcome.name` + " · kabul edildi"
   / " · accepted" (new i18n helper, e.g. `i18n::command_accepted(name)`). Errors keep their
   message. Use the real outcome only (no fake confirmations).
4. **Dedupe:** if the same `(is_error, message)` toast is still visible, don't add another;
   bump a counter and show "×2", "×3" at the right, and restart its timer.
5. **Timing:** success auto-dismisses after 4 s, errors after 8 s; fade in/out with
   `ctx.animate_value_with_time` (respect the "reduce animations" setting: no fade then).
6. Use the same toast renderer in `pages/plan.rs` (it has its own `add_toast`); keep one
   implementation in `widgets/shared.rs` (e.g. `ToastQueue` struct + `render_toasts`).
   Keep `toast_banner` only if something else still uses it; otherwise remove it.

## B. Startup splash

The user: "Mission Planner even has an opening animation; give the map etc. time to load."

1. On app start show a full-window splash for **at least 1.2 s and at most 3 s**: the
   Lunar UAV logo (`assets/brand/lunar-uav-ikon-beyaz.svg` dark theme /
   `-siyah.svg` light theme; load it the same way other SVG/images are loaded, via
   `egui_extras` image loaders already in the crate, or draw it as a texture — check
   `Cargo.toml`; no new crates), app name "Lunar GCS", version (`env!("CARGO_PKG_VERSION")`),
   and a thin indeterminate progress bar with a short real status line.
2. The status line shows real startup steps only (no fake percentages): e.g.
   "Ayarlar yüklendi", "Harita hazırlanıyor", "Araç bağlantısı başlatılıyor" — only steps
   the app really performs. Use the theme `bg` colour.
3. Animation: logo fades + scales in (0.9 → 1.0) over ~400 ms, the whole splash fades out
   over ~250 ms. If "reduce animations" is on: no scale/fade, minimum time 0.4 s.
4. The real UI (map, session, connection) starts underneath immediately; the splash is an
   overlay drawn last (`egui::Area` with `Order::Foreground`, consuming input), so nothing
   is delayed by it. The splash ends after the minimum time once the first map frame has been
   drawn, or at 3 s at the latest.
5. Skip the splash when `--screenshot` is used (screenshots must not show it), and add a
   `--no-splash` flag.

## Files you may change
- `crates/lunar-gcs/src/app.rs`
- `crates/lunar-gcs/src/main.rs` (CLI flag only)
- `crates/lunar-gcs/src/pages/fly.rs`, `crates/lunar-gcs/src/pages/plan.rs`
- `crates/lunar-gcs/src/widgets/shared.rs`
- new `crates/lunar-gcs/src/widgets/splash.rs` (+ `widgets/mod.rs` to register it)
- `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`

Nothing else. No new crates, no changes to `lunar-app` / `lunar-core`.

## Acceptance
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` pass.
- Unit tests: toast dedupe (same message twice → one toast with count 2), expiry
  (success 4 s / error 8 s), max 3 visible.
- No `unwrap()`/`expect()` outside tests. Turkish text stays valid UTF-8.
