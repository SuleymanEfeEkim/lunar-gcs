# 028 — Native app: Analyze, Plugins, Settings, signing, layout profiles (N7, without camera)

Read `AGENTS.md`, `docs/NATIVE-UI.md`, `docs/design/DESIGN.md`, the native crates, and as the reference to port: `ui/src/pages/{AnalyzePage,PluginsPage,SettingsPage}.tsx`, `ui/src/components/{analyze,plugins,settings,connection}/*`, `ui/src/store/{settings,layout}.ts`, and the matching commands in `src-tauri/src/bridge.rs` (`inspector_stats`, `logs_*`, `plugins_list`, `plugin_enable`, `list_signing_keys`, `create_signing_key`, `delete_signing_key`, `list_serial_ports`, `connect` with key).

## Files you MAY create / edit
`crates/lunar-app/**`, `crates/lunar-gcs/**`, root `Cargo.toml` (workspace deps: `lunar-plugin-host` for lunar-app). Forbidden: `crates/lunar-core/**`, `crates/lunar-plugin-host/**`, `src-tauri/**`, `ui/**`. Allowed new dependency: `egui_plot` (MIT/Apache) matching the egui version.

## Connection bar (top bar, replaces the plain text field)
Mission-Planner style: port dropdown (OTOMATİK, serial ports with friendly labels from `lunar_core::link::usb_ids` — autopilot / telemetri radyosu / Bluetooth, UDP dinle `0.0.0.0:14550`, UDP gönder `192.168.4.1:14550`, TCP `127.0.0.1:5760`, saved profiles), baud dropdown for serial (115200 default, 57600 for radios, …), address field for network links, signing key toggle (only when a key exists), **Bağlan** / **Bağlantıyı kes** (asks to confirm; mentions GCS failsafe when armed). Ports refresh when the dropdown opens. Remember the last selection (settings file).

## Settings page
Persist in `~/.lunaruav/settings.json` (`directories`): Genel (theme dark/light — dark default, units m/ft and m/s / km/h applied in all value formatting, alert volume), Bağlantı profilleri (add/edit/delete), İmza anahtarları (list with fingerprints only, create random / from passphrase via `lunar_core::security::keys`, delete with confirm — the secret is never displayed or logged), Harita (default layer, follow vehicle, tile cache size + "Önbelleği temizle"), Hakkında (version, licences of bundled components, map attribution).
Signed connect: `Session::connect` accepts an optional key name; the connection badge shows "Bağlı · imzalı" only when the link is really signing.

## Analyze page
MAVLink inspector (message name, Hz over 5 s, count, last age; click → last message as pretty text; filter box), live plot (up to 4 series of: irtifa, hız, tırmanma, roll, pitch, batarya V, kayıp % — last 60 s, `egui_plot`, series colours that are not the semantic red/green/amber), DataFlash log download (list, download with progress and cancel to a chosen folder via `rfd`).

## Plugins page
List from `lunar_plugin_host` (state badges, manifest, permissions, dependency tree), enable/disable with a confirm listing dependents. Running plugin processes stays out of scope.

## Layout profiles (Fly page)
Top-bar pencil menu: Varsayılan (map + fly tools + instrument panel only), TEKNOFEST (adds a mission-progress block: current waypoint / total, distance to next), Test uçuşu (adds a right column with detailed telemetry and link stats, and a bottom event-log panel with filters) — blocks never overlap the instrument panel or the fly tools. Selection persisted.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
