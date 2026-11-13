# 040i — User management goes through Session (core permission check)

Decision: permission checks live in the core. Today `pages/settings.rs` calls `UserStore::create_user / delete_user / change_role / change_password` directly, so nothing in lunar-app checks that the actor is an admin, and a user whose role was changed keeps the old role in the session.

## Read ONLY
`crates/lunar-app/src/auth.rs`, `crates/lunar-app/src/session.rs` (only the auth part: search `fn authorize`, `fn login`, `fn logout`, `fn actor`), `crates/lunar-gcs/src/pages/settings.rs` lines 280–330 and 1230–1560 and 1630–1660, `crates/lunar-gcs/src/widgets/top_bar.rs` (only the user chip block, search "Çıkış yap").

## Files you MAY edit
`crates/lunar-app/src/session.rs`, `crates/lunar-gcs/src/pages/settings.rs`, `crates/lunar-gcs/src/widgets/top_bar.rs`.

## Changes
1. session.rs — add these public methods; each first calls `self.authorize(Permission::AppAdmin, "<Turkish action>")` and returns `Err(AuthError)`-compatible errors (use `Result<(), String>` with the AuthError text, or a refusal "Bu işlem için yetkiniz yok"):
   - `admin_create_user(&self, store: &mut UserStore, username, role, password)` — "Kullanıcı ekle"
   - `admin_delete_user(&self, store, username)` — "Kullanıcı sil"
   - `admin_change_role(&self, store, username, role)` — "Rol değiştir"
   - `admin_reset_password(&self, store, username, new_password)` — "Şifre sıfırla"
   After a successful delete or role change: if `username` is the currently logged-in user, refresh the session's user from the store (role change) or `logout()` (delete). Audit line via the existing authorize call is enough.
   - `change_own_password(&self, store, new_password)` — NO admin permission needed, but requires a logged-in user (`current_user()` Some); changes only that user's password; "Şifremi değiştir". When auth is not required (implicit "yerel") return Err("Kullanıcı girişi kapalıyken şifre yok").
2. Unit tests in session.rs (auth required, temp store): Viewer → `admin_create_user` Err and store unchanged; Admin → Ok; Admin demotes self while another admin exists → `actor()` role becomes the new role immediately; Admin deletes self (another admin exists) → logged out; `change_own_password` works for a Viewer.
3. settings.rs: replace every direct `user_store.create_user / delete_user / change_role / change_password` call with the matching Session method (keep the UI as is, show the returned error text).
4. top_bar.rs: the "Çıkış yap" menu item must NOT be red (red is only for danger, DESIGN.md §2) — use normal `fg` text with the `SIGN_OUT` icon if it exists in icons.rs, else plain text.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'.
