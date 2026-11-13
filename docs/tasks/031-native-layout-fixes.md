# 031 — Native app: layout bugs seen in real screenshots

Real screenshots of every page (window 1920x1200, connected to SITL) show these bugs. Fix all of them. No new features.

## Files you MAY edit
`crates/lunar-gcs/**`. Forbidden: everything else.

## Common root cause (check first)
On Plan, Settings, Analysis and Plugins the page content collapses to a short strip (100–400 px tall) and the rest of the window is empty. Panels/cards/tables get their height from their content instead of filling `ui.available_height()`. Make each page fill the central panel: main column uses the full available height, tables and lists sit in a `ScrollArea` that takes the remaining height (`.auto_shrink([false, false])`), cards do not clip their content. Keep the `.max(0.0)` guards from task 030.

Every page also needs 16 px padding inside the central panel: today the titles "Parametreler", "Analiz", "Eklentiler" and the Setup step list touch the nav rail edge.

## Per page
**Plan**
- Map is a 130 px strip at the top right, summary table squeezed. Layout must be: toolbar on top, then left column (mission item list, ~380 px wide, scrolls) and the map filling the rest of the height and width.
- "Görev Özeti" table columns are 1 character wide (headers render as vertical letters "M e s", "T a h", "H e n"). Give columns sensible minimum widths.
- After a download finishes, hide the progress bar ("İndiriliyor (11 / 11) 100%" stays forever). Replace the English "vs" with "/".

**Plugins**
- egui shows red debug overlays "First use of ScrollArea ID …" / "widget ID …": two widgets share an id. Give every ScrollArea, Grid, CollapsingHeader and combo box in loops a unique `id_salt` (for example the plugin id). Check every page for the same problem.
- Plugin cards are clipped (description cut in half) and the second card overlaps the first. Cards in a vertical list, full width, each tall enough for its content; the detail panel on the right fills the height.

**Settings**
- The right card is clipped at ~350 px: "İrtifa ölçü birimi" is cut and nothing below it is visible. The content must scroll inside the full-height card.

**Analysis**
- MAVLink inspector: "18 / 18 mesaj tipi" but the table shows no rows. Rows must render and fill the height.
- The last column header "Son alınan" is cut at the right edge; the tab bar ("MAVLink Denetleyici / Canlı Grafik / Uçuş Kayıtları") overflows the window at the right. Put the tabs under the page title, left-aligned.

**Parameters**
- Filter chips overlap: "1434 parametre · 0 değişen" text is drawn on top of the "Korumalı (478)" chip. Lay chips out with `horizontal_wrapped` and put the counter text on its own line or before the chips.
- The failsafe warning header uses a "⚠" text glyph: use `icons::WARNING`.
- Enum dropdowns show "Bilinmeyen" when the current value is not in the enum list (ACRO_RP_RATE_TC = 0.5 for example). Show the numeric value instead (for example "0.5 (listede yok)").

**Setup**
- Steps are numbered 0–10 but the footer says "Adım 0 / 11". Number steps 1–11 everywhere ("1. Firmware", "Adım 1 / 11").
- Radio buttons "Resmi sürüm / Beta sürüm / Geliştirici / Özel .apj dosyası" touch each other: 16 px gap between options.

**Fly / top bar**
- Instrument panel shows "-0.0 m": never print negative zero (round first; if the rounded value is 0 print 0.0). Apply in the shared number formatting used by all pages.
- Waypoint labels on the map overlap when points are close ("2 · 30m" under "7 · 30m"). Draw the label only when it does not overlap an already drawn label; the number in the circle is always drawn.
- Top bar shows the English word "Disarmed": use "Disarm" / "Arm" consistently with the Arm button (Turkish UI convention in this app: "Arm edildi" when armed, "Arm değil" when disarmed).
- "Otomatik Bağlantı" → sentence case "Otomatik bağlantı". Check all button labels for Title Case and fix ("Bağlantı Profilleri" → "Bağlantı profilleri", "İmza Anahtarları" → "İmza anahtarları", "Görev Özeti" → "Görev özeti", "Uçuş Kayıtları" → "Uçuş kayıtları", "MAVLink Denetleyici" → "MAVLink denetleyici", "Canlı Grafik" → "Canlı grafik", "Failsafe Yapılandırma Uyarısı" → "Failsafe yapılandırma uyarısı").

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
