# 008 — Stage 4: vehicle commands (safety-critical)

Read `AGENTS.md`, `docs/ROADMAP.md` Aşama 4, `docs/SPEC.md` §2.4–2.5, `docs/SECURITY.md`, and the current code: `crates/lunar-core/src/connection.rs`, `crates/lunar-core/src/security/{monitor,arm_gate}.rs`, `src-tauri/src/bridge.rs`, `ui/src/store/connection.ts`, `ui/src/pages/FlyPage.tsx`, `ui/src/components/map/FlyMap.tsx`.
**Safety-critical:** no `unwrap/expect` outside tests, every rule below has a unit test, Claude reviews line by line and tests on SITL.

## Files you MAY create / edit
- `crates/lunar-core/src/command.rs` (new), `crates/lunar-core/src/lib.rs` (add `pub mod command;`), `crates/lunar-core/src/connection.rs`, `crates/lunar-core/src/security/monitor.rs` (only to call `note_own_mode_request`), `crates/lunar-core/src/vehicle.rs` (mode name ↔ number both ways)
- `crates/lunar-core/tests/sitl_commands.rs` (new, `#[ignore]` like `sitl_signing.rs`)
- `crates/lunar-cli/src/main.rs` (new subcommands below)
- `src-tauri/src/bridge.rs`, `src-tauri/src/lib.rs` (register commands)
- `ui/src/lib/commands.ts` (new), `ui/src/store/connection.ts`, `ui/src/components/fly/ActionBar.tsx` (new), `ui/src/components/fly/ConfirmDialog.tsx` (new), `ui/src/components/fly/*.test.tsx`, `ui/src/pages/FlyPage.tsx`, `ui/src/components/map/FlyMap.tsx` (guided "go here" only), `ui/src/i18n/locales/tr.json`, `en.json`
No new dependencies.

## 1. Core command engine (`command.rs`)
```rust
pub enum CommandSource { User, Plugin(String) }          // logged with every command
pub struct CmdOpts { pub timeout: Duration /*1.5 s*/, pub retries: u8 /*3*/, pub source: CommandSource }
pub enum CommandError { Rejected { result: MavResult, reasons: Vec<String> }, Timeout, NoVehicle, Blocked(Vec<ArmBlocker>), Link(LinkError) }
```
- `CommandClient` (cloneable) obtained from `Connection::commands()`; `command_long(cmd: MavCmd, params: [f32; 7], opts) -> Result<MavResult, CommandError>`.
- Sends COMMAND_LONG to the locked vehicle (sysid/compid from VehicleIdentity); waits for COMMAND_ACK with the same `command` from that vehicle; on timeout resends with `confirmation` +1 up to `retries`; `MAV_RESULT_IN_PROGRESS` extends the wait (up to 30 s) without resending.
- Result `ACCEPTED` → Ok. Any other result → `Rejected` with `reasons` = STATUSTEXTs from the vehicle in the 2 s before the ACK plus 0.5 s after (pre-arm messages), deduplicated.
- One in-flight command per `MavCmd` at a time (second call waits or returns an error — your choice, document it).
- Implementation: the Connection run loop already sees every frame; route COMMAND_ACK + STATUSTEXT to pending requests via a channel/map inside the run task. Do not add a second reader.
- `tracing::info!` every command with source, cmd, params, result.

## 2. High-level operations (also in `command.rs`)
- `arm(force: bool)` / `disarm(force: bool)` — MAV_CMD_COMPONENT_ARM_DISARM (param1 1/0; param2 21196 only when force). **Arm** first evaluates `arm_gate::arm_blockers(ctx)` built from live state (link signing, last vehicle heartbeat signature, MAVLink1 seen from vehicle, ForeignGcs/ForeignCommand in last 30 s, link degraded). If blockers exist → `Err(Blocked(..))` unless `allow_blocked_arm: true` is set in `ConnectionOptions` (dev/SITL setting, default **false**). Disarm is never blocked.
- `set_mode(mode: u32)` — MAV_CMD_DO_SET_MODE (param1 = 1, param2 = mode); calls `monitor.note_own_mode_request(mode)` **before** sending so the change is "expected".
- `takeoff(alt_m: f32)` — requires vehicle armed and mode GUIDED (return a clear error otherwise; do not auto-arm); MAV_CMD_NAV_TAKEOFF param7 = alt (1..=120 m, validated).
- `land()` → set_mode(LAND=9); `rtl()` → set_mode(RTL=6).
- `goto(lat, lon, rel_alt_m)` — only in GUIDED; sends SET_POSITION_TARGET_GLOBAL_INT (frame MAV_FRAME_GLOBAL_RELATIVE_ALT_INT, type_mask = position only) — no ACK exists, so return Ok after send; validate lat/lon ranges and alt 1..=120 m.
- Unit tests with the FakeVehicle UDP pattern from connection.rs: ACK accepted; ACK denied + STATUSTEXT reasons; timeout + retries (confirmation increments); IN_PROGRESS then ACCEPTED; arm blocked by unsigned link; arm allowed with `allow_blocked_arm`; set_mode marks the change expected (no `expected:false` ModeChanged when the fake vehicle switches to it); takeoff refused when not GUIDED/armed; goto validation.

## 3. CLI (`lunar-cli`)
Subcommands on a link (with `--key/--passphrase`, plus `--allow-blocked-arm`): `arm`, `disarm`, `mode <NAME|NUMBER>`, `takeoff <ALT>`, `land`, `rtl`. Print result and rejection reasons.

## 4. SITL test (`tests/sitl_commands.rs`, ignored)
On an unsigned SITL link with `allow_blocked_arm: true`: set GUIDED → arm → takeoff 10 m → wait until alt_rel > 8 m (from GLOBAL_POSITION_INT, timeout 30 s) → RTL → wait landed+disarmed (timeout 90 s). Also: arm while in a mode that rejects → reasons not empty.

## 5. Bridge + UI
- Tauri commands: `cmd_arm(force)`, `cmd_disarm(force)`, `cmd_set_mode(mode)`, `cmd_takeoff(alt)`, `cmd_land()`, `cmd_rtl()`, `cmd_goto(lat, lon, alt)`, `set_allow_blocked_arm(bool)` (dev setting; stored in the bridge, applied on next connect). Errors map to `UiError` with Turkish `messageTr`: rejected (include reasons), timeout, no vehicle, blocked (list blockers in Turkish), invalid input.
- `ActionBar` (bottom centre over the map, fixed layer, ≥ 44 px buttons): Arm/Disarm, Mode select (all ArduCopter modes from SPEC 2.4), Takeoff (altitude input, default 10 m), Land, RTL. Disabled with a tooltip when not connected. Shows a spinner while a command is in flight and the result toast ("Kabul edildi" only after a real ACCEPTED ACK; red with reasons when rejected).
- **ConfirmDialog** for Arm, Disarm-in-flight (when alt_rel > 1 m), Takeoff: title, consequence text, **propeller warning for arm** ("Pervanelerin çevresinde kimse olmadığından emin olun"), and a **slide-to-confirm** control (keyboard alternative: hold Enter 1 s). Arm dialog lists arm-gate blockers if any; when blocked and dev override is off, the confirm control is disabled and explains why.
- Guided "go here": in GUIDED mode, right-click (or long-press) on the map opens a small menu "Buraya git (irtifa X m)" → ConfirmDialog → `cmd_goto`. Draw the target marker until reached (< 2 m) or mode changes.
- Settings page: a "Geliştirici" section with the `allow_blocked_arm` toggle, red warning text, default off.
- Tests: ActionBar disabled when idle; arm opens dialog with propeller warning; blocked arm shows blocker list and disabled confirm; toast only on accepted result (mock invoke).

## Acceptance (Claude runs)
cargo fmt/clippy (-D warnings)/test; ignored SITL tests run by Claude; `npm --workspace ui run typecheck|lint|test|build` with zero lint warnings; only listed files changed.

## Notes
Do NOT run any terminal commands (blocked; aborts the session). Print a short summary.
