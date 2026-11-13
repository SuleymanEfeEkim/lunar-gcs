# 037 — SITL smoke tests for Setup and Analyze features

Extend `crates/lunar-app/tests/sitl_smoke.rs` (see its header for the run command). Same rules as task 035: every test `#[ignore]`, named `sitl_*`, uses only the public `lunar_app` API the UI uses, polls with timeouts, leaves the vehicle disarmed on the ground and restores every parameter it changed.

## Files you MAY edit
`crates/lunar-app/tests/sitl_smoke.rs`. If a test shows that a public function the UI needs is missing, you may add it in `crates/lunar-app/src/setup.rs` or `crates/lunar-app/src/session.rs` (no behaviour change for existing callers). Forbidden: everything else.

## Tests to add
1. `sitl_level_and_gyro_cal` — level calibration and gyro calibration on the ground, disarmed; success only from the vehicle's COMMAND_ACK / STATUSTEXT.
2. `sitl_baro_cal` — barometer calibration, same rule.
3. `sitl_compass_cal_start_cancel` — start compass calibration, wait for at least one progress report (MAG_CAL_PROGRESS) within 20 s, then cancel; the state must return to idle. (Do not accept: SITL may not finish without motion.)
4. `sitl_flight_modes_write` — read FLTMODE1..6, write a changed FLTMODE2 through the Setup function, read back the echo, restore.
5. `sitl_failsafe_and_battery_params` — through the Setup functions write FS_GCS_ENABLE and BATT_LOW_VOLT to new values, check the echo, restore.
6. `sitl_rc_channels_live` — RC_CHANNELS arrives (≥ 8 channels, values 800..2200) within 5 s.
7. `sitl_dataflash_log_list` — request the log list (LOG_REQUEST_LIST) through the Analyze function; SITL has at least one log after test 4 of task 035 flew, so expect ≥ 1 entry with size > 0 within 10 s. Download the smallest log to a temp dir with progress and check the file size equals the reported size (timeout 120 s). Delete the temp file.
8. `sitl_esc_calibration_refused_when_armed` — arm on the ground in GUIDED, the ESC calibration function must refuse; disarm.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the ignored SITL tests and do not run the GUI.

## Note from the previous attempt
The last run stopped because it tried to read a file outside the repository (probably a dependency's source in the cargo registry). Never do that. Every API you need is in this repository: crates/lunar-app/src/*.rs, crates/lunar-core/src/** and the existing tests in crates/lunar-app/tests/sitl_smoke.rs. For MAVLink message field names copy what crates/lunar-core already uses. Fix compile errors from the cargo output only.
