# 048 — Design system v3: warm-orange accent, soft cards, light + dark palettes

## Why
The user supplied a reference design (two HTML mockups: light and dark) and said this look is
more professional. We adopt its *visual language* only — palette, fonts, radii, card style.
The mockup's data is fake; we never copy its numbers. Functionality must not change.

Character: **calm professional control room — soft rounded cards on a near-black (or light grey)
canvas, one warm orange accent, mono numbers.**

## Files you may touch
- `crates/lunar-gcs/src/theme.rs`
- `crates/lunar-gcs/src/widgets/shared.rs`
- `docs/design/DESIGN.md`
Fonts are already in `crates/lunar-gcs/assets/fonts/`:
`PlusJakartaSans-Regular.ttf`, `PlusJakartaSans-SemiBold.ttf`, `JetBrainsMono-SemiBold.ttf`
(+ `OFL-PlusJakartaSans.txt`, `OFL-JetBrainsMono.txt`). Do not touch other files.

## Changes
1. **Fonts** (`load_fonts`): proportional = Plus Jakarta Sans Regular, `semibold()` family =
   Plus Jakarta Sans SemiBold, `mono()` family = JetBrains Mono SemiBold. Keep the IBM Plex
   files in the repo but stop loading them (remove their `include_bytes!`). Keep egui's default
   fonts as fallbacks after ours, and keep the Phosphor icon font loading exactly as it is.
2. **Palettes** — replace the color values (keep every field name; add new fields only if needed
   and give both palettes a value):

   | field | dark | light |
   |---|---|---|
   | bg | #090A0D | #F2F4F7 |
   | surface (cards) | #12141A | #FFFFFF |
   | surface2 (inputs, inactive buttons) | #1D212B | #F3F4F6 |
   | border | #272C3A | #E5E7EB |
   | fg | #F3F4F6 | #111827 |
   | fg_muted | #9CA3AF | #4B5563 |
   | accent | #F97316 | #EA580C |
   | accent_fg | #090A0D | #FFFFFF |
   | ok / ok_bg | #4ADE80 / #092917 | #15803D / #DCFCE7 |
   | warn / warn_bg | #FBBF24 / #3B1F06 | #B45309 / #FEF3C7 |
   | danger / danger_bg | #F87171 / #2A1215 | #B91C1C / #FEE2E2 |
   | danger_solid | #DC2626 | #B91C1C |
   | info / info_bg | #60A5FA / #0F1B2E | #1D4ED8 / #DBEAFE |
   | map_halo | #090A0D | #FFFFFF |

   Plot colors: alt = accent, speed = ok, climb #A78BFA, battery = warn, loss = danger,
   roll = fg_muted, pitch #F472B6 (light: darker variants with ≥3:1 contrast on white).
   Attitude sky/ground keep realistic blue/brown. Also add `surface_hover` (dark #171A22,
   light #F9FAFB) for hovered cards/rows.
3. **Visuals** (`apply`): window/menu radius 10, widget radius 6, window stroke 1 px `border`,
   soft window shadow (offset [0,4], blur 16, alpha ~40 dark / ~18 light). Inactive widgets:
   `surface2` fill, no stroke; hovered: `surface_hover`/`border` stroke; active/selected: accent.
   `selection.bg_fill` = accent at ~35 % alpha, `selection.stroke` = accent.
   Panel fill = `bg`, extreme_bg = surface2. Spacing: item_spacing 8x6, button_padding 12x6.
4. **Fonts sizes**: body 13, meta 11.5, page title 18 semibold, value 16 mono, value_small 13
   mono, instrument 24 mono. Keep function names.
5. **shared.rs**
   - `primary_button`: accent fill, `accent_fg` text, radius 6, semibold.
   - `secondary_button`: `surface2` fill, no stroke, `fg` text, radius 6.
   - `danger_button`: `danger_bg` fill, `danger` text, radius 6 (solid red only inside
     confirmation dialogs — keep whatever those already call).
   - `icon_button`: 32x32, radius 16 (circle), surface fill, 1 px border.
   - `status_badge`: pill (radius full), tone bg + tone text, 6 px dot before text.
   - `section_card` → a real card again: `surface` fill, 1 px `border`, radius 14, inner margin
     12, title 14 semibold + optional right-aligned meta in mono 11.5 `fg_muted`, no divider.
   - `callout`: radius 10, tone bg, tone icon, `fg` text, no left bar.
   - `tab_bar`: segmented pill — container `surface2` radius full, 3 px padding; active tab
     `surface` fill (light) / `surface_hover` (dark) + `fg`; inactive `fg_muted`.
   - New helpers (public, documented, used by later tasks):
     - `card_frame(colors) -> egui::Frame` (surface, border, radius 14, margin 12).
     - `pill_nav_item(ui, colors, icon, label, active) -> Response`: rounded-full button,
       active = accent fill + accent_fg, inactive = transparent + fg_muted, hover surface2.
     - `kpi_card(ui, colors, label, value, sub, sub_tone, icon, icon_tone) -> Response`:
       card with label (11.5 fg_muted), value (mono 16, or 20 when width ≥ 180), sub line
       (mono 11.5 tinted by `sub_tone`), and a 32x32 rounded (radius 10) icon tile on the
       right filled with tone bg (or surface2 for neutral). `value` "—" when unknown.
     - `float_card_frame(colors) -> egui::Frame`: like card_frame but fill at 94 % alpha and
       a soft shadow; for cards floating over the map.
6. **DESIGN.md**: rewrite the token tables and component rules to match the above. Keep the
   sections about safety (confirm dialogs, no fake data) unchanged.

## Rules
- AGENTS.md. No unwrap/expect. Keep every existing pub function signature (callers elsewhere
  must still compile); only add new ones.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.
- Edit in place; do not rewrite whole files.
