# LunarUAV GCS

ArduCopter için güvenlik öncelikli, modern bir yer kontrol istasyonu (GCS). QGroundControl'ün uçuş ekranı düzenini temel alır, Mission Planner seviyesinde kurulum ve parametre araçları sunar. Windows ve Linux'ta çalışır; Android sonra gelecek.

> Durum: geliştirme aşamasında (v0.1). İlk hedef TEKNOFEST. Gerçek uçuştan önce her özellik ArduPilot SITL'de test edilir.

## Özellikler

**Uçuş ekranı (QGC düzeni)**
- Tam ekran harita (uydu / sokak). Araç, home, görev rotası, yön okları ve waypoint irtifa etiketleri haritada görünür.
- Solda eylem şeridi: Arm / Disarm, Kalkış, İniş, RTL, Görev başlat, Duraklat (BRAKE) ve açıklamalı mod menüsü.
- Sağ altta gösterge paneli: yapay ufuk, pusula, büyük değerler (irtifa, hız, home mesafesi, uçuş süresi) ve isteğe bağlı kamera görüntüsü.
- Üst durum çubuğu: batarya, GPS, EKF ve link göstergeleri. Tıklayınca sade dilde durum ve ayrıntılar açılır. Mesajlar zil ikonunda toplanır.
- Düzen profilleri:
  - **Varsayılan:** sade.
  - **TEKNOFEST:** büyük kamera.
  - **Test uçuşu:** ayrıntılı telemetri ve filtrelenebilir log.
- Haritada sağ tık → "Buraya git" (GUIDED).

**Güvenlik**
- MAVLink2 imzalama. Anahtar yalnızca USB üzerinden araca yazılır, ekranda sadece parmak izi gösterilir.
- Yabancı GCS / yabancı komut tespiti, yetkisiz mod değişikliği uyarısı, link bozulması ve jamming şüphesi uyarıları.
- Arm öncesi güvenlik kontrolü (imza, failsafe ayarları, link kalitesi).
- Eşik tabanlı uyarılar (batarya, link, GPS, EKF). Kritik durumda kırmızı vurgu, sesli uyarı ve konuşma. Eşik tablosu SPEC §6.1'de.
- Kritik eylemler (arm, motor testi, firmware, görev başlatma) kaydırarak onay ister.
- Uzak waypoint (>2 km) ve home'u kapsamayan geofence çekirdekte engellenir.
- Arayüz sahte veri ya da sahte onay göstermez. Gösterilen her "kabul edildi" araçtan gelen gerçek bir mesaja (COMMAND_ACK, MISSION_ACK, PARAM_VALUE…) dayanır.

**Diğer ekranlar**
- **Plan:** görev, geofence ve rally noktası. Yükle / indir, QGC `.plan` dosyası. Araçta kayıtlı görev ile taslak ayrı gösterilir.
- **Kurulum:**
  - Firmware yükleme: USB üzerinden, ArduPilot sürüm listesinden ya da `.apj` dosyasından.
  - Çerçeve, ivmeölçer, seviye, pusula ve kumanda (RC) kalibrasyonu.
  - Uçuş modları, batarya, failsafe, motor testi, ESC.
- **Parametreler:** tüm parametreler (SITL'de 1434), açıklamalarıyla birlikte. Arama, değişenler, korumalı parametreler, `.param` dosyasına kaydetme / karşılaştırma.
- **Analiz:** MAVLink mesaj izleyici, canlı grafik, DataFlash log indirme.
- **Eklentiler:** ayrı süreçte çalışan eklentiler. Bağımlılık çözücü (isim, yetenek, semver).
- **Kamera:** RTSP, UDP RTP H.264 (port 5600) ve HTTP MJPEG.

## Teknoloji

| Katman | Kullanılan |
|---|---|
| Masaüstü | Tauri 2 |
| Çekirdek | Rust (tokio, `mavlink` crate, ardupilotmega dialect, MAVLink v2) |
| Arayüz | React 19, TypeScript, Vite, Tailwind v4, Zustand, MapLibre GL |
| Test | Vitest, `cargo test`, ArduPilot SITL |

```
crates/
  lunar-core         MAVLink bağlantısı, imzalama, güvenlik izleme, komutlar, parametre, görev
  lunar-firmware     ArduPilot firmware listesi, .apj, bootloader protokolü
  lunar-video        RTSP / RTP H.264 video alma
  lunar-plugin-host  eklenti yöneticisi ve bağımlılık çözücü
  lunar-plugin-sdk   eklenti geliştirme kiti
  lunar-cli          komut satırı test aracı
  lunar-sim          SITL senaryo başlatıcı
  lunar-agent        drone tarafı yardımcı
src-tauri/           masaüstü uygulaması ve Rust ↔ arayüz köprüsü
ui/                  React arayüzü
docs/                ROADMAP, SPEC, tasarım sistemi (docs/design/DESIGN.md), SITL ve güvenlik notları
```

## Kurulum (kullanıcı)

Windows için `LunarUAV GCS_x.y.z_x64-setup.exe` dosyasını çalıştırın. Kurulumun sonunda USB cihazları yeniden taranır.

USB sürücüsü gerekirse:
- **Pixhawk / Cube:** Windows 10/11'de ek sürücü gerekmez.
- **FTDI / CP210x / CH340 telemetri radyoları:** sürücüler genelde Windows Update'ten gelir.

## Geliştirme

Gereksinimler:
- Rust 1.90+ (MSVC)
- Node.js 20+
- Tauri 2 önkoşulları (Windows'ta WebView2)

```bash
npm install
npm run tauri dev -- --no-watch     # uygulamayı geliştirme modunda aç
npm run check                       # fmt + clippy + Rust testleri + typecheck + lint + UI testleri + build
npm run tauri build                 # kurulum paketi (Windows: NSIS setup.exe)
```

Komut satırı aracı:

```bash
cargo run -p lunar-cli -- udp:0.0.0.0:14550             # bağlan, telemetriyi izle
cargo run -p lunar-cli -- tcp:127.0.0.1:5762 params get BATT_LOW_VOLT
```

### SITL ile test

ArduCopter SITL'i başlatın; Mission Planner'ın Simulation sekmesinden de olur. Ayrıntılar `docs/SITL.md` dosyasında. Portlar:
- **TCP 5760:** Mission Planner
- **TCP 5762:** test / CLI
- **UDP 14550:** LunarUAV

Uygulamada sağ üstten **UDP (dinle) — 0.0.0.0:14550** seçip **Bağlan**'a basın.

SITL entegrasyon testleri SITL çalışırken elle çalıştırılır:

```bash
LUNAR_SITL_LINK=tcp:127.0.0.1:5762 cargo test -p lunar-core --test sitl_mission -- --ignored --nocapture
```

## Eklenti geliştirme

LunarUAV, harici yetenekler ve telemetri analizleri için modüler bir eklenti sistemi içerir. Mevcut durumda yalnızca manifest okuma ve bağımlılık çözümü çalışmaktadır; eklenti süreci başlatma, JSON-RPC iletişimi ve SDK henüz yazılmamıştır.

Ayrıntılı geliştirici kılavuzu, manifest formatı ve planlanan JSON-RPC protokolü için [docs/PLUGINS.md](docs/PLUGINS.md) belgesini inceleyin.

## Kurallar (katkı)

- Arayüz yalnızca araçtan gelen gerçek veriyi gösterir.
- Eklentiler failsafe, geofence, arming ve kalibrasyon parametrelerini değiştiremez.
- Rust kütüphane kodunda `unwrap()` / `expect()` kullanılmaz (testler hariç).
- Mission Planner ve QGroundControl kodundan kopyalama yapılmaz; protokol ve davranış örnek alınır.
- Her yeni bağımlılığın lisansı kontrol edilir.
- Her özellik önce SITL'de test edilir.

Ayrıntılı kurallar: `AGENTS.md`, `docs/SPEC.md`, `docs/design/DESIGN.md`.

## Lisans

Tescilli (proprietary). © LUNAR UAV. Tüm hakları saklıdır.

Üçüncü parti bileşenler kendi lisanslarıyla gelir:
- ArduPilot parametre tanımları
- MapLibre GL (BSD-3)
- Inter yazı tipi (OFL-1.1)
- `mavlink` crate (MIT/Apache-2.0)

Harita karoları: Esri World Imagery ve © OpenStreetMap katkıcıları.
