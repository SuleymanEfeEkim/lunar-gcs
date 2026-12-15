# 054b — i18n part 2: Fly page, dashboard widgets, Analysis, Simulation, Plugins

## Why
054 translated the shell and Settings. In English mode the Fly cards ("Araç", "Kalkış",
"Uçuş Göstergesi", "Sistem Sağlığı", "Ortala", "Uydu/Sokak"), Analysis, Simulation and Plugins
are still Turkish. README needs real English screenshots.

## Files you may touch
- `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
- `crates/lunar-gcs/src/pages/{fly,analysis,simulation,plugins}.rs`
- `crates/lunar-gcs/src/widgets/{map_view,dashboard,dashboard_editor,instrument_panel,fly_tools,slide_to_confirm,tools_strip,remote_access,nav_rail}.rs`

## Approach (same as 054)
- Add new `Key` variants to `define_keys!` in `crates/lunar-gcs/src/i18n/mod.rs`, and the exact text
  to `tr.rs` (copy the current Turkish string **verbatim**) and `en.rs` (natural, short English used
  by QGroundControl / Mission Planner, e.g. "Takeoff", "Land", "RTL", "Arm", "Disarm",
  "Go here", "Center", "Satellite", "Street"). Formatted strings: small helper fns in `i18n/mod.rs`
  like the existing ones (`fn xyz(arg) -> String` that matches on `current_lang()`).
- Replace every user-visible Turkish literal in the listed files with `i18n::t(Key::...)` or the
  helper. Group keys with a comment per page (`// Fly`, `// Plan` ...).
- Do NOT translate: vehicle mode names (STABILIZE, GUIDED...), MAVLink/parameter names, units,
  STATUSTEXT text from the vehicle, log/tracing messages, test strings.
- **Safety wording must keep exactly the same meaning** in English (propeller warnings, motor
  test, ESC calibration, arm/disarm, force disarm, failsafe, protected parameter confirmations).
- No behavior change. Widths: English text is often longer: make sure buttons/cards still fit at
  1024x600 (use the existing truncation / tooltip patterns; do not hard-code new widths unless needed).
- The existing test that iterates `Key::ALL` must keep passing (no empty strings).

## Rules
- AGENTS.md. No unwrap/expect outside tests. Keep Turkish UTF-8 exact.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative paths.
