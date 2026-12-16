# 069 — Joystick / gamepad control (MANUAL_CONTROL)

Read `AGENTS.md` first. **Safety-critical** (sends control to the vehicle): keep it small,
explicit and off by default. Claude reviews line by line and tests in SITL.

## Dependency
Add `gilrs = "0.11"` (MIT/Apache-2.0) to `crates/lunar-gcs/Cargo.toml` only. No other new
crates.

## Behaviour
1. **Off by default, per session.** Settings → new "Joystick" tab: device list (name,
   connected), live axis bars and button states, and per function an axis picker + invert
   + deadband (default 0.05): Roll, Pitch, Throttle, Yaw. Mapping persists in
   `AppSettings` (by device name); the *enabled* state does NOT persist (every app start
   begins disabled).
2. **Enable gate** — the "Joystick kontrolü" toggle (Settings tab and a small icon button
   in the Fly toolbar) only turns on when all hold, otherwise show why:
   - a vehicle is connected and the user's role allows commands (same permission as
     flight commands),
   - a mapped device is connected,
   - throttle stick is at the centre/low position the mapping defines (|thr| < 0.1 in
     the centred convention below) so the vehicle doesn't jump.
3. **Sending:** while enabled, send `MANUAL_CONTROL` (target = vehicle sysid) at **20 Hz**
   from a tokio task: x = pitch, y = roll, z = throttle, r = yaw, ranges per MAVLink
   (x/y/r −1000..1000, z 0..1000 with stick centre = 500). `buttons = 0` — joystick
   buttons do **not** arm, change modes or do anything else in this task.
4. **Auto-disable** (and stop sending) when: the device disconnects, the link is lost or
   disconnected, the vehicle changes, or the user disables it. Show a toast for each.
   ArduPilot itself reverts to RC after `RC_OVERRIDE_TIME` when MANUAL_CONTROL stops.
5. Top bar / Fly toolbar shows a clear "JOYSTICK" badge while sending.
6. No fake data: the axis bars show the real gilrs values.

## Code layout
- `crates/lunar-core/src/command.rs` (or a new `manual_control.rs` in lunar-core):
  `pub fn manual_control_msg(target_sysid: u8, x: i16, y: i16, z: i16, r: i16) -> MavMessage`
  plus a pure `pub fn axes_to_manual(roll, pitch, thr, yaw: f32) -> (i16,i16,i16,i16)`
  (clamps, NaN → centre). Unit tests: centre, full deflections, clamping, NaN.
- `crates/lunar-app/src/session.rs`: `start_manual_control()` / `stop_manual_control()` /
  `set_manual_axes(roll, pitch, thr, yaw)`; the 20 Hz sender reads the latest axes from an
  `Arc<Mutex<..>>` and stops by itself if no axes update arrives for 0.5 s (UI frozen ⇒
  stop sending). Unit test for the stale-axes stop with a fake clock or short durations.
- `crates/lunar-gcs/src/joystick.rs` (new): gilrs polling each frame (`Gilrs::new()`
  failure ⇒ feature shows "Joystick desteklenmiyor", no panic), mapping, deadband.
- `crates/lunar-gcs/src/pages/settings.rs`: the tab. `app.rs`: poll + feed the session.
- i18n TR + EN.

## Files you may change
`crates/lunar-gcs/Cargo.toml`, `crates/lunar-gcs/src/{app.rs,main.rs,joystick.rs}`,
`crates/lunar-gcs/src/pages/{settings.rs,fly.rs}`, `crates/lunar-gcs/src/widgets/{top_bar.rs,fly_tools.rs,shared.rs}`,
`crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`, `crates/lunar-gcs/src/settings.rs` (or wherever
`AppSettings` lives), `crates/lunar-app/src/session.rs`, `crates/lunar-core/src/command.rs`
(or new `crates/lunar-core/src/manual_control.rs` + its `mod` line).

## Acceptance
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` pass; the unit tests above exist.
- No `unwrap()`/`expect()` outside tests; UI fits 1024x600.
