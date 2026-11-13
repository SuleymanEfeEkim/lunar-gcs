# 034 — Setup page: safety fixes from code review (safety-critical)

## Files you MAY edit
`crates/lunar-app/src/setup.rs`, `crates/lunar-app/src/session.rs`, `crates/lunar-gcs/src/pages/setup.rs`. Forbidden: everything else.

## 1. RC write reports success when writes failed
`write_rc_params` in `crates/lunar-app/src/setup.rs` ignores the result of every `RC{n}_REVERSED / _MIN / _MAX / _TRIM` write (`let _ = params.set(...)`). The UI then says the write succeeded. Collect every failure; if any write failed return `UiError` "Kumanda parametrelerinin bir kısmı yazılamadı" with the failed parameter names in the detail. Also validate before writing: MIN < TRIM < MAX, all within 800..2200, RCMAP values 1..16 and all four distinct — otherwise refuse without writing anything. Unit test with the fake vehicle: one parameter never echoes → error lists its name.

## 2. ESC calibration write while armed
`write_esc_calibration` has no armed guard. Take `&CommandClient` and refuse with "Araç arm durumundayken ESC kalibrasyonu ayarlanamaz" when `cmd.is_armed_or_arming()`. Unit test: armed → refused, no PARAM_SET sent.

## 3. Firmware: the vehicle is rebooted before the file is checked
`flash_firmware` sends `reboot_to_bootloader` first and only then loads the .apj and compares the board id. A wrong or broken file leaves the vehicle sitting in the bootloader. Order must be: armed check → USB check → load and parse .apj → board-id check → only then reboot to bootloader → flash. Also `crates/lunar-gcs/src/pages/setup.rs` calls `session.setup_flash_firmware(source_type, source, None)`: pass the board id detected on the Firmware step (from the vehicle's AUTOPILOT_VERSION / detected board) instead of `None`; if no board was detected, refuse to flash with "Kart algılanmadı, firmware yüklenmedi". Firmware flashing stays marked "Donanım bekliyor".

## 4. Dialog titles
Setup confirm dialog titles are Title Case ("Firmware Yükle", "Pusula Kalibrasyonunu Kabul Et", "Kumanda Parametrelerini Kaydet", "Motor 1 Testini Başlat", "ESC Kalibrasyonu"). Use sentence case ("Firmware yükle", "Pusula kalibrasyonunu kabul et", …).

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
