# 040g — GCS: user chip, role-based nav, Settings "Kullanıcılar", ROADMAP note

Depends on 040f (`LunarGcsApp` has `user_store`, `settings.auth_required`, login screen).

## Read ONLY
`crates/lunar-app/src/auth.rs`, `crates/lunar-gcs/src/app.rs`, `crates/lunar-gcs/src/widgets/nav_rail.rs`, `crates/lunar-gcs/src/widgets/top_bar.rs` (only the right-hand group: search "notification" / bell icon), `crates/lunar-gcs/src/pages/settings.rs` (first 120 lines and the function that renders the section list), `crates/lunar-gcs/src/widgets/confirm_dialog.rs`, `crates/lunar-gcs/src/icons.rs`, `docs/ROADMAP.md` section 8.

## Files you MAY edit
`crates/lunar-gcs/src/app.rs`, `crates/lunar-gcs/src/widgets/nav_rail.rs`, `crates/lunar-gcs/src/widgets/top_bar.rs`, `crates/lunar-gcs/src/pages/settings.rs`, `crates/lunar-gcs/src/icons.rs`, `docs/ROADMAP.md`.

## Changes
1. Nav rail: `render_nav_rail` gets a `role: Option<Role>` argument (app.rs passes `session.actor().map(|(_, r)| r)`). For Moderator and Viewer hide Kurulum, Parametreler, Eklentiler; Ayarlar stays (it will only show limited content). If the current page becomes hidden, switch to Uçuş.
2. Top bar, right group, only when `session.auth_required()`: a user chip (icon from icons.rs + username + role label, e.g. "ahmet · Moderatör") with a menu containing "Çıkış yap" → `session.logout()`. Must still fit 1024x600 (in Tight density show only the icon).
3. Settings page: new section "Kullanıcılar".
   - Admin: toggle "Kullanıcı girişini zorunlu yap" bound to `settings.auth_required`: on change call `session.set_auth_required(new, &user_store)`; only save the setting if it returns Ok, otherwise show the error and revert the toggle. Table of users (Kullanıcı adı, Rol, Oluşturulma tarihi as YYYY-MM-DD), per row: rol değiştir (combo), şifre sıfırla (two password fields), sil (confirm dialog "<kullanıcı> silinsin mi?"). Form "Kullanıcı ekle": username, role combo, password twice. Show every `AuthError` text.
   - Moderator/Viewer: Ayarlar shows ONLY "Hakkında" and "Şifremi değiştir" (current user's password, twice) — no other settings sections.
   - The settings render function needs `&mut UserStore` and `&Session`; pass them from app.rs.
4. `crates/lunar-gcs/src/widgets/login_screen.rs` (you MAY edit it for this only): the field labels ("Kullanıcı adı", "Şifre", "Şifre (tekrar)") are centred because they sit inside `vertical_centered`; make them left-aligned above their fields (only the title stays centred).
5. docs/ROADMAP.md section 8: add one bullet: "13 Kasım 2026 — Yetki kontrolü, kullanıcılar ve şifre doğrulama çekirdekte (Yönetici/Moderatör/Seyirci). Giriş varsayılan kapalı (Mission Planner gibi); uzaktan erişim eklentisi açılınca giriş zorunlu olur; ilk sürüm sadece yerel ağ/hotspot, internet üzerinden erişim ileride ve aynı yetki kontrolünü kullanır. Uzak istemci aynı egui arayüzünün WebAssembly derlemesi olacak — HTML/JS yazılmaz."

Rules: sentence case Turkish, theme colours only, icons only from icons.rs, everything fits 1024x600 (scroll inside the section).

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
