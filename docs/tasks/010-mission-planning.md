# 010 — Stage 7: mission planning (missions, geofence, rally)

Read `AGENTS.md`, `docs/ROADMAP.md` Aşama 7, `docs/SPEC.md` §2.7, and the existing core (`connection.rs`, `command.rs`, `params/`), bridge and UI (map components, stores). Uploading a mission changes what the vehicle will fly: **safety-relevant** — unit tests for every protocol path, SITL test, Claude reviews.

## Files you MAY create / edit
- `crates/lunar-core/src/mission/{mod.rs,protocol.rs,plan_file.rs,geo.rs}` (new), `crates/lunar-core/src/lib.rs`, `crates/lunar-core/src/connection.rs` (route MISSION_* messages; `Connection::missions()`), `crates/lunar-core/src/command.rs` (only `start_mission()` = set AUTO + MAV_CMD_MISSION_START when armed)
- `crates/lunar-core/tests/sitl_mission.rs` (new, ignored)
- `crates/lunar-cli/src/main.rs` (`mission download FILE.plan`, `mission upload FILE.plan`, `mission clear`)
- `src-tauri/src/bridge.rs`, `src-tauri/src/lib.rs`
- `ui/src/lib/mission.ts`, `ui/src/store/mission.ts`, `ui/src/pages/PlanPage.tsx`, `ui/src/components/plan/*`, `ui/src/components/map/*` (shared map pieces may be extracted so Fly and Plan reuse them), Fly map overlay of the active mission, i18n, tests.
No new dependencies (serde_json is available in core via workspace — add it to lunar-core Cargo.toml `serde`/`serde_json` workspace deps if needed and say so).

## 1. Protocol (SPEC 2.7), for mission_type MISSION (0), FENCE (1), RALLY (2)
- Upload: MISSION_COUNT → answer each MISSION_REQUEST_INT (also accept legacy MISSION_REQUEST) with MISSION_ITEM_INT(seq) → final MISSION_ACK; per-request timeout 1.5 s, 5 retries of the last item/count; abort with the ACK error (`MAV_MISSION_*`) mapped to a Turkish reason.
- Download: MISSION_REQUEST_LIST → MISSION_COUNT → request each seq with MISSION_REQUEST_INT → MISSION_ITEM_INT → send MISSION_ACK(accepted). Retries as above.
- Clear: MISSION_CLEAR_ALL → ACK.
- ArduPilot: seq 0 is home; the user list starts at seq 1. Upload always sends a home item at seq 0 (current home if known, else first waypoint position).
- Track MISSION_CURRENT (active seq) and MISSION_ITEM_REACHED → events for the UI.
- Progress events for upload/download (done/total). One transfer at a time per type.
- Unit tests with the fake-vehicle UDP pattern: upload ok; upload with a dropped request (retry); vehicle NACK (e.g. MAV_MISSION_NO_SPACE) surfaces; download ok; download with missing item retry; clear; fence and rally types use the right mission_type.

## 2. Model + QGC `.plan` compatibility
- `MissionItem { seq, frame, command, current, autocontinue, params[1..4], x (lat 1e7 int), y (lon 1e7 int), z (alt m) }` and helpers for common commands: NAV_WAYPOINT (16), NAV_LOITER_TIME (19), NAV_RETURN_TO_LAUNCH (20), NAV_LAND (21), NAV_TAKEOFF (22), DO_CHANGE_SPEED (178), DO_SET_ROI (201), DO_JUMP (177).
- Read/write QGroundControl `.plan` JSON (fileType "Plan", version 1): `mission.items` (SimpleItem: command, frame, params[7], autoContinue, doJumpId, AMSLAltAboveTerrain, Altitude, AltitudeMode), `mission.plannedHomePosition`, `geoFence.polygons` (inclusion/exclusion) + `geoFence.circles`, `rallyPoints.points`. Unknown complex items (survey etc.) → error listing what is unsupported, never silently dropped. Round-trip unit test with a hand-written sample `.plan` (inline string).
- Geofence polygons/circles map to FENCE mission items (MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION/EXCLUSION 5001/5002, CIRCLE 5003/5004); rally to MAV_CMD_NAV_RALLY_POINT (5100).
- `geo.rs`: distance (haversine), total route length, estimated time at a given speed (default WPNAV_SPEED from params if loaded, else 5 m/s); unit tests.

## 3. Validation before upload
Reject (Turkish reasons): no items; altitude ≤ 0 or > 120 m relative (TEKNOFEST/regulation default; configurable later); waypoint farther than 2 km from home (warn, needs confirm); first item not TAKEOFF when the vehicle is on the ground (warn); fence that does not contain home (danger, block).

## 4. UI — Plan page
- Same map component as Fly (satellite/street, gestures). Left panel: item list (drag to reorder, select, delete), per-item editor (command select with Turkish labels, altitude, hold time, speed), mission totals (distance, est. time, item count).
- Map: click adds a waypoint at default altitude (input in toolbar, default 30 m); drag markers to move; numbered markers + route line; home "H"; selected item highlighted.
- Tool tabs: Görev / Geofence (draw polygon by clicking, close by clicking first vertex; circle by click + drag radius; inclusion/exclusion toggle) / Rally (click to add).
- Toolbar: Yükle (araca), İndir (araçtan), Temizle (araçta; ConfirmDialog), Aç (.plan), Kaydet (.plan), progress bar during transfers, result toasts only from real ACKs.
- Validation results shown before upload in a ConfirmDialog (danger blocks, warn needs confirm).
- Fly page: show the uploaded mission (route + numbered markers, faded) and highlight the current item from MISSION_CURRENT. ActionBar gets "Görevi başlat" (ConfirmDialog; requires armed; calls `start_mission`).
- Tests: adding/removing/reordering items in the store; totals; validation messages; plan file import error for unsupported items.

## 5. SITL test (ignored)
Upload a 4-waypoint mission + fence + 1 rally; download each type and compare; clear; optional flight: GUIDED→arm→takeoff 10 m→start mission→wait MISSION_ITEM_REACHED for the last waypoint (timeout 180 s)→RTL.

## Acceptance
cargo fmt/clippy -D warnings/test; `npm --workspace ui run typecheck|lint|test|build` zero warnings; only listed files changed.

## Notes
Do NOT run any terminal commands (blocked; aborts the session).
