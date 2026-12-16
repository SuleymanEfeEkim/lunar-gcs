# 070 — Lunar Agent v1 (companion-computer service)

Read `AGENTS.md`, `docs/SPEC.md` §5 and §4 (plugins) first. Pure Rust (plus one POSIX
shell install script). Runs headless on a Raspberry Pi / Ubuntu companion computer and
also on Windows for development.

```
Pixhawk ─serial─> mavlink-router ─udp:14550─> GCS
                        └──udp:14560──> lunar-agent ──> drone-side plugins (same protocol as GCS)
GCS <── control channel TCP 5800 (newline-delimited JSON-RPC 2.0, password) ──> lunar-agent
```

## Part A — source identity in lunar-core (safety-relevant, small)
Today every packet is sent as the GCS (sysid 255, compid 190, HEARTBEAT `MAV_TYPE_GCS`).
The agent must identify as an **onboard companion**, or GCSs (ours included) flag it as a
foreign ground station.
1. `lunar-core`: add `pub struct SourceIdentity { system_id: u8, component_id: u8, mav_type: MavType }`
   with `SourceIdentity::gcs()` (255, 190, `MAV_TYPE_GCS`) as `Default` and
   `SourceIdentity::companion(system_id)` (sysid, 191 = `MAV_COMP_ID_ONBOARD_COMPUTER`,
   `MAV_TYPE_ONBOARD_CONTROLLER`).
2. Add `source: SourceIdentity` to `LinkOptions` (default gcs) and use it instead of the
   `GCS_SYSTEM_ID`/`GCS_COMPONENT_ID` constants in `link/transport.rs`; the connection's
   heartbeat (`connection.rs` ~l.439/450) uses `source.mav_type`. Keep the constants
   exported for compatibility. **Behaviour for the GCS must not change** (all existing
   tests pass unchanged).
3. Unit tests: default identity is the old GCS one; companion heartbeat has
   `MAV_TYPE_ONBOARD_CONTROLLER`, header sysid/compid as configured.

## Part B — new crate `crates/lunar-agent` (binary `lunar-agent`)
Add it to the workspace `members`. Deps: workspace crates (`lunar-core`,
`lunar-plugin-host`), `tokio`, `serde`, `serde_json`, `toml`, `clap`, `tracing`,
`tracing-subscriber`, `thiserror`, `sha2` (already in the workspace lock? check; if not,
use what lunar-core already uses for SHA-256), `rand` for salt/nonce if already a dep.
No other new crates.

1. **Config** `agent.toml` (path: `--config`, default `/etc/lunar-agent/agent.toml` on
   Linux, `~/.lunaruav/agent.toml` elsewhere):
   ```toml
   mavlink = "udp:0.0.0.0:14560"   # any lunar-core link string
   system_id = 1                   # vehicle sysid; agent uses compid 191
   control_bind = "0.0.0.0:5800"
   password_sha256 = "<hex>"       # set via `lunar-agent set-password`
   plugins_dir = "/opt/lunar-agent/plugins"
   ```
   `lunar-agent set-password` prompts twice (no echo if possible, otherwise plain stdin)
   and writes `password_sha256 = sha256(salt || password)` + `password_salt`.
   Refuse to start the control channel without a password (log an error, keep MAVLink
   and plugins running).
2. **MAVLink:** open a `lunar_core::connection::Connection` with
   `LinkOptions { source: SourceIdentity::companion(system_id), .. }`,
   `request_streams: false`, `auto_param_pull: false`. Track vehicle connected / lost.
3. **Plugins:** `PluginHost` + `PluginRuntime` from `lunar-plugin-host` on `plugins_dir`;
   same manifest, dependency and permission rules as the GCS (plugins still can't touch
   failsafe/geofence/arming/calibration params). `requires.companion = true` plugins
   run here. Start enabled plugins on boot.
4. **Control channel** (TCP, one JSON object per line, JSON-RPC 2.0). First call must be
   `auth {password}` → `{ok:true}`; anything else before auth → error and close. Wrong
   password: close; 3 failures from one IP → refuse that IP for 60 s. Methods:
   - `status` → `{version, uptime_s, vehicle: {connected, system_id, last_heartbeat_ms}, plugins_dir}`
   - `plugins.list` → `[{id, name, version, state, enabled, requires_companion, error}]`
   - `plugins.start {id}`, `plugins.stop {id}`, `plugins.enable {id, enabled}`
   - `plugins.logs {id, lines}` → last N stderr lines
   Max 4 clients, 64 KiB max line, idle timeout 5 min. Put the request/response types in
   `crates/lunar-agent/src/protocol.rs` as `pub` serde structs **and** export them from a
   small lib target (`crates/lunar-agent/src/lib.rs`) so task 071 (GCS UI) can reuse them.
5. Logging via `tracing` to stdout (journald picks it up). Graceful shutdown on
   Ctrl-C / SIGTERM: stop plugins, close link.
6. **Install script** `scripts/agent/install.sh` (POSIX sh, Debian/Ubuntu/Raspberry Pi
   OS): installs `mavlink-router` (apt if available, otherwise prints the build-from-source
   URL), writes `/etc/mavlink-router/main.conf` (serial `/dev/ttyAMA0` or `/dev/serial0`
   at 921600, UDP endpoints 14550 for GCS broadcast and 127.0.0.1:14560 for the agent),
   copies the `lunar-agent` binary from the argument path to `/usr/local/bin`, creates
   `/etc/lunar-agent/agent.toml` if missing, and two systemd units
   (`mavlink-router.service` if the package didn't ship one, `lunar-agent.service`,
   `Restart=on-failure`, `User=lunar` system user). Idempotent, `set -eu`, no `curl | sh`.
   Plus `scripts/agent/README.md` (TR + EN, short).

## Tests
- Part A unit tests (above).
- `lunar-agent`: config parse/defaults; password hash verify; JSON-RPC: unauthenticated
  call rejected, wrong password closes, `auth` then `status` works, `plugins.list` on a
  temp dir with the example plugin from `plugins/` (if one exists) — use an in-process
  server bound to `127.0.0.1:0`.
- An `#[ignore]` SITL test: agent connects to `LUNAR_SITL_LINK`, sees the vehicle, and its
  HEARTBEAT seen from a second link has compid 191 and `MAV_TYPE_ONBOARD_CONTROLLER`.

## Files you may change
- `Cargo.toml` (workspace members only), new `crates/lunar-agent/**`
- `crates/lunar-core/src/link/{transport.rs,mod.rs,codec.rs}`, `crates/lunar-core/src/connection.rs`,
  new `crates/lunar-core/src/identity.rs` (+ `lib.rs` mod line)
- Call sites that construct `LinkOptions { signer }` anywhere in the workspace
  (add `..Default::default()` or `source: SourceIdentity::gcs()` — nothing else there)
- new `scripts/agent/install.sh`, `scripts/agent/README.md`

## Acceptance
`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace` pass. No `unwrap()`/`expect()` outside tests.
