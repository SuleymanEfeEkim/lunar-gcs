# 033 — Native app: `--screenshot` start flag for automated visual checks

The reviewer checks every page from screenshots. Capturing the screen from outside fails when the window is not in front or the PC is locked. Add a self-capture flag.

## Files you MAY edit
`crates/lunar-gcs/src/app.rs`, `crates/lunar-gcs/src/main.rs`. Forbidden: everything else. No new dependencies (`image` is already a dependency of lunar-gcs).

## Behaviour
`lunaruav-gcs-native [--connect <link>] [--page <name>] --screenshot <path.png> [--screenshot-delay <seconds>] [--size <W>x<H>]`

- `--size 1280x800` sets the window inner size (no maximize when `--size` is given). Default unchanged.
- After the delay (default 8 s, counted from the first frame, keep requesting repaints meanwhile), send `egui::ViewportCommand::Screenshot(Default::default())`. When the `egui::Event::Screenshot { image, .. }` arrives in `ctx.input(|i| i.raw.events …)`, save it as PNG to the given path with the `image` crate (RGBA8, width/height from `image.size`), log with tracing, then close the app with `ViewportCommand::Close`.
- If saving fails, log the error with tracing and still close. Never panic, no unwrap/expect.
- Without `--screenshot` nothing changes.
- Put the argument parsing in a small pure function with a unit test (`--size 1280x800` → (1280.0, 800.0); bad value → None).

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
