# 042a — Session: commands on behalf of a remote user (safety-critical)

Read `docs/REMOTE.md` (decisions 3 and 4) first.

## Read ONLY
`docs/REMOTE.md`, `crates/lunar-app/src/auth.rs` (Role, Permission, allows, User), `crates/lunar-app/src/session.rs` (only: `fn authorize`, `fn record_audit`, and the bodies of `send_arm`, `send_disarm`, `send_set_mode`, `send_takeoff`, `send_land`, `send_rtl`, `send_pause`, `send_goto`, `send_start_mission`).

## File you MAY edit
`crates/lunar-app/src/session.rs` only.

## Changes
1. `pub(crate) fn authorize_as(&self, actor: &User, perm: Permission, action: &str) -> bool` — same as `authorize` but uses the given actor (no implicit local admin); audit user "uzak:<username>", role label; pushes a Gcs event "uzak:<user> (<rol>): <action>" (Warning "— yetki yok" when refused). Does NOT send a CommandOutcome on refusal (the caller replies to the remote client).
2. `pub enum RemoteCommand { Arm, Disarm, SetMode(u32), Takeoff(f32), Land, Rtl, Pause, Goto { lat: f64, lon: f64, alt: f32 }, StartMission }` with `pub fn permission(&self) -> Permission` using the same mapping as the local methods (Arm/Disarm/SetMode/Takeoff/Goto → FlightControl, Land/Rtl/Pause → SafetyCommand, StartMission → StartMission) and `pub fn label(&self) -> String` (Turkish, same names as the local methods).
3. `pub async fn remote_command(&self, actor: &User, cmd: RemoteCommand) -> Result<(), String>`: `authorize_as` first (refused → `Err("Bu işlem için yetkiniz yok (<rol>)")`); then run the SAME core call the local method uses (reuse the `crate::commands::*` functions with `raw_command_client()`), awaiting the result and mapping `UiError` to its Turkish message. StartMission must keep the existing start-mission guard behaviour (only start if the vehicle mission is present; use the existing helper the local path uses). Do NOT go through `execute_command` (the remote caller needs the result directly).
4. Unit tests: Viewer → every RemoteCommand refused; Moderator → Rtl/Pause/Land/StartMission pass authorization (they then fail with "Bağlı araç yok" because no vehicle — assert that text, which proves authorization passed), Arm refused; Admin → Arm passes authorization; audit file lines contain "uzak:".

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
