# 055 — Windows installer (.exe) with optional USB drivers

## Why
User wants a normal Setup.exe like Mission Planner / QGC, which also installs the USB drivers
flight controllers need (the user's PC already had them from MP, others won't).

## Files you may touch
- NEW `installer/windows/lunaruav.iss` (Inno Setup 6 script), `installer/windows/README.md`
- NEW `scripts/build-installer.ps1`
- NEW `installer/windows/drivers/README.md` (what goes there and why; no binaries committed)
- `README.md` (only an "Install" section pointer — full README is task 056)
Read first: AGENTS.md, `Cargo.toml` (version), `LICENSE`.

## Installer (Inno Setup 6, free; script only — the user/CI installs Inno Setup)
- AppName "LunarUAV GCS", AppVersion from `scripts/build-installer.ps1` (reads
  `cargo metadata` / Cargo.toml version), publisher "LUNAR UAV", GPL-3.0 license page
  (LICENSE), per-user or all-users choice, default dir `{autopf}\LunarUAV GCS`,
  Start menu + optional desktop shortcut, uninstaller, `.plan`/`.param` file association
  (optional task), app icon (if `crates/lunar-gcs/assets/icon.ico` exists; else default).
- Files: release exe, fonts are embedded already; ffmpeg not bundled (video uses system
  ffmpeg if present — show a note on the finish page).
- **Drivers task (checked by default on Windows 10/11):** ArduPilot ChibiOS boards (Cube,
  Pixhawk 6, Matek…) use the standard USB CDC class; Windows 10/11 bind them to the built-in
  `usbser.sys` automatically, so no driver is required there. Older/other cases need:
  1. STM32 DFU/bootloader (for firmware flashing in DFU mode) and
  2. legacy PX4/3DR FMU v2 CDC .inf for Windows 7/8.
  The script installs any signed driver packages found in `installer/windows/drivers/*/` with
  `pnputil /add-driver <inf> /install` (runs elevated; skip silently if the folder is empty) and
  writes a log. `drivers/README.md` documents which official, redistributable driver packages
  to place there and where to get them (ArduPilot/MP driver package, STM32 DFU via
  ImpulseRC Driver Fixer is NOT redistributable → link only). No driver binaries in git.
- `scripts/build-installer.ps1`: `cargo build --release -p lunar-gcs`, then runs
  `ISCC.exe` (looked up in Program Files; clear error with install link if missing),
  outputs `dist/LunarUAV-GCS-<version>-setup.exe`. `dist/` in .gitignore.

## Rules
- AGENTS.md. Don't run the installer or ISCC; only write files. Only run:
  `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.
