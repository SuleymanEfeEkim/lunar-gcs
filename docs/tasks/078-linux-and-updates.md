# 078 — Linux packages and update check

Read `AGENTS.md` first. No new Rust crates except what's listed. Do not change the
Windows build. You cannot run Linux here: write the files carefully; CI (ubuntu-24.04)
will verify them.

## Part A — Linux packaging (`scripts/linux/`)
1. `scripts/linux/build-appimage.sh` (POSIX sh, `set -eu`): `cargo build -p lunar-gcs
   --release --locked`, builds an AppDir (`usr/bin/lunaruav-gcs-native`,
   `lunar-gcs.desktop`, icon from `assets/icon-256.png` as `lunar-gcs.png`, `AppRun`
   symlink), then runs `appimagetool` (path from `$APPIMAGETOOL`, default `appimagetool`
   on PATH; the script does **not** download it) → `dist/LunarGCS-<version>-x86_64.AppImage`.
   Version read from `Cargo.toml` `[workspace.package] version`.
2. `.deb` via `cargo-deb`: add `[package.metadata.deb]` to `crates/lunar-gcs/Cargo.toml`
   (maintainer "LUNAR UAV", license GPL-3.0-or-later, depends on `libgtk-3-0, libudev1,
   libasound2t64 | libasound2`, assets: binary → `usr/bin/`, desktop file →
   `usr/share/applications/`, icon → `usr/share/icons/hicolor/256x256/apps/`, and a udev
   rule `scripts/linux/99-lunar-gcs.rules` giving the `dialout` group access to CubePilot
   (2dae), 3DR/Pixhawk (26ac), ArduPilot (1209:5740) and Holybro (3162) USB serial devices).
   `scripts/linux/build-deb.sh` runs `cargo deb -p lunar-gcs --no-build` after the release build.
3. Desktop file `scripts/linux/lunar-gcs.desktop` (Name=Lunar GCS, Categories=Utility;Science;).
4. `scripts/linux/README.md` (TR + EN): build commands, dialout group note
   (`sudo usermod -aG dialout $USER`).
5. CI: new workflow `.github/workflows/release.yml` **only on tag push `v*`** (and
   `workflow_dispatch`): ubuntu-24.04 job installs the same apt deps as `ci.yml`, installs
   `cargo-deb` (`cargo install cargo-deb --locked`) and appimagetool (download the
   official release from github.com/AppImage/appimagetool, pinned version, check its
   SHA-256 in the workflow), builds both, writes `SHA256SUMS.txt`, uploads them to the
   GitHub release of that tag with `gh release upload` (uses `GITHUB_TOKEN`,
   `permissions: contents: write`). A windows-latest job builds the Inno installer the
   same way `scripts/build-installer.ps1` does, appends its hash to the same
   `SHA256SUMS.txt` (upload as a separate `SHA256SUMS-windows.txt` to avoid races), uploads.
   Do **not** touch `ci.yml` except adding a step that runs `sh -n` on the new scripts.

## Part B — update check in the app
- `crates/lunar-app/src/updates.rs`: `check_latest(current: &semver-like str) ->
  Result<Option<UpdateInfo>, UpdateError>` using `reqwest` (already a dep of lunar-gcs; add
  to lunar-app with the same features) against
  `https://api.github.com/repos/SuleymanEfeEkim/lunar-gcs/releases?per_page=10`
  (header `User-Agent: LunarGCS/<version>`, no other identifying data). Pick the newest
  non-draft release whose tag `vX.Y.Z` is greater than the current version (simple
  numeric compare, pre-release tags allowed only if the setting "include pre-releases" is
  on — default on while we are in alpha). `UpdateInfo { version, notes_md, html_url,
  assets: Vec<{name, url, size}> }`. Pure parsing/compare functions unit-tested with
  fixture JSON.
- Settings → General: "Güncellemeleri denetle" toggle (default on), "Ön sürümleri dahil et",
  "Şimdi denetle" button with result text. On startup: at most once per 24 h
  (`last_update_check` in settings), on a background thread, never blocks the UI, silent
  on network errors.
- When newer: a small dismissible card in the top bar area / toast: "Yeni sürüm vX.Y.Z" →
  opens a modal with the release notes (plain text is fine) and **"Sürüm sayfasını aç"**
  which opens `html_url` in the browser (`open::that` if already a dep; otherwise use the
  existing link-opening helper; else `std::process::Command` with `explorer`/`xdg-open`).
  **No automatic download or install** in this version (safer; v2 can add a verified
  installer download). "Bu sürümü atla" stores the skipped version.
- Never show the update modal while the vehicle is armed (queue it).

## Files you may change
`scripts/linux/**`, `.github/workflows/release.yml`, `.github/workflows/ci.yml` (one
step only), `crates/lunar-gcs/Cargo.toml` (`[package.metadata.deb]` only),
`crates/lunar-app/{Cargo.toml,src/lib.rs,src/updates.rs,src/settings.rs}`,
`crates/lunar-gcs/src/{app.rs,pages/settings.rs,widgets/shared.rs}`,
`crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`.

## Acceptance
fmt / clippy `-D warnings` / `cargo test --workspace` pass on Windows; scripts pass
`sh -n`; no `unwrap()`/`expect()` outside tests; fits 1024x600; TR + EN.
