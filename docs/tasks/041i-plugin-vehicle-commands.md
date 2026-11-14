# 041i — Plugins may send a limited set of vehicle commands and write unprotected params (safety-critical)

User decision (14 Nov 2026): plugins act with THEIR OWN manifest permissions (not the logged-in user's role). Limits below are fixed — implement exactly.

## Allowed for a plugin with permission `vehicle_command`
`vehicle.command { cmd }` where cmd is one of: `"set_mode"` (params `{ "mode": u32 }`), `"rtl"`, `"land"`, `"pause"` (BRAKE, same as the GCS Duraklat), and `vehicle.goto { lat, lon, alt }` (only when the vehicle is in GUIDED; otherwise error "Buraya git sadece GUIDED modda").
Every other cmd (arm, disarm, takeoff, motor test, ESC, any calibration, reboot, firmware, mission upload/clear/start, anything unknown) → `PERMISSION_DENIED` "Eklentiler bu komutu gönderemez: <cmd>". Arming/takeoff need the pilot's confirm dialog and propeller warning, so plugins can never do them.

## Allowed for a plugin with permission `param_write`
`param.set { name, value }` unless `lunar_core::params::protocol::is_protected(name)` (failsafe, geofence, arming, calibration...) → `PROTECTED_PARAM` "Korunan parametre eklentiden yazılamaz: <name>". Write with `confirm_critical = false` (the core also refuses protected params without confirm — keep both layers).

## Read ONLY
`crates/lunar-plugin-host/src/api.rs`, `crates/lunar-plugin-host/src/runtime.rs` (request routing part), `crates/lunar-plugin-host/src/rpc.rs` (error codes), `crates/lunar-app/src/plugins.rs`, `crates/lunar-app/src/commands.rs` lines 150–240 (set_mode, land, rtl, pause/brake, goto), `crates/lunar-app/src/session.rs` (only: raw client accessors near line 340, `fn record_audit`, `fn snapshot`, `push_event` usage), `crates/lunar-core/src/params/protocol.rs` lines 30–60, `docs/PLUGINS.md` sections 4, 5, 8.

## Files you MAY edit
`crates/lunar-plugin-host/src/api.rs`, `crates/lunar-plugin-host/src/runtime.rs`, `crates/lunar-app/src/plugins.rs`, `crates/lunar-app/src/session.rs` (visibility + one audit helper only), `docs/PLUGINS.md`.

## Changes
1. api.rs: `vehicle.command` / `vehicle.goto` require `vehicle_command`; `param.set` requires `param_write` (missing permission → PERMISSION_DENIED "Bu eklentinin <perm> izni yok"). Add `HostCall::VehicleCommand { plugin_id, cmd: String, params: Value, reply }` and `HostCall::ParamSet { plugin_id, name, value: f64, reply }`. Add `pub fn plugin_command_allowed(cmd: &str) -> bool` (the allow-list above) and check it in the runtime BEFORE forwarding, so refused commands never reach lunar-app. Update the existing tests (the "always denied" test changes) and add allow-list tests.
2. runtime.rs: route the two methods → the HostCalls, await reply with 10 s timeout.
3. session.rs: make `raw_command_client` and `raw_param_client` `pub(crate)`; add `pub(crate) fn audit_plugin(&self, plugin_id: &str, action: &str, allowed: bool)` that writes the audit line with user "eklenti:<plugin_id>", role null, and pushes a Gcs event "<plugin_id> eklentisi: <action>" (Warning when refused). Nothing else in session.rs.
4. plugins.rs: make the per-call handler public: `pub fn handle_host_call(&self, session: &Session, call: HostCall)` (drain_host_calls just loops over it), so tests can inject calls. VehicleCommand: re-check `plugin_command_allowed` (defence in depth), audit, then spawn on the session runtime handle the matching `crate::commands::*` function with `session.raw_command_client()`; reply Ok(null) or the error text (NOT_CONNECTED when no vehicle). goto: check `session.snapshot().telemetry` mode is GUIDED first. ParamSet: re-check `is_protected`, audit, `raw_param_client().set(name, value, false)`; reply with the confirmed value or error.
5. Unit tests (no vehicle): protected param refused and never reaches a client (no client connected → still must answer PROTECTED_PARAM, not NOT_CONNECTED); `arm` refused; `rtl` without vehicle → NOT_CONNECTED; plugin without `vehicle_command` → PERMISSION_DENIED.
6. PLUGINS.md: document the allow-list, protected params, audit "eklenti:<id>", and update section 8.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
