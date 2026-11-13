# 040b — Session: actor, authorize() helper, audit log, gated raw clients (safety-critical)

Depends on 040a (`crates/lunar-app/src/auth.rs` exists: `Role`, `Permission`, `allows`, `User`, `UserStore`, `AuthError`).

## Read ONLY
`crates/lunar-app/src/auth.rs`, `crates/lunar-app/src/session.rs` lines 1–380 and 1170–1240, `crates/lunar-app/src/commands.rs` (for `CommandOutcome`, `UiError`).

## File you MAY edit
`crates/lunar-app/src/session.rs` only. Do NOT add permission checks to the individual `setup_*`/`send_*` methods yet (that is task 040c) — only the parts below.

## Changes
1. New private struct in session.rs:
   ```rust
   struct AuthState { required: bool, user: Option<crate::auth::User>, audit_path: Option<std::path::PathBuf> }
   ```
   Add field `auth: Arc<std::sync::RwLock<AuthState>>` to `Session`, initialised in `with_default_options` as `{ required: false, user: None, audit_path: None }`.
2. Public methods on `Session`:
   - `pub fn auth_required(&self) -> bool`
   - `pub fn current_user(&self) -> Option<crate::auth::User>`
   - `pub fn actor(&self) -> Option<(String, crate::auth::Role)>`: if `!required` → `Some(("yerel".into(), Role::Admin))`; else the logged-in user's name and role, or `None`.
   - `pub fn login(&self, store: &mut crate::auth::UserStore, username: &str, password: &str) -> Result<crate::auth::User, crate::auth::AuthError>`: calls `store.verify`, on Ok stores the user, pushes a Gcs event "<user> (<rol>) giriş yaptı" and an audit line; on Err pushes a Gcs warning event "Hatalı giriş denemesi: <username>" and an audit line (never the password).
   - `pub fn logout(&self)`: clears the user, event + audit line.
   - `pub fn set_auth_required(&self, required: bool, store: &crate::auth::UserStore) -> Result<(), String>`: turning ON requires `store.has_admin()` else `Err("Önce bir yönetici hesabı oluşturun")`; turning OFF while required requires the current actor to be Admin else `Err("Bu işlem için yetkiniz yok")`. On success set it, clear the logged-in user when turning ON (everyone must log in), event + audit.
   - `pub fn set_audit_path(&self, path: Option<std::path::PathBuf>)` (default None = no file; the GCS sets `~/.lunaruav/audit.log` later; tests leave it None or use a temp file).
3. `pub(crate) fn authorize(&self, perm: crate::auth::Permission, action: &str) -> bool`:
   - `let actor = self.actor();` allowed = `actor.map(|(_, r)| allows(r, perm)).unwrap_or(false)`.
   - Audit: if `audit_path` is Some, append ONE JSON line (serde_json `json!`) `{ "time": <unix secs>, "user": .., "role": .., "action": action, "allowed": bool }` (open with append+create; ignore/log write errors with `tracing::warn!`, never panic).
   - If `required` is true, push a Gcs event: allowed → Info "<user> (<rol>): <action>"; refused → Warning "<user> (<rol>): <action> — yetki yok" (use "Giriş yapılmadı" as user when None). When `required` is false push no event (keeps today's behaviour).
   - If refused: send `CommandOutcome { name: action.to_string(), result: Err(UiError::new(format!("Bu işlem için yetkiniz yok ({})", role label or "giriş yok"), "permission denied")) }` on `self.outcome_tx` and call `(self.repaint)()`.
   - Return allowed. Never hold the RwLock guard while calling other methods that lock it.
4. Raw client gating: rename the existing bodies of `command_client`, `param_client`, `mission_client`, `calibration_client` to PRIVATE `fn raw_command_client`, `raw_param_client`, `raw_mission_client`, `raw_calibration_client`, and change EVERY internal use inside session.rs (`self.command_client()` etc.) to the raw version. Then re-add the four PUBLIC methods with the same signatures that return `None` unless `self.actor()` has a role where `allows(role, Permission::VehicleConfig)` is true, otherwise the raw client. `log_client` and `inspector_client` stay as they are (read-only).
5. Unit tests in session.rs `#[cfg(test)]` (no vehicle needed; `Session::new(|| {})`):
   - default: `auth_required()==false`, `actor()==Some(("yerel", Admin))`, `authorize(FlightControl, "Arm")==true`.
   - with a temp `UserStore` holding one Viewer and one Admin: `set_auth_required(true, &store)` ok; `actor()==None`; `authorize(..)==false` and `poll_outcomes()` contains the refusal; login Viewer → `authorize(ViewTelemetry)` true, `authorize(SafetyCommand)` false; `command_client()` is None for Viewer (even if disconnected that is None anyway — just assert no panic); Viewer `set_auth_required(false, ..)` → Err; login Admin → `set_auth_required(false, ..)` → Ok.
   - `set_auth_required(true, &empty_store)` → Err.
   - audit file test: `set_audit_path(Some(temp))`, call authorize twice, file has 2 lines, contains "allowed".

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
