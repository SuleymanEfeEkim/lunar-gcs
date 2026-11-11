# How to run your current task (read this first)

Your task file: **docs/tasks/014-setup-calibration.md**. A previous run already finished the Rust core (crates/lunar-core/src/calibration, bridge commands) and started the UI (ui/src/components/setup/AccelStep.tsx, FrameStep.tsx, LevelStep.tsx, SetupWizardNav.tsx, ui/src/store/setup.ts, ui/src/lib/calibration.ts). Read that code, keep it, and finish everything left: all remaining setup steps and ui/src/pages/SetupPage.tsx, the UI tests, and the UI tests. Note: the core caps motor test at 20 % throttle and 5 s (MOTOR_TEST_MAX_THROTTLE_PCT / MOTOR_TEST_MAX_DURATION_S in command.rs) — cap the UI sliders the same way. Run every command in the foreground and wait for it; never start background tasks.

Rules:
- Read AGENTS.md first.
- You have NO directory-listing tool: the list of repository files is in docs/tasks/_files.txt. Use only your file read/write/edit tools to explore and change files.
- The ONLY terminal commands you may run, typed EXACTLY like this (any other command, flag or variation aborts your whole session):
  - cargo fmt --all
  - cargo clippy --workspace --all-targets -- -D warnings
  - cargo test --workspace
  - npm --workspace ui run typecheck
  - npm --workspace ui run lint
  - npm --workspace ui run test
  - single-crate forms are also allowed: cargo test -p lunar-core, cargo check -p lunar-core, cargo clippy -p lunar-core --all-targets -- -D warnings
- Repeat the checks and fix until all of them pass with zero warnings.
- Never hold a std Mutex/RwLock guard across .await; no unwrap/expect outside tests.
- Do not remove unrelated code (for example the WebView2 setup in src-tauri/src/lib.rs).
- UI must fit 1024x600 and larger: panels scroll internally, dialogs/popovers use createPortal to document.body, no window.confirm, no backdrop-blur on overlays.
- Only write inside this repository, using relative paths.
- At the end print a short summary with the final command results.
