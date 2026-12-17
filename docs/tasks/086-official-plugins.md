# 086 — Richer plugin telemetry + three official plugins (logbook, alert rules, telemetry recorder)

## Goal
Plugins today only get `armed, mode, lat, lon, alt, battery_voltage, battery_percent, gps_fix`.
That is too little for useful plugins. This task:
1. Adds more **read-only** telemetry fields for plugins (additive, old keys unchanged).
2. Gives every plugin its own **data folder** and the UI **language** at `initialize`.
3. Adds a typed `Telemetry` helper to the SDK.
4. Ships three **official plugins** in a new crate. All three are **information only**: they never
   send vehicle commands, never write parameters, and need only `telemetry_read`.

Hard rules (AGENTS.md + CLAUDE.md):
- No `unwrap()`/`expect()`/`panic!` outside tests. `thiserror` for errors, `tracing`/`host.log` for logs.
- Plugins must not crash on missing data: every telemetry field is optional (`null` when unknown).
- No fake data: if a value is unknown, write an empty CSV cell / leave it out of a message — never 0.
- Plugins must keep working (not exit) if their data folder is missing or unwritable: log the error,
  notify once with level `"error"`, keep running.
- Every behaviour has unit tests (pure logic separated from I/O so it is testable without a host).
- Only these commands may be run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Nothing else.

## Allowed files (do not touch anything else)
- `crates/lunar-app/src/plugins.rs` — telemetry snapshot fields (part 1)
- `crates/lunar-plugin-host/src/runtime.rs` — `data_dir` + `lang` in `initialize` params (part 2)
- `crates/lunar-plugin-sdk/src/lib.rs` — `InitContext` fields + `Telemetry` helper (parts 2, 3)
- `crates/lunar-plugins-official/` (new crate: `Cargo.toml`, `src/**`) (part 4)
- `plugins/ucus-defteri/plugin.toml`, `plugins/uyari-kurallari/plugin.toml`,
  `plugins/telemetri-kaydedici/plugin.toml` (new)
- `scripts/plugins/build-official.sh` (new)
- `docs/PLUGINS.md` — document everything new (Turkish, like the rest of the file)
- `README.md` — one bullet in the existing plugin/SDK section, TR and EN

## 1. Telemetry fields (`crates/lunar-app/src/plugins.rs`, `HostCall::Telemetry`)
Keep the existing 8 keys exactly as they are. Add (all from `session.snapshot()`; `null` when `None`):
| key | source |
|---|---|
| `connected` | `snapshot.status == SessionStatus::Connected` (bool, never null) |
| `sysid` | `t.system_id` |
| `alt_msl` | `t.alt_msl_m` (or `t.msl_alt_m()` if that is the correct accessor) |
| `heading` | `t.heading_deg` |
| `groundspeed` | `t.groundspeed_ms` |
| `climb` | `t.climb_ms` |
| `roll`, `pitch` | `t.roll_deg`, `t.pitch_deg` |
| `satellites` | `t.satellites` |
| `hdop` | `t.hdop` |
| `battery_current` | `t.battery_current_a` |
| `home_lat`, `home_lon` | `t.home_lat`, `t.home_lon` |
| `dist_home_m` | haversine(lat/lon, home) when all four are known, else null |
| `ekf_variance_max` | `t.ekf_variance_max` |
| `time_unix_ms` | host wall clock (`SystemTime::now()`), u64 |
Put the JSON building in a small pure function (e.g. `fn plugin_telemetry_json(snapshot) -> Value`)
and unit-test it (all-None telemetry → nulls + `connected:false`; a filled one → numbers; dist_home_m
correct within 1 m for a known pair). Do not touch any other `HostCall` arm.

## 2. `initialize` params (`crates/lunar-plugin-host/src/runtime.rs`)
Add two keys to the `initialize` params the host sends:
- `"data_dir"`: absolute path `<get_storage_dir(config)>/<sanitize_plugin_id(id)>/files/`. The host
  creates it (`create_dir_all`) before sending; if that fails, log a warning and still send the path.
- `"lang"`: `"en"` if `lunar_core::lang::is_english()`, else `"tr"`.
Existing keys unchanged. Add/adjust a unit test that checks both keys are present.

## 3. SDK (`crates/lunar-plugin-sdk/src/lib.rs`)
- `InitContext`: add `#[serde(default)] pub data_dir: Option<std::path::PathBuf>` and
  `#[serde(default)] pub lang: String` (Default impl: `None`, `"tr"`). Add `pub fn is_english(&self) -> bool`.
- `pub struct Telemetry` (`Deserialize`, `Clone`, `Debug`, `Default`, `PartialEq`): one `Option<_>`
  field per key in part 1 (plus `connected: bool` with `#[serde(default)]`), field names = JSON keys,
  types: f64 for lat/lon/home, f32 for the rest, u8 satellites/sysid, i8 battery_percent,
  String mode/gps_fix, u64 time_unix_ms. Unknown keys ignored.
  `impl Telemetry { pub fn from_value(v: &Value) -> Option<Self> }`.
- `pub fn subscribe_telemetry(host: &HostHandle, max_hz: f64) -> Result<(), (i64, String)>` helper
  that calls `bus.subscribe` with `{"topic":"telemetry","max_hz":max_hz}`.
- Unit tests for `Telemetry::from_value` (old 8-key payload still parses; new keys parse; nulls → None).
- Do not change existing public API signatures.

## 4. Crate `crates/lunar-plugins-official`
`Cargo.toml`: workspace package fields like the other crates, `[lints] workspace = true`, deps:
`lunar-plugin-sdk` (workspace), `serde` (derive), `serde_json`, `toml = "0.8"`. No other deps.
Three `[[bin]]` targets: `ucus-defteri`, `uyari-kurallari`, `telemetri-kaydedici` (`src/bin/*.rs`, thin `main`
calling into `src/lib.rs` modules). Shared helpers in the lib: haversine, UTC timestamp formatting
(ISO-8601 `YYYY-MM-DDTHH:MM:SSZ` and file-safe `YYYY-MM-DDTHH-MM-SSZ`, civil-from-days algorithm, no
chrono), a CSV cell writer (quote if needed), bilingual text `fn t(en: bool, tr: &str, en_s: &str)`.
All timestamps use `time_unix_ms` from telemetry (fallback: local `SystemTime::now()`), UTC.

Each plugin subscribes to telemetry in `start` and does all work in `on_event`. Pure state machines
(take a `Telemetry` + time, return actions like "write row" / "notify X") are unit-tested.

### 4a. `ucus-defteri` (flight logbook)
- Subscribe at 2 Hz.
- A flight starts when `armed` becomes `true`; it ends when `armed` becomes `false`, or when
  `connected` is false / no event arrives for 120 s while a flight is open (then note `baglanti_koptu`).
- Track per flight: start time, duration, max `alt`, max `dist_home_m`, path length (sum of haversine
  between consecutive fixes, only add segments < 100 m to skip GPS jumps), max `groundspeed`,
  battery % at start and end, min `battery_voltage`, consumed mAh (integrate `battery_current` × dt,
  dt capped at 2 s; empty if current never known), `sysid`, distinct modes used (joined with `|`).
- Discard armed sessions shorter than 5 s with max alt < 1 m (arm/disarm on the bench).
- Append one row to `<data_dir>/ucus-defteri.csv` (write header if the file is new). Columns:
  `no,baslangic_utc,sure_sn,maks_irtifa_m,maks_uzaklik_m,yol_m,maks_hiz_ms,batarya_bas_pct,batarya_son_pct,min_voltaj_v,harcanan_mah,sysid,modlar,not`.
  `no` = previous max `no` in the file + 1 (read the file on start; robust to a corrupt/missing file).
- After each flight: `ui.notify` info, e.g. TR `Uçuş #12: 6 dk 12 sn, maks 48 m, 320 m uzak, %82→%41`,
  EN `Flight #12: 6 min 12 s, max 48 m, 320 m away, 82%→41%` (skip parts whose value is unknown).
- On `start`: notify info with totals if there is history: TR `Uçuş defteri: 34 uçuş, toplam 5 sa 12 dk`.
- `on_request("defter.ozet")` → `{ "ucus_sayisi", "toplam_sure_sn", "son_ucus": {..} | null }`.

### 4b. `uyari-kurallari` (custom alert rules)
- Rules live in `<data_dir>/kurallar.toml`. If missing, write a default file (comments in the plugin's
  language explaining every field) and use it. If it fails to parse: notify `error` with the parse
  message once and run with no rules (do not use defaults silently).
- Format:
  ```toml
  [[kural]]
  alan = "alt"            # alt, alt_msl, dist_home_m, groundspeed, climb, satellites, hdop,
                          # battery_percent, battery_voltage, battery_current, ekf_variance_max
  kosul = ">"             # >, >=, <, <=
  deger = 120.0
  seviye = "warning"      # info | warning | error
  mesaj = "Yasal irtifa sınırı (120 m) aşıldı"
  sadece_havada = false   # true: only while armed
  tekrar_sn = 60          # repeat while still true every N s; 0 = only once per crossing
  ```
- Defaults (in the active language): `alt > 120` warning (legal 120 m limit, `sadece_havada=false`);
  `satellites < 8` warning, armed only; `battery_percent < 25` warning, armed only;
  `hdop > 2.0` info, armed only; `dist_home_m > 500` info, armed only.
- Logic: subscribe at 2 Hz. A rule fires on the rising edge (false → true) and then every `tekrar_sn`
  while true. It re-arms only after the condition has been false for 2 consecutive samples (debounce).
  Unknown value (null) = condition not evaluated (neither true nor false; does not re-arm).
  Notify text: the rule's `mesaj` + ` (` + current value with 1 decimal + `)`.
- Unknown `alan`/`kosul`/`seviye` in a rule: notify `error` once naming the rule index, skip that rule.
- Reload the file when its modified time changes (check at most every 5 s).
- `on_request("kurallar.listele")` → the parsed rules as JSON.

### 4c. `telemetri-kaydedici` (telemetry CSV recorder)
- Settings in `<data_dir>/ayarlar.toml`, default file written if missing (commented):
  `hz = 2.0` (clamp 0.2–10), `her_zaman = false` (false: record only while armed; true: whenever
  connected), `en_fazla_dosya = 200` (delete oldest CSVs beyond this), `udp_hedef = ""` (off; e.g.
  `"127.0.0.1:14600"` sends each sample as one JSON line over UDP for Node-RED / Python / Excel).
- One CSV per recording: `<data_dir>/kayitlar/<file-safe UTC start>.csv`, columns = all telemetry keys
  of part 1 in a fixed order, starting with `zaman_utc`. Flush every 10 rows and on stop/shutdown.
- A recording starts on the condition becoming true and stops when it becomes false or on `shutdown`.
  Notify info on stop: TR `Kayıt kaydedildi: <file name> (<rows> satır)`.
- UDP: bind `0.0.0.0:0` once, `send_to` errors are logged at most once per minute and never stop
  recording. If `udp_hedef` does not parse as a socket address: notify `error` once, UDP off.

### Manifests (`plugins/<id>/plugin.toml`)
Like `plugins/ornek-a/plugin.toml`: `id`, Turkish `name` (`Uçuş Defteri`, `Uyarı Kuralları`,
`Telemetri Kaydedici`), `version = "0.1.0"`, a one-line Turkish `description`, `authors = ["LUNAR UAV"]`,
`capabilities` (`flight-logbook`, `alert-rules`, `telemetry-recorder`), `permissions = ["telemetry_read"]`,
`[entrypoint] bin = "bin/<id>"`.

### Build script `scripts/plugins/build-official.sh`
POSIX sh (`set -eu`), runs from any cwd: `cargo build --release -p lunar-plugins-official`, then copies
each binary (with `.exe` on Windows/MSYS if present) to `plugins/<id>/bin/`. With `--install`, also
copies each `plugins/<id>/` folder (manifest + bin) to `${LUNAR_HOME:-$HOME/.lunaruav}/plugins/<id>/`.
Prints what it did. (Write the script; do not run it.)

## Docs
`docs/PLUGINS.md`: table of all telemetry keys (old + new), `data_dir` and `lang` in the `initialize`
example, the SDK `Telemetry` helper, and a new section "Resmî eklentiler" describing the three plugins,
their files and how to build/install them. Remove the outdated `ui = "ui/panel.js"` example line
(the web UI no longer exists; say panels are not supported yet).
README (TR + EN): one bullet under the plugin/SDK section: "Hazır eklentiler: Uçuş Defteri, Uyarı
Kuralları (örn. 120 m sınırı), Telemetri Kaydedici (CSV)". No Turkish characters may be mangled
(no `Ã` anywhere).

## Acceptance
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass.
- New unit tests cover: telemetry JSON (part 1), initialize keys (part 2), SDK parsing (part 3),
  logbook flight detection / bench discard / path length / mAh / CSV row / numbering / notify text,
  rule parsing / rising edge / repeat / debounce / null handling / bad rule, recorder start/stop /
  pruning / bad UDP target.
- No vehicle command, `param.set`, or `vehicle.goto` anywhere in the new crate.
