# 042b — New crate `lunar-remote`: LAN WebSocket server (safety-critical)

Read `docs/REMOTE.md` first; implement decisions 2, 3 and 5 exactly. The GUI wiring is a later task (042d) — this task is the crate + tests only.

## Read ONLY
`docs/REMOTE.md`, root `Cargo.toml`, `crates/lunar-app/Cargo.toml`, `crates/lunar-app/src/lib.rs`, `crates/lunar-app/src/auth.rs` (public API), `crates/lunar-app/src/session.rs` (only: `RemoteCommand`, `remote_command`, `snapshot`, `SessionSnapshot` field names for telemetry and events).

## Files you MAY create / edit
NEW `crates/lunar-remote/**`, root `Cargo.toml` (add the member and workspace deps). New dependencies allowed (check they are MIT/Apache): `axum` with feature `ws`, `futures-util`, and dev-dependency `tokio-tungstenite`. Nothing else.

## API
```rust
pub struct RemoteConfig { pub bind: SocketAddr /* default 0.0.0.0:8640 */, pub max_clients: usize /* 8 */, pub telemetry_hz: f32 /* 5.0 */ }
pub struct RemoteServer { /* handle */ }
impl RemoteServer {
    pub async fn start(cfg: RemoteConfig, session: Arc<Session>, users: Arc<std::sync::Mutex<UserStore>>) -> Result<Self, RemoteError>;
    pub fn local_addr(&self) -> SocketAddr;
    pub fn clients(&self) -> Vec<ClientInfo>; // { username, role, peer: SocketAddr, connected_at }
    pub async fn stop(self);
}
```
## Behaviour
- `GET /` → small Turkish HTML page "LunarUAV uzak istemcisi henüz hazır değil" (no JS).
- `GET /ws` → WebSocket. Over the limit → close immediately with reason "Bağlantı sınırı dolu".
- Messages are JSON text, max 64 KB (larger → close). Until a successful login, only `login` is accepted; anything else → `{"t":"error","msg":"Önce giriş yapın"}`.
- `{"t":"login","user","pass"}` → `UserStore::verify` (lock the std mutex only around the verify call, never across `.await`) → `{"t":"login_ok","role":"<label>"}` or `{"t":"login_err","msg":<AuthError text>}`.
- After login: every 1/telemetry_hz s send `{"t":"telemetry", armed, mode, lat, lon, alt_rel, groundspeed, heading, battery_v, battery_pct, gps_fix, sats, link}` from `session.snapshot()` — only real values, `null` when missing. New events (track the last sent count/time) → `{"t":"event","level","text","source"}`.
- `{"t":"cmd","id","name","args"}` with name ∈ arm, disarm, set_mode{mode}, takeoff{alt}, land, rtl, pause, goto{lat,lon,alt}, start_mission → `session.remote_command(&user, RemoteCommand::..)` → `{"t":"cmd_result","id","ok":bool,"msg"}`. Unknown name / bad args → ok=false "Geçersiz komut". The user object comes from the successful login on THIS connection only.
- Logs (tracing): connect/disconnect with peer address and username; never log passwords.
- No unwrap/expect outside tests; thiserror for `RemoteError`.

## Tests (tokio, real server on 127.0.0.1:0, `Session::new(|| {})` without a vehicle, temp UserStore with admin/moderator/viewer)
wrong password → login_err; command before login → error; viewer login → telemetry message within 2 s; viewer `rtl` → ok=false with "yetkiniz yok"; moderator `rtl` → ok=false "Bağlı araç yok" (authorization passed); moderator `arm` → "yetkiniz yok"; 9th client is closed; 70 KB message closes the socket; `clients()` lists logged-in users.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
