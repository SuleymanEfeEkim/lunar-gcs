# 071 — Manage Lunar Agent from the GCS

Read `AGENTS.md` and `docs/tasks/070-lunar-agent.md` (protocol). Depends on 070: reuse the
request/response types from the `lunar-agent` lib target (`lunar_agent::protocol`); do
not redefine them.

## Goal
Plugins page gets a second section **"Drone (Lunar Agent)"** next to the existing GCS
plugins list.

1. **Connect form:** agent address (`host:5800`, default `192.168.x.x:5800` placeholder,
   remembered in `AppSettings`), password field (never saved to disk; session only),
   Connect / Disconnect. Errors shown in plain words (timeout, wrong password, refused).
2. **Status card:** agent version, uptime, vehicle connected yes/no + sysid, plugins dir —
   from `status`, refreshed every 2 s while the section is visible.
3. **Plugin table:** id, name, version, state badge, enabled toggle, Start / Stop buttons,
   "Logs" that opens a scrollable panel with the last 200 stderr lines (`plugins.logs`,
   refreshed every 2 s while open). Every action shows the agent's real answer (no
   optimistic UI); failures as error toasts.
4. Networking on the existing tokio runtime (`Session::runtime_handle()` or the app's
   runtime) with a small client in `crates/lunar-app/src/agent_client.rs`:
   `AgentClient::connect(addr, password) -> Result<AgentClient, AgentError>`,
   `status()`, `plugins_list()`, `plugin_start(id)`, `plugin_stop(id)`,
   `plugin_enable(id, bool)`, `plugin_logs(id, n)`; 5 s per-call timeout; reconnect is
   manual (button). Unit test against an in-process `lunar-agent` control server on
   `127.0.0.1:0` (use the lib target's server function if 070 exposes one; otherwise a
   minimal fake line-JSON-RPC server in the test).
5. Permissions: only Moderator/Admin roles may start/stop/enable (same rule as GCS
   plugins); Viewer sees read-only.
6. Fits 1024x600; TR + EN strings.

## Files you may change
- `crates/lunar-app/Cargo.toml` (add `lunar-agent` path dependency for the protocol types),
  `crates/lunar-app/src/{lib.rs,agent_client.rs,settings.rs}`
- `crates/lunar-gcs/src/pages/plugins.rs` (or wherever the Plugins page lives),
  `crates/lunar-gcs/src/app.rs` (state wiring only), `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
- `crates/lunar-agent/src/lib.rs` only to make the server function / types `pub` if 070
  didn't.

## Acceptance
`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace` pass. No `unwrap()`/`expect()` outside tests.
