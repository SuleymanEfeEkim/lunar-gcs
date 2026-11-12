# How to run your current task (read this first)

FIRST RULE: do NOT run any terminal command until you have finished editing files. Never run git, ls, dir, cat, type, npx, node, vitest, find, grep or any command not listed below — use your file tools. A single unlisted command ends your session and all work is lost.

SECOND RULE: never read, open or list any file outside this repository (for example the cargo registry under the user profile, system folders, or dependency sources) — that also ends your session. For library APIs (egui, eframe, walkers) copy the patterns already used in crates/lunar-gcs and correct mistakes from the compiler errors of the allowed cargo commands.

Your task file: **docs/tasks/026-native-plan.md**. A previous run already wrote crates/lunar-app/src/mission.rs but stopped: its tests do not compile (they use the private type lunar_core::mission::protocol::MissionTaskMsg — rewrite those tests with a fake vehicle over UDP like the tests in crates/lunar-app/src/commands.rs, using only public lunar-core API). Keep that file, fix it, then do everything else in the task (the Plan page in crates/lunar-gcs/src/pages/plan.rs, Fly page integration). Implement every section. IMPORTANT: compiling can take several minutes — run each command in the foreground and wait for it to finish; never start background tasks and never end your turn while a command is running. Never run a command that is not in the list below.

Rules:
- Read AGENTS.md, docs/NATIVE-UI.md, docs/design/DESIGN.md and .agents/skills/human-made-design/SKILL.md first.
- You have NO directory-listing tool: the list of repository files is in docs/tasks/_files.txt. Use only your file read/write/edit tools to explore and change files.
- The ONLY terminal commands you may run, typed EXACTLY like this (any other command, flag or variation aborts your whole session):
  - cargo fmt --all
  - cargo clippy --workspace --all-targets -- -D warnings
  - cargo test --workspace
  - cargo build -p lunar-gcs, cargo check -p lunar-gcs, cargo check -p lunar-app, cargo test -p lunar-app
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
