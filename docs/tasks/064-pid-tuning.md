# 064 — PID tuning screen (Parameters → "Ayar / Tuning" view)

Today tuning is only possible by editing raw parameters in the list. Add a QGroundControl-style tuning
view for ArduCopter. Parameter reads/writes only; nothing else is sent to the vehicle.

## Where
`crates/lunar-gcs/src/pages/parameters.rs`: a two-option segmented control at the top of the page,
"Liste / List" (today's page, unchanged) and "Ayar / Tuning" (new). Put the new view in a new file
`crates/lunar-gcs/src/pages/tuning.rs` (+ `pub mod tuning;` in `pages/mod.rs`).

## Content (only parameters that exist on the vehicle are shown; missing → row hidden)
1. **Roll / Pitch rate controller** — a "Roll ve Pitch'i birlikte ayarla / Link roll and pitch" toggle
   (default on). Rows: P, I, D, FF (`ATC_RAT_RLL_P/I/D/FF`, `ATC_RAT_PIT_P/I/D/FF`). Each row: slider + exact
   numeric field + the value currently on the vehicle in muted text. Slider range = ±60 % around the value
   at page open, clamped to the parameter's min/max from the parameter metadata if available
   (`lunar-core` already ships `assets/apm.pdef.xml` metadata — reuse the existing lookup; don't parse again).
   Linked mode writes the same value to RLL and PIT.
2. **Yaw rate controller** — `ATC_RAT_YAW_P/I/D`.
3. **Angle (stabilize) controller** — `ATC_ANG_RLL_P`, `ATC_ANG_PIT_P`, `ATC_ANG_YAW_P`.
4. **Feel** — `ATC_INPUT_TC` as "Tepki yumuşaklığı / Input smoothing" (lower = sharper), `ATC_ACCEL_R_MAX`,
   `ATC_ACCEL_P_MAX`, `ATC_ACCEL_Y_MAX` (show in deg/s² ×100 as stored, with unit text).
5. **Read-only info** (protected, never written here): `MOT_THST_HOVER`, `INS_GYRO_FILTER`, `ATC_RAT_RLL_FLTD`
   etc. shown as values with a note "Parametreler sayfasından değiştirilir / Change in the parameter list".
6. **AUTOTUNE guide** card: short steps (calm wind, open area, hover in AltHold, switch to AUTOTUNE, wait for
   "AutoTune: Success", land and disarm *in AUTOTUNE* to save). Show `AUTOTUNE_AXES` (bitmask checkboxes
   roll/pitch/yaw/yaw-D) and `AUTOTUNE_AGGR` (0.05–0.10 slider) as editable. Show the last STATUSTEXT lines
   that start with "AutoTune" from the session event log. Do **not** add any button that changes flight mode.

## Writing (safety)
- Edits are drafts; changed rows get an accent marker. Bottom bar: "N değişiklik", "Geri al / Revert",
  "Araca yaz / Write to vehicle".
- "Write" opens the existing confirm dialog listing name, old → new for every change. Then write each with
  `ParamClient::set(name, value, false)` and **await the echo**; show per-row status: pending / ✓ written
  (only after `set` returned Ok with the echoed value) / ✗ error text. Never show success before the echo.
- Writing is **disabled while armed** (tooltip: "Disarm edin / Disarm first").
- Refuse any name that `lunar_core::params::is_protected` returns true for (defensive check, even though
  the list above avoids them).
- Before the first write in a session, save the current values of all tuning params to
  `~/.lunaruav/tuning-backups/<UTC YYYY-MM-DD_HH-MM-SS>.json`; a "Yedeğe dön / Restore backup" button lists
  backups and loads one as drafts (user still has to press Write).
- A per-change guard: if a new value is more than 2× or less than 0.5× the vehicle value, the confirm dialog
  marks it in warning color with "Büyük değişiklik / Large change".

## i18n / layout
All strings in `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs` (correct Turkish UTF-8). Fits 1024x600 (scrolls) and
1280x720, dark and light.

## Files you may touch
- `crates/lunar-gcs/src/pages/{parameters,tuning,mod}.rs`, `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
- `crates/lunar-core/src/params/*.rs` only to expose an existing metadata lookup (min/max/description) if it is
  not public yet — no behavior change.
Nothing else. No new dependencies.

## Rules
- AGENTS.md. No unwrap/expect outside tests. No fake confirmations.
- Unit tests: linked roll/pitch produces both names; slider range clamps to metadata min/max; protected names
  are refused; the "large change" rule; backup JSON round-trip (write to a temp dir, not the real home).
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.

## Done when
- With SITL connected, Tuning shows real values; changing Roll P (linked) and writing updates both
  `ATC_RAT_RLL_P` and `ATC_RAT_PIT_P` on the vehicle (reviewer verifies via the parameter list / CLI).
- fmt, clippy (-D warnings), workspace tests pass.
