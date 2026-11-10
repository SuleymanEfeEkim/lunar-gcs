# 009 — Stage 5: parameters + failsafe pre-arm check

Read `AGENTS.md`, `docs/ROADMAP.md` Aşama 5 and 8.3.6, `docs/SPEC.md` §2.6, and the code from tasks 002–008 (`connection.rs`, `command.rs`, `bridge.rs`, `ui/src/store/*`, `ui/src/pages/ParamsPage.tsx`). Parameter writes change the vehicle: **safety-relevant** — no unwrap/expect outside tests, unit tests for every protocol path, Claude reviews and tests on SITL.

## Files you MAY create / edit
- `crates/lunar-core/src/params/{mod.rs,protocol.rs,metadata.rs,file.rs}` (new), `crates/lunar-core/src/lib.rs`, `crates/lunar-core/src/connection.rs` (route PARAM_VALUE to the param engine; expose `Connection::params()`), `crates/lunar-core/src/security/arm_gate.rs` + `crates/lunar-core/src/command.rs` (failsafe blocker only)
- `crates/lunar-core/Cargo.toml`: you may add `quick-xml` (MIT) for metadata parsing — note it in the summary; Claude installs/approves.
- `crates/lunar-core/assets/apm.pdef.xml` — DO NOT download; Claude provides it. Reference it via `include_str!` behind a function that returns a parse error if the file is empty.
- `crates/lunar-core/tests/sitl_params.rs` (new, `#[ignore]`)
- `crates/lunar-cli/src/main.rs` (`params pull`, `params get NAME`, `params set NAME VALUE`, `params save FILE`, `params diff FILE`)
- `src-tauri/src/bridge.rs`, `src-tauri/src/lib.rs`
- `ui/src/lib/params.ts`, `ui/src/store/params.ts`, `ui/src/pages/ParamsPage.tsx`, `ui/src/components/params/*`, i18n files, tests.

## 1. Protocol (SPEC 2.6)
- `ParamEngine` inside the connection task: `pull_all()` → PARAM_REQUEST_LIST; learn `param_count` from the first PARAM_VALUE; store by index and name (16-char ids, trim NULs); progress events (received/total); after 3 s without new values request missing indices one by one with PARAM_REQUEST_READ (index), max 5 rounds; finish with `Complete` or `Incomplete { missing }`.
- Values: keep `param_type` (MAV_PARAM_TYPE) and the raw f32 as sent by ArduPilot (ArduPilot uses float encoding for all types); expose as f64 for UI; integers shown without decimals.
- `set(name, value)`: validate name exists and type/range (metadata Range when known, integer types must be whole numbers); PARAM_SET → wait for PARAM_VALUE with the same name (1 s, 3 tries); success only if the echoed value equals the requested one (float tolerance 1e-6 relative); else `ParamError::Mismatch { requested, actual }`.
- Unsolicited PARAM_VALUE updates (vehicle or another GCS changed something) update the cache and emit `ParamChanged { name, old, new, source: Ours | External }`. External changes also go to the security monitor as an event `ExternalParamChange { name }` (danger if the name is in the protected list below).
- **Protected list** (writes need an explicit `confirm_critical: true` flag from the UI dialog; plugins can never write them — note for stage 8): prefixes `FS_`, `FENCE_`, `ARMING_`, `BATT_FS_`, `BATT_LOW`, `BATT_CRT`, `INS_`, `COMPASS_`, `AHRS_`, `EK3_`, `SYSID_`, `SERIAL`, `BRD_`, `SR`, `MOT_`, `ESC_`, `RC`, `FLTMODE`.
- Cache: `~/.lunaruav/cache/<sysid>.param` written after a complete pull (Mission Planner `.param` format: `NAME,VALUE` lines, comments with `#`).
- Unit tests (fake vehicle over UDP like connection tests): full pull; pull with dropped indices recovered by PARAM_REQUEST_READ; set ok; set mismatch; set timeout; protected param without confirm rejected; external change event.

## 2. Metadata
- Parse ArduPilot `apm.pdef.xml` (Copter): per param `humanName` (DisplayName), `documentation` (Description), `Units`, `Range` (low/high), `Values` (code → label), `Bitmask` (bit → label), `RebootRequired`, `User` (Standard/Advanced). Parse once lazily (`OnceLock`), expose `metadata(name)`. Unknown params still work (no metadata).
- Unit test against a small inline XML snippet (do not depend on the big file in unit tests).

## 3. Failsafe pre-arm check (ROADMAP 8.3.6)
- `failsafe_issues(params) -> Vec<FailsafeIssue>` using ArduCopter params: `FS_THR_ENABLE` = 0 (RC loss off), `FS_GCS_ENABLE` = 0 (GCS loss off), `BATT_FS_LOW_ACT` = 0 and `BATT_FS_CRT_ACT` = 0 (battery failsafe off), `FS_EKF_ACTION` = 0, `FENCE_ENABLE` = 0 (warn only), `ARMING_CHECK` = 0 (all pre-arm checks disabled → danger). Each issue: param, current value, severity (danger/warn), Turkish message.
- `ArmBlocker::FailsafeMisconfigured` added to `arm_gate`; `ArmContext` gets `failsafe_danger: bool` (true if any danger issue). If params are not pulled yet → blocker `ParamsNotLoaded`. Update `command.rs` arm path and tests.

## 4. UI — Parametreler page
- Toolbar: "Parametreleri indir" (progress bar with count), search box (name + display name + description), filter chips: Tümü / Değişenler / Standart / Gelişmiş / Korumalı, "Kaydet (.param)", "Yükle (.param)" (shows a diff dialog: param, current, file value; user ticks which to write; protected ones need the extra confirmation), "Önbellekten karşılaştır".
- Table (virtualised for ~1000+ rows — no new dependency: simple windowing with fixed row height): Name, Value (editable inline; enum → select with labels; bitmask → checkbox popover; numbers → input with unit and range hint), Units, Description (truncated, full in a side panel when a row is selected).
- Edited-but-not-written values highlighted (warn); "Yaz (N)" button writes them one by one showing per-row result (ok / mismatch / timeout). Rows changed externally flash once and show a small "dışarıdan değişti" tag.
- RebootRequired params show a "yeniden başlatma gerekir" badge after write.
- Failsafe panel at the top of the page (collapsible) listing `failsafe_issues` with severity colours.
- File dialogs: use a hidden `<input type="file">` for load and a Blob download for save (no new Tauri plugin).
- Tests: renders rows from store; search filters; editing marks row dirty; protected param shows confirm requirement; failsafe panel shows danger issue.

## 5. SITL test (`tests/sitl_params.rs`, ignored)
Pull all (expect > 500 params, complete); set `RTL_ALT` to current+100, verify echo, restore original; failsafe_issues on default SITL params (print them).

## Acceptance
cargo fmt/clippy -D warnings/test; `npm --workspace ui run typecheck|lint|test|build` zero warnings; only listed files changed.

## Notes
Do NOT run any terminal commands (blocked; aborts the session). If you need `quick-xml`, write the code for it and say so in the summary — do not edit Cargo.lock.
