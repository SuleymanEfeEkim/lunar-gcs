# 025 — Native app: Parameters page (N4) + health alerts and messages (N3)

Read `AGENTS.md`, `docs/NATIVE-UI.md`, `docs/design/DESIGN.md`, the native crates, and as the reference to port: `ui/src/pages/ParamsPage.tsx`, `ui/src/components/params/*`, `ui/src/store/params.ts`, the `params_*` commands and `map_param_error` in `src-tauri/src/bridge.rs`; for part B `ui/src/components/layout/HealthMonitor.tsx`, `ui/src/lib/alertSound.ts`, `ui/src/store/connection.ts` (alerts vs events), `ui/src/components/fly/SecurityAlerts.tsx`.

## Files you MAY create / edit
`crates/lunar-app/**`, `crates/lunar-gcs/**`, root `Cargo.toml` (workspace deps). Forbidden: `crates/lunar-core/**`, `src-tauri/**`, `ui/**`. Allowed new deps: `rodio` (MIT/Apache, default features off + only what a generated tone needs), `tts` (MIT), `rfd` (MIT, native file dialogs).

## A. Parameters
`lunar-app/params.rs` over `lunar_core` `ParamClient` via `Session` (connect with `auto_param_pull: true`): pull all with progress, list with metadata (description, units, range, enum values from `lunar_core::params` metadata), set one / set many with per-parameter result from the real PARAM_VALUE echo, protected-parameter confirmation flag (`confirm_critical`), failsafe issues, save to / compare with a `.param` file. Turkish errors (port `map_param_error`). Tests with the fake vehicle (pull 3 params, set ok, set timeout).
Page (`pages/params.rs`): toolbar (Yeniden indir, Kaydet (.param), Karşılaştır (.param), search box, filter chips Tümü / Değişenler / Standart / Gelişmiş / Korumalı with counts, "N parametre, M değişti"), failsafe panel (**"Failsafe durumu bilinmiyor"** until a complete pull — never "all safe" without data), a virtualised table (`egui_extras::TableBuilder`, 30 px rows, sticky header): Ad, Değer (inline editable; enum → combo), Birim, Aralık, Açıklama; changed rows marked (amber bar + "değişti"); protected rows with a lock icon and tooltip; "Yaz (N)" primary button → writes drafts; protected ones need an in-app confirm dialog; per-row result (ok / uyuşmadı / zaman aşımı) from the vehicle's echo only. States: not connected, pulling (progress bar), empty search. Must stay smooth with 1434 rows.

## B. Alerts, messages, sound
- `lunar-app/alerts.rs`: separate **security alerts** (foreign GCS, foreign command, unexpected mode change, link degraded, radio interference, signing rejects, and health criticals battery/link/GPS/EKF) from the **event log** (our own commands and expected mode changes, link recovered, vehicle STATUSTEXT). Group identical alerts (count + last time). Port the rules from `connection.ts`. Tests.
- Health monitor: on entering Crit raise the alert, speak once ("Batarya kritik" …) and repeat a two-tone chime every 10 s while any value is critical; on entering Warn one short beep. Sound via `rodio` generated tones, speech via `tts`; a failure to open audio must not crash (log and continue). Volume setting kept in memory for now.
- UI: bell button in the top bar with a count (red when a danger alert exists) opening a messages panel: "Güvenlik uyarıları" list on top, then "Araç mesajları ve olaylar" with level filter (Tümü/Kritik/Uyarı/Bilgi/GCS), search, Dondur, Kopyala, Kaydet (.txt). Critical strip at the top centre of the Fly page showing the newest danger alert text with a dismiss button. Proportional font, text ≥ 12 px.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
