# 036 — Fixes from the first SITL run + last small polish

The SITL smoke test (`crates/lunar-app/tests/sitl_smoke.rs`) was run against ArduCopter SITL: 4 of 6 pass (connect, arm/takeoff/land, pause/RTL, motor-test guard). Two fail.

## Files you MAY edit
`crates/lunar-app/src/session.rs`, `crates/lunar-app/src/mission.rs`, `crates/lunar-app/src/setup.rs`, `crates/lunar-app/tests/sitl_smoke.rs`, `crates/lunar-gcs/src/pages/plugins.rs`, `crates/lunar-gcs/src/pages/setup.rs`. Forbidden: everything else (`lunar-core` is forbidden).

## 1. Real app bug: mission upload right after connect fails
`sitl_mission_upload_readback` fails with `UiError { message_tr: "Yükleme başarısız", detail: "Görev aktarımı zaten devam ediyor (Mission)" }`. On connect the session starts an automatic mission download; an upload started while that download runs is rejected by the core. A user who presses "Yükle" in the first seconds gets the same error.
Fix in `Session`: serialize all mission transfers of one session (upload, upload-and-start, download/read, clear, the start-mission guard download, and the automatic download on connect) behind one `tokio::sync::Mutex<()>` held for the whole transfer (a tokio mutex, never a std lock across `.await`). A queued transfer waits (max 20 s, then "Görev aktarımı meşgul, tekrar deneyin"). Unit test with the fake UDP vehicle: start a download that the fake vehicle answers slowly, start an upload immediately → the upload succeeds after the download.

## 2. Test bug: parameter name
`sitl_param_write_readback` fails with "WPNAV_SPEED parametresi SITL'den okunamadi". Recent ArduCopter renamed several WPNAV_* parameters (see docs/tasks/009b-param-renames.md). Use a parameter that exists in every ArduCopter 4.x: `RTL_ALT` (cm). Wait for the full parameter pull to finish (status Done, timeout 90 s) before reading, instead of polling `get` for 30 s. Restore the original value at the end.

## 3. RC write: only calibrated channels
`write_rc_params` now writes MIN/MAX/TRIM for all 8 channels, so channels that were never moved during calibration get the UI defaults 1000/1500/2000 and overwrite the vehicle's real values. Pass a `calibrated: [bool; 8]` (a channel counts as calibrated when its captured min/max moved at least 200 µs apart during this calibration) and write MIN/MAX/TRIM only for those; still validate them; RCMAP and REVERSED are written as before. Update the Setup page call and the test.

## 4. Plugins page spacing
Detail panel: "Örnek Eklenti Av0.1.0" needs a space before the version ("Örnek Eklenti A  v0.1.0", version muted), and "Geliştirici:LUNAR UAV", "Konum:plugins\ornek-a" need a space after the colon.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the ignored SITL tests and do not run the GUI.
