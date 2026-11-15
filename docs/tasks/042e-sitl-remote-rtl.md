# 042e — SITL test: remote moderator flies and sends RTL over WebSocket

## Goal
Prove end-to-end, against a real ArduCopter SITL, that a remote client logged in over
the `lunar-remote` WebSocket can command the vehicle according to its role, and that
every "ok" comes from the real vehicle (mode/armed/altitude seen in telemetry).

## Files you may touch (nothing else)
- `crates/lunar-remote/tests/sitl_remote.rs` (new)
- `crates/lunar-remote/Cargo.toml` — `[dev-dependencies]` only: add `lunar-core = { workspace = true }` if you need `ConnectionOptions` / mode constants.

## What to write
One integration test file, every test `#[tokio::test(flavor = "multi_thread")]` +
`#[ignore = "needs running ArduCopter SITL"]`. Reuse patterns from:
- `crates/lunar-app/tests/sitl_smoke.rs` (SITL link `LUNAR_SITL_LINK` default `tcp:127.0.0.1:5762`,
  `ConnectionOptions { request_streams: true, allow_blocked_arm: true, auto_param_pull: true, ..Default }`,
  `Session::with_default_options`, `connect_with_options`, `wait_for_connection`, `CleanupGuard` that disarms + disconnects on drop).
- `crates/lunar-remote/tests/remote_tests.rs` (temp `UserStore`, creating users, `RemoteServer::start` on `127.0.0.1:0`, login JSON, `cmd` / `cmd_result` JSON).

Setup per test: SITL session connected FIRST, then create a temp user store with an
admin + a moderator + a viewer, call `session.set_auth_required(true, &store)`, start the
remote server on `127.0.0.1:0`, connect with tokio-tungstenite.

### Test 1 `sitl_remote_moderator_takeoff_and_rtl`
Log in as the moderator. Over WebSocket send, in order, waiting for each `cmd_result` with ok=true:
1. `set_mode` GUIDED (4) → wait (≤10 s) until a `telemetry` message (or `session.snapshot()`) shows custom_mode 4.
2. `arm` → wait (≤15 s, retry arm like `arm_on_ground` does if needed) until armed = true.
3. `takeoff` 10 m → wait (≤40 s) until relative altitude ≥ 8 m.
4. `rtl` → wait (≤10 s) until custom_mode = 6 (RTL), then wait (≤90 s) until disarmed (landed).
Also assert at least one `telemetry` JSON arrived over WebSocket during the flight with a non-null altitude.

### Test 2 `sitl_remote_viewer_cannot_rtl`
Log in as viewer, send `rtl` → `cmd_result` ok=false, and the vehicle mode does NOT become RTL within 3 s.

## Rules
- AGENTS.md rules. Tests may use unwrap/expect (add `#![allow(clippy::unwrap_used, clippy::expect_used)]`).
- Helper functions with timeouts must panic with a clear Turkish message, not hang.
- Read the exact JSON field names from `crates/lunar-remote/src/lib.rs`; do not invent fields.
- Do not change any non-test code. If something in lib code blocks the test, write a note instead.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. The SITL test itself is `#[ignore]`d; Claude runs it.

## Done when
clippy clean, `cargo test --workspace` green (new tests ignored), and Claude sees both tests pass against SITL.
