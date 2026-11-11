# 015 — Settings, Analyze and Plugins pages functional

Read `AGENTS.md`, `docs/SPEC.md` §4 (plugin protocol) and §6, `docs/ROADMAP.md` Aşama 8 and 12, the existing code. UI must fit 1024×600 (internal scroll, portals for dialogs, no window.confirm, no blur on overlays). No new dependencies unless stated (charts: draw with SVG/canvas yourself).

## Files you MAY create / edit
`crates/lunar-plugin-host/src/*` (+ its Cargo.toml: you may add `semver` (MIT/Apache), `toml` (MIT/Apache), `serde` workspace deps), `crates/lunar-core/src/logs/*` (new) + `lib.rs` + `connection.rs` (route LOG_* messages, message-rate stats for the inspector), `src-tauri/src/*`, `ui/src/pages/{SettingsPage,AnalyzePage,PluginsPage}.tsx`, `ui/src/components/{settings,analyze,plugins}/*`, `ui/src/store/*`, `ui/src/lib/*`, i18n, tests, `plugins/ornek-a/*`, `plugins/ornek-b/*` (new example manifests).

## A. Settings (Ayarlar)
Sections (left list on wide screens, stacked on narrow): Genel (language, theme, units: m/ft, m/s/km/h — store + apply in telemetry formatting), Bağlantı profilleri (save/edit/delete named links with optional key; ConnectionCard quick-pick uses them), İmza anahtarları (list with fingerprints via `list_signing_keys`; create random or from passphrase via new bridge commands using `KeyStore`; never display the secret; delete with in-app confirm), Harita (default layer, follow-vehicle default), Geliştirici (existing arm override), Hakkında (versions, licences note).

## B. Analyze (Analiz)
- **MAVLink inspector**: table of message types seen from the vehicle with rate (Hz, 5 s window), count, last-received age; clicking a row shows the last decoded message as pretty JSON (from the bridge; `serde_json` debug of the MavMessage is fine). Filter box.
- **Live plot**: pick up to 4 telemetry fields (alt, speed, climb, roll, pitch, battery V, loss %); SVG line chart of the last 60 s at 5 Hz, no library.
- **Log download** (ArduPilot DataFlash over MAVLink): LOG_REQUEST_LIST → LOG_ENTRY list (id, size, time) → LOG_REQUEST_DATA chunks (90 B) with gap re-requests → write `.bin` to a user-chosen path via a Tauri save dialog **without a new plugin**: ask for a folder path in an input defaulting to `~/.lunaruav/logs/` and write there from Rust. Progress %, cancel (LOG_REQUEST_END). Unit tests for chunk assembly with gaps.

## C. Plugins (Eklentiler) — plugin host v1 (SPEC §4)
- `lunar-plugin-host`: parse `plugin.toml` manifests from `<repo>/plugins` and `~/.lunaruav/plugins` (dev path configurable); validate; dependency resolver (by id + semver range, by capability, optional deps), cycle detection (DFS), Kahn topological order, states `Disabled | MissingDeps | Error | Ready | Running | Waiting | Crashed`. **Mandatory unit tests** (SPEC §4.4): chain, diamond, cycle, version mismatch, capability resolution, optional missing, dependency crash → dependents Waiting.
- Process start/stop for plugins with a `bin`/`main.py` is out of scope for this task (stub "çalıştırma Aşama 8b'de"); enable/disable state persisted.
- Example plugins `plugins/ornek-a` (provides capability `demo-source`) and `plugins/ornek-b` (depends on capability `demo-source`).
- UI: list with state badges, details panel (manifest, permissions, dependencies tree), enable/disable with "bunu kapatırsan şunlar da kapanır" in-app confirm listing dependents.

## D. Vehicle reboot (found on SITL during 014)
- Core: `CommandClient::reboot_autopilot()` = MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN (246) p1=1; refused while armed (PreconditionFailed); ACK required. Unit test: refused when armed, sent when disarmed. You may edit `crates/lunar-core/src/command.rs` (new helper + tests only) and `crates/lunar-core/tests/sitl_calibration.rs`.
- Bridge command + UI: Setup › Pusula shows "Aracı yeniden başlat" after a compass calibration (and when a STATUSTEXT says "requires reboot"); in-app confirm. In `sitl_calibration.rs` reboot the vehicle after the compass test and wait for the heartbeat again.

## Verify (only these commands, typed exactly)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test'.
