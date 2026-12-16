# Lunar GCS Windows Installer

Builds a standard Windows setup executable (`dist/LunarGCS-<version>-setup.exe`) using **Inno Setup 6**.

## Prerequisites

1. **Rust toolchain** (1.90+, MSVC target `x86_64-pc-windows-msvc`).
2. **Inno Setup 6** (free): download and install from <https://jrsoftware.org/isdl.php>.
3. **Internet access at build time**: the script downloads the WHQL-signed STM32 DFU driver from a pinned Mission Planner commit and verifies its SHA-256. See [drivers/README.md](drivers/README.md).
4. **Application icon**: `crates/lunar-gcs/assets/icon.ico` (generated from the LUNAR UAV logo with `cargo run -p lunar-gcs --example gen_icons`) is embedded in the exe and used as the installer icon.

## Build

From the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-installer.ps1
```

The script:
1. Reads the `lunar-gcs` version via `cargo metadata`.
2. Verifies that `ISCC.exe` (Inno Setup 6 compiler) is installed.
3. Runs `cargo build --release -p lunar-gcs` (skip with `-SkipBuild`).
4. Downloads and verifies the bundled driver packages.
5. Compiles `installer/windows/lunaruav.iss` into `dist/LunarGCS-<version>-setup.exe`.

## Installer features

- GPL-3.0-or-later license agreement (`LICENSE`)
- Per-user or all-users installation choice (`{autopf}\Lunar GCS`)
- Start Menu shortcuts, uninstaller, and optional Desktop shortcut
- Optional `.plan` and `.param` file associations
- Optional STM32 DFU driver step (checked by default; asks for administrator rights and runs `pnputil /add-driver <inf> /install`). ArduPilot boards need no driver on Windows 10/11.
- Embedded fonts (no system font install needed); finish-page note that live video uses system FFmpeg when present on `PATH`
