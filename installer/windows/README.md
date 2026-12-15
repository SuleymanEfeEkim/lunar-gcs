# Lunar GCS Windows Installer

Builds a standard Windows setup executable (`dist/LunarGCS-<version>-setup.exe`) using **Inno Setup 6**.

## Prerequisites

1. **Rust toolchain** (1.90+, MSVC target `x86_64-pc-windows-msvc`).
2. **Inno Setup 6** (free): download and install from <https://jrsoftware.org/isdl.php>.
3. *(Optional)* **Signed USB driver packages**: place redistributable `.inf`/`.cat` driver folders under `installer/windows/drivers/<package>/`. See [drivers/README.md](drivers/README.md).
4. *(Optional)* **Application icon**: if `crates/lunar-gcs/assets/icon.ico` exists, it is used automatically as the installer icon; otherwise Inno Setup's default icon is used.

## Build

From the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-installer.ps1
```

The script:
1. Reads the `lunar-gcs` version via `cargo metadata`.
2. Verifies that `ISCC.exe` (Inno Setup 6 compiler) is installed.
3. Runs `cargo build --release -p lunar-gcs`.
4. Compiles `installer/windows/lunaruav.iss` into `dist/LunarGCS-<version>-setup.exe`.

## Installer features

- GPL-3.0-or-later license agreement (`LICENSE`)
- Per-user or all-users installation choice (`{autopf}\Lunar GCS`)
- Start Menu shortcuts, uninstaller, and optional Desktop shortcut
- Optional `.plan` and `.param` file associations
- Optional USB flight-controller driver step (checked by default; runs `pnputil /add-driver <inf> /install` elevated if `.inf` packages are bundled in `drivers/*/`, or skips silently if empty)
- Embedded fonts (no system font install needed); finish-page note that live video uses system FFmpeg when present on `PATH`
