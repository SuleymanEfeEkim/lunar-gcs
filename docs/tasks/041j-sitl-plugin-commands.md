# 041j — SITL test: plugin vehicle commands are limited at the real vehicle

## Read ONLY
`crates/lunar-app/src/plugins.rs` (public API: `PluginManager::new`, `handle_host_call`), `crates/lunar-plugin-host/src/api.rs` (`HostCall`), `crates/lunar-plugin-host/src/rpc.rs` (error code constants), `crates/lunar-app/tests/sitl_smoke.rs` lines 1–200 (helpers) and the test `sitl_auth_roles_enforced` (for style).

## File you MAY edit
`crates/lunar-app/tests/sitl_smoke.rs` only — add ONE test at the end.

## Test `sitl_plugin_commands_limited` (`#[tokio::test(flavor = "multi_thread")]`, `#[ignore = "needs running ArduCopter SITL"]`)
Connect like the other tests and wait for a 3D fix. Create `PluginManager::new()`. Helper: build a `HostCall` with a `tokio::sync::oneshot` reply, call `manager.handle_host_call(&session, call)`, await the reply with a 10 s timeout. Plugin id "test.sitl".
1. `VehicleCommand { cmd: "arm" }` → Err code PERMISSION_DENIED; after 3 s the vehicle is NOT armed.
2. `VehicleCommand { cmd: "set_mode", params: {"mode": 1} }` (ACRO) → Err (mode not allowed); mode is not 1 after 2 s.
3. `VehicleCommand { cmd: "set_mode", params: {"mode": 4} }` → Ok; within 10 s `telemetry.custom_mode == Some(4)`.
4. `VehicleCommand { cmd: "goto", params: {lat, lon, alt: 10} }` using the current position → Ok or a vehicle refusal, but NOT PERMISSION_DENIED (vehicle is disarmed; just check the code path reaches the vehicle).
5. `ParamSet { name: "FS_THR_ENABLE", value: 0.0 }` → Err code PROTECTED_PARAM; read `FS_THR_ENABLE` back through the session parameter cache or `param_client()` and assert it did not change.
6. `ParamSet { name: "WPNAV_SPEED", value: <current value> }` (write the same value it already has — harmless) → Ok.
7. `cleanup_and_disarm`.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'. Do not run the ignored SITL tests.
