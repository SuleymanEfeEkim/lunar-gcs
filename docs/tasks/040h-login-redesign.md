# 040h — Redesign the login / first-admin screen

The user saw the 040f screen and rejected it ("iğrenç"). It breaks our own design rules: everything centred, a floating card, 6 px radius (rule is 4 px), no brand, no context, no password reveal, rules only shown after an error. Rebuild it to this spec exactly.

## Read ONLY
`docs/design/DESIGN.md` sections 2–4, `crates/lunar-gcs/src/widgets/login_screen.rs`, `crates/lunar-gcs/src/theme.rs` (token names), `crates/lunar-gcs/src/icons.rs`, `crates/lunar-app/src/auth.rs` (only `Role::label`, `AuthError` messages, username/password rules).

## Files you MAY edit
`crates/lunar-gcs/src/widgets/login_screen.rs`, `crates/lunar-gcs/src/icons.rs` (add constants only). Keep the public function signature `render_login_screen(ui, state, session, store, settings, colors) -> bool` and the existing login / create-admin logic (create_user → set_auth_required → login, clearing passwords after each attempt). Do NOT derive `Debug` on `LoginScreenState`.

## Character
"The station waking up" — calm, precise, cockpit-like. Not a website login. No floating centred card, no shadow, no gradient, no illustration.

## Layout (must fit 1024x600; check 1280x720 and 1920x1080 too)
Two columns filling the whole window, split by a 1 px `border` line:

**Left column — station panel** (`surface` fill, width = 38 % of the window, min 340 px, max 480 px; 32 px padding):
- Top: wordmark "LunarUAV" (22 px, 600, `fg`), under it "Yer kontrol istasyonu" (14 px, `fg_muted`).
- Middle (with 32 px space above): heading "Bu istasyonda kullanıcı girişi açık" (14 px, 600, `fg`), then one paragraph (14/20, `fg_muted`, wraps): "Rolünüz araca hangi komutları gönderebileceğinizi belirler. Yetkiniz olmayan komutlar araca hiç gönderilmez."
- Role list (16 px below): three rows separated by 1 px `border` lines, each row 8 px vertical padding: role name (14 px, 500, `fg`) on the left, what it may do (13 px, `fg_muted`) under it:
  - Yönetici — "Tüm komutlar, kurulum, parametreler ve kullanıcılar"
  - Moderatör — "Görevi başlatma, duraklatma, RTL ve iniş"
  - Seyirci — "Yalnızca izleme: harita, telemetri, mesajlar"
- Bottom-aligned (stick to the bottom of the column): "Sürüm " + `env!("CARGO_PKG_VERSION")` and on the next line "Her giriş ve komut denetim kaydına yazılır." (both 12 px, `fg_muted`).

**Right column — form** (`bg` fill). A single column 340 px wide, left-aligned inside a block that is vertically centred and placed at 64 px from the left divider (NOT horizontally centred in the window):
- Title 18 px / 600 `fg`: login mode "Giriş yap"; create mode "İlk yönetici hesabı".
- Subtitle 14/20 `fg_muted`, 6 px below, wraps: login mode "Bu istasyonda kayıtlı kullanıcı adınız ve şifreniz."; create mode "Kullanıcı girişi açıldı ama henüz hesap yok. Bu hesap diğer kullanıcıları ekler ve tüm komutları gönderebilir."
- 24 px gap, then fields. Each field: label 12 px / 500 `fg_muted`, LEFT-aligned, 4 px gap, input 40 px high, full column width, `surface2` fill, 1 px `border`, 4 px radius; focused input gets a 2 px `info` stroke. 16 px between fields.
- Password fields: an icon button inside the right end of the input (or directly right of it, same height) toggling show/hide (icons `EYE` / `EYE_SLASH`, add `pub const EYE: &str = ph::EYE;` and `pub const EYE_SLASH: &str = ph::EYE_SLASH;` to icons.rs), tooltip "Şifreyi göster" / "Şifreyi gizle". Store the toggle in `LoginScreenState` (`show_password: bool`).
- Create mode only, under the fields, a live checklist (12 px), each line icon + text, icon `CHECK` in `ok` when satisfied, `MINUS` in `fg_muted` when not (never red before the user presses the button):
  - "Kullanıcı adı 3–32 karakter: harf, rakam, . _ -"
  - "Şifre en az 8 karakter"
  - "Şifreler aynı"
- Error (only after a submit): a strip under the fields, full column width, `danger_bg` fill, 4 px radius, 8 px padding, `WARNING` icon + the error text in `danger`, 13 px, wraps.
- 24 px gap, primary button full column width, 40 px high, 4 px radius, `info` fill, `fg_on_solid` text 14 px / 500: "Giriş yap" or "Hesabı oluştur ve giriş yap". Disabled (and visibly dimmed) until required fields are non-empty (create mode: until all three checklist items pass).
- Login mode only, 12 px under the button, 12 px `fg_muted`: "Şifrenizi unuttuysanız istasyon yöneticisine başvurun."
- On the first frame the username field gets keyboard focus; Enter submits (only when the button is enabled); Tab moves between fields.

**Narrow window (< 760 px wide):** hide the left column; show "LunarUAV · Yer kontrol istasyonu" (14 px, `fg_muted`) above the title; form column becomes min(340, width − 48) and is centred.

## Rules
Theme tokens only (works in light and dark theme), icons only from icons.rs, Inter only, sentence case, no emoji, 4 px radius everywhere, no shadows, nothing ALL CAPS.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
