# 066 — Fixes from the first real Cube Orange+ bench test

Found on 2026-12-16 with a real Cube Orange+ (ArduCopter 4.4.4) + Here 3+ over USB.

## 1. "Reboot required" is invisible (user missed it after accelerometer calibration)
After accel calibration the vehicle sent `PreArm: Accels calibrated requires reboot`; only compass
calibration has a reboot banner (`pages/setup.rs`, `compass_reboot_required`). The user never saw it.

- `lunar-app`: add `reboot_required: Option<RebootReason>` (or a reason string) to `SessionSnapshot`.
  Set it when a vehicle STATUSTEXT contains (case-insensitive) `requires reboot`, `reboot required`,
  `reboot to take effect`, or when compass calibration reports `reboot_required` (keep the existing
  compass flag working). Store the vehicle's text as the reason.
  Clear it when the vehicle actually rebooted: link lost and the vehicle reconnects, or
  `SYSTEM_TIME.time_boot_ms` / `HEARTBEAT` gap shows a new boot (boot time went backwards), or a new
  connection is opened. Never clear it on a timer.
- `lunar-gcs`: an app-wide banner in the same place and style as the existing alert banner
  (`EKF güvenilmez …` row under the instrument strip), warning tone, visible on every page:
  "Araç yeniden başlatılmalı: <vehicle text>" + button "Yeniden başlat". The button opens the existing
  confirm dialog and then calls `session.setup_reboot_autopilot()`. Disabled while armed (tooltip
  "Önce disarm edin"). No close/dismiss button that hides it before a reboot.
- Unit tests: STATUSTEXT matching (the three phrases, case-insensitive, `PreArm:` prefix), cleared by a
  boot-time reset, not cleared without one.

## 2. Position 0,0 shown as real data (violates "no fake data")
With no GPS fix the vehicle card shows `Konum 0.000000, 0.000000` and the map centers on 0,0 (ocean,
zoom 17, "Map data not yet available"). ArduPilot sends lat=lon=0 when it has no position.
- Treat lat==0 && lon==0 (and non-finite) as "no position" everywhere position is shown or used:
  vehicle card (`widgets/fly_tools.rs`, `FlyPositionLabel`) shows "—"; map does not draw the vehicle
  marker at 0,0 and does not auto-center/follow to 0,0 (keep the previous view or the default start view).
  Home at 0,0 likewise.
- Add a small shared helper (e.g. `lunar_app::telemetry::valid_position(lat, lon) -> bool`) with tests.

## 3. `--connect serial:auto` does not work in the GUI
`lunaruav-gcs-native --connect serial:auto[:BAUD]` shows "Seri port hatası: auto: …". The CLI resolves
`auto` with `lunar_core::link::usb_ids::find_autopilot_port()`. Do the same in the GUI connect path
(app.rs startup connect and anywhere a link string from `--connect` is parsed). Default baud 115200.
If no autopilot port is found, show the existing connection error with a clear text
("USB'de uçuş kontrolcüsü bulunamadı").

## Files you may touch
- `crates/lunar-app/src/{session.rs,alerts.rs,setup.rs,telemetry.rs}` (+ `lib.rs` only if a module export is needed)
- `crates/lunar-gcs/src/{app.rs}`, `crates/lunar-gcs/src/widgets/{fly_tools.rs,map_view.rs,instrument_panel.rs,top_bar.rs,connection_bar.rs,shared.rs}`,
  `crates/lunar-gcs/src/pages/{fly.rs,setup.rs}`, `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
Nothing else. No new dependencies.

## Rules
- AGENTS.md. No unwrap/expect outside tests. No fake data; banner text comes from the vehicle.
- The reboot button goes through the confirm dialog and is refused while armed.
- Fits 1024x600 and 1280x720, dark and light; correct Turkish UTF-8.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.

## Done when
- fmt, clippy (-D warnings), workspace tests pass.
- Reviewer: in SITL, a vehicle STATUSTEXT "requires reboot" (e.g. after a level/accel calibration or an
  INS_* change) shows the banner on every page; reboot clears it after the vehicle comes back.
- With no GPS the vehicle card shows "—" and the map is not dragged to 0,0.
- `--connect serial:auto` connects to the Cube's MAVLink port.
