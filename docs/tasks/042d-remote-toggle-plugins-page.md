# 042d — "Uzaktan erişim" on/off on the Plugins page (safety-relevant)

Read `docs/REMOTE.md` first. The `lunar-remote` crate (042b) already works; this task wires it into the GUI. The server listens on `0.0.0.0:8640`, so devices on the PC's hotspot AND on the LAN the PC is connected to can reach it.

## Read ONLY
`docs/REMOTE.md`, `crates/lunar-remote/src/lib.rs` (public API only: `RemoteConfig`, `RemoteServer`, `ClientInfo`), `crates/lunar-gcs/Cargo.toml`, root `Cargo.toml`, `crates/lunar-gcs/src/widgets/mod.rs`, `crates/lunar-gcs/src/app.rs`, `crates/lunar-gcs/src/pages/plugins.rs` (only `render_plugins_page` and the header / list layout), `crates/lunar-app/src/session.rs` (only the signatures of `actor`, `auth_required`, `set_auth_required`, `runtime_handle`), `crates/lunar-app/src/auth.rs` (only `Role`, `Permission`, `allows`).

## Files you MAY create / edit
- root `Cargo.toml`: add workspace dep `if-addrs = "0.13"` (MIT OR BSD-3-Clause).
- `crates/lunar-gcs/Cargo.toml`: add `lunar-remote = { workspace = true }`, `if-addrs = { workspace = true }`.
- NEW `crates/lunar-gcs/src/widgets/remote_access.rs`, and `crates/lunar-gcs/src/widgets/mod.rs` (one `pub mod` line).
- `crates/lunar-gcs/src/app.rs`, `crates/lunar-gcs/src/pages/plugins.rs`.
Nothing else. Do NOT change `settings.rs` or `login_screen.rs`: they keep taking `&mut UserStore`; in `app.rs` pass `&mut guard` from the mutex.

## app.rs changes
- `session: Session` → `session: Arc<Session>` (`Arc::new(Session::new(..))`); existing `&self.session` uses keep working through deref.
- `user_store: UserStore` → `user_store: Arc<std::sync::Mutex<UserStore>>`. At every existing use lock briefly with `.lock().unwrap_or_else(std::sync::PoisonError::into_inner)` and pass `&mut *guard`. Never hold the guard across another call that also locks it.
- New field `remote: RemoteAccess` (from the new widget). Pass it to `render_plugins_page` together with `&self.session` / `&self.user_store`.
- Every frame call `self.remote.poll(&self.session)` (see below).
- On app exit (`on_exit` or Drop) stop the server.
- Not persisted: remote access always starts OFF when the app launches.

## widgets/remote_access.rs
```rust
pub struct RemoteAccess { /* server: Option<RemoteServer>, pending start receiver, last error, cached addresses */ }
impl RemoteAccess {
    pub fn new() -> Self;
    pub fn is_running(&self) -> bool;
    pub fn start(&mut self, session: &Arc<Session>, users: &Arc<Mutex<UserStore>>) -> Result<(), String>;
    pub fn stop(&mut self, session: &Session);
    pub fn poll(&mut self, session: &Session);
    pub fn clients(&self) -> Vec<ClientInfo>;
    pub fn addresses(&self) -> &[RemoteAddress]; // { label: String, url: String }
    pub fn last_error(&self) -> Option<&str>;
}
pub fn can_toggle(actor: Option<&(String, Role)>) -> bool; // true only if role allows Permission::AppAdmin
pub fn classify_addresses(ips: &[std::net::IpAddr], port: u16) -> Vec<RemoteAddress>;
```
- `start`: refuse with "Bu işlem için Yönetici yetkisi gerekir" unless `can_toggle(session.actor().as_ref())`. Then `session.set_auth_required(true, &store)` (lock briefly; if it errors, e.g. no admin user, return that error and do NOT start). Then `session.runtime_handle()` (None → "Çalışma zamanı yok"), spawn `RemoteServer::start(RemoteConfig::default(), ..)` on it and send the result back through a `tokio::sync::oneshot`; `poll` picks it up (non-blocking `try_recv`). Bind error → `last_error` = "Uzaktan erişim başlatılamadı: <err>" (e.g. port in use).
- `stop`: same admin check (refused → keep running, set last_error); take the server and spawn `server.stop()` on the runtime handle.
- `poll`: also, if the server is running and `!session.auth_required()`, stop it and set last_error "Kullanıcı girişi kapatıldığı için uzaktan erişim durduruldu" (remote access must never run without login).
- Addresses: on successful start, read `if_addrs::get_if_addrs()`, keep non-loopback IPv4, pass to `classify_addresses`: label "Hotspot" for `192.168.137.x` (Windows mobile hotspot), otherwise "Yerel ağ"; url `http://<ip>:<port>`. Hotspot entries first.
- Log start/stop with `tracing::info!`. No unwrap/expect.

## Plugins page UI (must fit 1024x600, Turkish, same card style as the plugin list)
At the TOP of the plugin list, one built-in card "Uzaktan erişim" (badge "Yerleşik"), always shown (it is not a manifest plugin):
- Description: "Hotspot ve aynı yerel ağdaki cihazlar kullanıcı adı ve şifreyle bağlanır."
- A toggle/button "Aç" / "Kapat". Disabled with hover text "Yalnız Yönetici" when `!can_toggle`. While the start is pending show "Başlatılıyor…".
- When running: status "Açık" (green) with the address list (label + url, selectable text), and "Bağlı kullanıcılar (N/8)": each row username, role label, peer IP, connected time (HH:MM:SS local). When none: "Bağlı kullanıcı yok".
- When off: status "Kapalı". Show `last_error` in the warning color if set.
- Under the status a small muted note: "Açılınca kullanıcı girişi zorunlu olur. Windows güvenlik duvarı izin sorabilir."

## Tests (unit, in remote_access.rs)
`can_toggle`: None → false, Viewer/Moderator → false, Admin → true. `classify_addresses`: `192.168.137.1` → "Hotspot" first; `192.168.1.20` → "Yerel ağ"; loopback is filtered out; url format `http://192.168.1.20:8640`. `start` with a Viewer actor returns Err and the server is not running (use `Session::new(|| {})`, auth on, viewer logged in, temp UserStore).

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
