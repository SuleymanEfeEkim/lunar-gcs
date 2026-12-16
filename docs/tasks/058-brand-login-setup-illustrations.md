# 058 — Real LUNAR UAV logo, compact login, setup illustrations that look hand-designed

## Why (user feedback, 16 Dec 2026)
- "These illustrations all look AI-made" — battery chain, failsafe flowchart, CH5 mode boxes,
  and the rest of the setup step drawings are generic rounded boxes + arrows.
- Login screen is "unnecessarily big and looks bad".
- Use the real LUNAR UAV logo (icon form) as app icon and brand mark.
- Setup step list: the selected step has a full outline box — wanted: only a line under it
  and a soft color glow.

Read first: AGENTS.md, `.agents/skills/human-made-design/SKILL.md`, `docs/design/DESIGN.md`.

## Files you may touch (nothing else)
- `crates/lunar-gcs/src/widgets/illustrations.rs`
- `crates/lunar-gcs/src/widgets/login_screen.rs`
- `crates/lunar-gcs/src/widgets/top_bar.rs` (brand mark call only)
- `crates/lunar-gcs/src/pages/setup.rs` — ONLY the step-list styling and the arguments passed
  to illustration functions. Do not touch any `session.` call, confirm dialog, arm/armed check,
  `vehicle_frame`, `motor_test_seq` mapping or param-writing code.
- `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs` (new keys / text fixes; TR and EN both)
- `crates/lunar-gcs/src/app.rs` — ONLY: `egui_extras::install_image_loaders` and the window icon
- `crates/lunar-gcs/Cargo.toml`, new `crates/lunar-gcs/build.rs`,
  new `crates/lunar-gcs/examples/gen_icons.rs`
- `docs/design/DESIGN.md`

## A. Brand mark and app icon
Logo files (do not edit them): `crates/lunar-gcs/assets/brand/lunar-uav-ikon-beyaz.svg`
(white) and `lunar-uav-ikon-siyah.svg` (black). Single evenodd path: crescent outline + solid
crescent + X quad with four rotor rings.
1. Enable the `svg` feature of `egui_extras` in `crates/lunar-gcs/Cargo.toml`
   (`egui_extras = { workspace = true, features = ["svg"] }`) and call
   `egui_extras::install_image_loaders(&cc.egui_ctx)` once at startup.
2. Rewrite `illustrations::draw_lunar_mark(painter, rect, colors)` → keep the name, but render
   the white SVG via `egui::Image::new(egui::include_image!("../../assets/brand/lunar-uav-ikon-beyaz.svg"))`
   tinted with `colors.fg` (single colour, no orange, no tile/box behind it). If a `Painter`
   cannot paint an `Image`, change the signature to take `&mut Ui` and update the two callers
   (top bar, login). Header size 28 px, login 40 px. Keep aspect ratio (viewBox 1012x1043).
3. `examples/gen_icons.rs` (dev tool, NOT run by you): with dev-dependencies `resvg` (MPL-2.0)
   and `ico` (MIT) render the white logo centred on a rounded-square tile (radius 22 % of
   size, fill vertical gradient #1A2236 → #0B0F1A, logo occupies 68 % of the tile) and write
   `crates/lunar-gcs/assets/icon.ico` (16, 24, 32, 48, 64, 128, 256 px) and
   `crates/lunar-gcs/assets/icon-256.png`. Paths relative to `CARGO_MANIFEST_DIR`.
4. Window/taskbar icon: in `app.rs`/`main` set `ViewportBuilder::with_icon` from
   `include_bytes!("../assets/icon-256.png")` via `eframe::icon_data::from_png_bytes`, but
   only if the file exists at build time — use `build.rs` to emit `cfg(lunar_has_icon)` when
   `assets/icon-256.png` exists, and gate the code with `#[cfg(lunar_has_icon)]`
   (also `cargo::rustc-check-cfg=cfg(lunar_has_icon)`).
5. Exe icon (Explorer): in `build.rs`, on `target_os = "windows"` and when `assets/icon.ico`
   exists, embed it with the `winresource` build-dependency (MIT). Never fail the build if
   the icon is missing.

## B. Login screen: compact, calm
Current card is ~740 px wide with 64 px logo tile, huge inputs and a disabled button whose
label is invisible (white text on pale orange).
- Card width 360 px (fits 1024x600 with margin), padding 24 px, radius 12.
- Header row: logo 40 px (no tile/box), then "Lunar GCS" (18 px semibold) above
  "Yer kontrol istasyonu" (12 px muted). 20 px gap, then "Giriş yap" 16 px semibold and the
  hint line 12 px muted.
- Labels 12 px, inputs 36 px high, 10 px between fields.
- Primary button 36 px. Disabled state: `surface2` fill + `fg_muted` text (readable), enabled:
  orange fill + `accent_fg` text.
- Footer two lines 11 px muted. Keep the star field, keep all login logic untouched.

## C. Setup step list (left column)
Selected step: no outline rectangle. Instead: text and number badge in accent, a 2 px accent
line under the row (inset 12 px left/right, rounded ends) and a soft glow: the same line
drawn 3 more times wider/blurred with decreasing alpha (e.g. 6/10/14 px tall at 18/10/5 %
alpha) beneath it. Hover: `surface_hover` fill only. Completed steps keep their check mark.

## D. Setup illustrations — direction: "engineering drawing / instrument panel"
The look must come from the subject, not from generic boxes. Rules for every drawing:
- Hairline construction (1–1.5 px) in `fg_muted`, ONE emphasis colour (accent) for the
  thing the step is about, `ok/warn/danger` only for real states. No filled pastel boxes, no
  drop shadows, no emoji, no default-looking arrow chains.
- Real hardware shapes in top/side view with believable proportions; labels as callouts with
  thin leader lines (mono font for values/units, body font for names); dimension-line style
  where a range is shown.
- Every number shown must come from real vehicle data or parameters already passed in;
  when data is missing draw the neutral state with "—", never invented values.
- Must look right in both themes and at the panel sizes used (min ~300x220 px).

Per step:
1. **Firmware** (`draw_firmware_board`): top view of a flight controller (Cube-style carrier:
   rectangle with rounded corners, mounting holes, connector rows labelled TELEM1/2, GPS,
   USB) with a USB cable leader to a small laptop glyph; board name text from data.
2. **Frame** (`draw_frame_diagram`, also used by motor test): keep geometry (ArduPilot tables —
   do NOT change `frame_def`/`frame_motors`/test-seq functions). Visual fixes: the "Ön/Front"
   label must sit above the hub inside a small notch arrow and never overlap an arm or motor;
   selected motor = filled accent circle with `accent_fg` number (readable), others hairline;
   prop discs drawn as faint translucent circles (props are what spins); CW/CCW as small
   curved arrows with tiny "CW"/"CCW" captions placed outward along the arm, never colliding
   with neighbours (check Quad +, Quad X, Hexa X, Octa X, OctaQuad X, Y6).
3. **Accel** (`draw_accel_pose`, `draw_accel_poses_overview`): side-view vehicle silhouette on a
   ground line, with a gravity arrow "g" and the pose title; the overview as a 3x2 strip of the
   six poses with the current one in accent, done ones with a check.
4. **Level** (`draw_level_board`): bubble level (spirit level) instrument with live roll/pitch.
5. **Compass** (`draw_compass_dance`): vehicle top view at centre with three rotation axes as
   dashed ellipses and a live progress arc per compass from the data passed in.
6. **RC** (`draw_rc_sticks`): two gimbal squares with crosshair, stick dot at live position,
   min/trim/max ticks on the edges in mono.
7. **Flight modes** (`draw_flight_modes`): a horizontal PWM ruler 1000–2000 µs with tick marks
   every 100, the six ArduPilot bands (≤1230, 1231–1360, 1361–1490, 1491–1620, 1621–1749,
   ≥1750) as segments with the mode name for each, a live needle at the current channel PWM
   and the active band highlighted. Replaces the six boxes.
8. **Battery** (`draw_battery_monitor`): side view of a LiPo pack with balance lead, XT60 to a
   power-module board, 6-pin cable to the FC; measured V and A as callouts on the
   power module with leader lines. No green blocks inside the battery.
9. **Failsafe** (`draw_failsafe_flow`): replace the flowchart with a "trigger rail": one row per
   trigger (RC loss, GCS loss, battery, geofence) — left the trigger name, a thin rail with the
   threshold value from params in mono (e.g. `FS_THR_VALUE 975 µs`), right the configured
   action as plain text with a small icon; disabled triggers drawn muted with "kapalı/off".
   Fix the text "Gaz esigi" → "Gaz eşiği" (TR) and make sure EN matches.
10. **Motor test**: see 2.
11. **ESC** (`draw_esc_calibration`): throttle-stick + ESC + motor chain shown as a 3-stage
    sequence with the stage number in a small circle and the PWM levels (max → min) as a
    dimension line; propeller-off warning stays elsewhere (do not remove it).

## Acceptance
- Exactly the files above changed (+ new build.rs, examples/gen_icons.rs).
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace` pass. No unwrap/expect outside tests.
- No `session.` calls added/removed/changed; safety warnings and confirms untouched.
- TR and EN strings for every new label; no hard-coded Turkish/English in drawings.
- Fits 1024x600 in both themes.

## Rules
- AGENTS.md. Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative paths.
