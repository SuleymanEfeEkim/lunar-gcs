# 057 — "Moonlight" character for the theme (Lunar GCS)

## Why
The app is renamed **Lunar GCS**. User: weave a moonlight / lunar feeling into the theme —
subtly, so it stays a serious flight tool (current base: graphite surfaces, orange accent,
Plus Jakarta Sans + JetBrains Mono, see docs/design/DESIGN.md).

## Files you may touch
- `crates/lunar-gcs/src/theme.rs`, `widgets/shared.rs` (keep pub signatures)
- `crates/lunar-gcs/src/widgets/top_bar.rs` (brand mark only), `widgets/login_screen.rs`
- `crates/lunar-gcs/src/widgets/illustrations.rs` (add the logo drawing only)
- `crates/lunar-gcs/src/app.rs` (only: background painting hook)
- `docs/design/DESIGN.md`
Read first: AGENTS.md, `.agents/skills/human-made-design/SKILL.md`, `docs/design/DESIGN.md`.

## Direction: "night sky over the airfield, lit by the moon"
1. **Dark palette shift** (not a rewrite): surfaces get a faint cold blue-slate cast instead of
   neutral graphite (bg ≈ #07090F, surface ≈ #0F131C, surface2 ≈ #171C28, border ≈ #232A3A,
   fg ≈ #E8ECF4 "moon white", fg_muted ≈ #8B93A7 "lunar grey"). Keep contrast ≥ 4.5:1 for text.
2. **Second accent "moonlight"** `moon` ≈ #C9D6F2 (dark) / #4A5A80 (light) — used ONLY for
   selection rings, focus outlines, the active nav item's text/underline glow, the KPI bar
   dividers' top highlight and info tone. Orange stays the single action color (Arm, primary
   buttons, vehicle marker). Add `moon` + `moon_soft` (≈ 10 % alpha) fields to both palettes.
3. **Light theme = "lunar day"**: surfaces like moon dust: bg #EEF0F4, surface #FAFBFC,
   surface2 #E6E9EF, border #D5DAE3, fg #141821, fg_muted #5A6275; same orange accent.
4. **Moonlit glow**: cards in dark mode get a 1 px top inner highlight in `moon` at ~8 % alpha
   (light from above) — subtle; the window background gets a very soft radial gradient
   (moon_soft) from the top-right corner, painted once per frame behind panels (cheap mesh,
   no textures). Respect the theme animation (colors come from the lerped palette).
5. **Brand mark**: replace the paper-plane tile with a drawn crescent moon + small quad
   silhouette mark (vector, `illustrations::draw_lunar_mark(painter, rect, colors)`), crescent
   in `moon`, quad in orange; used in the header (32 px) and login screen (64 px). App name text
   "Lunar GCS".
6. **Login screen**: faint star field (deterministic, ~60 tiny dots, seeded positions, alpha
   10–35 %, no animation by default; a very slow twinkle only if it costs <0.1 ms/frame and is
   off in screenshot mode).
7. Update DESIGN.md (palette tables, the moon accent rule: "orange = action, moon = focus/info").

## Rules
- AGENTS.md. No unwrap/expect. No behavior change. Must fit 1024x600, both themes.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative paths.
