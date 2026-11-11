# How to run your current task (read this first)

Your task file: **docs/tasks/016-camera-widget.md**. A previous run created crates/lunar-video (rfc6184.rs, rtsp.rs, udp.rs, manager.rs) but it does not compile yet (retina Credentials::new does not exist in retina 0.4 — read the retina API from ~/.cargo is NOT possible, so build credentials with a struct literal or skip credentials support for now). Keep that code, make it compile, then do everything else: Tauri commands, the camera widget UI, ui/src/lib/video.ts, tests. IMPORTANT: compiling can take several minutes — run each command in the foreground and simply wait for it to finish; never start background tasks and never end your turn while a command is running. Never run a command that is not in the list below (cargo test -p lunar-video and cargo check -p lunar-video are also allowed).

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
