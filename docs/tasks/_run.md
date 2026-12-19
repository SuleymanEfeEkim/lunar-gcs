# How to run your current task (read this first)

FIRST RULE: do NOT run any terminal command until you have finished editing files. Never run git, ls, dir, cat, type, find, grep or any command not listed below — use your file tools. A single unlisted command ends your session and all work is lost.

SECOND RULE: never read, open or list any file outside this repository (for example the cargo registry under the user profile) — that also ends your session. For library APIs (egui, egui_plot, walkers) copy the patterns already used in crates/lunar-gcs and fix mistakes from the compiler errors of the allowed cargo commands.

Your task file: **docs/tasks/093-python-plugin-templates.md**. Implement every section. Compiling can take several minutes — run each command in the foreground and wait; never end your turn while a command is running.

Rules:
- Read AGENTS.md first.
- You have NO directory-listing tool: the list of repository files is in docs/tasks/_files.txt. Use only your file read/write/edit tools to explore and change files.
- The ONLY terminal commands you may run, typed EXACTLY like this:
  - cargo fmt --all
  - cargo clippy --workspace --all-targets -- -D warnings
  - cargo test --workspace
  - cargo check -p lunar-gcs, cargo test -p lunar-core, cargo check -p lunar-core, cargo clippy -p lunar-core --all-targets -- -D warnings, cargo test -p lunar-app, cargo test -p lunar-plugin-host
- Repeat the checks and fix until all of them pass with zero warnings.
- No unwrap/expect outside tests. Do not remove unrelated code. Only touch the files the task lists.
- UI must fit 1024x600 and larger: panels scroll internally.
- Only write inside this repository, using relative paths.
- At the end print a short summary with the final command results.
