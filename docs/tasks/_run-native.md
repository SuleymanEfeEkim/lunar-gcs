# How to run your current task (read this first)

Your task file is named in the prompt that started you (for example `docs/tasks/027-native-setup.md`). Do that task completely, every section.

FIRST RULE: do NOT run any terminal command until you have finished editing files. Never run git, ls, dir, cat, type, npx, node, find, grep or any command not listed below — use your file tools. A single unlisted command ends your session and all work is lost.

SECOND RULE: never read, open or list any file outside this repository (for example the cargo registry under the user profile, system folders, or dependency sources) — that also ends your session. For library APIs (egui, eframe, walkers, egui_plot) copy the patterns already used in crates/lunar-gcs and correct mistakes from the compiler errors of the allowed cargo commands.

THIRD RULE: the app is pure Rust. Never touch `src-tauri/**` or `ui/**`, never add TypeScript, HTML or any other language.

Rules:
- Read AGENTS.md, docs/NATIVE-UI.md and docs/design/DESIGN.md first. Then read the existing native code you will extend (crates/lunar-app/src/*.rs, crates/lunar-gcs/src/**).
- You have NO directory-listing tool: the list of repository files is in docs/tasks/_files.txt.
- The ONLY terminal commands you may run, typed EXACTLY like this, in the foreground, one at a time:
  - cargo fmt --all
  - cargo clippy --workspace --all-targets -- -D warnings
  - cargo test --workspace
  - cargo build -p lunar-gcs
  - cargo check -p lunar-gcs
  - cargo check -p lunar-app
  - cargo test -p lunar-app
- Compiling can take several minutes: wait for each command to finish; never start background tasks; never end your turn while a command is running. Do not run the GUI.
- Repeat the checks and fix until all four verify commands pass with zero warnings.
- Never hold a std Mutex/RwLock guard across .await; no unwrap()/expect() outside tests; errors with thiserror, logs with tracing.
- The UI never shows fake data or fake confirmations: every "accepted / done" comes from a real vehicle message (COMMAND_ACK, STATUSTEXT, PARAM_VALUE, MISSION_ACK). When there is no data show "Veri yok".
- Dangerous actions (arm, motor test, ESC calibration, parameter writes to protected parameters) need a confirm dialog with a propeller warning.
- Icons only from crates/lunar-gcs/src/icons.rs (Phosphor font). Never put emoji or symbol characters such as ✕ ✓ ⚠ → ≤ in UI strings; add a constant to icons.rs instead, or write the word.
- Colours only from the theme tokens (crates/lunar-gcs/src/theme.rs). All user-visible text in Turkish, sentence case, no ALL CAPS labels, no monospace.
- Everything must fit a 1024x600 window: panels scroll internally.
- Only write inside this repository, using relative paths.
- At the end print a short summary with the final command results.
