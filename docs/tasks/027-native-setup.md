# 027 — Native app: Setup (Kurulum) page (N6) — safety-critical

Read `AGENTS.md`, `docs/NATIVE-UI.md`, `docs/design/DESIGN.md`, the native crates, and as the reference to port: `ui/src/pages/SetupPage.tsx`, `ui/src/components/setup/*`, `ui/src/store/setup.ts`, the `calib_*`, `motor_test`, `firmware_*`, `reboot` commands in `src-tauri/src/bridge.rs`, `docs/tasks/014-setup-calibration.md`, `docs/tasks/018-firmware-upload.md`.

## Files you MAY create / edit
`crates/lunar-app/**`, `crates/lunar-gcs/**`, root `Cargo.toml` (workspace deps: add `lunar-firmware` to lunar-app). Forbidden: `crates/lunar-core/**`, `crates/lunar-firmware/**`, `src-tauri/**`, `ui/**`. No new dependencies.

## lunar-app `setup.rs`
Wrappers over `lunar_core::calibration::CalibrationClient`, `CommandClient` (reboot), `ParamClient` and `lunar_firmware`, exposing state the UI polls: accel 6-position flow (requested position, confirm position, done/failed), level, gyro, baro, compass (per-compass progress, report, accept/cancel, reboot-required flag), RC live channels + min/max/trim capture and write, flight-mode slots (FLTMODE_CH, FLTMODE1..6, live active slot), battery params, failsafe params, motor test, ESC calibration write, firmware (detect board, list versions, flash with progress). Every "done" comes from the vehicle's real message. Keep every guard that exists in the core/bridge: motor test refused while armed (and in the 3 s arm-ACK window), throttle ≤ 20 %, duration ≤ 5 s; firmware only over a USB link, never while armed, board-id mismatch refused. Turkish errors. Tests with the fake vehicle for: accel handshake state machine, compass progress→report→accept, motor test refused when armed.

## Setup page (wizard, SPEC §6)
Left step list (11 steps, a tick only for steps that really completed in this session), right content, bottom Geri / İleri: 1 Firmware, 2 Çerçeve (FRAME_CLASS/TYPE with simple painter drawings), 3 İvmeölçer, 4 Seviye & sensörler (level, gyro, baro), 5 Pusula, 6 Kumanda (RC bars, min/max/trim, reverse, RCMAP), 7 Uçuş modları, 8 Güç & batarya, 9 Failsafe, 10 Motor testi, 11 ESC.
- Danger actions (motor test, ESC calibration, firmware flash, compass accept, RC write) use the existing confirm dialog + **slide-to-confirm** with the propeller warning; sliders capped at 20 % / 5 s.
- Steps that need real hardware show "Donanım bekliyor — gerçek kartta henüz denenmedi" (firmware flash, ESC).
- States: not connected ("Araç bağlı değil"), parameters not loaded yet, in progress, error text.
- Below 1100 px width the step list becomes a combo box.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
