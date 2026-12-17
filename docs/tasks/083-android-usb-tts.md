# 083 — Android step 10b: USB OTG serial (flight controller by cable) + voice alerts

Read `AGENTS.md` first. Android today (082) connects over Wi-Fi only and speech is off
(the `tts` crate's JNI_OnLoad panics). This task adds a small **Java** bridge
(`LunarActivity extends NativeActivity`) for two things only: USB serial via
`usb-serial-for-android` (MIT) and Android `TextToSpeech`. Rust talks to it over JNI.
Desktop behaviour must not change at all.

Claude cannot run Gradle or the Android build from your session: write the code so it
compiles; Claude builds the APK and reviews afterwards. Keep it small and boring.

## 1. Core hook: `crates/lunar-core/src/link/external_serial.rs` (new, unit-tested)
Platform-neutral; no Android code in lunar-core.
```rust
pub struct ExternalPortInfo { pub name: String, pub vid: Option<u16>, pub pid: Option<u16>,
                              pub manufacturer: Option<String>, pub product: Option<String> }
pub trait ExternalSerialPort: Send + Sync {
    /// Blocking read, waits at most `timeout`. Ok(0) = nothing arrived (NOT end of file).
    fn read(&self, buf: &mut [u8], timeout: Duration) -> std::io::Result<usize>;
    fn write_all(&self, data: &[u8]) -> std::io::Result<()>;
    fn close(&self);
}
pub trait ExternalSerialProvider: Send + Sync {
    fn list_ports(&self) -> Vec<ExternalPortInfo>;
    fn open(&self, port: &str, baud: u32) -> Result<Arc<dyn ExternalSerialPort>, String>;
}
pub fn set_external_serial_provider(p: Arc<dyn ExternalSerialProvider>) -> bool; // OnceLock, 2nd call false
pub fn external_serial_provider() -> Option<Arc<dyn ExternalSerialProvider>>;
```
- An async adapter `ExternalSerialStream` implementing `AsyncRead + AsyncWrite + Unpin + Send`:
  - one `std::thread` reader: loop `port.read(buf, 100 ms)`; non-empty chunk →
    `tokio::sync::mpsc::Sender<Vec<u8>>::blocking_send`; stops when the receiver is dropped
    or on an I/O error (then the stream reports the error / EOF to the link, which closes it).
  - one `std::thread` writer: receives `Vec<u8>` from an unbounded std/tokio channel and
    calls `write_all`; stops when the sender is dropped, then calls `port.close()`.
  - `poll_read` drains the mpsc (keep leftover bytes of a chunk), `poll_write` queues the
    whole buffer and returns its length, `poll_flush`/`poll_shutdown` → Ready(Ok).
  - Dropping the stream must stop both threads within ~200 ms and call `close()` once.
- `transport.rs`, `LinkConfig::Serial` branch: if `external_serial_provider()` is Some,
  `open(port, baud)` (error → `LinkError::Serial(format!("{port}: {e}"))`) and pass an
  `ExternalSerialStream` to the existing `spawn_stream(.., true)`; otherwise today's
  tokio_serial code, unchanged.
- `usb_ids::list_serial_ports()`: if a provider is set, also map its `list_ports()` into
  `SerialPortDescriptor` with the same `classify_port` / `identify_autopilot` /
  `format_port_label` logic (so a Cube shows as an autopilot and auto-detect picks it).
- Tests (run on desktop): a fake provider with an in-memory loopback port → `Link::open`
  over `serial:fake0:115200`, send a HEARTBEAT, receive it back; dropping the link calls
  `close()` exactly once; a `read` error closes the link; provider list ports appear in
  `list_serial_ports()` classified by vid/pid. Because the provider is a process-wide
  OnceLock, put all provider tests in ONE `#[test]` function (or a dedicated integration
  test file) so they don't race.

## 2. Speech hook: `crates/lunar-app/src/sound.rs`
- `pub fn set_speech_backend(f: Box<dyn Fn(&str, &str) -> Result<(), String> + Send + Sync>) -> bool`
  (OnceLock; args: text, BCP-47 language tag `"tr-TR"` or `"en-US"` from
  `lunar_core::lang::is_english()`).
- The Android `speech::Tts` stub: `default()` is Ok only if a backend is registered;
  `speak(text, _)` calls it. Desktop `tts` path unchanged.
- `session.rs` `is_usb` check: also treat ports starting with `/dev/bus/usb/` as USB.

## 3. Android JNI side: `crates/lunar-gcs/src/android_bridge.rs` (new, `cfg(target_os = "android")`)
- New deps, Android target only (`[target.'cfg(target_os = "android")'.dependencies]` in
  `crates/lunar-gcs/Cargo.toml`): `jni = "0.21"` and `ndk-context = "0.1"` (both MIT/Apache).
- Get the VM and the activity from `ndk_context::android_context()`
  (`JavaVM::from_raw(ctx.vm().cast())`, activity = `ctx.context()` → make one
  `GlobalRef`). Call **instance methods on the activity object** (never `FindClass` for
  app classes from native threads; the system class loader can't see them).
- Every JNI call: attach the current thread (`attach_current_thread_permanently` in the
  pump threads, `attach_current_thread` elsewhere); on any `Err`, if
  `env.exception_check()` then `exception_describe()` + `exception_clear()`; never panic,
  never `unwrap`/`expect`.
- `AndroidUsbProvider: ExternalSerialProvider` → Java methods below. `list_ports` parses
  the JSON with `serde_json` (already a workspace dep).
- `register_android_bridges()` called from `android_main` in `lib.rs` **before**
  `run_native`: registers the provider and the speech backend (`speak(text, lang)`).

## 4. Java bridge: `android/app/src/main/java/org/lunaruav/gcs/LunarActivity.java` (new)
`public class LunarActivity extends android.app.NativeActivity`, Java 11, no Kotlin.
Methods (all thread-safe, never throw to native code: catch `Exception`, return error values):
- `String usbListJson()` → `[{"name":dev.getDeviceName(),"vid":..,"pid":..,"manufacturer":..,"product":..}]`
  for every attached USB device that has a serial driver (see probing).
- `int usbOpen(String name, int baud)` → handle > 0; `-1` not found, `-2` permission
  requested (call `UsbManager.requestPermission` with a `PendingIntent.getBroadcast(this, 0,
  new Intent("org.lunaruav.gcs.USB_PERMISSION").setPackage(getPackageName()),
  PendingIntent.FLAG_MUTABLE)`; the user taps Connect again after allowing), `-3` no
  driver, `-4` open failed. `String usbLastError()` returns the last message. Rust maps
  them to clear Turkish/English errors (`-2`: "USB izni istendi; izin verip tekrar Bağlan'a basın").
- Probing: `UsbSerialProber.getDefaultProber().probeDevice(d)`; if null and the device has
  a CDC interface (class 2 or 10), use `new CdcAcmSerialDriver(d)` (ArduPilot boards, Cube,
  Holybro are CDC ACM). Open the first port, `setParameters(baud, 8, STOPBITS_1, PARITY_NONE)`,
  `setDTR(true)`, `setRTS(true)`.
- `byte[] usbRead(int h, int timeoutMs)` → bytes (empty array on timeout), `null` on error
  or closed handle. `int usbWrite(int h, byte[] data, int timeoutMs)` → `data.length` or `-1`.
  `void usbClose(int h)`. Handles in a `ConcurrentHashMap<Integer, UsbSerialPort>`.
- `boolean speak(String text, String langTag)`: one `TextToSpeech` created in `onCreate`,
  `setLanguage(Locale.forLanguageTag(langTag))`, `QUEUE_ADD`; returns false until the
  engine reports `SUCCESS`. `onDestroy` shuts it down and closes all USB ports.
- `AndroidManifest.xml`: `android:hasCode="true"`, activity `android:name=".LunarActivity"`
  (keep the `android.app.lib_name` meta-data, theme, orientation), add
  `<uses-feature android:name="android.hardware.usb.host" android:required="false"/>`,
  intent-filter `android.hardware.usb.action.USB_DEVICE_ATTACHED` + meta-data
  `android.hardware.usb.action.USB_DEVICE_ATTACHED` → `@xml/device_filter`.
- `android/app/src/main/res/xml/device_filter.xml` (new): vendor-ids (decimal) for
  CubePilot 0x2DAE, 3DR/Pixhawk 0x26AC, ArduPilot 0x1209, Holybro 0x3162, FTDI 0x0403,
  Silicon Labs CP210x 0x10C4 (SiK radios), WCH CH34x 0x1A86, mRo 0x1FC9 is NOT needed.
- Gradle: `settings.gradle.kts` add `maven { url = uri("https://jitpack.io") }` to
  `dependencyResolutionManagement.repositories`; `app/build.gradle.kts` add
  `implementation("com.github.mik3y:usb-serial-for-android:3.8.1")` and
  `compileOptions { sourceCompatibility = JavaVersion.VERSION_11; targetCompatibility = JavaVersion.VERSION_11 }`.
- `docs/ANDROID.md`: short section "USB ile bağlanma (OTG)" + "Sesli uyarılar" (TR and EN).

## Files you may touch (nothing else)
`crates/lunar-core/src/link/{external_serial.rs,mod.rs,transport.rs,usb_ids.rs}`,
`crates/lunar-core/tests/external_serial.rs` (if you use an integration test),
`crates/lunar-app/src/{sound.rs,session.rs}`, `crates/lunar-gcs/{Cargo.toml,src/lib.rs,src/android_bridge.rs}`,
`Cargo.lock`, `android/settings.gradle.kts`, `android/app/build.gradle.kts`,
`android/app/src/main/AndroidManifest.xml`, `android/app/src/main/java/org/lunaruav/gcs/LunarActivity.java`,
`android/app/src/main/res/xml/device_filter.xml`, `docs/ANDROID.md`.

## Rules
- No `unwrap()`/`expect()` in library code (tests are fine). `thiserror` + `tracing`.
- No new crates except `jni` and `ndk-context` (Android target only).
- The link security path is unchanged: signing, foreign-GCS/jamming detection and the
  raw tap all sit above the byte stream, so the new stream must only move bytes.
- No fake data: if USB is unavailable, the port list is simply empty.

## Done when
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace` pass on Windows, with the new loopback tests.
- (Claude) `cargo ndk -t arm64-v8a clippy -p lunar-gcs -p lunar-app -- -D warnings` clean,
  APK builds, `LunarActivity` is in `classes.dex`, manifest has the USB filter.
- (User, phone + Cube by OTG cable) the Cube appears in the port list, Connect works,
  telemetry flows; Turkish voice alerts are heard.
