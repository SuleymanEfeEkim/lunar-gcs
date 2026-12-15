# 051b — Fix all dialogs, popups and floating windows

## Why
User: "pencereler sorunlu görünüyor". Screenshots show: the disconnect confirm dialog is a
huge 700x700 box with one sentence and a big empty area; the messages window lets map
overlays (the edit pencil, mission status chip/tooltip) draw ON TOP of it; message rows are
uneven-width bubbles; the "Bilgi" tag is blue; a stray collapse triangle in the title.

## Files you may touch
- `crates/lunar-gcs/src/widgets/confirm_dialog.rs`, `messages_window.rs`, `mode_menu.rs`,
  `remote_access.rs`, `login_screen.rs`, `slide_to_confirm.rs`
- `crates/lunar-gcs/src/widgets/top_bar.rs` and `connection_bar.rs` (popups only)
- `crates/lunar-gcs/src/pages/fly.rs`, `widgets/dashboard.rs`, `widgets/map_view.rs`
  (only: overlay `Area` orders / hiding overlays while a modal or the messages window is open)
- `crates/lunar-gcs/src/widgets/shared.rs` (add helpers only, keep existing signatures)
Read first: AGENTS.md, `docs/design/DESIGN.md`, `.agents/skills/human-made-design/SKILL.md`.

## Changes
1. **One modal helper** in shared.rs: `modal(ctx, id, title, width, |ui| body) -> ModalResult`
   — dim scrim (black 45 % dark / 30 % light) on `Order::Foreground`, dialog on `Order::Tooltip`
   level above everything, width fixed (360 for confirms, 480–640 for tools), height = content
   (no min height, no empty space), radius 12, `surface` fill, 1 px border, soft shadow,
   padding 20, title 16 semibold left, close X ghost 28x28 right, body 13 `fg_muted` max 2–4
   lines, footer buttons right-aligned 8 px gap: secondary "Vazgeç" then the action.
   Esc = cancel, Enter = confirm only for non-dangerous dialogs.
2. **Confirm dialog** uses it. Tone by danger: dangerous actions (arm, motor test, ESC cal,
   disconnect while armed, firmware) get a small danger icon next to the title and the action
   button `danger_solid`; neutral ones (disconnect while disarmed, reset layout) use accent.
   Propeller warnings stay exactly as they are (text + slide-to-confirm where used now).
   "Bağlantı kesilsin mi?" must become a compact ~360x170 dialog.
3. **Messages window**: render as a right-side drawer (width 420, full content height under the
   header, slides in 160 ms) on top of everything; while open, map overlay Areas (edit pencil,
   mission chips, tooltips, vehicle card) must not draw above it (give the drawer a higher
   order or skip those overlays while open). Toolbar: segmented filter tabs, search, then an
   overflow row (Dondur, Kopyala, Kaydet) as ghost icon+text buttons on ONE line; no title
   triangle. Rows: full-width list rows (not bubbles), 1 px dividers, time mono 12 `fg_muted`,
   source 11.5 `fg_muted`, level as small text tag colored by tone (Bilgi = `fg_muted`,
   Uyarı = warn, Kritik = danger), message `fg`, wraps. Same data and filters as now.
4. **Popups** (port/baud/profile dropdowns, mode menu, KPI popups): radius 10, `surface`,
   border, shadow, item rows 32 px, hover `surface2`, selected = accent text + check icon.
5. **Login screen**: centered 380 px card, logo tile + app name, inputs full width, accent
   primary button full width, quiet footer text.

## Rules
- AGENTS.md. No unwrap/expect. Same actions, same confirmations, same safety texts.
  Must fit 1024x600.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative
  paths. Edit in place. Keep Turkish text UTF-8.
