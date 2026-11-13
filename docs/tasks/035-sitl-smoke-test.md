# 035 — SITL smoke test for the native app's vehicle actions

Every vehicle action of the native app must be proven against ArduCopter SITL. Write an automated test the reviewer runs by hand against a running SITL.

## Files you MAY create / edit
`crates/lunar-app/tests/sitl_smoke.rs` (new). Forbidden: everything else. No new dependencies (use what lunar-app already has in [dependencies] and [dev-dependencies]; if you need tokio test macros they are already used in lunar-app tests).

## Shape
- Every test is `#[ignore]` (normal `cargo test --workspace` must not need SITL) and named `sitl_*`.
- Link from env var `LUNAR_SITL_LINK`, default `tcp:127.0.0.1:5762`.
- Use only the public `lunar_app` API that the UI uses (`Session` or the public functions in `commands`, `params`, `mission`, `setup`). Poll `session.snapshot()` with timeouts; never sleep blindly longer than needed. Every wait has a timeout and a clear assert message in Turkish or English.
- Tests run one after another against the same SITL, so run them with `--test-threads=1` and make each test leave the vehicle disarmed on the ground (land/disarm in a cleanup step, also on failure where possible).

## Tests
1. `sitl_connect_and_telemetry` — connect, wait ≤ 15 s for Connected, heartbeat, GPS fix ≥ 3D, battery voltage present.
2. `sitl_param_write_readback` — write `WPNAV_SPEED` to a new value through the same function the Parameters page uses, read back the PARAM_VALUE echo, then restore the old value.
3. `sitl_mission_upload_readback` — build a 3-waypoint draft around home (50 m square, 20 m alt), upload with the same function the Plan page uses, download again and compare with `missions_equal`, then clear.
4. `sitl_arm_takeoff_land` — GUIDED → arm (the ACK must come from the vehicle) → takeoff 10 m → wait relative altitude ≥ 8 m (timeout 40 s) → land → wait disarmed (timeout 60 s).
5. `sitl_pause_and_rtl` — GUIDED → arm → takeoff 10 m → goto a point 30 m north → after 3 s Duraklat (BRAKE) → mode must become BRAKE and ground speed < 1 m/s within 8 s → RTL → wait disarmed at home (timeout 90 s).
6. `sitl_motor_test_refused_when_armed` — arm on the ground in GUIDED, call the motor-test function → must be refused without sending the command; disarm.

At the top of the file write a doc comment with the exact command:
`cargo test -p lunar-app --test sitl_smoke -- --ignored --test-threads=1 --nocapture`

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the ignored tests and do not run the GUI.
