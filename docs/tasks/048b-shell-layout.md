# 048b — App shell like the reference: header with pill navigation + KPI card strip

## Why
Second step of the v3 redesign (048 added the palette and helpers). The reference mockup has:
a header row (brand left, floating pill navigation centered, connection controls right),
a 6-card telemetry KPI strip under it, a rounded alert bar, and content in soft cards on a
padded canvas. Replace the nav rail and the annunciator bar with this. Same functions, same
data, same logic — only where and how things are drawn changes.

## Files you may touch
- `crates/lunar-gcs/src/app.rs` (only the panel layout in `update`: top bar, nav rail, alert
  banner, central panel margins)
- `crates/lunar-gcs/src/widgets/top_bar.rs`
- `crates/lunar-gcs/src/widgets/nav_rail.rs`
- `crates/lunar-gcs/src/widgets/connection_bar.rs` (looks only)
Read first: `theme.rs`, `widgets/shared.rs` (use `pill_nav_item`, `kpi_card`, `card_frame`,
`status_badge`, `icon_button`), `docs/design/DESIGN.md`. Do not edit them.

## Changes
1. **Canvas**: whole window fill `bg`, outer margin 10 px, 8 px gaps between rows/cards.
2. **Header row** (height 44, transparent on `bg`):
   - Left: 32x32 accent tile (radius 8) with a plane glyph in `accent_fg`, next to it
     "LunarUAV GCS" 14 semibold and under it the link string in mono 11.5 `fg_muted`
     (real port/baud/protocol from the session; "Bağlı değil" when disconnected).
   - Center: the page navigation as one pill container (`surface` fill, 1 px border, radius
     full, 4 px padding) holding `pill_nav_item`s: Uçuş, Plan, Kurulum, Param., Analiz,
     Eklenti, Ayarlar — same pages, same role filtering as `render_nav_rail` today. Move the
     logic out of nav_rail.rs (it can become this function, e.g. `render_pill_nav`). Below
     1180 px width show icons only with the label as hover text.
   - Right: existing connection controls (status pill with colored dot + text like "Bağlı ·
     korumasız", connect/disconnect, profile selector, theme toggle, notifications bell with
     count). Pill shapes, radius full, `surface` fill + 1 px border; disconnect uses
     `danger_bg`/`danger`; bell gets `danger_bg` when there are unread danger alerts.
     Keep all existing popups/actions wired exactly as now.
   - Remove the left `SidePanel` nav rail.
3. **KPI strip** (below header, height ~60, 6 equal cards, 8 px gap) using `kpi_card` — replace
   the annunciator cells (MOD/ARM/BAT/GPS/EKF/LİNK). Same data sources and same warning
   thresholds/health levels as the current cells:
   1. "Uçuş Modu": mode; sub = Arm/Disarm (warn tone when armed? no: armed = accent, disarm =
      fg_muted). Icon compass.
   2. "Batarya": %; sub "12.6 V · 0.0 A" style from real values; tone by current battery level.
   3. "GPS": "sats · fix"; sub "HDOP x.x"; tone from `gps_level`.
   4. "EKF": max variance; sub "Normal"/"Eşik üstünde"; tone from `ekf_level`.
   5. "Link": quality % (100 - loss); sub "x kayıp" or "Bağlı değil".
   6. "İrtifa · Hız": relative alt m; sub ground speed m/s.
   Unknown values show "—". When the window is narrower than 1100 px drop the icon tiles;
   cards must still fit 1024 px. Tooltip on each card = the old cell tooltip.
4. **Alert bar**: same messages and same dismiss logic as the current banner, but drawn as a
   rounded (radius 10) bar inside the canvas margins: tone bg, tone icon, `fg` text, "Kapat"
   as a small `surface` pill button on the right. Height 32.
5. **Central content** sits under these with the same 10 px side margins. Pages keep their
   own content; do not edit page files in this task.

## Rules
- AGENTS.md. No unwrap/expect. No command, confirmation or safety logic changes. Page
  switching, role filtering and every popup must behave exactly as before.
- Must fit 1024x600 (Claude checks with screenshots).
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.
- Edit in place; do not rewrite whole files.
