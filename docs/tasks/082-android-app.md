# 082 — Android app, step 10a: build, run, connect over Wi-Fi (UDP/TCP)

Read `AGENTS.md` first. Same app, same pages; Android is a new build target of
`crates/lunar-gcs`. Pure Rust (no Kotlin/Java code in this task). USB OTG is 10b, later.

Measured by Claude (17 Dec 2026): `lunar-core` and `lunar-app` already compile for
`aarch64-linux-android`. `lunar-gcs` fails only on (a) the winit/eframe Android activity
feature and (b) `rfd` (no Android backend; 15 call sites in analysis.rs, files.rs,
parameters.rs, plan.rs, dashboard_editor.rs, messages_window.rs, replay_view.rs).

## 1. Data folder: `crates/lunar-core/src/paths.rs` (new, unit-tested)
- `pub fn set_home_override(path: PathBuf)` (OnceLock; second call ignored, returns bool).
- `pub fn lunaruav_home() -> PathBuf`: override if set, else `<home>/.lunaruav` via
  `directories::BaseDirs`, else `./.lunaruav`. Never panics.
- Replace every hand-made `.lunaruav` path with it (keep the same sub-paths):
  `lunar-app/src/{auth,layout,session,settings,sim}.rs`, `lunar-core/src/params/file.rs`,
  `lunar-core/src/security/keys.rs`, `lunar-firmware/src/manifest.rs`,
  `lunar-gcs/src/offline_tiles.rs`, `lunar-gcs/src/pages/{analysis,tuning}.rs`.
  `sim::lunaruav_home_dir()` stays as a thin wrapper. `lunar-agent` is not touched.
  Desktop behaviour must not change (same folders as today).

## 2. `crates/lunar-gcs` becomes lib + bin
- `Cargo.toml`: `[lib] name = "lunar_gcs", crate-type = ["rlib", "cdylib"], path = "src/lib.rs"`;
  keep the existing `[[bin]]` (desktop exe name unchanged).
- `src/lib.rs`: holds the `mod` declarations and `pub fn run_desktop() -> eframe::Result`
  (today's `main` body moved as is). `src/main.rs` just calls it.
- Android: `#[cfg(target_os = "android")] #[unsafe(no_mangle)] fn android_main(app: AndroidApp)`:
  init `tracing` to logcat-friendly stdout (no new crate unless already in the tree),
  `paths::set_home_override(app.internal_data_path()/"lunaruav")` (fallback: app
  external data path), then `eframe::run_native` with `NativeOptions { android_app:
  Some(app), .. }` and the same `App`. No CLI args on Android.
- Dependencies: `eframe` with feature `android-native-activity` only for
  `cfg(target_os = "android")` (target-specific dependency entry); `rfd` only for
  `cfg(not(target_os = "android"))`. No other new crates.

## 3. File dialogs: `crates/lunar-gcs/src/widgets/file_dialog.rs` (new)
One small API used by all 15 call sites (replace every direct `rfd::` use):
`pick_file(title, filters) -> Option<PathBuf>`, `pick_files(...)`, `pick_folder(...)`,
`save_file(title, default_name, filters) -> Option<PathBuf>`.
- Desktop: exactly today's rfd behaviour.
- Android: `save_file` returns `lunaruav_home()/exports/<default_name>` (folder created)
  and the caller's existing success toast shows that path; `pick_file`/`pick_files`/
  `pick_folder` return `None` and set a one-shot notice (e.g. a static/atomic flag the
  app turns into a toast) "Android'de dosya seçici henüz yok; dosyaları <exports dir>
  klasörüne koyun". Mission/param/log *downloads* still work.
- Unit test for the Android-side path helper (compiled on desktop: put the path logic in a
  plain function).

## 4. Android-only UI differences (cfg-gated, desktop unchanged)
- Hide the Simulation page (runs Windows/Linux SITL binaries) and firmware flashing
  (Setup firmware step) and the Plugins page's start buttons (no child processes);
  show a short "Android'de yok / masaüstünde kullanın" note instead.
- Connection bar: serial port list stays (empty on Android); default link text
  `udp:0.0.0.0:14550` so a Wi-Fi telemetry module or another PC's share (081) works.
- Touch: on Android set `style.spacing.interact_size.y >= 44.0` and slightly larger
  default text via the existing theme hook; landscape only.
- No `std::process::Command` reached on Android (URL opening: skip with a toast).

## 5. Android project: `android/` (Gradle, no Java/Kotlin sources)
- `android/settings.gradle.kts`, `android/build.gradle.kts`, `android/gradle.properties`,
  `android/app/build.gradle.kts`: AGP 8.x compatible with Gradle 8.13, namespace and
  applicationId `org.lunaruav.gcs`, minSdk 26, targetSdk/compileSdk 35, ABI arm64-v8a
  only, `jniLibs` from `app/src/main/jniLibs`, debug signing default.
- `android/app/src/main/AndroidManifest.xml`: `android:hasCode="false"`,
  `android.app.NativeActivity` with `meta-data android.app.lib_name = "lunar_gcs"`,
  `screenOrientation="sensorLandscape"`, configChanges
  `orientation|screenSize|screenLayout|keyboardHidden|keyboard|density|uiMode`,
  permissions INTERNET, ACCESS_NETWORK_STATE, ACCESS_WIFI_STATE,
  CHANGE_WIFI_MULTICAST_STATE, WAKE_LOCK; app label "Lunar GCS"; icon from
  `crates/lunar-gcs/assets/icon-256.png` copied to `res/mipmap-xxxhdpi/ic_launcher.png`
  (Claude copies the binary; you only reference `@mipmap/ic_launcher`).
- `scripts/android/build-apk.ps1`: sets ANDROID_HOME/ANDROID_NDK_HOME from
  `$env:LOCALAPPDATA\Android\Sdk` (newest ndk folder) if unset, runs
  `cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --release -p lunar-gcs --lib`,
  then `android\gradlew.bat -p android assembleDebug`, prints the APK path.
  Claude creates the Gradle wrapper files; do not write `gradlew*` or the wrapper jar.
- `.gitignore`: `android/.gradle/`, `android/app/build/`, `android/build/`,
  `android/app/src/main/jniLibs/`, `android/local.properties`.
- `docs/ANDROID.md`: how to build, install (`adb install -r`), connect (UDP 14550 /
  another PC's share 14551), what is missing on Android (USB OTG -> 10b, file picker,
  SITL, firmware, plugins).

## Files allowed
Everything listed above, plus `crates/lunar-gcs/src/app.rs`, `widgets/mod.rs`,
`pages/{setup,plugins,simulation,settings}.rs` for the cfg-gating, `theme.rs`,
`i18n/{mod,tr,en}.rs`, `crates/lunar-core/src/lib.rs`, the `Cargo.toml` files of
`lunar-gcs`/`lunar-core` (no new crates except feature flags). Nothing else.

## Acceptance
- Desktop unchanged: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` pass; desktop exe name and data folders unchanged.
- Claude checks: `cargo ndk -t arm64-v8a check -p lunar-gcs` and the APK build; the APK
  starts on an emulator and connects to SITL over TCP/UDP.
