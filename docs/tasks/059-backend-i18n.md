# 059 — English for backend messages (lunar-app, lunar-core, lunar-firmware, lunar-plugin-host, lunar-remote)

## Why
In English mode the UI still shows Turkish text that is produced *below* the GUI: link errors,
command results, setup/calibration status, mission/param progress, simulation errors, plugin
runtime errors, auth messages. Task 054 translated only `lunar-gcs`. ~600 Turkish literals
remain in the backend crates.

## Already done (use it, don't change it)
`crates/lunar-core/src/lang.rs`:
- `lunar_core::lang::pick(tr, en) -> &str` — returns the variant for the current UI language.
- `lunar_core::lang::is_english()`, `set_english()` (the GUI calls it from `i18n::set_lang`).
- `lunar_core::lang::describe_io_error(&io::Error) -> String` — our wording for OS errors.
`lunar-app/src/commands.rs::map_link_error` and `session.rs::map_link_error` are already
bilingual — use them as the pattern.

## What to do
For every **user-visible** Turkish string literal in these crates' `src/` (not tests):
- Plain text: `"Metin"` → `lunar_core::lang::pick("Metin", "Text")` (add `.to_string()` /
  `.into()` where the old code needed an owned value).
- With values: use `if lunar_core::lang::is_english() { format!("... {x}") } else { format!("... {x}") }`
  or a small private helper fn returning `String`.
- `UiError::new(...)`: translate the message argument the same way (field keeps its name
  `message_tr`; do not rename).
- `#[error("...")]` thiserror attributes can't call functions: replace the derive's message for
  those variants with a manual `impl std::fmt::Display` that uses `pick` (keep the same variants,
  fields and `#[from]` conversions; `thiserror` may stay for `source`).
- `io::Error` shown to the user: use `describe_io_error(&e)` instead of `e.to_string()`.

**Not** user-visible, leave as is: `tracing::` log messages, comments, test code (`#[cfg(test)]`,
`tests.rs`, `tests/`), parameter names, MAVLink names, STATUSTEXT received from the vehicle
(never translate vehicle text).

## Files you may touch
Only string literals and the minimal code around them in:
- `crates/lunar-app/src/{alerts,auth,commands,conn_state,health,keys,layout,mission,params,plugins,session,settings,setup,sim,sound}.rs`
- `crates/lunar-core/src/calibration/{accel,mod,types}.rs`, `crates/lunar-core/src/connection.rs`,
  `crates/lunar-core/src/link/usb_ids.rs`, `crates/lunar-core/src/mission/{mod,plan_file,protocol}.rs`,
  `crates/lunar-core/src/params/protocol.rs`
- `crates/lunar-firmware/src/{apj,error,flasher,manifest,protocol}.rs`
- `crates/lunar-remote/src/lib.rs`
- `crates/lunar-plugin-host/src/{api,host,manifest,resolver,runtime}.rs`
- `Cargo.toml` of lunar-firmware / lunar-remote / lunar-plugin-host only if they don't depend
  on `lunar-core` yet (add `lunar-core = { workspace = true }`).
Do not touch `lunar-gcs`, `lang.rs`, or anything else.

## Rules (safety)
- **No behavior change.** Only text. Same control flow, same conditions, same values sent to the
  vehicle. Do not reorder or rewrite logic in `commands.rs`, `setup.rs`, `calibration/`,
  `session.rs`, `security/` — the reviewer diffs these line by line.
- Turkish text must stay byte-identical (copy it, never retype; UTF-8, no mojibake).
- English must keep the same meaning, especially safety wording (propellers, arming, failsafe,
  motor test, firmware). Short, plain English.
- If existing tests assert on a Turkish string, keep them passing (default language is Turkish).
- Add one test in `lunar-app` that sets `lunar_core::lang::set_english(true)`, maps a
  `LinkError::Closed` and a `CommandError` to `UiError`, asserts English, then resets to Turkish.
- AGENTS.md. No unwrap/expect outside tests.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.

## Done when
- `grep -P '"[^"]*[çğıöşüÇĞİÖŞÜ][^"]*"'` over the listed files finds Turkish only inside `pick(`
  / `is_english()` branches, tracing logs, comments, or tests.
- fmt, clippy (-D warnings) and workspace tests pass.
