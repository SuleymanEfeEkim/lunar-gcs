# 041e — Host API for plugins, read-only part (notify, storage, telemetry, param.get)

Depends on 041a–041d. Vehicle commands and parameter writes from plugins are NOT part of this task (they need a user decision on which actor a plugin acts as); they must keep answering `PERMISSION_DENIED` "Eklentiden araç komutu henüz desteklenmiyor".

## Read ONLY
`crates/lunar-plugin-host/src/runtime.rs`, `crates/lunar-plugin-host/src/rpc.rs`, `crates/lunar-plugin-host/src/manifest.rs` (permissions), `crates/lunar-app/src/plugins.rs`, `crates/lunar-app/src/session.rs` (only `snapshot()` and `SessionSnapshot` fields for telemetry, and `pull_params`/params snapshot field names), `docs/SPEC.md` 4.3, `docs/PLUGINS.md` sections 4–5.

## Files you MAY edit
`crates/lunar-plugin-host/src/runtime.rs`, NEW `crates/lunar-plugin-host/src/api.rs`, `crates/lunar-plugin-host/src/lib.rs`, `crates/lunar-app/src/plugins.rs`, `crates/lunar-gcs/src/app.rs` (only to drain plugin calls each frame and wire the runtime), `docs/PLUGINS.md` (sections 4–5, 8 status lines only).

## Design
1. plugin-host `api.rs`: `pub enum HostCall { Notify { plugin_id, level, text }, ParamGet { plugin_id, name, reply: oneshot::Sender<Result<Value,(i64,String)>> }, Telemetry { plugin_id, reply } }` and `pub fn check_permission(granted: &[String], method: &str) -> Result<(), (i64, String)>`:
   - `ui.notify`, `storage.get`, `storage.set`, `bus.publish` → no permission
   - `bus.subscribe`, telemetry topics → `telemetry_read`
   - `param.get` → `param_read`
   - `vehicle.command`, `vehicle.goto`, `param.set` → always `PERMISSION_DENIED` "Eklentiden araç komutu henüz desteklenmiyor"
   - unknown → `METHOD_NOT_FOUND`
2. runtime.rs: route plugin→host requests through `check_permission`, then:
   - `storage.get {key}` / `storage.set {key, value}`: per-plugin JSON file `~/.lunaruav/plugin-data/<plugin_id>.json` (key ≤ 64 chars, file ≤ 1 MiB, atomic write) handled inside the runtime.
   - `ui.notify {level: info|warning|error, text ≤ 300 chars}` → `HostCall::Notify` on an mpsc channel (`take_host_calls()`), reply null.
   - `param.get {name}` → `HostCall::ParamGet`, await reply (2 s timeout → TIMEOUT).
   - `bus.subscribe {topic: "telemetry", max_hz ≤ 10}` → the runtime asks for `HostCall::Telemetry` at that rate and forwards the value as `bus.event {topic, data}` notifications until the plugin stops.
   - Every call (allowed or refused) logged with tracing as `plugin=<id> method=<m> allowed=<bool>`.
3. lunar-app plugins.rs: `PluginManager` owns the `PluginRuntime` (created with the Session's runtime handle) and exposes `start_all()`, `stop_all()`, `states()`, `stderr_tail(id)`, `drain_host_calls(&self, session: &Session)`: Notify → push a Gcs event "<plugin_id>: <text>" with the level mapped to EventSeverity; ParamGet → value from the session's parameter cache (or error NOT_CONNECTED / "Parametre bulunamadı"); Telemetry → a small JSON object built from `session.snapshot().telemetry` (armed, mode, lat, lon, alt, battery voltage/percent, gps fix) — only real values, null when missing.
4. gcs app.rs: call `drain_host_calls(&self.session)` once per frame; start plugins on app start (`start_all`) and `stop_all` on exit.

## Tests
`check_permission` table; storage round-trip and size/key limits; a runtime test with the echo plugin is optional.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'.
