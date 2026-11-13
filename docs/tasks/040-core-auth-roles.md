# 040 — Core: users, roles, permission check on every vehicle command (safety-critical)

Decision (user, 13 Nov 2026): the permission check, users and password verification live in the core (only the core can stop a command before it reaches the vehicle, and passwords never leave the core). Login itself is OFF by default: without the remote-access plugin the app works like Mission Planner — no login screen, the local operator is an implicit Yönetici. Login becomes mandatory only when "auth required" is switched on; a later task's remote-access plugin (LAN/hotspot and internet access for moderators and viewers) switches it on when enabled. This task builds the core part and the local UI.

## Auth mode
- `settings.json` gets `auth_required: bool` (default false).
- `auth_required == false`: no login screen, `Session` acts as an implicit local actor `{ username: "yerel", role: Admin }`; everything works exactly as today. The audit log still records actions as "yerel (Yönetici)".
- `auth_required == true`: login screen at start (see UI), every Session action checked against the logged-in user's role.
- Turning `auth_required` on needs at least one admin account (the UI walks through creating it); turning it off needs an admin to be logged in. Add a public `Session::set_auth_required(bool)` with these rules so the future plugin path goes through the same checks. Until the plugin exists, the switch is in Settings → Kullanıcılar ("Kullanıcı girişini zorunlu yap").

## Files you MAY create / edit
`crates/lunar-app/**`, `crates/lunar-gcs/**`, root `Cargo.toml` (workspace deps), `docs/ROADMAP.md` (one short decision note in section 8). Forbidden: `crates/lunar-core/**`, `src-tauri/**`, `ui/**`.
Allowed new dependency: `argon2` (RustCrypto, MIT/Apache-2.0) with its `password-hash` re-export and `rand_core`/`OsRng` from it. No other new dependency.

## Roles and permissions (fixed — implement exactly this table)
| Action | Yönetici (admin) | Moderatör | Seyirci |
|---|---|---|---|
| See telemetry, map, mission progress, messages | yes | yes | yes |
| Görev başlat (start mission) | yes | yes | no |
| Duraklat (BRAKE), RTL, İniş | yes | yes | no |
| Arm / disarm, kalkış, mod değiştir, buraya git | yes | no | no |
| Plan: upload / clear mission, fence, rally | yes | no | no |
| Parameter write, calibration, motor test, ESC, firmware, RC write | yes | no | no |
| Connect / disconnect, signing keys, settings, user management, plugins enable/disable | yes | no | no |

## lunar-app `auth.rs`
- `Role { Admin, Moderator, Viewer }`, `Permission` enum covering every row above, `fn allows(role, permission) -> bool` as one `match` (the table is the single source of truth; unit-test every cell).
- `User { username, role, password_hash (PHC string, argon2id), created_at }`, stored in `~/.lunaruav/users.json` (same `directories` base as settings.json). Write atomically (temp file + rename). Never store or log a plain password; never put a password or hash in `tracing` output or `Debug` (custom Debug that redacts).
- `UserStore`: load/save, `create_user`, `delete_user` (cannot delete the last admin), `change_password`, `change_role` (cannot demote the last admin), `verify(username, password) -> Result<User, AuthError>` (constant-time via argon2 verify; same error text for unknown user and wrong password: "Kullanıcı adı veya şifre hatalı"). Password rule: at least 8 characters. Usernames: 3–32 chars, letters/digits/._-.
- Lockout: after 5 wrong passwords for a username, refuse logins for that username for 60 s ("Çok fazla hatalı deneme, 60 sn bekleyin").
- No default account and no default password. When `auth_required` is on and users.json has no admin, the app shows the "create admin" screen.
- Public `UserStore::verify` is also what the future remote-access plugin will call through the core (the plugin never sees password hashes).

## Enforcement in `Session` (the important part)
- `Session` holds the current `Option<User>` (logged-in actor). Add `login`, `logout`, `current_user`.
- EVERY public `Session` method that sends something to the vehicle or changes vehicle/app configuration (all `send_*`, mission upload/clear/start, param writes, every `setup_*`, connect/disconnect, plugin enable/disable, signing key ops) first checks `allows(role, permission)`. If not allowed (or nobody is logged in): do nothing, send nothing, return/emit a `CommandOutcome` error "Bu işlem için yetkiniz yok (<rol adı>)". The check must be inside lunar-app, not only in the UI.
- Audit: every allowed and every refused action is pushed as an event with the username and role ("ahmet (Moderatör): Görev başlat"), and appended as one JSON line to `~/.lunaruav/audit.log` (time, user, role, action, allowed, result when known).
- Tests also cover auth mode off: no login needed, actions allowed and audited as "yerel".
- Tests (fake UDP vehicle like the existing tests): Viewer calling `send_arm` → no COMMAND_LONG reaches the fake vehicle, outcome is the refusal; Moderator `send_rtl` → command sent; Moderator `send_arm` → refused; logged-out session → everything refused; last-admin protections; lockout; users.json never contains the plain password.

## UI (lunar-gcs)
- Only when `auth_required` is on: if there is no admin in users.json show "Yönetici hesabı oluştur" (username, password, password again); otherwise start on a login screen (username, password, "Giriş"); the map and pages are not shown before login, and `--connect` connects only after an admin logs in. When `auth_required` is off the app starts exactly as today.
- Top bar right: user chip (icon + username + role), menu with "Çıkış yap".
- Controls the role cannot use are shown disabled with tooltip "Yetkiniz yok (Seyirci)" — but the real block is in Session.
- Settings page: new section "Kullanıcılar" (admin only): list (username, role, created), add user (username, role, password twice), change role, reset password, delete (confirm dialog). Non-admins do not see the section.
- Viewer sees Uçuş and Plan pages read-only; Kurulum, Parametreler, Eklentiler, Ayarlar are hidden in the nav rail for Viewer and Moderator (Ayarlar shows only "Hakkında" and their own password change).
- The `--screenshot` flag (task 033) must keep working for automated checks: add `--login <user>` read together with env var `LUNAR_PASSWORD` (never a password on the command line) so the reviewer can log in non-interactively.

## ROADMAP note
Add to section 8: "13 Kasım 2026 — Yetki kontrolü, kullanıcılar ve şifre doğrulama çekirdekte (Yönetici/Moderatör/Seyirci). Giriş varsayılan kapalı (Mission Planner gibi); uzaktan erişim eklentisi açılınca giriş zorunlu olur; ilk sürüm sadece yerel ağ/hotspot (GCS bilgisayarının açtığı ağ), internet üzerinden erişim (sunucu) ileride ve aynı yetki kontrolünü kullanır. Uzak istemci, aynı egui arayüzünün WebAssembly (tarayıcı) derlemesi olacak — HTML/JS yazılmaz."

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
