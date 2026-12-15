# 051c — Setup page: clear step illustrations and friendlier content

## Why
User: setup visuals/content should be much clearer and nicer. Each step should show WHAT to do
with a drawn illustration, like a good onboarding wizard, not walls of callouts.

## Files you may touch
- `crates/lunar-gcs/src/pages/setup.rs` (layout of each step's header/body; small targeted edits)
- NEW `crates/lunar-gcs/src/widgets/illustrations.rs` (+ `widgets/mod.rs`)
Read first: AGENTS.md, `docs/design/DESIGN.md`, `.agents/skills/human-made-design/SKILL.md`,
`widgets/shared.rs`. Do not change any setup logic, commands or enable conditions.

## Illustrations (vector, drawn with egui `Painter`, theme colors only, no image files)
Each `fn draw_xxx(ui, size: Vec2, colors, state…) -> Response`, crisp lines 1.5–2 px,
`fg_muted` strokes, accent for the "active"/"do this" part, ok color for done parts.
1. `frame_diagram(kind)` — top-down airframes: Quad X, Quad +, Hexa X, Octo X, Y6: arms,
   motors as circles numbered in ArduPilot order, rotation arrows (CW/CCW), nose arrow.
   Used on the frame step (selected frame highlighted in accent) and motor test step
   (motor being tested highlighted).
2. `accel_pose(pose, done)` — a small side/3-D-ish drone drawing in the 6 accel calibration
   poses (level, left side, right side, nose down, nose up, on its back) shown as a 6-tile row;
   the pose the vehicle is asking for (from the existing calibration state) highlighted accent,
   completed ones get an ok check.
3. `compass_dance(progress)` — drone with circular rotation arrows and a progress ring for the
   compass calibration progress (use the real progress value already in state; none → no ring).
4. `rc_sticks(ch_values)` — two gimbal boxes (left: throttle/yaw, right: pitch/roll) with the
   stick dot at the real live RC positions, plus min/max marks seen so far if available.
5. `level_board()` — drone sitting on a level surface with a spirit level bubble (level/gyro/baro).
6. `battery_monitor()` — battery → power module → flight controller line diagram.
7. `failsafe_flow()` — small flow: "Sinyal kaybı → bekle → RTL/İniş" chips connected by arrows,
   reflecting the currently selected failsafe actions.
8. `firmware_board()` — flight controller board with USB cable plug.

## Step layout
- Step header: step number chip (accent soft) + title 18 semibold + one-line plain-Turkish
  purpose; at right a status pill (Tamamlandı / Bekliyor / Donanım bekliyor) from real state.
- Two columns when width ≥ 900: left = illustration card (fixed ~320 px), right = the
  instructions as a short numbered list (3–5 steps, plain words) and the existing controls.
  Below 900 px: illustration on top, smaller.
- Replace stacks of 3 callouts with: one callout for the most important warning
  (propeller warning stays prominent where it exists now), other info as quiet `fg_muted` text.
- Step list (dropdown) → a compact horizontal stepper at the top: numbered dots with short
  labels, done = ok, current = accent, scrolls horizontally at 1024 px. Same navigation.

## Rules
- AGENTS.md. No unwrap/expect. No logic change; no fake progress — illustrations only reflect
  real state; when data is missing draw the neutral version.
- Must fit 1024x600. Keep Turkish text UTF-8; do not re-encode setup.rs.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative paths.
