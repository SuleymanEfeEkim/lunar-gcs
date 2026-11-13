# 038 — Small window (1024x600) fixes

The user's laptop is 1280x720 at 150 % scaling, so the app must work at 1024x600 logical pixels. Screenshots at `--size 1024x600` show two bugs. Check every page at that size in code (you cannot run the GUI) and fix these:

## Files you MAY edit
`crates/lunar-gcs/**`. Forbidden: everything else.

## 1. Top bar overlaps
At 1024 px the right side of the top bar draws "Bağlantıyı kes" on top of the "Varsayılan" layout-profile button (both texts overlap). Make the top bar responsive using the available width:
- ≥ 1400 px: as today.
- 1100–1399 px: hide the text labels of the "Otomatik bağlantı" connection-port control and the profile button (icon only, tooltip with the full text); values like "60% · 12.6V" stay.
- < 1100 px: additionally drop the HDOP value and the "kayıp" word (keep the percentage with the link icon), and show "Bağlantıyı kes" as an icon button (DISCONNECT icon, red, tooltip "Bağlantıyı kes").
Layout the bar as: left group (status badge + telemetry chips) left-to-right, right group (connection controls, profile, bell) right-to-left, and never let the groups overlap: if the left group would reach the right group, drop chips from the end of the left group (the lowest priority chip first: HDOP, then link loss, then GPS) instead of overlapping.

## 2. Setup page: action button hidden under the footer
At 600 px height the "Firmware yükle" button is half hidden under the bottom "Geri / Adım 1 / 11 / İleri" bar. The step content must be in a vertical ScrollArea whose height ends above the footer (footer drawn with `TopBottomPanel::bottom(...).show_inside` or allocated first), so every step's buttons can be scrolled into view. Check all 11 steps.

## 3. Parameters page at small height
The failsafe warning box takes ~260 px, leaving room for only 3 table rows at 600 px. Show it collapsed to one line by default when the window height is < 800 px (the chevron expands it).

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
