# 087 — Plugin alerts: event log, on-screen toast and voice

## Goal
Today a plugin's `ui.notify` only reaches a `tracing::info!` line (`HostCall::Notify` in
`crates/lunar-app/src/plugins.rs`). The pilot never sees "120 m aşıldı". Make plugin notifications:
1. appear in the session **event log** (the messages list the Fly page already shows),
2. pop up as a **toast** (info = normal, warning = amber, error = red),
3. **warning/error are spoken** by the existing voice alert engine (`session.sound().speak(..)`),
with per-plugin rate limits so a buggy plugin cannot spam the pilot, and two settings to turn
toasts / voice for plugins off.

Hard rules (AGENTS.md + CLAUDE.md): no `unwrap()/expect()` outside tests; no fake data; every UI fits
1024x600; Turkish + English strings through the existing i18n; unit tests for all new logic. Only run
`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Allowed files
- `crates/lunar-app/src/plugins.rs`
- `crates/lunar-app/src/session.rs` — only a new `pub(crate) fn push_plugin_event(..)` (see below)
- `crates/lunar-app/src/settings.rs` — two new fields
- `crates/lunar-app/src/lib.rs` — re-exports only
- `crates/lunar-gcs/src/app.rs` — consume notices each frame
- `crates/lunar-gcs/src/widgets/shared.rs` — toast warning style
- `crates/lunar-gcs/src/pages/settings.rs` — two toggles
- `crates/lunar-gcs/src/i18n/*` — new keys (TR + EN)
- `docs/PLUGINS.md` — update the `ui.notify` section: where notices appear, levels, limits

## 1. lunar-app
- `Session::push_plugin_event(&self, plugin_name: &str, severity: EventSeverity, text: &str)`:
  push to the snapshot event log with `EventSource::Gcs`, text `"<plugin_name>: <text>"`
  (same pattern as `audit_plugin`). Truncate `text` to 200 chars (char-safe) and strip control chars.
- `pub struct PluginNotice { pub plugin_id: String, pub plugin_name: String, pub level: NoticeLevel, pub text: String }`,
  `pub enum NoticeLevel { Info, Warning, Error }` (unknown level strings → Info).
- `PluginManager`: a bounded queue (max 50, drop oldest) of `PluginNotice`. In `HostCall::Notify`:
  look up the plugin's manifest `name` (fallback: id), call `session.push_plugin_event`, push the notice.
  Keep the existing tracing line. `pub fn take_ui_notices(&self) -> Vec<PluginNotice>`.
- `pub struct PluginAlertLimiter` (pure, `Instant`-injected for tests):
  `fn admit(&mut self, notice: &PluginNotice, now: Instant) -> AlertDecision { toast: bool, speak: bool }`.
  Rules: toast at most 1 per plugin per 2 s (extra ones are still in the event log, just no toast);
  speak only Warning/Error, at most 1 per plugin per 6 s and at most 1 globally per 3 s;
  identical text from the same plugin is spoken at most once per 30 s.
  Unit tests for each rule.
- Settings (`#[serde(default)]`): `plugin_alert_toasts: bool` (default true),
  `plugin_alert_voice: bool` (default true).

## 2. lunar-gcs
- `ToastQueue`: add a warning variant (amber, uses the theme's warning colour) without breaking the
  existing `push(is_error, ..)` API, e.g. `push_kind(ToastKind::{Success, Warning, Error}, ..)`.
  Render warning toasts with the amber colour; keep error/success visuals unchanged.
- `app.rs`, right after `drain_host_calls`: take notices, run them through a `PluginAlertLimiter`
  held in the app; if `settings.plugin_alert_toasts` and decision.toast → toast
  `"<plugin_name>: <text>"` (Info → success style, Warning → warning, Error → error);
  if `settings.plugin_alert_voice` and decision.speak → `self.session.sound().speak(text)`
  (only the text, not the plugin name; the sound manager already honours mute / LUNAR_MUTE).
  Toasts must show on every page (the existing app-level toast layer).
- Settings page: in the existing voice/alerts (or plugins) area, two checkboxes:
  TR "Eklenti uyarılarını ekranda göster" / EN "Show plugin alerts on screen",
  TR "Eklenti uyarılarını sesli oku (uyarı ve hata)" / EN "Speak plugin alerts (warning and error)".

## Acceptance
- fmt / clippy / tests pass; new unit tests for limiter, queue bound, unknown level, text truncation.
- A plugin `ui.notify` with level warning shows in the event log, as an amber toast, and is spoken
  (Claude verifies in SITL with the `uyari-kurallari` plugin).
