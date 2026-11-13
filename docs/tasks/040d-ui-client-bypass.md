# 040d — Close the two UI paths that take raw clients

Depends on 040b/040c: public `Session::param_client()` / `mission_client()` now return `None` unless the actor is Admin.

## Read ONLY
`crates/lunar-app/src/session.rs` lines 320–420 (client accessors) and the `start_mission_guard` method (search "pub async fn start_mission_guard"), `crates/lunar-gcs/src/pages/fly.rs` lines 260–320, `crates/lunar-gcs/src/pages/parameters.rs` lines 860–910.

## Files you MAY edit
`crates/lunar-app/src/session.rs`, `crates/lunar-gcs/src/pages/fly.rs`, `crates/lunar-gcs/src/pages/parameters.rs`. Only the spots named below.

## Changes
1. session.rs: add
   ```rust
   /// Mission client for the start-mission guard (read-only download + compare).
   /// Allowed for roles with StartMission (Admin, Moderator).
   pub fn mission_client_for_start(&self) -> Option<lunar_core::mission::MissionClient>
   ```
   that returns `self.raw_mission_client()` only if `self.actor()` has a role where `allows(role, Permission::StartMission)`; otherwise `None`. No audit here (the real start command is checked in `send_start_mission`).
2. fly.rs (~line 280, `FlyToolAction::StartMission`): replace `session.mission_client()` with `session.mission_client_for_start()`. In its `else` branch, if `session.snapshot().status == SessionStatus::Connected` show the toast "Bu işlem için yetkiniz yok" instead of "Bağlı araç yok" (import SessionStatus if needed).
3. parameters.rs `write_drafts_to_vehicle` (~line 870): when `session.param_client()` is `None`, show "Bu işlem için yetkiniz yok" if `session.snapshot().status == SessionStatus::Connected`, else keep "Bağlı araç yok".
4. Nothing else.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
