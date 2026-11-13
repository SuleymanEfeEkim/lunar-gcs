# 040f — GCS: auth_required setting, login / create-admin screen, `--login`

Depends on 040a–040d (`lunar_app::auth::{UserStore, Role, User}`, `Session::{login, logout, current_user, actor, auth_required, set_auth_required, set_audit_path}`).

## Read ONLY
`crates/lunar-app/src/auth.rs`, `crates/lunar-app/src/settings.rs`, `crates/lunar-gcs/src/app.rs`, `crates/lunar-gcs/src/widgets/mod.rs`, `crates/lunar-gcs/src/widgets/confirm_dialog.rs` (style reference only), `crates/lunar-gcs/src/theme.rs`, `crates/lunar-gcs/src/icons.rs`.

## Files you MAY edit
`crates/lunar-app/src/settings.rs`, `crates/lunar-gcs/src/app.rs`, `crates/lunar-gcs/src/widgets/mod.rs`, NEW `crates/lunar-gcs/src/widgets/login_screen.rs`, `crates/lunar-gcs/src/icons.rs` (only to add an icon constant if needed).

## Changes
1. settings.rs `AppSettings`: add `#[serde(default)] pub auth_required: bool` (default false) and include it in `Default`.
2. app.rs `LunarGcsApp`: add fields `user_store: UserStore` (loaded with `UserStore::load(UserStore::default_path())`; on Err log with tracing and use an empty store at the same path — never panic), `login_state: LoginScreenState`, `pending_connect: Option<String>`.
   In `new`: call `session.set_audit_path(Some(<~/.lunaruav/audit.log>))` (same base dir as `UserStore::default_path()`, use its parent). If `settings.auth_required` is true call `session.set_auth_required(true, &user_store)`; if that returns Err (no admin yet) keep going — the create-admin screen will handle it. If `cli.connect` is Some: when auth is required store it in `pending_connect` instead of connecting; otherwise connect as today.
3. CLI: add `login: Option<String>` to `CliArgs`, parsed from `--login <user>` / `--login=<user>`. In `new`, if `cli.login` is Some and auth is required, read the password from env var `LUNAR_PASSWORD` (never from the command line) and call `session.login(&mut user_store, ..)`; log the error text on failure. Add a parse unit test next to the existing CliArgs tests.
4. NEW widgets/login_screen.rs: `pub struct LoginScreenState { username, password, password2: String, error: Option<String> }` (Default) and `pub fn render_login_screen(ui, state, session, store: &mut UserStore, settings: &AppSettings, colors) -> bool` (returns true when a user is logged in now). A centred card (max width 360, theme colours, sentence case Turkish, fits 1024x600):
   - if `!store.has_admin()`: title "Yönetici hesabı oluştur", fields Kullanıcı adı / Şifre / Şifre (tekrar) (passwords with `.password(true)`), button "Oluştur ve giriş yap": passwords must match ("Şifreler aynı değil"); `store.create_user(name, Role::Admin, pw)`, then `session.set_auth_required(true, store)` and `session.login(..)`. Show `AuthError` text in `error` (colors.danger).
   - else: title "Giriş", fields Kullanıcı adı / Şifre, button "Giriş" (Enter also submits) → `session.login`. Show the error text.
   - Clear both password strings from the state after every attempt.
5. app.rs `update`: after the screenshot handling, if `self.session.auth_required() && self.session.current_user().is_none()` (or `settings.auth_required && !self.user_store.has_admin()`), show ONLY `CentralPanel` with the login screen (no top bar, no nav rail, no pages) and return. When login succeeds and `pending_connect` is Some and the actor is Admin, call `session.connect(link, None)` and clear it.
6. When `settings.auth_required` is false the app must start and look exactly like today.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
