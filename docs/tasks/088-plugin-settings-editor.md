# 088 — Edit plugin settings inside the app (rules form + settings files)

## Goal
Today a pilot must find `~/.lunaruav/plugin-data/uyari-kurallari/files/kurallar.toml` and edit it by
hand. Add to the Plugins page (detail view of a selected plugin):
1. A **"Kurallar / Rules" tab for the `uyari-kurallari` plugin**: a form-based editor (add / delete /
   edit / reorder rules) that writes `kurallar.toml`. The plugin already reloads the file when its
   modified time changes, so no restart is needed.
2. A generic **"Ayarlar / Settings" tab** for any plugin whose manifest declares settings files:
   a monospace text editor per file with TOML syntax check, "Kaydet" (save) and "Kaydet ve yeniden
   başlat" (save + restart the plugin process).

Hard rules (AGENTS.md + CLAUDE.md): no `unwrap()/expect()` outside tests; no fake data (if a file
does not exist yet, say so and offer "Varsayılanı oluştur" which writes the plugin's real default);
every screen fits 1024x600 (form scrolls inside its panel); TR + EN strings via i18n; unit tests for
all non-UI logic. Only run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`.

## Allowed files
- `crates/lunar-plugin-host/src/manifest.rs` — optional `[settings]` table
- `crates/lunar-plugin-host/src/runtime.rs` — make the data-dir function public (see below)
- `crates/lunar-app/src/plugins.rs` — `PluginManager::data_dir(id)`, `restart(id)` if missing
- `crates/lunar-plugins-official/src/alert_rules.rs` — `rules_to_toml`
- `crates/lunar-gcs/Cargo.toml` — add `lunar-plugins-official = { path = "../lunar-plugins-official" }`
  (library only, to reuse the rule types; no other new deps)
- `crates/lunar-gcs/src/pages/plugins.rs` and a new `crates/lunar-gcs/src/pages/plugin_settings.rs`
  (put the new UI there, keep plugins.rs changes small); `crates/lunar-gcs/src/pages/mod.rs`
- `crates/lunar-gcs/src/i18n/*`
- `plugins/uyari-kurallari/plugin.toml`, `plugins/telemetri-kaydedici/plugin.toml` — add `[settings]`
- `docs/PLUGINS.md` — document `[settings]` and the editors

## 1. Manifest `[settings]`
```toml
[settings]
files = ["ayarlar.toml"]   # relative to the plugin's data_dir; TOML files the GCS may edit
```
`#[serde(default)] pub settings: PluginSettings { files: Vec<String> }`. Validation: each entry must
be a plain relative file name (no `/`, `\`, `..`, no absolute path, must end in `.toml`); invalid
entries are dropped with a `tracing::warn!`. Unit tests (valid, traversal, absolute, non-toml).
Add `files = ["kurallar.toml"]` to uyari-kurallari and `files = ["ayarlar.toml"]` to telemetri-kaydedici.

## 2. Data dir
Make the host's per-plugin data dir function public (`pub fn plugin_data_dir(config, id)` or a
`PluginRuntime::data_dir(&self, id) -> PathBuf`) and expose `PluginManager::data_dir(id)`. The GCS
must use exactly the same path the plugin gets in `initialize`.

## 3. Rules form (`uyari-kurallari` only, detected by plugin id)
- `alert_rules.rs`: `pub fn rules_to_toml(rules: &[AlertRule], en: bool) -> String` that writes a
  short header comment + one `[[kural]]` block per rule using the same keys the parser reads.
  Round-trip test: `parse_rules_toml(rules_to_toml(x)) == x` for defaults and edge cases
  (quotes / newlines / Turkish characters in `mesaj`).
- UI: one row per rule: field dropdown (all `RuleField` values, with a readable TR/EN label and unit,
  e.g. "İrtifa (m)", "Eve uzaklık (m)", "Uydu sayısı"), operator dropdown (> ≥ < ≤), number value,
  level dropdown (Bilgi/Uyarı/Hata, coloured blue/amber/red), message text, "sadece havada"
  checkbox, repeat seconds; delete button and up/down buttons. "+ Kural ekle" adds a sensible new row.
  "Kaydet" writes via a temp file + rename (atomic). "Varsayılanlara dön" asks for confirmation
  then writes `default_rules_toml(lang)`.
- If the file fails to parse: show the parser error in red and offer only the raw text editor
  (section 4) so nothing is silently lost.
- Unsaved changes are marked ("Kaydedilmemiş değişiklikler") and kept when switching tabs/pages.

## 4. Generic settings editor (any plugin with `[settings] files`)
- One sub-tab per file. Monospace multiline `TextEdit` (scrolls, fits the panel). Below it: live
  TOML check (`toml::from_str::<toml::Value>`), red error with line/column when invalid; save buttons
  disabled while invalid.
- "Kaydet" (atomic write) and "Kaydet ve yeniden başlat" (save, then stop + start that plugin; show the
  real resulting plugin state, not a fake "OK").
- Missing file: text "Dosya henüz yok; eklenti ilk çalıştığında oluşturur." and a "Yeniden yükle" button.
- "Klasörü aç" button opening the data dir in the OS file manager (use what the app already uses to
  open folders, if anything; otherwise skip this button).

## Acceptance
- fmt / clippy / tests pass; new tests for manifest settings validation and rules round-trip.
- Claude checks in SITL: edit a rule in the form (e.g. 15 m), save, fly above it → the plugin alert
  uses the new value without restarting; the recorder settings editor saves + restarts the plugin.
- Screens fit 1024x600.
