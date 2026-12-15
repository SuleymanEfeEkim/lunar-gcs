# 052 — Parameters and Analysis pages: more useful, easier

## Why
User: Parameters, Analysis and Settings pages must be more useful and easier to use. Today:
Parameters is one 1434-row flat table with a huge failsafe box on top, floats print as
`0.10000000149011612`, the "Yaz (0)" button hides far right. Analysis inspector only lists
message counts across a mostly empty full-width table.

## Files you may touch
- `crates/lunar-gcs/src/pages/parameters.rs`, `crates/lunar-gcs/src/pages/analysis.rs`
- `crates/lunar-gcs/src/widgets/shared.rs` (add helpers only)
- `crates/lunar-app/src/*` ONLY to expose data that already exists (read-only getters); no
  behavior change. Add unit tests for any new pure function.
Read first: AGENTS.md, `docs/design/DESIGN.md`, `.agents/skills/human-made-design/SKILL.md`.

## Parameters
1. **Left group list** (width 200, scrolls): groups by name prefix before the first `_`
   (ACRO, ATC, BATT, COMPASS, FENCE, FS, INS, MOT, RC, SERVO…), each with count; top entries
   "Tümü", "Değişenler", "Favoriler", "Korumalı". Clicking filters the table. Search box on
   top of this column searches name + description across all groups.
2. **Failsafe warning**: one compact line callout ("Failsafe: 2 kritik, 1 dikkat — Göster");
   expanding shows each item with a "Parametreye git" link that selects the group and
   scrolls/highlights the row. Collapsed by default after first view of the session.
3. **Table**: columns Ad (with ☆ favorite toggle and lock icon if protected), Değer (inline
   editor), Birim, Aralık, Açıklama (wraps, 2 lines max, full text on hover). Number
   formatting: integers as integers; floats with up to 6 significant digits, trailing zeros
   trimmed (`0.1`, `202.5`, `0.000125`) — pure fn `format_param_value(f32) -> String` with
   unit tests. Rows 34 px; changed rows: accent left marker, new value accent, old value
   struck in `fg_muted` next to it. Hover row → `surface_hover`.
4. **Pending-changes bar**: when ≥1 draft change, a sticky bottom bar: "3 değişiklik
   yazılmadı" + "Gözden geçir" (dialog listing name, old → new) + secondary "Vazgeç" +
   primary "Araca yaz". Uses the exact existing write path, protections and confirmations.
5. Toolbar row: Yeniden indir / Dosyadan yükle (.param) / Kaydet (.param) / Karşılaştır —
   icon+text ghost buttons on the left; nothing floating far right.
6. Favorites persist in `AppSettings` only if a field already exists; otherwise keep them in
   memory for the session (do not change settings schema in this task).

## Analysis
1. Sub-tabs as before (MAVLink denetleyici / Canlı grafik / Uçuş kayıtları).
2. **Inspector = master/detail**: left list (width ~340): message name, ID muted, Hz right
   aligned with a tiny 20-sample rate sparkline, rows 32 px, search on top, sort by name/Hz.
   Right pane: the selected message — header (name, id, Hz, total, last received) and, if
   the existing inspector keeps the last decoded message, a field/value table (mono values);
   if it does not, show the rate sparkline large plus counters (no fake fields).
   Messages with no traffic for >5 s fade to `fg_muted`.
3. Canlı grafik and Uçuş kayıtları: content inside `card_frame`, controls in one toolbar row,
   empty states with one clear sentence and the action button.

## Rules
- AGENTS.md. No unwrap/expect outside tests. No change to param write/protection/failsafe
  logic or any vehicle command. No fake data. Must fit 1024x600. Keep Turkish UTF-8.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`, `cargo test -p lunar-app`.
  Write only inside the repo, relative paths. Edit in place.
