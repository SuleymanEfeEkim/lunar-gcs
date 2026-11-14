# 041f — Plugins page shows the real runtime: state, log, start/stop

Depends on 041a–041e. `PluginManager` (crates/lunar-app/src/plugins.rs) already has `start_all`, `stop_all`, `states()`, `stderr_tail(id)`, `toggle_enable`.

## Read ONLY
`crates/lunar-app/src/plugins.rs`, `crates/lunar-app/src/session.rs` (only `fn authorize` signature), `crates/lunar-gcs/src/pages/plugins.rs`, `crates/lunar-gcs/src/theme.rs` (token names), `crates/lunar-gcs/src/icons.rs`, `docs/design/DESIGN.md` sections 2–4.

## Files you MAY edit
`crates/lunar-app/src/plugins.rs`, `crates/lunar-gcs/src/pages/plugins.rs`, `crates/lunar-gcs/src/icons.rs` (constants only), `crates/lunar-gcs/src/app.rs` (only if the page needs `&Session` passed in).

## Changes
1. plugins.rs (lunar-app): add `start(&self, session: &Session, id)`, `stop(&self, session: &Session, id)` and make `toggle_enable` take `session: &Session`; each first calls `session.authorize(Permission::AppAdmin, "Eklenti başlat" / "Eklenti durdur" / "Eklenti aç/kapat")` and returns `Err("Bu işlem için yetkiniz yok")` when refused. Update callers.
2. Plugins page, per plugin row (keep the current layout, add — do not redesign):
   - State badge (2 px radius, 12 px, sentence case): Çalışıyor (`ok` text on `ok_bg`), Başlatılıyor / Bekliyor (`warn`/`warn_bg`), Çöktü / Hata (`danger`/`danger_bg`), Kapalı / Eksik bağımlılık (`fg_muted` on `surface2`). Under the badge, the detail text (crash reason, missing deps) in 12 px `fg_muted`.
   - Buttons "Başlat" / "Durdur" (secondary style, not red) enabled only when it makes sense (Ready/Crashed/Error → Başlat; Running/Waiting → Durdur). Errors from the call shown inline.
   - A collapsible "Günlük" section showing `stderr_tail(id)` (last 200 lines) in a ScrollArea max 200 px high, 12 px Inter (not monospace), with a "Kopyala" button (copies the text). Empty → "Bu eklenti henüz bir şey yazmadı".
   - The page refreshes states at most twice per second (store last refresh Instant), not every frame from disk.
3. Must fit 1024x600 (page scrolls internally), theme tokens only, icons from icons.rs, no emoji.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'.
