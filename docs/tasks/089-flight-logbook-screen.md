# 089 — Flight logbook screen (Analysis page)

## Goal
The `ucus-defteri` plugin writes every flight to `<data_dir>/ucus-defteri.csv`. Show it in the app:
a new **"Uçuş Defteri / Logbook"** tab on the Analysis page with totals, a sortable table, and CSV
export. Information only, read-only (the app never edits the logbook file).

Hard rules (AGENTS.md + CLAUDE.md): no `unwrap()/expect()` outside tests; **no fake data** — if the
plugin is not installed or the file is missing/empty, show an honest empty state (see below), never
sample rows; screen fits 1024x600 (table scrolls); TR + EN via i18n; unit tests for parsing/totals.
Only run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Allowed files
- `crates/lunar-plugins-official/src/logbook.rs` — public read helpers if needed (parse full rows)
- `crates/lunar-gcs/src/pages/analysis.rs` — new `AnalysisTab::Logbook` + tab button only
- `crates/lunar-gcs/src/pages/logbook.rs` (new) — the tab UI and its state; `pages/mod.rs`
- `crates/lunar-gcs/src/app.rs` — only if needed to pass the plugin data dir / `--analysis-tab logbook`
- `crates/lunar-gcs/src/i18n/*`
- `docs/PLUGINS.md`, `README.md` (one line TR + EN)

Depends on task 088 (`lunar-gcs` → `lunar-plugins-official` dependency and `PluginManager::data_dir`).

## Data
- Path: `PluginManager::data_dir("ucus-defteri")/ucus-defteri.csv`.
- Parse every row into a struct with all columns of the logbook CSV (`no, baslangic_utc, sure_sn,
  maks_irtifa_m, maks_uzaklik_m, yol_m, maks_hiz_ms, batarya_bas_pct, batarya_son_pct, min_voltaj_v,
  harcanan_mah, sysid, modlar, not`); empty cells stay `None`. Reuse the plugin crate's CSV parsing.
  Bad rows are skipped and counted ("2 satır okunamadı").
- Reload when the file's modified time changes (check at most every 2 s while the tab is visible) so a
  just-landed flight appears without restarting.

## UI
- Top: totals row of stat tiles — Uçuş sayısı, Toplam süre (sa dk), En uzun uçuş, En yüksek irtifa,
  En uzak mesafe, Toplam yol (km), Toplam harcanan mAh (only over rows that have it; label how many).
- Filter: date range quick chips (Tümü / Son 7 gün / Son 30 gün) + optional sysid filter when more
  than one sysid exists.
- Table (egui_extras `TableBuilder`, already in the workspace): No, Tarih (local time from UTC),
  Süre, Maks irtifa, Maks uzaklık, Yol, Maks hız, Batarya (82→41 %), Min V, mAh, Modlar, Not.
  Click a header to sort (asc/desc). Unknown values show "—".
- "CSV dışa aktar" button: save dialog (rfd, already used) and copy the file (filtered rows only).
- "Klasörü aç" if the app already has an open-folder helper.
- Empty states (no fake data):
  - plugin not installed / not found → explain what the logbook is and how to install the plugins
    zip (`~/.lunaruav/plugins/`), with the plugin id.
  - installed but no flights yet → "Henüz kayıtlı uçuş yok. Araç arm edilip uçtuğunda burada görünür."
- Add `--analysis-tab logbook` CLI value if the analysis tab CLI parsing exists.

## Acceptance
- fmt / clippy / tests pass; tests for row parsing (good, missing cells, bad rows), totals, filters, sort.
- Claude checks in SITL: fly → the new flight appears in the table within a few seconds; fits 1024x600.
