# 014 — Stage 6: Setup (Kurulum) page — frame, calibrations, RC, flight modes, battery, failsafe, motor test

Read `AGENTS.md`, `docs/ROADMAP.md` Aşama 6, `docs/SPEC.md` §2.8 (calibration table) and §6 (UI), existing `command.rs`, `params/`, `connection.rs`, bridge and UI stores. **Safety-critical** (motor test, calibration writes): no unwrap/expect outside tests, unit tests per flow, never hold std locks across await, propeller warnings and slide-to-confirm, nothing reports "done" without the vehicle's real message.

## Files you MAY create / edit
`crates/lunar-core/src/calibration/*` (new), `crates/lunar-core/src/lib.rs`, `crates/lunar-core/src/connection.rs` (route MAG_CAL_PROGRESS/REPORT, COMMAND_LONG ACCELCAL_VEHICLE_POS from vehicle, RC_CHANNELS to the calibration engine), `crates/lunar-core/src/command.rs` (only new helpers), `crates/lunar-core/tests/sitl_calibration.rs` (ignored), `src-tauri/src/bridge.rs`, `src-tauri/src/lib.rs`, `ui/src/pages/SetupPage.tsx`, `ui/src/components/setup/*`, `ui/src/lib/*`, `ui/src/store/*` (new setup store), i18n, tests. No new dependencies.

## Core (`calibration`)
- Gyro (241 p1=1), Level (241 p5=2), Baro (241 p3=1): command + ACK.
- Accelerometer 6-position: start 241 p5=1; vehicle requests positions via COMMAND_LONG `MAV_CMD_ACCELCAL_VEHICLE_POS` (42429) param1 = position (1 Level … 6 Back, 16777215 success, 16777216 failed); UI shows the requested position with an illustration; user clicks "Hazır" → GCS sends 42429 with the same position. Completion from STATUSTEXT "Calibration successful"/"FAILED" or the success/failed position codes. Cancel button.
- Compass onboard: 42424 (p1=0 all, p3=1 autosave) → MAG_CAL_PROGRESS (% per compass) → MAG_CAL_REPORT (fitness, status); accept 42425, cancel 42426; reboot hint afterwards.
- RC: stream RC_CHANNELS at 20 Hz while on the RC screen (SET_MESSAGE_INTERVAL 65), record min/max per channel, trim when sticks centred; write RCx_MIN/MAX/TRIM via the param engine (protected → confirm); RCMAP_ROLL/PITCH/THROTTLE/YAW selection; RCx_REVERSED toggles.
- Flight modes: FLTMODE_CH + FLTMODE1..6 read/write; live active slot from the mode channel PWM (ArduPilot bands: <1231, <1361, <1491, <1621, <1750, ≥1750).
- Motor test: MAV_CMD_DO_MOTOR_TEST (209) p1 motor (1-based), p2 0 (percent), p3 throttle % (max 20 by default, slider capped), p4 seconds (max 5); only when disarmed; ACK required.
- ESC calibration: only instructions + `ESC_CALIBRATION=3` write with double confirm and propeller warning (hardware pending note).
- Unit tests with the fake vehicle for: accel position handshake, compass progress→report→accept, RC min/max recording, motor test refused when armed.

## UI — Setup page (wizard layout from SPEC §6)
Left step list with status ticks (only from real results), right content, bottom Geri/İleri. Steps: Çerçeve (FRAME_CLASS/FRAME_TYPE with simple drawings), İvmeölçer, Level, Pusula, Kumanda (RC bars + min/max/trim + mapping + reverse), Uçuş modları, Güç/Batarya (BATT_MONITOR, BATT_CAPACITY, voltage/current scaling fields), Failsafe (FS_THR_ENABLE/VALUE, FS_GCS_ENABLE, BATT_FS_LOW_ACT/CRT_ACT, FENCE_ENABLE — from the params engine), Motor testi, ESC. Steps needing hardware show "Donanım bekliyor" where SITL cannot do it. Every write uses the param engine with real echo results; every danger action uses the existing ConfirmDialog (portal) with the propeller warning.
Must fit 1024×600: step list collapses to a select below 1100 px width; content scrolls internally.

## SITL test (ignored)
Level calibration ACK; compass calibration start → progress events → report or cancel; flight mode params read/write round trip; motor test refused while armed.

## Verify (only these commands, typed exactly)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test'.
