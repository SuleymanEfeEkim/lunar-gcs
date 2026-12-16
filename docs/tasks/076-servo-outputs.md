# 076 — Servo / relay outputs setup step

Read `AGENTS.md` first. Writes vehicle parameters and sends commands: real
`PARAM_VALUE` / `COMMAND_ACK` only, same permission and safety rules as the other setup
steps. No new crates.

## Goal
New setup step **"Servo çıkışları / Servo outputs"** (after "Güç & batarya", before
"Failsafe"), like Mission Planner's Servo Output screen, for ArduCopter 4.5+.

## Data
- Read `SERVO1..16_FUNCTION`, `_MIN`, `_MAX`, `_TRIM`, `_REVERSED` from the param cache
  (pull missing ones like other steps do). Rows for outputs whose params don't exist are
  hidden.
- Live PWM: `SERVO_OUTPUT_RAW` (msg 36, servo1..16_raw incl. the extension fields with
  `port`): request it with `SET_MESSAGE_INTERVAL` at 5 Hz while the step is visible and
  set the interval back to 0 (= default) when leaving. Show a bar + number per output;
  "—" when no data.
- Function names: a table in `crates/lunar-app/src/servo_functions.rs` for the ArduPilot
  `SERVOx_FUNCTION` enum (0 Disabled, 1 RCPassThru, 6/7/8 Mount1 yaw/pitch/roll, 10
  CameraTrigger, 27 Parachute, 28 Gripper, 33–40 Motor1–8, 51–66 RCIN1–16, 82–85
  Motor9–12, 94–109 Script1–16, 120 NeoPixel1, 133–136 ProfiLED etc.). Unknown values shown
  as the number. Unit test for a few entries and `is_motor_function(f)` (33–40, 82–85).

## Editing
- Per row: function combo, min/max/trim drag values (800–2200, min < trim < max
  validated), reversed toggle. "Kaydet" writes only changed params via the existing param
  write path (`Permission::VehicleConfig`), each confirmed by `PARAM_VALUE` (show per-row
  ✓ / error from the real answer).
- **Safety:**
  - Refused while armed (show reason).
  - Changing a function **to or from** a motor function, or changing min/max/trim/reverse of
    a motor output, needs the confirm dialog with the propeller warning (same dialog as
    motor test) and the note "Yanlış atama motorların başka sırayla dönmesine yol açar".
  - Plugins can't reach this (UI-only path).

## Test outputs
- "Test" button per non-motor output: slider 1000–2000 + send
  `MAV_CMD_DO_SET_SERVO(instance, pwm)`; shows the ACK. **Disabled for motor functions**
  (motors are tested only in Motor test). Disabled while armed.
- Relays: list `RELAY1..6_FUNCTION`/`RELAYx_PIN` (4.5+ names; fall back to
  `RELAY_PIN`, `RELAY_PIN2`… if those exist instead) and On / Off buttons sending
  `MAV_CMD_DO_SET_RELAY(instance, 0|1)` with the ACK result. Disabled while armed.

## Files you may change
`crates/lunar-app/src/{setup.rs,session.rs,servo_functions.rs,lib.rs,telemetry.rs}`,
`crates/lunar-core/src/command.rs` (DO_SET_SERVO / DO_SET_RELAY builders + tests),
`crates/lunar-gcs/src/pages/setup.rs`, `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`.
`--setup-step` numbering may shift; keep the flag working by step name or update its
mapping in `app.rs` (allowed: that mapping only).

## Acceptance
fmt / clippy `-D warnings` / `cargo test --workspace` pass; unit tests for the function
table, validation (min<trim<max, range), motor-change detection, message builders; no
`unwrap()`/`expect()` outside tests; fits 1024x600; TR + EN.
