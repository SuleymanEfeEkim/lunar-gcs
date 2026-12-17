# Lunar GCS on Android

Lunar GCS compiles directly to a native Android library (`liblunar_gcs.so`) using `eframe` with `android-native-activity`, plus a minimal `LunarActivity` Java bridge (`android/app/src/main/java/org/lunaruav/gcs/LunarActivity.java`) for USB OTG serial ports and Android `TextToSpeech`.

## Prerequisites

1. Rust toolchain + Android target:
   ```powershell
   rustup target add aarch64-linux-android
   cargo install cargo-ndk
   ```
2. Android SDK (`compileSdk = 35`, `minSdk = 26`), Android NDK, and JDK 17+.
   - Set `ANDROID_HOME` (and optionally `ANDROID_NDK_HOME`; the build script auto-detects `$ANDROID_HOME/ndk/<latest>` if unset).
3. Gradle wrapper (`android/gradlew.bat`) or `gradle` 8.13+ on `PATH`.

## Building the APK

From the repository root on Windows PowerShell:

```powershell
.\scripts\android\build-apk.ps1
```

Options:
- `-Profile debug` builds a debug `.so` and `assembleDebug` APK (default is `release`, signed with the debug keystore for local installation).
- `-NativeOnly` builds only `android/app/src/main/jniLibs/arm64-v8a/liblunar_gcs.so` without invoking Gradle.

Install to a connected device over ADB:

```powershell
adb install -r android\app\build\outputs\apk\release\app-release.apk
```

View runtime logs:

```powershell
adb logcat -s LunarGCS:V RustStdoutStderr:V *:S
```

## Connecting to a Vehicle

- The top connection bar defaults to `udp:0.0.0.0:14550` on first launch.
- Connect your tablet/phone to the vehicle telemetry Wi-Fi hotspot or companion computer network:
  - **UDP listen (`udp`)**: leave `0.0.0.0:14550` and click Connect when the telemetry bridge sends MAVLink to port 14550.
  - **UDP client (`udpout`)** or **TCP (`tcp`)**: select from the port selector and enter `<host>:<port>`.

## USB ile bağlanma (OTG) / Connecting over USB (OTG)

- **TR:** Uçuş kontrolcüsünü (CubePilot, Pixhawk, ArduPilot, Holybro) veya SiK telemetri radyosunu USB OTG kablosuyla bağladığınızda port üst bağlantı çubuğunda otomatik olarak görünür (`Otomatik` seçiliyse doğrudan seçilir). İlk bağlantıda Android USB izin penceresi açılır; izni onayladıktan sonra **Bağlan**'a tekrar basın.
- **EN:** When you plug a flight controller (CubePilot, Pixhawk, ArduPilot, Holybro) or SiK telemetry radio in over a USB OTG cable, it appears in the top connection bar (and is picked automatically when **Auto** is selected). On first connection Android prompts for USB permission; grant it and tap **Connect** again.

## Sesli uyarılar / Voice Alerts

- **TR:** Kritik uyarılar ve konuşma bildirimleri Android'in dahili `TextToSpeech` motorunu kullanır (uygulama diline göre Türkçe `tr-TR` veya İngilizce `en-US`). Türkçe sesli uyarılar için cihazınızda Android metin okuma (TTS) Türkçe ses paketinin yüklü olması gerekir.
- **EN:** Critical alerts and spoken announcements use Android's built-in `TextToSpeech` engine (`tr-TR` or `en-US` matching the app language). Ensure the corresponding language voice data is installed in Android's TTS settings.

## Storage & File Import / Export

- App data (`settings.json`, `users.json`, `layouts.json`, `keys/`, `tlogs/`, `logs/`, `map_cache/`, `offline_tiles/`) lives inside Android's app-private data directory (`internal_data_path()/lunaruav`, falling back to `external_data_path()/lunaruav`).
- Export actions (mission `.plan`, parameter `.param`, layout `.json`, message logs `.txt`, MAVFTP downloads) automatically save into `<data_dir>/exports/<filename>` and display the saved path.
- Interactive OS file pickers are not yet available on Android; place files to import in `<data_dir>/exports/`.

## Desktop-Only Features Disabled on Android

Android sandboxes child process execution and direct USB bootloader access. The following features show `"Android'de yok / masaüstünde kullanın"` on Android:
- **Simülasyon (SITL)** page
- **Kurulum → Firmware** bootloader/USB firmware flashing step
- **Eklentiler** local plugin process **Başlat** buttons
- External browser launch from release notes modal
