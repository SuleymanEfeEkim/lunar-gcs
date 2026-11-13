# 041c — Plugin lifecycle in the host: start in dependency order, heartbeat, restart, stop

Depends on 041a/041b (`rpc.rs`, `process.rs` with `PluginProcess`).

## Read ONLY
`crates/lunar-plugin-host/src/host.rs`, `crates/lunar-plugin-host/src/state.rs`, `crates/lunar-plugin-host/src/process.rs` (public API only), `crates/lunar-plugin-host/src/resolver.rs` (only `ResolutionResult` and how `runtime_overrides` are used), `docs/SPEC.md` section 4.2.

## Files you MAY edit
NEW `crates/lunar-plugin-host/src/runtime.rs`, `crates/lunar-plugin-host/src/lib.rs`, `crates/lunar-plugin-host/src/state.rs` (add `Starting` variant only if missing), `crates/lunar-plugin-host/src/host.rs` (replace the two stubs only).

## runtime.rs — `pub struct PluginRuntime`
Owns running `PluginProcess`es; created with a `tokio::runtime::Handle`. All public methods are sync (they spawn on the handle) so the UI never blocks.
- `start_all(&self, host: &PluginHost)`: for every plugin id in `last_resolution.start_order` whose state is `Ready`, start it (in that order, each one only after the previous answered `initialize`).
- Start of one plugin: `process::resolve_command` → spawn (cwd = plugin dir) → `request("initialize", { "core_api": "1", "plugin_id", "granted_permissions": manifest.permissions, "dependencies": {id: version} }, 5 s)` → `notify("start")` → state `Running`. Any failure → state `Error("<Turkish reason>")`, process killed.
- Heartbeat task per plugin: every 2 s `request("ping", null, 1 s)`; 3 consecutive failures or process exit → state `Crashed("Yanıt vermiyor")`, kill, then restart policy: at most 3 restarts within 5 minutes, otherwise stays `Crashed`. While a plugin is not Running, every plugin that depends on it (use `dependents`) becomes `Waiting(vec![id])` and is resumed (back to Running, no restart needed) when it recovers.
- `stop(id)` / `stop_all()`: reverse start order; `shutdown(grace 5 s)`.
- `states(&self) -> HashMap<String, PluginState>` and `stderr_tail(id) -> Vec<String>` for the UI.
- Incoming plugin→host requests: for now answer every request with error `METHOD_NOT_FOUND` "Henüz desteklenmiyor" (041e adds the real API); log notifications with tracing.
- Never hold a std Mutex across `.await`; no unwrap/expect outside tests.

## host.rs
`start_plugin` / `stop_plugin` keep their signatures but delegate to an optional `PluginRuntime` set with `pub fn attach_runtime(&mut self, rt: PluginRuntime)`; without a runtime they return the existing Turkish error. Feed runtime states back through `runtime_overrides` so `list_plugins()` shows Running/Crashed/Waiting.

## Tests (use the `lunar-echo-plugin` binary from 041b: write a temp plugin dir with a `plugin.toml` whose `[entrypoint] bin` points at a copy of that exe)
start → Running; a plugin depending on it starts after it; kill the process → Crashed then restarted → Running; dependent goes Waiting while the dependency is down; stop_all stops both in reverse order. Keep timeouts short via a `RuntimeConfig { ping_interval, ping_timeout, max_misses }` (defaults 2 s / 1 s / 3).

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
