# 029 — Native app: visual polish and review fixes

Read `docs/design/DESIGN.md` (rev 2) carefully — it is the source of truth. The native app works but looks rough. This task makes every page look finished and consistent. No new features.

## Files you MAY edit
`crates/lunar-gcs/**`, `crates/lunar-app/src/session.rs`, `crates/lunar-app/src/mission.rs` (only for the review fixes below). Forbidden: everything else.

## Review fixes from 026 (do these first)
1. `Session::upload_mission` and `upload_and_start_mission` store the uploaded draft as `mission_on_vehicle`. That is not ground truth. After a successful upload, download the mission again from the vehicle and store the downloaded items; if that download fails, set `mission_on_vehicle = None` and report "Yükleme sonrası görev okunamadı". `upload_and_start_mission` starts the mission only when the read-back equals the draft (`missions_equal`). Add a unit test with the fake UDP vehicle.
2. `crates/lunar-gcs/src/pages/fly.rs` uses the literal "✕" in the mission-difference dialog; `widgets/top_bar.rs` has "≤" in a tooltip. Replace with `icons::CLOSE` / the words "en fazla". Search every file in `crates/lunar-gcs/src` for non-Phosphor symbol characters and remove them.

## Polish (every page: Uçuş, Plan, Kurulum, Parametreler, Analiz, Eklentiler, Ayarlar)
- One shared set of widgets in `crates/lunar-gcs/src/widgets/` used by all pages — do not restyle per page: primary button, secondary button, danger button, icon button, text input, dropdown, toggle, tab bar, section card, table header/row, status badge (ok / warn / danger / info / muted), empty state ("Veri yok" with one line of what to do), toast. Heights: buttons and inputs 36 px, table rows 32 px, corner radius 4 px, 1 px border from tokens.
- Spacing on an 4 px grid: 8 px inside groups, 16 px between groups, 16 px page padding. No element touches a panel edge.
- Type scale from DESIGN.md: minimum 12 px, body 14 px, values 18 px semibold, instrument values 28 px semibold, page title 20 px semibold. Remove every other size.
- Colour only through theme tokens; red/amber/green only for real state (danger/warn/ok), never decoration. Check both dark and light themes: no hard-coded `Color32::from_rgb`, `WHITE`, `BLACK` left outside theme.rs (scrims may use black alpha).
- Hover, pressed, disabled and keyboard-focus states for every interactive element. Disabled controls explain why in a tooltip (for example "Araç bağlı değil").
- Top bar: icon + value pairs aligned on one baseline, equal gaps, values do not jump when digits change (fixed minimum widths). Connection badge texts exactly "Bağlı · imzalı", "Bağlı · korumasız", "Bağlı değil".
- Nav rail: 64 px, icon 24 px + 11–12 px label, selected item clearly marked, tooltips.
- Fly page: fly-tools strip and instrument panel never overlap the map controls or each other at 1024x600; attitude indicator and compass drawn crisp (anti-aliased, 1.5 px strokes), numbers readable.
- Tables (Parametreler, Plan waypoint list, MAVLink inspector): sticky header, zebra off, row hover, right-aligned numbers, column widths stable while scrolling.
- Dialogs: one style (title 18 px, body 14 px, buttons right-aligned, primary rightmost, Esc closes, scrim without blur), max width 480 px, always inside the window at 1024x600.
- Every string Turkish, sentence case. No placeholder text like "TODO", "Lorem", "Coming soon"; a page section that is not implemented says "Bu bölüm henüz hazır değil".

## Do not change
Behaviour of commands, confirm flows, thresholds, session logic (except review fix 1). Keep all existing tests passing.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
