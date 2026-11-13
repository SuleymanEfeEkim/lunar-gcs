# 040a — lunar-app `auth.rs`: roles, permission table, user store (safety-critical)

Background: users/roles/permission check live in the core (lunar-app). Login is OFF by default; this task only builds the standalone module — no Session or UI changes.

## Read ONLY
`crates/lunar-app/src/lib.rs`, `crates/lunar-app/src/settings.rs` (only `fn settings_path`, ~line 190–205, to copy the `~/.lunaruav` base dir), `crates/lunar-app/Cargo.toml`, root `Cargo.toml`.

## Files you MAY edit
- NEW `crates/lunar-app/src/auth.rs`
- `crates/lunar-app/src/lib.rs`: add `pub mod auth;` and `pub use auth::{AuthError, Permission, Role, User, UserStore, allows};`
- root `Cargo.toml` `[workspace.dependencies]`: add `argon2 = { version = "0.5", features = ["std"] }`
- `crates/lunar-app/Cargo.toml` `[dependencies]`: add `argon2 = { workspace = true }`
No other dependency. Use `argon2::password_hash::{SaltString, rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier}` and `argon2::Argon2::default()` (argon2id).

## auth.rs contents
1. `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum Role { Admin, Moderator, Viewer }` with `pub fn label(self) -> &'static str` returning "Yönetici", "Moderatör", "Seyirci".
2. `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Permission { ViewTelemetry, StartMission, SafetyCommand, FlightControl, MissionEdit, VehicleConfig, AppAdmin }` with doc comments:
   - ViewTelemetry: see telemetry/map/messages, download logs
   - StartMission: start the mission on the vehicle
   - SafetyCommand: pause (BRAKE), RTL, land
   - FlightControl: arm/disarm, takeoff, mode change, goto
   - MissionEdit: upload/clear mission, fence, rally
   - VehicleConfig: param write, calibration, motor test, ESC, firmware, RC write, reboot
   - AppAdmin: connect/disconnect, signing keys, settings, users, plugins
3. `pub fn allows(role: Role, perm: Permission) -> bool` — ONE `match` implementing exactly:
   Admin → everything. Moderator → ViewTelemetry, StartMission, SafetyCommand. Viewer → ViewTelemetry only.
4. `pub struct User { pub username: String, pub role: Role, pub password_hash: String, pub created_at: u64 }` (Serialize/Deserialize, Clone). `created_at` = unix seconds from `std::time::SystemTime`. Implement `Debug` BY HAND printing `password_hash: "<redacted>"`.
5. `#[derive(Debug, thiserror::Error)] pub enum AuthError` with Turkish messages: `InvalidCredentials` "Kullanıcı adı veya şifre hatalı", `LockedOut` "Çok fazla hatalı deneme, 60 sn bekleyin", `WeakPassword` "Şifre en az 8 karakter olmalı", `InvalidUsername` "Kullanıcı adı 3-32 karakter olmalı (harf, rakam, . _ -)", `UserExists` "Bu kullanıcı adı zaten var", `UnknownUser` "Kullanıcı bulunamadı", `LastAdmin` "Son yönetici silinemez veya rolü düşürülemez", `Io(String)` "Kullanıcı dosyası okunamadı/yazılamadı: {0}", `Hash` "Şifre işlenemedi".
6. `pub struct UserStore { path: PathBuf, users: Vec<User>, failures: HashMap<String, (u32, Option<Instant>)> }`:
   - `pub fn default_path() -> PathBuf` → `~/.lunaruav/users.json` (same base logic as settings_path).
   - `pub fn load(path: PathBuf) -> Result<Self, AuthError>` (missing file = empty store).
   - `fn save(&self)`: serialize `users` with serde_json pretty, write to `path.with_extension("json.tmp")`, then `std::fs::rename` over the real file (create parent dir first).
   - `pub fn users(&self) -> &[User]`, `pub fn has_admin(&self) -> bool`.
   - `pub fn create_user(&mut self, username, role, password) -> Result<(), AuthError>`: validate username (3–32 chars, ASCII letters/digits/`.`/`_`/`-`), password ≥ 8 chars, unique; hash with argon2id + random salt; save.
   - `pub fn delete_user(&mut self, username)`, `pub fn change_role(&mut self, username, role)` — both return `LastAdmin` if they would leave zero admins; save.
   - `pub fn change_password(&mut self, username, new_password)`; save.
   - `pub fn verify(&mut self, username, password) -> Result<User, AuthError>`: if the username has ≥5 failures and the last failure is < 60 s ago → `LockedOut`. Unknown user → still run one argon2 verify against a fixed dummy hash (compute once with a `std::sync::OnceLock`) then `InvalidCredentials`. Wrong password → count failure, `InvalidCredentials`. Success → reset failures, return a clone.
   - Never log passwords or hashes; no `unwrap`/`expect` outside tests.
7. Unit tests (`#[cfg(test)]`, use a temp dir under `std::env::temp_dir()` with a unique name):
   - every cell of the role × permission table (3 × 7 asserts);
   - create + verify ok; wrong password → InvalidCredentials; unknown user → same error;
   - 5 wrong → 6th attempt (even with the right password) → LockedOut;
   - weak password, bad username, duplicate user rejected;
   - deleting / demoting the last admin → LastAdmin; with two admins it works;
   - the saved users.json does not contain the plain password string;
   - `format!("{:?}", user)` does not contain the hash.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
