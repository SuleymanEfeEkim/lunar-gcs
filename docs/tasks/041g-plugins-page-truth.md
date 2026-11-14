# 041g — Plugins page must show the real state (no false "Hazır")

Reviewer screenshot (1024x600, Eklentiler page) after app start:
- Log: `Failed to start plugin ornek-a: Süreç başlatılamadı: ... Sistem belirtilen yolu bulamıyor` and `Failed to start plugin ornek-b: Çalıştırma komutu çözülemedi: no entrypoint found`.
- But both rows and the detail panel show "Hazır". That is a fake state (CLAUDE.md: never show fake data).
- Detail panel "İzinler" says "Özel bir izin talep edilmedi" although ornek-a's plugin.toml has `permissions = ["telemetry_read"]` (and ornek-b has two).

## Read ONLY
`crates/lunar-plugin-host/src/runtime.rs` (start path and how states are stored/returned), `crates/lunar-plugin-host/src/host.rs`, `crates/lunar-plugin-host/src/manifest.rs` (where `permissions` live: top-level and/or `[plugin]`), `crates/lunar-app/src/plugins.rs`, `crates/lunar-gcs/src/pages/plugins.rs`, `plugins/ornek-a/plugin.toml`, `plugins/ornek-b/plugin.toml`.

## Files you MAY edit
`crates/lunar-plugin-host/src/runtime.rs`, `crates/lunar-plugin-host/src/host.rs`, `crates/lunar-plugin-host/src/manifest.rs`, `crates/lunar-app/src/plugins.rs`, `crates/lunar-gcs/src/pages/plugins.rs`.

## Changes
1. A failed start must leave the plugin in `PluginState::Error("<Turkish reason>")` and `list_plugins()` / `PluginManager::states()` must return that state (runtime state wins over the resolver's `Ready`). Turkish reasons: missing file → "Çalıştırılabilir dosya bulunamadı: <relative path>"; no entrypoint → "Bu eklentinin çalıştırılabilir dosyası tanımlı değil"; initialize timeout → "Eklenti başlangıçta yanıt vermedi".
2. Page: Error shows the "Hata" badge (`danger`/`danger_bg`) plus the reason line; "Başlat" stays enabled for Error (retry).
3. Permissions: the manifest's effective permission list = union of top-level `permissions` and `[plugin].permissions` (deduplicated); use it everywhere (detail panel, `granted_permissions` in initialize, API permission checks). Add a manifest unit test for both locations.
4. Detail panel lists each permission with a one-line Turkish meaning: telemetry_read "Telemetriyi okuyabilir", param_read "Parametreleri okuyabilir", vehicle_command "Araca komut göndermek ister (şu an her zaman reddedilir)", param_write "Parametre yazmak ister (şu an her zaman reddedilir)", unknown → the raw name.
5. Add a runtime unit test: plugin whose entrypoint file does not exist → state Error with the Turkish reason.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'.
