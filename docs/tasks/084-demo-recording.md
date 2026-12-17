# 084 — Demo recording mode (`--record` + `--demo`)

## Goal
Produce **real screen recordings** of the app for promo videos and the README, without ever showing
a window on the user's screen. The app renders off-screen (same as `--screenshot`), saves every frame
as a PNG at a fixed frame rate, and an optional **demo script** drives the UI with synthetic mouse
input (real egui input events, the same code paths a user's mouse would hit).

Nothing here may change normal behaviour: without `--record`/`--demo` the app behaves exactly as today.
No vehicle commands are ever sent by a demo script (scripts only move the pointer, click UI chrome
like navigation/theme/editor buttons and drag dashboard widgets in edit mode).

## CLI (parse in `parse_cli_args`, add unit tests next to the existing ones)
- `--record DIR` — record mode. Implies the screenshot-style off-screen window (position -10000,
  no taskbar, not active), no splash, reduce-motion OFF (we want the real animations).
- `--record-fps N` (default 30), `--record-secs S` (default 10). After S seconds of *virtual* time
  the app writes the last frame and closes itself (`ViewportCommand::Close`).
- `--demo NAME` — run a built-in script while recording: `widgets`, `theme`, `tour` (see below).
  `--demo` without `--record` is allowed (runs the script live, for debugging) but is not required.

## Deterministic frame stepping (important)
Readback is slow, so wall-clock timing would give uneven video. In record mode:
- Implement `eframe::App::raw_input_hook` and set `raw_input.time = Some(frame_index as f64 / fps)`
  and `raw_input.predicted_dt = 1.0 / fps` so all egui animations advance exactly one frame per step.
- Each frame: request `ViewportCommand::Screenshot`, and only when the `Event::Screenshot` for that
  frame arrives, save it as `DIR/frame_00001.png` (5 digits, starting at 1), increment `frame_index`,
  and `ctx.request_repaint()`. So frame N in the folder == virtual time (N-1)/fps.
- Save PNGs on a background thread (bounded channel, e.g. 8) so encoding doesn't stall rendering;
  on close, wait for the writer to finish. Errors are logged with `tracing`, never `unwrap`.
- Any other time-based code that uses `Instant::now()` for UI animation (splash, toasts, pulses) is
  fine to leave as is; but the demo script itself must be driven by the virtual time above.

## Demo targets (how the script finds things)
Add a tiny registry module `crates/lunar-gcs/src/demo.rs`:
- `pub fn mark(ctx: &egui::Context, key: &str, rect: egui::Rect)` stores the rect for this frame
  (e.g. in `ctx.data_mut(|d| d.insert_temp(...))` keyed by a `HashMap<String, Rect>` cleared at frame start).
  It must be cheap and only do work when a demo is active (check a flag in ctx data / a static atomic).
- Call `demo::mark` from:
  - top bar: each nav button (`nav.fly`, `nav.plan`, `nav.setup`, `nav.params`, `nav.analysis`,
    `nav.sim`, `nav.plugins`, `nav.settings`), the theme toggle (`topbar.theme`).
  - dashboard editor: each widget body/title area (`editor.widget.<widget_id>`), its resize grip
    (`editor.grip.<widget_id>`), the "add panel" buttons (`editor.add.<kind>`), the Done button
    (`editor.done`). Use whatever stable ids the editor already has.

## Scripts (virtual-time timelines, smooth pointer motion with ease-in-out)
Synthetic input = push `egui::Event::PointerMoved`, `PointerButton { pressed: true/false, .. }` into
`raw_input.events` from `raw_input_hook`. Move the pointer smoothly (interpolate every frame), never teleport.
Draw a visible **cursor overlay** (white arrow with dark outline, ~22 px, top layer) at the synthetic
pointer position — only in demo mode — so viewers can follow it.

1. `widgets` (start with `--page fly --edit-layout`, ~12 s):
   pointer enters, moves to a mid-size widget (pick the first visible one that is not the map, prefer
   "Uçuş göstergesi"/flight display), presses, drags it ~200 px left and ~120 px down over 1.5 s,
   releases; pause 0.7 s; drags its resize grip to make it ~25 % bigger over 1.2 s; pause;
   clicks the "add panel" button for the compass (`editor.add.compass` or equivalent); pause 1.5 s;
   clicks Done. Hold the final frame ~1.5 s.
2. `theme` (start on `--page fly`, ~9 s): pointer moves to `topbar.theme`, clicks; waits 2.5 s;
   clicks again; waits 2.5 s. (Light ↔ dark must visibly switch each time.)
3. `tour` (~14 s): starting on fly, clicks nav buttons in order plan → setup → params → analysis →
   plugins → fly, holding ~2 s on each page.

If a target key is missing on a frame, the script waits (does not click blindly) and logs a warning
once; after 3 s of virtual time without the target it skips that step.

## Settings safety
Demo/record runs must NOT persist anything to `~/.lunaruav/settings.json` (theme toggles, layout
changes made by the script). Add a "do not save settings" flag for record mode and honour it wherever
settings/layouts are saved.

## Files you may touch
- `crates/lunar-gcs/src/demo.rs` (new), `crates/lunar-gcs/src/lib.rs`, `crates/lunar-gcs/src/app.rs`,
  `crates/lunar-gcs/src/widgets/top_bar.rs`, `crates/lunar-gcs/src/widgets/nav_rail.rs`,
  `crates/lunar-gcs/src/widgets/dashboard_editor.rs`, `crates/lunar-gcs/src/pages/fly.rs`,
  `crates/lunar-app/src/settings.rs` (only for the no-save flag, if settings are saved there).
- Nothing else. No new dependencies (the `image` crate is already used for screenshots).

## Acceptance
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass.
- Unit tests: CLI parsing of the new flags; easing/interpolation helper; timeline step selection
  (given virtual time, which step/pointer position) — pure functions, no window needed.
- No `unwrap()`/`expect()` in non-test code. English comments, Turkish user-facing text unchanged.
- Manual (Claude does it): `--record out --demo widgets --page fly --edit-layout --size 1024x1066`
  produces evenly numbered frames, the widget visibly moves and grows, compass panel appears,
  and `~/.lunaruav/settings.json` is unchanged afterwards.
