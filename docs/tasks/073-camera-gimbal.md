# 073 — Camera and gimbal control

Read `AGENTS.md` first. Sends commands to the vehicle: every action needs the real
`COMMAND_ACK` (no fake "done"), same permission as other flight commands. No new crates.

## Commands (lunar-core, `command.rs`, unit-tested message builders)
- Take one photo: `MAV_CMD_DO_DIGICAM_CONTROL` (param5 = 1 shoot). (ArduPilot 4.4+ also
  accepts `MAV_CMD_IMAGE_START_CAPTURE` — use DIGICAM_CONTROL, it works with `CAMx_TYPE`
  servo/relay cameras.)
- Trigger by distance on/off: `MAV_CMD_DO_SET_CAM_TRIGG_DIST` (param1 metres, 0 = off).
- Gimbal: `MAV_CMD_DO_MOUNT_CONTROL` (param1 pitch deg, param3 yaw deg, param7 =
  `MAV_MOUNT_MODE_MAVLINK_TARGETING` = 2), plus "neutral" (mode 1) and "RC targeting"
  (mode 3) presets. Pitch clamp −90..+30, yaw −180..180.
- Region of interest: `MAV_CMD_DO_SET_ROI_LOCATION` (lat, lon, alt) and
  `MAV_CMD_DO_SET_ROI_NONE`.
Each returns the `COMMAND_ACK` result through the existing command path.

## Telemetry
Show gimbal attitude when the vehicle reports it: `GIMBAL_DEVICE_ATTITUDE_STATUS`
(quaternion → pitch/yaw) or `MOUNT_STATUS` (ArduPilot legacy) — whichever arrives;
"—" when neither does. Photo count from `CAMERA_FEEDBACK` (ArduPilot) increments a
counter per image (real feedback only).

## UI
1. Fly page: a compact **Kamera** widget for the dashboard (same widget system as others,
   default hidden in "Varsayılan", visible in "TEKNOFEST" layout): "Fotoğraf çek" button,
   trigger-distance field + on/off, gimbal pitch slider (−90..30) and yaw slider, Neutral /
   RC buttons, live gimbal attitude, photo counter. Disabled with a reason when there is no
   vehicle or the role can't command.
2. Map right-click menu: "Buraya bak (ROI)" and "ROI'yi kaldır" next to the existing
   "Buraya git".
3. Plan page: mission item types "Fotoğraf çek", "Mesafeyle tetikle", "Gimbal açısı",
   "ROI" in the add-item menu, edited with the same item editor (they are DO_ commands,
   no map position except ROI).

## SITL check (document in the task result, Claude runs it)
`CAM1_TYPE=1` (servo), `MNT1_TYPE=1` (servo) + `SERVO9_FUNCTION=7` etc.; photo → ACK
ACCEPTED and `CAMERA_FEEDBACK`; mount control → `MOUNT_STATUS`/servo output changes.

## Files you may change
`crates/lunar-core/src/command.rs`, `crates/lunar-app/src/{session.rs,telemetry.rs,mission.rs}`,
`crates/lunar-gcs/src/widgets/{dashboard.rs,map_view.rs,shared.rs}` (or wherever widgets
are registered), new `crates/lunar-gcs/src/widgets/camera_widget.rs` (+ `widgets/mod.rs`),
`crates/lunar-gcs/src/pages/{fly.rs,plan.rs}`, `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`,
the layout preset file(s) for "TEKNOFEST".

## Acceptance
fmt / clippy `-D warnings` / `cargo test --workspace` pass; message builder unit tests;
no `unwrap()`/`expect()` outside tests; fits 1024x600; TR + EN.
