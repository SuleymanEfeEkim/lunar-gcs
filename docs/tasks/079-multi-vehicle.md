# 079 — Multiple vehicles (v1: monitor several, command the selected one)

Read `AGENTS.md` first. Safety-relevant: every command must go to exactly the vehicle
the user selected. No new crates.

## Today
`Connection` locks onto the first autopilot HEARTBEAT (`VehicleIdentity`) and ignores
other system IDs; the session has one telemetry/state.

## Goal (v1)
One link (e.g. a mavlink-router UDP port or SITL with several instances) carrying several
autopilots (different sysids) → the GCS shows all of them, the user picks the **active**
vehicle, and all existing pages (Fly, Plan, Setup, Params, commands) work on the active
one exactly as today.

## Core (`lunar-core`)
- `Connection` keeps tracking the active vehicle as now, **plus** a lightweight
  `vehicles: watch<BTreeMap<u8 sysid, VehicleSummary>>` updated from every autopilot
  HEARTBEAT / GLOBAL_POSITION_INT / SYS_STATUS / VFR_HUD (sysid, mav_type, armed, mode
  custom_mode, lat/lon/alt, heading, battery %, last_seen). Entries expire after
  `vehicle_timeout`. Only components with compid 1 (autopilot) and type != GCS/ADSB/
  gimbal/camera/onboard-controller count.
- `Connection::set_active_vehicle(sysid)`: switches the identity all clients
  (commands, params, missions, calibrations, logs, FTP) target; resets per-vehicle state
  (param cache, mission state, stream requests → re-request streams for the new one,
  security monitor's vehicle id). Refuse if that sysid isn't present. Unit tests with two
  fake vehicles: commands after switching carry the new `target_system`; frames of the
  non-active vehicle never reach the active vehicle's telemetry/params.
- The security monitor must not flag the other vehicles' HEARTBEATs as foreign GCS.

## App + UI
- Session: `vehicles()` list in the snapshot; `select_vehicle(sysid)` (Permission
  FlightControl); refused while the **current** active vehicle is armed **and** a mission
  upload / param write / calibration is in progress (show why). Switching while armed is
  allowed (watching a swarm) but shows a toast "Aktif araç: #N".
- Top bar: when > 1 vehicle, a vehicle chip "#1 ▾" listing all (sysid, mode, battery,
  armed) to switch. Fly map: draw the non-active vehicles as smaller grey/blue icons with
  "#N" labels; clicking one selects it (with the same rules). Active vehicle stays the
  orange icon.
- Every confirm dialog that sends a vehicle command (arm, takeoff, mode, mission start,
  motor test, reboot...) shows "Araç #N" in its title when > 1 vehicle is present.

## SITL check (Claude runs it)
Two ArduCopter SITL instances on one UDP port via `--serial0 udpclient:127.0.0.1:14550`
with `SYSID_THISMAV` 1 and 2: both appear, switching changes telemetry, arming #2 arms
only #2.

## Files you may change
`crates/lunar-core/src/{connection.rs,command.rs,security/monitor.rs}` and the client
modules only where they read the target identity (`params/`, `mission/`, `calibration/`,
`logs/`, `ftp/` — target lookup lines only), `crates/lunar-app/src/{session.rs,telemetry.rs}`,
`crates/lunar-gcs/src/{app.rs,widgets/map_view.rs,widgets/shared.rs,widgets/top_bar.rs,pages/fly.rs}`,
the confirm-dialog helper, `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`.

## Acceptance
fmt / clippy `-D warnings` / `cargo test --workspace` pass (all existing tests unchanged
except where a test constructs an options struct); new unit tests above; no
`unwrap()`/`expect()` outside tests; fits 1024x600; TR + EN.
