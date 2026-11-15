# LunarUAV GCS

ArduCopter için güvenlik öncelikli, modern bir yer kontrol istasyonu (GCS). QGroundControl'ün uçuş ekranı düzenini temel alır, Mission Planner seviyesinde kurulum ve parametre araçları sunar. Saf Rust ile yazılır (web motoru yok); Windows ve Linux'ta çalışır, Android sonra gelecek.

> Durum: geliştirme aşamasında (v0.1). İlk hedef TEKNOFEST. Gerçek uçuştan önce her özellik ArduPilot SITL'de test edilir.

## Özellikler

**Uçuş ekranı (QGC düzeni)**
- Tam ekran harita (uydu / sokak). Araç, home, görev rotası, yön okları ve waypoint irtifa etiketleri haritada görünür.
- Solda eylem şeridi: Arm / Disarm, Kalkış, İniş, RTL, Görev başlat, Duraklat (BRAKE) ve açıklamalı mod menüsü.
- Sağ altta gösterge paneli: yapay ufuk, pusula, büyük değerler (irtifa, hız, home mesafesi, uçuş süresi).
- Üst durum çubuğu: batarya, GPS, EKF ve link göstergeleri. Tıklayınca sade dilde durum ve ayrıntılar açılır. Mesajlar zil ikonunda toplanır.
- Düzen profilleri: Varsayılan, TEKNOFEST, Test uçuşu.
- Haritada sağ tık → "Buraya git" (GUIDED).
- Kamera görüntüsü: sol altta küçük pencere, "Büyüt" ile harita ile yer değiştirir. RTP/UDP veya RTSP H.264 (Ayarlar → Video).

**Güvenlik**
- MAVLink2 imzalama. Anahtar yalnızca USB üzerinden araca yazılır, ekranda sadece parmak izi gösterilir.
- Yabancı GCS / yabancı komut tespiti, yetkisiz mod değişikliği uyarısı, link bozulması ve jamming şüphesi uyarıları.
- Arm öncesi güvenlik kontrolü (imza, failsafe ayarları, link kalitesi).
- Eşik tabanlı uyarılar (batarya, link, GPS, EKF). Kritik durumda kırmızı vurgu, sesli uyarı ve konuşma. Eşik tablosu SPEC §6.1'de.
- Kritik eylemler (arm, motor testi, firmware, görev başlatma) kaydırarak onay ister.
- Uzak waypoint (>2 km) ve home'u kapsamayan geofence çekirdekte engellenir.
- Kullanıcı girişi ve roller (Seyirci / Moderatör / Yönetici). Her komut çekirdekte rol kontrolünden geçer ve denetim kaydına yazılır.
- Arayüz sahte veri ya da sahte onay göstermez. Gösterilen her "kabul edildi" araçtan gelen gerçek bir mesaja (COMMAND_ACK, MISSION_ACK, PARAM_VALUE…) dayanır.

**Diğer ekranlar**
- **Plan:** görev, geofence ve rally noktası. Yükle / indir, QGC `.plan` dosyası. Araçta kayıtlı görev ile taslak ayrı gösterilir.
- **Kurulum:**
  - Firmware yükleme: USB üzerinden, ArduPilot sürüm listesinden ya da `.apj` dosyasından.
  - Çerçeve, ivmeölçer, seviye, pusula ve kumanda (RC) kalibrasyonu.
  - Uçuş modları, batarya, failsafe, motor testi, ESC.
- **Parametreler:** tüm parametreler (SITL'de 1434), açıklamalarıyla birlikte. Arama, değişenler, korumalı parametreler, `.param` dosyasına kaydetme / karşılaştırma.
- **Analiz:** MAVLink mesaj izleyici, canlı grafik, DataFlash log indirme.
- **Eklentiler:** ayrı süreçte çalışan eklentiler (JSON-RPC, izin sistemi, bağımlılık çözücü). Eklentiler failsafe / geofence / arming / kalibrasyon parametrelerine dokunamaz.
- **Uzaktan erişim:** hotspot'a ya da aynı yerel ağa bağlı cihazlar kendi kullanıcı adıyla girip rolüne göre izler ve komut gönderir (Eklentiler ekranından açılır; tarayıcı istemcisi yapım aşamasında).

## Teknoloji

| Katman | Kullanılan |
|---|---|
| Çekirdek | Rust (tokio, `mavlink` crate, ardupilotmega dialect, MAVLink v2) |
| Arayüz | egui / eframe, walkers (harita) |
| Uzaktan erişim | axum (WebSocket) |
| Test | `cargo test`, ArduPilot SITL |

```
crates/
  lunar-core         MAVLink bağlantısı, imzalama, güvenlik izleme, komutlar, parametre, görev
  lunar-app          oturum, kullanıcılar ve roller, eklenti yönetimi, ses uyarıları
  lunar-gcs          masaüstü uygulaması (egui arayüzü)
  lunar-remote       yerel ağ uzaktan erişim sunucusu
  lunar-firmware     ArduPilot firmware listesi, .apj, bootloader protokolü
  lunar-video        RTSP / RTP H.264 video alma
  lunar-plugin-host  eklenti süreçleri, JSON-RPC, bağımlılık çözücü
  lunar-plugin-sdk   eklenti geliştirme kiti
  lunar-cli          komut satırı test aracı
plugins/             örnek eklentiler
docs/                ROADMAP, SPEC, tasarım ve güvenlik notları, görev dosyaları
```

## Geliştirme

Gereksinimler: Rust 1.90+ (Windows'ta MSVC). Linux'ta ek paketler için `.github/workflows/ci.yml` dosyasına bakın.

```bash
cargo run -p lunar-gcs --release                      # uygulamayı aç
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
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

SITL entegrasyon testleri SITL çalışırken elle çalıştırılır:

```bash
cargo test -p lunar-app --test sitl_smoke -- --ignored --test-threads=1 --nocapture
```

## Eklenti geliştirme

Eklentiler ayrı süreçte çalışır ve GCS ile stdin/stdout üzerinden JSON-RPC konuşur. Her eklenti manifestinde istediği izinleri (telemetri okuma, araç komutu, parametre yazma…) bildirir; GCS yalnız bu izinlere ve güvenli komut listesine izin verir. Kılavuz, manifest formatı ve protokol: [docs/PLUGINS.md](docs/PLUGINS.md).

## Kurallar (katkı)

- Arayüz yalnızca araçtan gelen gerçek veriyi gösterir.
- Eklentiler failsafe, geofence, arming ve kalibrasyon parametrelerini değiştiremez.
- Rust kütüphane kodunda `unwrap()` / `expect()` kullanılmaz (testler hariç).
- Mission Planner ve QGroundControl kodundan kopyalama yapılmaz; protokol ve davranış örnek alınır.
- Her yeni bağımlılığın lisansı kontrol edilir.
- Her özellik önce SITL'de test edilir.

Ayrıntılı kurallar: `AGENTS.md`, `docs/SPEC.md`.

## Lisans

Tescilli (proprietary). © LUNAR UAV. Tüm hakları saklıdır.

Üçüncü parti bileşenler kendi lisanslarıyla gelir:
- ArduPilot parametre tanımları
- `mavlink` crate (MIT/Apache-2.0)
- egui / eframe / walkers (MIT/Apache-2.0)

Harita karoları: Esri World Imagery ve © OpenStreetMap katkıcıları.
