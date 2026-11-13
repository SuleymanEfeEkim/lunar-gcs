# 037b — SITL tests: compass calibration needs a reboot afterwards

Single-file task. Read only `crates/lunar-app/tests/sitl_smoke.rs`, `crates/lunar-app/src/session.rs` and `crates/lunar-app/src/setup.rs`.

## File you MAY edit
`crates/lunar-app/tests/sitl_smoke.rs` only.

## Problem (measured by the reviewer)
SITL finishes the onboard compass calibration in about one second and autosaves it. After that ArduPilot refuses to arm with STATUSTEXT "Arm: Compass calibrated requires reboot". Because `sitl_compass_cal_start_cancel` runs before `sitl_esc_calibration_refused_when_armed`, `sitl_motor_test_refused_when_armed` and `sitl_pause_and_rtl` (alphabetical order), those three fail to arm, and on the next full run `sitl_arm_takeoff_land` fails too.

## Change
1. `sitl_compass_cal_start_cancel`: accept either outcome after the start ACK — progress/Running then cancel → Idle, OR the calibration already finished (`compass_status` Success/Failed or a report arrived). In BOTH cases, at the end of the test, if `snapshot.setup.compass_reboot_required` is true or the calibration finished, call `session.setup_reboot_autopilot()`, wait for its outcome to be Ok (reboot is only allowed disarmed), then wait up to 60 s until the session is connected again and telemetry has a 3D GPS fix (SITL drops the TCP link while rebooting; use the existing helper style; reconnect with `connect_with_options` if the session reports disconnected).
2. Add a shared helper `async fn arm_on_ground(session: &Session) -> bool` that sends `send_arm(false)` and, while the newest vehicle event text starts with "PreArm" or "Arm:", retries every 2 s for up to 45 s (SITL needs time for EKF/GPS after a reboot). Print the last refusal text with `eprintln!` when it gives up. Use it in every test that arms on the ground (arm_takeoff_land, pause_and_rtl, motor_test_refused_when_armed, esc_calibration_refused_when_armed) instead of the single `send_arm` + 15 s wait, keeping each test's own assertions.
3. Nothing else.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'. Do not run the ignored SITL tests.
