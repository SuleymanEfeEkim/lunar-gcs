# 043 — UI polish pass (visual bugs and confusing widgets)

Found by Claude from 1024x600 screenshots of every page while connected to SITL.
Fix each item below. UI code only.

## Files you may touch
- `crates/lunar-gcs/src/**` (UI crate only). Do NOT touch `lunar-app`, `lunar-core` or any other crate.

## Items

### Global
1. **Text field hints look like typed text.** Every search box ("Parametre ara...", "Mesaj adı veya ID ara...", "Eklenti ara...") shows its hint in full white, same size as real text, so it looks pre-filled. Use `TextEdit::hint_text` styled with `colors.fg_muted`, and give search boxes the same height (~36 px) as neighbouring buttons with a search icon (icons::SEARCH if it exists, else none).
2. **Top bar link value "0%"** reads as "link is 0 %" (bad) while it actually is 0 % packet loss. In the compact (Tight) density show link QUALITY instead: `100 - loss` as `"%{q:.0}"` (Turkish style), colour unchanged. The Full density text "X% kayıp" stays.
3. **Top bar layout-profile combo** (pencil icon) is a wide empty box in compact density. Make its width fit the content (pencil only, ~40 px) in compact mode; in Full mode keep pencil + name.

### Uçuş (fly)
4. **Bogus trail line**: on the map a straight blue line comes from far off-screen to the vehicle right after connecting. The flight trail must not keep points recorded before a valid 3D GPS fix, and must drop/restart the trail when two consecutive points are more than 1 km apart (position jump). Find the trail code in `pages/fly.rs` (or the map widget it uses).
5. **Home mesafesi / Uçuş süresi show "—"** while the vehicle is connected with home known: if home position is known show the distance (0 m on the ground); flight time shows "00:00" when connected but not yet armed. Keep "—" only when there is no data.

### Plan
6. **Map starts on all of Turkey** even when connected to a vehicle. When the page is opened and the vehicle has a valid position (or home), centre the map there once (zoom ~16), like pressing "Aracı göster". Keep Turkey only when there is no position.
7. **"Yükle" (upload) is highlighted blue when the draft is empty.** Disable it (and "Kaydet (.plan)") when the draft has 0 items.
8. The top toolbar frame does not span the full page width (ends ~170 px before the map's right edge). Make it fill the available width.

### Kurulum (setup) — firmware step
9. The three warning boxes each have a different width (sized to their text). Make all info/warning boxes on setup steps full width.
10. **"Firmware yükle" is a bright red enabled button although no board is detected.** Disable it (muted style) until a board is detected; when enabled keep the danger colour.
11. The first warning box is clipped at the top by the step header separator — add top spacing so its border is fully visible.

### Parametreler
12. Failsafe warning bar: the ">" expand button is a separate grey square glued inside the red box and the icon touches the text ("⚠Failsafe"). Make the whole bar one clickable row: chevron, space, icon, space, text.
13. Value column: text inputs (~145 px) and dropdowns (~195 px) have different widths. Use one fixed width for both (e.g. 170 px).
14. The column header row (Ad, Değer, Birim, Aralık, Açıklama) needs a slightly different background or a bottom separator, and the vertical column lines should start at the header, not below it.

### Analiz
15. MAVLink table: ID column is centred while message names are indented — left-align both with the same padding as the headers.

### Eklentiler
16. **"2 / 2 aktif" counts a plugin that is in error.** Count only plugins whose state is running. Also make the counter a plain small label, not a big framed box next to the search field.
17. Plugin cards show two badges side by side, e.g. "Çalışıyor" + "Açık" / "Hata" + "Açık"; the second one looks like a button and is confusing. Keep only the state badge (Çalışıyor / Durdu / Hata). If "Açık" means enabled, show it as text inside the detail panel only.
18. Remote-access card: the "Kapalı" badge looks like a button. Use the same badge style as the plugin state badges (muted colour for Kapalı, green for Açık).
19. Detail panel, İzinler: the permission chip and its description touch each other — add 8 px spacing and vertically centre them.

### Ayarlar
20. The right settings panel overflows the window: its right border is cut off. It must fit inside the window with the same right margin as the left.
21. Theme / unit choices: the selected option is a framed button, the unselected one is bare text. Render each pair as a proper segmented control (both options framed, selected one highlighted).
22. "Sesli uyarı düzeyi" slider: the track is not filled and the knob is a tall empty rectangle. Use the standard egui slider look with the filled track (trailing fill) and the theme accent colour.

## Rules
- AGENTS.md rules; no fake data; every screen must fit 1024x600; Turkish texts.
- No unwrap/expect outside tests.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- If an item needs a change outside `lunar-gcs`, skip it and write a note.

## Done when
clippy clean, tests green, and Claude's new screenshots show each item fixed.
