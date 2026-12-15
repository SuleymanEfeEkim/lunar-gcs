<div align="center">

# 🌙 Lunar GCS

**ArduCopter için güvenlik öncelikli, saf Rust yer kontrol istasyonu · Security-first, pure Rust ground control station for ArduCopter**

[🇹🇷 Türkçe](#turkce) · [🇬🇧 English](#english)

<p>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-orange.svg" alt="License: GPL-3.0-or-later"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-1.90%2B-dea584.svg?logo=rust" alt="Rust 1.90+"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-0078d4.svg" alt="Platform: Windows | Linux">
  <img src="https://img.shields.io/badge/autopilot-ArduPilot%20Copter-1f6feb.svg" alt="ArduPilot Copter">
  <img src="https://img.shields.io/badge/status-alpha%20(v0.1.0)-fbbf24.svg" alt="Status: Alpha">
</p>

<img src="docs/media/tour.gif" alt="Lunar GCS Tour" width="900">

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/media/fly-dark.png" alt="Lunar GCS Dark Theme"><br>
      <sub><b>Koyu Tema · Dark Theme</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/media/fly-light.png" alt="Lunar GCS Light Theme"><br>
      <sub><b>Açık Tema · Light Theme</b></sub>
    </td>
  </tr>
</table>

</div>

---

<a id="turkce"></a>

## 🇹🇷 Türkçe

**Lunar GCS**, ArduPilot (ArduCopter) tabanlı insansız hava araçları için **saf Rust** (`tokio` + `mavlink` + `egui`/`eframe` + `walkers`) ile geliştirilen, web motoru (Electron/WebView2) içermeyen, güvenlik öncelikli bir yer kontrol istasyonudur. QGroundControl'ün uçuş ekranı ergonomisini Mission Planner düzeyinde kurulum, kalibrasyon ve parametre araçlarıyla birleştirir.

> [!NOTE]
> Proje şu anda **alfa (v0.1.0)** aşamasındadır. Arayüz hiçbir zaman sahte telemetri veya sahte onay göstermez; ekrandaki her onay araçtan gelen gerçek bir MAVLink mesajına (`COMMAND_ACK`, `MISSION_ACK`, `PARAM_VALUE`, `STATUSTEXT`) dayanır.

### Özellikler

#### 🛰️ Uçuş Ekranı (`Fly`)
- **Özelleştirilebilir widget panosu:** Düzenleme modunda 8 px ızgaraya oturan sürükle-bırak ve boyutlandırma desteği; Yapay Ufuk, Pusula, Uçuş Göstergesi, Sistem Sağlığı, Mesajlar, Video ve görev/test kartları; **Varsayılan** ve **Test uçuşu** gibi düzen profilleri (`~/.lunaruav/layouts.json` dışa/içe aktarım).
- **Canlı harita (`walkers`):** Esri World Imagery uydu ve OpenStreetMap sokak katmanları, çevrimdışı disk önbelleği, araç izi, home noktası ve sağ tık ile **"Buraya git"** (`GUIDED`).
- **Uçuş göstergeleri ve eylem şeridi:** Vektörel PFD (yapay ufuk), home yönlü pusula, hızlı araç kartı (Arm / Disarm, Kalkış, İniş, RTL, Görev başlat, Duraklat / `BRAKE`) ve açıklamalı mod menüsü.
- **Kamera akışı:** `lunar-video` + `openh264` ile UDP/RTP veya RTSP H.264 küçük pencere (PiP) görüntüsü; tek tıkla harita ile yer değiştirir.
- **Tema ve pencere:** Çerçevesiz pencere, koyu ve açık tema arasında yumuşak geçiş animasyonu; `1024×600` ekranlarda kaydırmadan sığan duyarlı düzen.

<details>
<summary>📷 Uçuş ekranı ve tema geçişi görselleri</summary>

| Uçuş (Koyu) | Tema Geçişi |
|---|---|
| ![Uçuş ekranı koyu tema](docs/media/fly-dark.png) | ![Tema geçiş animasyonu](docs/media/theme-switch.gif) |

</details>

#### 🗺️ Görev Planlama (`Plan`)
- **Görev, Coğrafi Çit ve Rally:** Harita üzerinden waypoint, kalkış, loiter, iniş, RTL, çokgen/daire geofence (dahil/hariç) ve rally noktaları oluşturma.
- **MAVLink görev protokolü:** Araca yükleme, araçtan indirme ve temizleme (`MISSION_ITEM_INT` / `MISSION_ACK`); araçtaki kayıtlı görev ile taslağın ayrı izlenmesi.
- **QGC `.plan` uyumluluğu:** QGroundControl `.plan` (JSON) dosyalarını içe ve dışa aktarma.
- **Yükleme öncesi doğrulama:** Uzak waypoint (>2 km) ve home noktasını kapsamayan geofence uyarıları/engelleri.

<details>
<summary>📷 Görev planlama ekranı</summary>

![Görev planlama ekranı](docs/media/plan-dark.png)

</details>

#### 🛠️ Görselli Kurulum Sihirbazı (`Setup`)
11 adımlı, canlı duruma tepki veren vektörel çizimlerle desteklenmiş kurulum sihirbazı:
1. **Firmware:** USB üzerinden kart algılama, ArduPilot sürüm listesi veya yerel `.apj` dosyası ile bootloader yükleme *(yalnızca sahte bootloader ile test edildi; gerçek otopilot kartında donanım testi bekliyor)*.
2. **Çerçeve:** `FRAME_CLASS` / `FRAME_TYPE` görselli seçimi.
3. **İvmeölçer:** 6 yönlü rehberli kalibrasyon (`ACCELCAL_VEHICLE_POS`).
4. **Seviye ve Sensörler:** Yatay seviye, gyro ve barometre kalibrasyonları.
5. **Pusula:** Araç üstü kalibrasyon (`MAG_CAL_PROGRESS` / `MAG_CAL_REPORT`).
6. **Kumanda (RC):** Canlı `RC_CHANNELS` çubukları, min/max/trim kaydı, kanal ters çevirme ve `RCMAP`.
7. **Uçuş Modları:** `FLTMODE_CH` ve `FLTMODE1..6` seçimi, canlı aktif slot göstergesi.
8. **Güç ve Batarya:** `BATT_MONITOR`, kapasite ve ölçülen gerilimden çarpan hesabı.
9. **Failsafe ve Coğrafi Çit:** Gaz/RC, GCS, batarya ve geofence failsafe ayarları.
10. **Motor Testi:** Güvenlik sınırlı `MAV_CMD_DO_MOTOR_TEST` (zorunlu pervane sökülü onayı ile).
11. **ESC Kalibrasyonu:** Adım adım yönlendirme (zorunlu pervane sökülü onayı ile).

<details>
<summary>📷 Kurulum sihirbazı (koyu ve açık tema)</summary>

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/media/setup-dark.png" alt="Kurulum ekranı koyu"><br>
      <sub>Koyu tema</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/media/setup-light.png" alt="Kurulum ekranı açık"><br>
      <sub>Açık tema</sub>
    </td>
  </tr>
</table>

</details>

#### 🎛️ Parametreler (`Parameters`)
- **Tam parametre ve metadata:** Gömülü ArduPilot Copter parametre tanımları (`apm.pdef.xml`) ile açıklama, birim, aralık, seçenek listesi, bitmask ve yeniden başlatma uyarısı.
- **Hızlı filtreleme ve düzenleme:** Arama, grup ağacı, `Tümü / Değişenler / Standart / Gelişmiş / Korumalı` filtreleri, favoriler, bekleyen değişiklik çubuğu ve `PARAM_VALUE` ile doğrulamalı yazma.
- **`.param` karşılaştırma:** `.param` dosyası kaydetme, yükleme ve fark (diff) penceresi.
- **Korumalı parametreler:** `FS_`, `FENCE_`, `ARMING_`, `BATT_FS_`, `INS_`, `COMPASS_`, `MOT_` gibi kritik ön ekler için ek onay; üstte failsafe ön kontrol bandı.

<details>
<summary>📷 Parametreler ekranı</summary>

![Parametreler ekranı](docs/media/params-dark.png)

</details>

#### 📈 Analiz (`Analysis`)
- **MAVLink Mesaj İnceleyici:** Gelen mesajların Hz hızı, kıvılcım çizgileri (sparkline), gecikme/bayatlık durumu ve alan bazlı ayrıntı görünümü.
- **Canlı Grafik (`egui_plot`):** İrtifa, yer hızı, tırmanma hızı, roll, pitch, batarya gerilimi ve paket kaybı yüzdesinin gerçek zamanlı çoklu çizimi.
- **DataFlash Log İndirme:** Araç üzerindeki log listesini görüntüleme ve indirme.

<details>
<summary>📷 Analiz ekranı</summary>

![Analiz ekranı](docs/media/analysis-dark.png)

</details>

#### 🛡️ Güvenlik (`Security`)
- **MAVLink 2 imzalama:** Anahtarlar `~/.lunaruav/keys` altında saklanır, arayüzde yalnızca SHA-256 parmak izi gösterilir; `SETUP_SIGNING` anahtar yüklemesi yalnızca USB seri bağlantıda varsayılan olarak izinlendirilir (`lunar-cli` ve Ayarlar → İmza Anahtarları).
- **Yabancı GCS ve komut tespiti (`security::monitor`):** Güvenilmeyen `sysid` kaynaklarından gelen `HEARTBEAT` (`ForeignGcs`) ve yetkisiz komutlar (`ForeignCommand`) ile beklenmeyen mod değişimleri (`ModeChanged`) anında raporlanır. *(Not: GCS tarafı izleme aktif; ArduPilot Lua / Lunar Agent tabanlı araç içi mod bekçisi yol haritasındadır.)*
- **Jamming ve link bozulması tespiti:** Yuvarlanan 5 saniyelik pencerede paket kaybı sıçramaları (`LinkDegraded` / `LinkRecovered`) ve telemetri modemlerinin `RADIO_STATUS` mesajlarındaki düşük SNR marjı / ani RSSI düşüşleri (`RadioInterference`) izlenir.
- **Arm kapısı ve failsafe ön kontrolü (`arm_gate` + `failsafe_issues`):** İmzasız link, doğrulanmamış araç heartbeat'i, MAVLink 1 paketi, aktif yabancı GCS, bozulmuş link, yüklenmemiş parametreler veya kapalı failsafe (`FS_THR_ENABLE`, `FS_GCS_ENABLE`, `BATT_FS_*`, `FS_EKF_ACTION`, `ARMING_CHECK`/`ARMING_SKIPCHK`) durumlarında arm engellenir.
- **Kritik eylem koruması ve roller:** Arm, motor testi, ESC kalibrasyonu ve korumalı parametre yazımlarında pervane/güvenlik uyarılı onay penceresi; isteğe bağlı Argon2 şifreli kullanıcı girişi (`Seyirci` / `Moderatör` / `Yönetici`).

#### 🧩 Eklentiler ve Uzaktan Erişim (`Plugins` & `lunar-remote`)
- **Süreç yalıtımlı eklentiler:** Eklentiler ayrı işletim sistemi süreçleri olarak `stdin`/`stdout` üzerinden JSON-RPC 2.0 ile konuşur (`lunar-plugin-host`, `lunar-plugin-sdk`, örnekler: `plugins/ornek-a`, `plugins/ornek-b`). Bir eklenti çöktüğünde GCS ayakta kalır ve host eklentiyi yeniden başlatabilir.
- **İzin ve bağımlılık çözücü:** SemVer aralıkları, yetenek (`capability`) tabanlı bağımlılıklar, döngü tespiti ve topolojik başlatma/kapatma sırası. Eklentiler `failsafe`, `geofence`, `arming` ve kalibrasyon parametrelerine asla yazamaz. *(Özel eklenti UI panelleri ve drone tarafı Lunar Agent sonraki aşamalardadır.)*
- **Yerleşik Uzaktan Erişim (`lunar-remote`):** Hotspot veya yerel ağ üzerindeki cihazların WebSocket (`0.0.0.0:8640`, `/ws`) üzerinden kullanıcı adı/şifre ile bağlanıp rolüne göre telemetri izlemesini ve yetkili komutları göndermesini sağlar. *(WebSocket sunucusu ve protokolü hazır; tarayıcı/WASM istemcisi geliştirme aşamasındadır.)*

#### 🧪 Yerleşik Simülasyon (`Simulation`)
- **Tek tıkla ArduPilot SITL:** Resmi `ArduCopter` SITL ikililerini önbelleğe indirir, gizli pencerede başlatır ve GCS'yi otomatik olarak bağlar (`Quad +/X`, `Hexa`, `Octa`, `Heli`; `Plane` ve `Rover` *yakında*).
- **Haritadan konum seçimi ve ağ paylaşımı:** Harita üzerinden başlangıç konumu (TEKNOFEST alanı hazır seçimi dahil), hız çarpanı (`1x` / `2x` / `5x`), örnek başına EEPROM sıfırlama, canlı 200 satırlık log çıktısı ve takım arkadaşlarının aynı SITL'e bağlanabilmesi için isteğe bağlı **LAN UDP yönlendiricisi** (`0.0.0.0:14550`).

#### 🌐 Çoklu Dil (`i18n`)
- **Türkçe / English:** **Ayarlar → Genel → Dil / Language** üzerinden yeniden başlatma gerektirmeden anlık dil değişimi mevcuttur. *(Bölüm 1 tamamlandı: üst çubuk, gezinme, bağlantı çubuğu, KPI şeridi ve açılır pencereler, uyarı çubuğu, onay pencereleri, mesajlar çekmecesi, mod menüsü, giriş ekranı ve tüm Ayarlar sayfası çevrilmiştir; diğer alt sayfalar sonraki güncellemelerde eklenecektir.)*

---

### Hızlı Başlangıç

#### Kurulum paketi ile (Windows)
- Hazır Windows kurulum dosyası (`.exe`) yayınlandığında **GitHub Releases** üzerinden indirilebilir.
- Kendi Windows kurulum paketinizi (`dist/LunarGCS-<sürüm>-setup.exe`, isteğe bağlı USB sürücü kurulumu ile) derlemek için [installer/windows/README.md](installer/windows/README.md) ve [scripts/build-installer.ps1](scripts/build-installer.ps1) dosyalarına bakın.

#### Kaynak koddan derleme
**Gereksinimler:**
- **Rust 1.90+** (Windows'ta MSVC hedefi; Linux'ta gereken sistem paketleri için [ci.yml](.github/workflows/ci.yml) dosyasına bakın)
- **Ekran:** En az `1024×600` çözünürlük (tüm ekranlar ve paneller bu boyuta göre tasarlanmıştır)
- **İsteğe bağlı:** Sistem `PATH` üzerinde `ffmpeg` (canlı video akışı için gerektiğinde)

```bash
# Masaüstü uygulamasını derle ve başlat
cargo run --release -p lunar-gcs

# Bu çalıştırma için dil / tema / bağlantı seçimi (ayarları değiştirmez)
cargo run --release -p lunar-gcs -- --lang en --theme light --connect tcp:127.0.0.1:5760

# Komut satırı aracını çalıştır (örnek: UDP 14550 dinle)
cargo run -p lunar-cli -- udp:0.0.0.0:14550
```

#### SITL ile bağlanma
1. Uygulama içindeki **Simülasyon** sekmesinden ArduCopter SITL'i tek tıkla indirip başlatabilirsiniz (otomatik bağlanır), **veya**
2. Harici bir ArduPilot SITL örneği çalıştırıp üst çubuktan `tcp:127.0.0.1:5760` veya `udp:0.0.0.0:14550` adresine bağlanabilirsiniz. Ayrıntılar için [docs/SITL.md](docs/SITL.md) dosyasına bakın.

---

### Mimari

```mermaid
flowchart LR
    V["ArduPilot / SITL<br/>(USB · UDP · TCP)"] <-->|"MAVLink v2 + İmza"| CORE["lunar-core<br/>link · security · vehicle<br/>command · params · mission · logs"]
    CORE --> APP["lunar-app<br/>session · telemetry · health<br/>alerts · auth · layout · sim"]
    FW["lunar-firmware<br/>.apj · bootloader"] --> APP
    PH["lunar-plugin-host<br/>JSON-RPC 2.0 · resolver"] <-->|"stdin/stdout"| PLG["Harici Eklentiler<br/>(lunar-plugin-sdk)"]
    APP <--> PH
    APP <--> REM["lunar-remote<br/>axum WebSocket :8640"]
    VID["lunar-video<br/>RTSP / RTP H.264"] --> GCS["lunar-gcs<br/>egui / eframe · walkers · egui_plot"]
    APP --> GCS
    CORE --> CLI["lunar-cli<br/>headless CLI"]
```

---

### Güvenlik Bildirimi

> [!WARNING]
> Gerçek bir hava aracı üzerinde işlem yapmadan önce **pervaneleri mutlaka sökün**. Motor testi, ESC kalibrasyonu ve arm işlemleri onay penceresi ile korunur; ancak fiziksel güvenlik pilotun sorumluluğundadır.
> - Lunar GCS **hiçbir zaman sahte veri veya sahte onay üretmez**; veri yoksa *"Veri yok"* gösterilir.
> - Her özellik gerçek uçuştan önce **ArduPilot SITL** üzerinde doğrulanır.

### Yol Haritası Özeti
- **Tamamlanan çekirdek ve arayüz:** MAVLink v2 bağlantı katmanı, imzalama ve güvenlik izleyicisi, saf Rust `egui` arayüzü, özelleştirilebilir Uçuş panosu, Plan (`.plan`/geofence/rally), 11 adımlı görselli Kurulum, Parametreler (`apm.pdef.xml`), Analiz, yerleşik SITL + LAN paylaşımı, süreç yalıtımlı eklenti altyapısı, LAN WebSocket sunucusu, Windows kurulum betiği ve Türkçe/İngilizce altyapısı (Bölüm 1).
- **Sıradaki adımlar:** Gerçek otopilot donanımıyla (Cube/Pixhawk) USB firmware & sensör testleri, diğer sayfalar için i18n devamı, tarayıcı (WASM) uzaktan erişim istemcisi, drone tarafı **Lunar Agent** ve ArduPilot Lua mod bekçisi. Ayrıntılar: [docs/ROADMAP.md](docs/ROADMAP.md), [docs/SPEC.md](docs/SPEC.md).

### Katkıda Bulunma
Katkı kuralları ve mimari ilkeler için [AGENTS.md](AGENTS.md) ve [docs/SPEC.md](docs/SPEC.md) belgelerini inceleyin:
- Çekirdek kütüphane kodunda (testler hariç) `unwrap()` / `expect()` kullanılmaz; hatalar `thiserror`, kayıtlar `tracing` ile yönetilir.
- Mission Planner veya QGroundControl kaynak kodundan kopyalama yapılmaz (lisans uyumu); yalnızca açık protokol ve davranışlar referans alınır.
- Yeni bağımlılıkların lisansı kontrol edilir; değişiklikler önce `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` ve SITL ile doğrulanır.

### Lisans ve Teşekkür
- **Lisans:** [GNU General Public License v3.0 or later (GPL-3.0-or-later)](LICENSE).
- **TEKNOFEST:** İlk saha hedefi TEKNOFEST insansız hava aracı yarışmalarıdır; bu projedeki güvenlik katmanı, gerçek yarışma ortamında yaşanan telemetri ele geçirme risklerine doğrudan yanıt olarak tasarlanmıştır.
- **Teşekkür ve üçüncü parti bileşenler:**
  - [ArduPilot](https://ardupilot.org/) (parametre tanımları `apm.pdef.xml` ve SITL)
  - [`rust-mavlink`](https://github.com/mavlink/rust-mavlink), [`egui` / `eframe`](https://github.com/emilk/egui), [`walkers`](https://github.com/podusowski/walkers), `egui_plot`, `axum`, `tokio`, `openh264`
  - **Yazı tipleri (SIL OFL 1.1):** IBM Plex Sans / Mono, Plus Jakarta Sans, JetBrains Mono (`crates/lunar-gcs/assets/fonts/`)
  - **İkonlar:** Phosphor Icons (`egui-phosphor`) · **Harita karoları:** Esri World Imagery, © OpenStreetMap katkıcıları, © OpenTopoMap

---

<a id="english"></a>

## 🇬🇧 English

**Lunar GCS** is a security-first ground control station for ArduPilot (ArduCopter) unmanned aerial vehicles, written in **pure Rust** (`tokio` + `mavlink` + `egui`/`eframe` + `walkers`) with zero web engine overhead. It pairs QGroundControl-style flight ergonomics with Mission Planner-grade setup, calibration, and parameter tooling.

> [!NOTE]
> The project is currently in **alpha (v0.1.0)**. The UI never fabricates telemetry or confirmations—every accepted status shown on screen comes from a real vehicle message (`COMMAND_ACK`, `MISSION_ACK`, `PARAM_VALUE`, `STATUSTEXT`).

### Features

#### 🛰️ Flight Screen (`Fly`)
- **Customizable widget dashboard:** Edit mode with an 8 px snap grid, drag & resize, addable cards (Attitude, Compass, Flight Values, System Health, Messages, Video, TEKNOFEST Mission, Test Flight Telemetry/Log), named layout profiles (Default, Test flight, etc.), and JSON import/export (`~/.lunaruav/layouts.json`).
- **Interactive map (`walkers`):** Esri World Imagery satellite and OpenStreetMap street layers, offline disk tile cache, vehicle trail, home marker, and right-click **"Go here"** (`GUIDED`).
- **Avionics & action card:** Vector Primary Flight Display (artificial horizon), compass with home bearing, quick vehicle card (Arm / Disarm, Takeoff, Land, RTL, Start Mission, Pause / `BRAKE`), and a documented flight-mode selector.
- **Camera stream:** UDP/RTP or RTSP H.264 Picture-in-Picture feed via `lunar-video` + `openh264`, swappable with the full map in one click.
- **Themes & layout:** Frameless window, animated dark/light theme switching, and responsive scrolling built to fit `1024×600` screens.

<details>
<summary>📷 Flight screen & theme transition previews</summary>

| Flight (Dark) | Theme Transition |
|---|---|
| ![Flight screen dark theme](docs/media/fly-dark.png) | ![Theme transition animation](docs/media/theme-switch.gif) |

</details>

#### 🗺️ Mission Planning (`Plan`)
- **Mission, Geofence & Rally:** Map-based editing for waypoints, takeoff, loiter, land, RTL, polygon/circle geofences (inclusion & exclusion), and rally points.
- **MAVLink mission protocol:** Upload, download, and clear (`MISSION_ITEM_INT` / `MISSION_ACK`) with explicit separation between the vehicle's active mission and the local draft.
- **QGC `.plan` compatibility:** Import and export standard QGroundControl `.plan` JSON files.
- **Pre-upload safety validation:** Blocks or warns on distant waypoints (>2 km) and geofences that do not enclose the home position.

<details>
<summary>📷 Mission planning preview</summary>

![Mission planning screen](docs/media/plan-dark.png)

</details>

#### 🛠️ Illustrated Setup Wizard (`Setup`)
An 11-step setup wizard paired with state-reactive vector illustrations:
1. **Firmware:** USB board detection and ArduPilot manifest / local `.apj` bootloader flashing *(verified against a mock bootloader; awaiting physical flight-controller hardware testing)*.
2. **Frame:** Visual `FRAME_CLASS` / `FRAME_TYPE` selection.
3. **Accelerometer:** 6-axis guided calibration (`ACCELCAL_VEHICLE_POS`).
4. **Level & Sensors:** Level horizon, gyro, and barometer calibrations.
5. **Compass:** Onboard calibration (`MAG_CAL_PROGRESS` / `MAG_CAL_REPORT`).
6. **Radio (RC):** Live `RC_CHANNELS` bars, min/max/trim capture, channel reversal, and `RCMAP`.
7. **Flight Modes:** `FLTMODE_CH` and `FLTMODE1..6` assignment with live active-slot indicator.
8. **Power & Battery:** `BATT_MONITOR`, capacity, and measured-voltage multiplier helper.
9. **Failsafe & Geofence:** Throttle/RC, GCS, battery, and fence failsafe settings.
10. **Motor Test:** Safety-capped `MAV_CMD_DO_MOTOR_TEST` with mandatory propeller-removal confirmation.
11. **ESC Calibration:** Guided sequence with mandatory propeller-removal confirmation.

<details>
<summary>📷 Setup wizard previews (dark & light themes)</summary>

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/media/setup-dark.png" alt="Setup screen dark"><br>
      <sub>Dark theme</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/media/setup-light.png" alt="Setup screen light"><br>
      <sub>Light theme</sub>
    </td>
  </tr>
</table>

</details>

#### 🎛️ Parameters (`Parameters`)
- **Full parameter list & metadata:** Embedded ArduPilot Copter definitions (`apm.pdef.xml`) with descriptions, units, ranges, value enums, bitmasks, and reboot-required indicators.
- **Fast filtering & editing:** Search, group sidebar, `All / Changed / Standard / Advanced / Protected` filters, favorites, sticky pending-changes review bar, and `PARAM_VALUE`-verified writes.
- **`.param` diffing:** Export, load, and compare `.param` files with a visual diff dialog.
- **Protected parameters & failsafe banner:** Critical confirmation required for protected prefixes (`FS_`, `FENCE_`, `ARMING_`, `BATT_FS_`, `INS_`, `COMPASS_`, `MOT_`, etc.) plus a pre-arm failsafe check bar.

<details>
<summary>📷 Parameters screen preview</summary>

![Parameters screen](docs/media/params-dark.png)

</details>

#### 📈 Analysis (`Analysis`)
- **MAVLink Inspector:** Master/detail view showing message Hz rates, sparklines, staleness state, and decoded fields.
- **Live Plot (`egui_plot`):** Real-time multi-series plotting for altitude, groundspeed, climb rate, roll, pitch, battery voltage, and packet loss percentage.
- **DataFlash Log Download:** Browse onboard vehicle logs and download them locally.

<details>
<summary>📷 Analysis screen preview</summary>

![Analysis screen](docs/media/analysis-dark.png)

</details>

#### 🛡️ Security (`Security`)
- **MAVLink 2 signing:** Keys are stored under `~/.lunaruav/keys` with only SHA-256 fingerprints shown in the UI; `SETUP_SIGNING` key installation requires a USB serial link by default (`lunar-cli` and Settings → Signing Keys).
- **Foreign GCS & command detection (`security::monitor`):** Flags `HEARTBEAT` traffic from untrusted `sysid` sources (`ForeignGcs`), unauthorized commands (`ForeignCommand`), and unexpected mode changes (`ModeChanged`). *(GCS-side detection is active; the onboard ArduPilot Lua / Lunar Agent mode guard is planned on the roadmap.)*
- **Jamming & link-degradation detection:** Tracks packet-loss spikes over a rolling 5 s window (`LinkDegraded` / `LinkRecovered`) and low SNR margins or sudden RSSI drops in `RADIO_STATUS` (`RadioInterference`).
- **Arm gate & failsafe pre-checks (`arm_gate` + `failsafe_issues`):** Blocks arming when the link is unsigned, vehicle heartbeat is unverified, MAVLink 1 is seen, a foreign GCS was recently active, the link is degraded, parameters are not loaded, or critical failsafes (`FS_THR_ENABLE`, `FS_GCS_ENABLE`, `BATT_FS_*`, `FS_EKF_ACTION`, `ARMING_CHECK`/`ARMING_SKIPCHK`) are disabled.
- **Safety confirmations & roles:** Confirm / slide-to-confirm dialogs with propeller warnings on hazardous actions; optional Argon2-hashed user authentication with roles (`Viewer`, `Moderator`, `Admin`).

#### 🧩 Plugins & Remote Access (`Plugins` & `lunar-remote`)
- **Process-isolated plugins:** Plugins run as separate OS child processes communicating via newline-delimited JSON-RPC 2.0 over `stdin`/`stdout` (`lunar-plugin-host`, `lunar-plugin-sdk`, examples: `plugins/ornek-a`, `plugins/ornek-b`). A plugin crash does not bring down the GCS.
- **Dependency & permission enforcement:** SemVer ranges, capability-based dependencies, cycle detection, and topological startup/shutdown. Plugins are unconditionally blocked from modifying protected failsafe, geofence, arming, or calibration parameters. *(Custom plugin UI panels and the companion-side Lunar Agent are planned for later stages.)*
- **Built-in LAN / Hotspot Remote Access (`lunar-remote`):** Starts an `axum` WebSocket server (`0.0.0.0:8640`, `/ws`) allowing devices on the same hotspot or LAN to authenticate and view live telemetry or issue role-authorized commands. *(The WebSocket server and protocol are implemented and tested; the browser WASM client is under development.)*

#### 🧪 Built-in Simulation (`Simulation`)
- **One-click ArduPilot SITL:** Downloads official `ArduCopter` SITL binaries to cache, launches in a hidden window, and connects the GCS automatically (`Quad +/X`, `Hexa`, `Octa`, `Heli`; `Plane` and `Rover` marked *coming soon*).
- **Map location picker & LAN sharing:** Interactive start-location picker on the map (including a TEKNOFEST preset), speedup (`1x` / `2x` / `5x`), per-instance EEPROM reset, live 200-line log tail, and an optional **LAN UDP forwarder** (`0.0.0.0:14550`) with copyable local IP chips so teammates can connect too.

#### 🌐 Multi-language UI (`i18n`)
- **Türkçe / English:** Instant language switching under **Settings → General → Dil / Language** without restarting. *(Part 1 is live: top bar, navigation, connection bar, KPI strip & popups, alert strip, confirm dialogs, messages drawer, mode menu, login screen, and the entire Settings page are translated; remaining inner pages will follow in upcoming parts.)*

---

### Quick Start

#### Windows Installer
- Prebuilt Windows setup executables (`.exe`) will be published under **GitHub Releases**.
- To build the Inno Setup 6 installer (`dist/LunarGCS-<version>-setup.exe`, with optional USB driver bundling), see [installer/windows/README.md](installer/windows/README.md) and [scripts/build-installer.ps1](scripts/build-installer.ps1).

#### Build from Source
**Requirements:**
- **Rust 1.90+** (MSVC toolchain on Windows; see [ci.yml](.github/workflows/ci.yml) for required Linux system packages)
- **Display:** Minimum `1024×600` resolution (all screens and panels fit `1024×600`)
- **Optional:** System `ffmpeg` on `PATH` when external video decoding is needed

```bash
# Build and launch the desktop GCS
cargo run --release -p lunar-gcs

# Pick language / theme / link for this run only (settings are not changed)
cargo run --release -p lunar-gcs -- --lang tr --theme dark --connect tcp:127.0.0.1:5760

# Run the headless CLI tool (e.g., listen on UDP 14550)
cargo run -p lunar-cli -- udp:0.0.0.0:14550
```

#### Connecting to SITL
1. Open the **Simulation** tab inside Lunar GCS to download and launch ArduCopter SITL in one click (connects automatically), **or**
2. Start an external ArduPilot SITL instance and connect via `tcp:127.0.0.1:5760` or `udp:0.0.0.0:14550` from the top connection bar. See [docs/SITL.md](docs/SITL.md) for details.

---

### Architecture

```mermaid
flowchart LR
    V["ArduPilot / SITL<br/>(USB · UDP · TCP)"] <-->|"MAVLink v2 + Signing"| CORE["lunar-core<br/>link · security · vehicle<br/>command · params · mission · logs"]
    CORE --> APP["lunar-app<br/>session · telemetry · health<br/>alerts · auth · layout · sim"]
    FW["lunar-firmware<br/>.apj · bootloader"] --> APP
    PH["lunar-plugin-host<br/>JSON-RPC 2.0 · resolver"] <-->|"stdin/stdout"| PLG["External Plugins<br/>(lunar-plugin-sdk)"]
    APP <--> PH
    APP <--> REM["lunar-remote<br/>axum WebSocket :8640"]
    VID["lunar-video<br/>RTSP / RTP H.264"] --> GCS["lunar-gcs<br/>egui / eframe · walkers · egui_plot"]
    APP --> GCS
    CORE --> CLI["lunar-cli<br/>headless CLI"]
```

---

### Safety Notice

> [!WARNING]
> **Always remove propellers** before working on a real vehicle. Motor tests, ESC calibration, and arming require explicit confirmation dialogs, but physical safety remains the pilot's responsibility.
> - Lunar GCS **never displays fake telemetry or fake confirmations**; when data is absent, *"No data / Veri yok"* is shown.
> - Every flight-critical feature is tested on **ArduPilot SITL** prior to real hardware flights.

### Roadmap Summary
- **Implemented:** MAVLink v2 link & signing, security monitor & arm gate, pure Rust `egui` UI, customizable Fly dashboard, Plan (`.plan`/geofence/rally), 11-step illustrated Setup wizard, Parameters (`apm.pdef.xml`), Analysis, built-in SITL + LAN sharing, process-isolated plugin host/SDK, LAN WebSocket server, Windows installer scripts, and TR/EN i18n (Part 1).
- **Up next:** Physical flight-controller hardware testing (USB firmware flashing & sensor calibration), i18n completion across remaining pages, browser WASM remote client, companion-side **Lunar Agent**, and onboard ArduPilot Lua mode guard. See [docs/ROADMAP.md](docs/ROADMAP.md) and [docs/SPEC.md](docs/SPEC.md).

### Contributing
Please read [AGENTS.md](AGENTS.md) and [docs/SPEC.md](docs/SPEC.md) before opening a PR:
- No `unwrap()` / `expect()` in non-test code; use `thiserror` for errors and `tracing` for logs.
- No code copying from Mission Planner or QGroundControl (license compliance); use open protocols and documented behavior only.
- Check licenses of any new dependency and verify changes with `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, and SITL.

### License & Credits
- **License:** [GNU General Public License v3.0 or later (GPL-3.0-or-later)](LICENSE).
- **TEKNOFEST:** Built with TEKNOFEST UAV competitions as the initial field target; the security layer directly addresses real-world telemetry hijacking risks observed in competition environments.
- **Credits & third-party components:**
  - [ArduPilot](https://ardupilot.org/) (`apm.pdef.xml` parameter metadata and SITL)
  - [`rust-mavlink`](https://github.com/mavlink/rust-mavlink), [`egui` / `eframe`](https://github.com/emilk/egui), [`walkers`](https://github.com/podusowski/walkers), `egui_plot`, `axum`, `tokio`, `openh264`
  - **Fonts (SIL OFL 1.1):** IBM Plex Sans / Mono, Plus Jakarta Sans, JetBrains Mono (`crates/lunar-gcs/assets/fonts/`)
  - **Icons:** Phosphor Icons (`egui-phosphor`) · **Map tiles:** Esri World Imagery, © OpenStreetMap contributors, © OpenTopoMap
