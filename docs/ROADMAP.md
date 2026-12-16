# Lunar GCS — Yol Haritası ve Adım Adım Plan

Hedef: QGroundControl / Mission Planner seviyesinde; Windows + Linux + Android'de "tıkla çalıştır" kurulan; firmware yükleme, kalibrasyon, kumanda ayarı, parametre, görev planlama ve canlı uçuş ekranı olan bir yer kontrol istasyonu (GCS). Temel GCS özellikleri çekirdekte; tüm ekstra görevler (görüntü işleme, payload, haritalama vb.) **plugin** olarak eklenir. Plugin'ler birbirine bağımlı olabilir.

---

## 1. Şu an neredeyiz?

*Güncelleme: 17 Aralık 2026.* MVP (Aşama 0-7) bitti; üstüne plugin sistemi, firmware yükleme ve analiz araçları geldi. Saf Rust (egui) masaüstü uygulaması Windows'ta çalışıyor ve gerçek bir **Cube Orange+ + Here 3+** ile masa başında denendi.

| Parça | Durum |
|---|---|
| MAVLink bağlantı (UDP/TCP/Seri, otomatik port), imzalama, güvenlik izleyicisi | Bitti, gerçek kartta seri bağlantı doğrulandı |
| Uçuş ekranı, komutlar, görev planlama, geofence/rally | Bitti (SITL) |
| Parametreler, PID ayar ekranı | Bitti; parametre yazma gerçek kartta doğrulandı |
| Kalibrasyonlar (ivmeölçer, seviye, pusula, kumanda, CompassMot) | Bitti; ivmeölçer + seviye gerçek kartta yapıldı, CompassMot SITL'de |
| Firmware yükleme | Bitti; gerçek Cube Orange+'a ArduCopter 4.7.3 yüklendi |
| Plugin sistemi v1, uzaktan erişim (`lunar-remote`) | Bitti |
| Analiz: MAVLink denetleyici, canlı grafik, `.bin` log grafikleri, `.tlog` kaydı/oynatma | Bitti |
| Windows kurulum dosyası (Inno Setup), Linux AppImage/.deb, `v*` etiketiyle otomatik release, güncelleme kontrolü | Var; ilk sürüm yayınlanmadı |
| RTK, ADS-B, kamera/gimbal, alan tarama, servo/röle, MAVFTP (parametre, log, dosya, Lua) | Bitti (SITL); gerçek RTK ve Cube SD kartı donanım bekliyor |
| Aynı bağlantıda birden fazla araç; bağlantıyı ağda paylaşma (salt okunur / tam kontrol) | Bitti (SITL, iki araç ve iki istasyonla) |
| Lunar Agent v1 (Pi, kontrol kanalı, drone tarafı plugin) | Bitti (masaüstünde); Pi kurulumu donanım bekliyor |
| Android 10a (Wi-Fi/UDP) | APK derleniyor; telefonda henüz denenmedi. 10b (USB OTG) başlanmadı |
| Motor testi, ESC kalibrasyonu, CompassMot gerçek motorla, gerçek uçuş | **Donanım bekliyor** (motorlu drone yok) |
| Lua mod bekçisi (8.3) | Kullanıcı kararı bekliyor (uçuşta pilotun mod değişikliğini geri alma riski) |

---

## 2. Kaç dil kullanacağız?

**Ana diller: 2. Yardımcı: 1-2 küçük parça.**

| Dil | Nerede | Ne kadar |
|---|---|---|
| **Rust** | Çekirdek: MAVLink bağlantısı, araç durumu, parametre/görev protokolleri, kalibrasyon akışları, firmware yükleyici, plugin yöneticisi, Lunar Agent | Kodun ~%50'si |
| **TypeScript (React)** | Arayüz: uçuş ekranı, harita, ayar sayfaları, plugin panelleri | ~%45 |
| **Kotlin** | Sadece Android'de USB seri port erişimi için küçük bir Tauri eklentisi | ~%3 (Aşama 9'da) |
| **Python** (opsiyonel) | Plugin yazmak için (ör. OpenCV ile görüntü işleme) — plugin'ler ayrı process olduğu için istenen dil kullanılabilir | Plugin'e göre |

Neden bu kombinasyon (Tauri 2):
- Rust: hızlı, çökmeyen, bellek güvenli → bağlantı katmanı için ideal. Tek çekirdek kodu her platformda çalışır.
- Tauri 2: aynı uygulamadan Windows (.msi/.exe), Linux (.AppImage/.deb) ve Android (.apk) çıkarır. Electron'dan çok daha hafif.
- React/TS: AI ile en verimli yazılan arayüz teknolojisi, hazır bileşen kütüphaneleri bol.

Değerlendirilip elenen alternatifler:
- **QGC'yi fork'lamak (C++/Qt/QML):** En hızlı "tam özellik" yolu ama devasa C++ kod tabanı, öğrenmesi zor, kendi ürünün olmaz.
- **Flutter/Dart:** Mobil iyi ama MAVLink ve seri port ekosistemi zayıf.
- **Python (PyQt):** Prototip hızlı, ama dağıtım/Android ve performans zayıf.
- **DroneKit:** Uzun süredir aktif geliştirilmiyor; kullanmayacağız. Drone tarafında gerekirse pymavlink veya MAVSDK.

Kapsam kararı: **İlk sürüm sadece ArduPilot (ArduCopter)**. PX4 farklı mod/parametre yapısı kullanır; sonra eklenir.

Drone tarafı yönlendirici: **varsayılan mavlink-router** (C/C++, hafif, tek binary, stabil). MAVProxy sadece geliştirme/test sırasında komut satırından deneme için, opsiyonel.

---

## 3. Mimari

```
lunaruav/
├─ crates/
│  ├─ lunar-core/        # Saf Rust kütüphane (Tauri'den bağımsız, test edilebilir)
│  │  ├─ link/           # UDP, TCP, Serial bağlantıları + otomatik algılama
│  │  ├─ vehicle/        # Araç durumu (attitude, GPS, batarya, mod, arm)
│  │  ├─ bus/            # İç olay yolu: telemetri/komut yayını (plugin API buna dayanır)
│  │  ├─ params/         # Parametre indirme/yazma + metadata
│  │  ├─ mission/        # Görev/geofence/rally yükle-indir
│  │  ├─ calibration/    # İvmeölçer, pusula, kumanda, ESC akışları
│  │  └─ firmware/       # Bootloader protokolü, .apj yükleme
│  ├─ lunar-plugin-host/ # Plugin keşfi, bağımlılık çözümü, başlat/durdur, izinler
│  ├─ lunar-plugin-sdk/  # Plugin yazarları için Rust SDK (Python SDK de aynı protokolle)
│  ├─ lunar-agent/       # Drone üstü bilgisayarda çalışan servis (drone tarafı plugin'leri yönetir)
│  └─ lunar-cli/         # Terminalden test aracı (arayüzsüz deneme için)
├─ plugins/              # Resmi plugin'ler (kamera-akisi, goruntu-isleme, payload ...)
├─ src-tauri/            # Tauri uygulaması: core'u arayüze bağlar (komutlar + olaylar)
└─ ui/                   # React + TypeScript arayüz
```

Kural: Arayüz **asla** sahte veri üretmez. Ekrandaki her onay ("ARM kabul edildi", "kalibrasyon tamam") araçtan gelen gerçek mesaja (COMMAND_ACK, STATUSTEXT vb.) dayanır.

Arayüz yapısı (QGC'den kanıtlanmış düzen):
1. **Uçuş (Fly)** — harita + PFD + hızlı eylemler (Arm, Kalkış, RTL, Mod)
2. **Plan** — görev, geofence, rally noktaları
3. **Kurulum (Setup)** — Firmware, Çerçeve, Sensörler (kalibrasyon), Kumanda, Uçuş modları, Güç, Failsafe, Motor testi
4. **Parametreler** — tam liste, arama, açıklamalar
5. **Analiz** — MAVLink inceleyici, log indirme, grafikler
6. **Plugin'ler** — kurulu/aktif plugin'ler, bağımlılıklar, izinler; plugin'lerin eklediği paneller
7. **Ayarlar** — bağlantılar, birimler, harita

Arayüz kütüphaneleri: Tailwind + shadcn/ui (temiz, tutarlı bileşenler), harita için MapLibre GL veya Leaflet (gerçek uydu/OSM katmanı, offline tile desteği sonradan).

---

## 3b. Plugin sistemi

### Çekirdek mi, plugin mi?
- **Çekirdek (plugin değil):** bağlantı, uçuş ekranı, parametreler, kalibrasyon, kumanda, görev planlama, firmware. Uçuş güvenliği için kritik; plugin'ler bunları bozamaz.
- **Plugin:** her ekstra özellik — görüntü işleme, kamera akışı, payload bırakma, haritalama/fotogrametri, sürü uçuşu, özel sensörler...

### Plugin yapısı
Bir plugin iki parçadan oluşabilir (biri ya da ikisi):
1. **GCS tarafı** — uygulamaya panel/sekme/harita katmanı ekler (TypeScript/React) + isteğe bağlı arka plan mantığı.
2. **Drone tarafı** — companion bilgisayarda (Raspberry Pi / Jetson) **Lunar Agent** tarafından çalıştırılır; ağır işler burada (ör. OpenCV).

Plugin'in mantık kısmı **ayrı process** olarak çalışır ve çekirdekle basit bir mesaj protokolüyle konuşur (JSON-RPC benzeri, yerel soket üzerinden). Faydası:
- İstenen dilde yazılabilir (Rust, Python, C++).
- Plugin çökerse uygulama ve uçuş ekranı ayakta kalır; host plugin'i yeniden başlatabilir.

### Manifest (`plugin.toml`) örneği
```toml
[plugin]
id = "lunar.goruntu-isleme"
name = "Görüntü İşleme"
version = "1.2.0"
core_api = "^1.0"            # uyumlu çekirdek API sürümü

[provides]
capabilities = ["object-detection"]   # bu plugin başkalarına ne sunuyor

[dependencies]
"lunar.kamera-akisi" = "^2.0"          # zorunlu: belirli plugin + sürüm aralığı
capability.video-source = "*"          # zorunlu: bu yeteneği sunan HERHANGİ bir plugin
[dependencies.optional]
"lunar.kayit" = "^1.0"                 # varsa kullanır, yoksa da çalışır

[requires]
companion = true                       # drone üstü bilgisayar şart
hardware = ["camera"]

[permissions]
telemetry_read = true
vehicle_command = false                # araca komut gönderebilir mi
```

### Bağımlılık kuralları
1. **İki tür bağımlılık:**
   - *İsimle:* "lunar.kamera-akisi ^2.0 olmadan çalışmam."
   - *Yetenekle (capability):* "video-source sunan herhangi bir plugin yeter" — böylece USB kamera, RTSP kamera, gimbal kamera plugin'lerinden hangisi kuruluysa o kullanılır. Bu, plugin'leri birbirine sıkı bağlamaktan çok daha esnek.
2. **Sürüm aralıkları (semver):** `^2.0` = 2.x olur, 3.0 olmaz. Uyumsuzlukta plugin yüklenmez, ekranda sebebi yazar.
3. **Çözümleme:** Host tüm manifestleri okur → bağımlılık grafiği kurar → **döngü varsa (A→B→A) reddeder** → topolojik sıraya göre başlatır (önce bağımlı olunan, sonra bağımlı olan).
4. **Kurulum:** Plugin kurulurken eksik bağımlılıklar listelenir, kullanıcı onayıyla birlikte kurulur.
5. **Kapatma/silme:** Bir plugin kapatılırsa ona zorunlu bağımlı olanlar da kapanır; önce uyarı gösterilir ("Bunu kapatırsan Görüntü İşleme ve Hedef Takip de kapanacak").
6. **Çalışırken düşme:** Bağımlı olunan plugin çökerse bağımlılar "beklemede" durumuna geçer, o geri gelince devam eder.
7. **Opsiyonel bağımlılık:** Yoksa plugin kısıtlı modda çalışır, arayüzde belirtilir.
8. **Plugin'ler birbirleriyle** doğrudan değil, host üzerinden konuşur (servis çağrısı / olay aboneliği). Host izinleri burada denetler.

### Güvenlik kuralları
- Plugin'ler failsafe'leri, geofence'i ve kritik parametreleri değiştiremez (izin listesinde yok).
- `vehicle_command` izni kullanıcı onayıyla verilir; verilen komutlar logda plugin adıyla görünür.
- Pilotun her zaman tek tuşla **"Plugin kontrolünü kes + RTL/Land"** hakkı var.

---

## 4. Adım adım plan

Her adımın sonunda **"Bitti sayılır eğer"** kriteri var. Bir adım bitmeden diğerine geçme. Her adım bitince git commit at.

### Aşama 0 — Hazırlık (1-2 gün)
1. Kur: Git, Node.js (LTS), Rust (rustup), VS Code + rust-analyzer, Tauri 2 Windows ön gereksinimleri (WebView2, MSVC Build Tools).
2. GitHub'da yeni repo aç: `lunaruav-gcs`.
3. **ArduPilot SITL** kur (gerçek drone olmadan test için şart). Windows'ta WSL2 + Ubuntu içinde, ya da CachyOS kurunca doğrudan Linux'ta. `sim_vehicle.py -v ArduCopter --console --map` çalışmalı.
4. Mission Planner veya QGC'yi SITL'e bağlayıp çalıştığını gör (referans olarak).

**Bitti sayılır eğer:** SITL'de sanal bir kopter var ve UDP 14550'den MAVLink yayını alınabiliyor (QGC, Mission Planner veya küçük bir dinleyiciyle doğrulanır). Kurulum notu: `docs/SITL.md`.

> ✅ 10 Kasım 2026: Mission Planner 1.3.83 SITL (ArduCopter V4.8.0-dev) + `--serial2=udpclient:127.0.0.1:14550` → 14550'de 1 Hz HEARTBEAT (sysid 1, quadrotor, ArduPilot) doğrulandı.

### Aşama 1 — İskelet (2-3 gün)
1. Yukarıdaki klasör yapısıyla Tauri 2 + React + TS projesi oluştur (plugin crate'leri şimdilik boş).
2. `lunar-core` boş kütüphane olarak, `lunar-cli` ona bağlı.
3. Arayüzde 7 sekmeli boş ana düzen (Fly / Plan / Setup / Params / Analyze / Plugins / Settings).
4. GitHub Actions: her push'ta Windows + Linux build.

**Bitti sayılır eğer:** `npm run tauri dev` ile boş ama düzgün iskelet açılıyor; CI yeşil.

### Aşama 2 — Gerçek bağlantı katmanı (1-2 hafta) ⭐ en kritik
1. `rust-mavlink` crate'i ile MAVLink v2 (ardupilotmega dialect) okuma/yazma.
2. UDP (dinleme 14550), TCP istemci, Seri port (baud seçimli) bağlantıları.
3. Seri portları listeleme + Pixhawk otomatik algılama (USB VID/PID).
4. 1 Hz GCS HEARTBEAT gönderme, araç HEARTBEAT takibi, bağlantı kopma tespiti (ör. 3 sn).
5. `SET_MESSAGE_INTERVAL` ile istenen mesaj hızlarını ayarlama.
6. Gerçek link istatistikleri: alınan/kayıp paket (seq numarasından), byte/sn.
7. `lunar-cli` ile terminalden test: `lunar-cli udp:0.0.0.0:14550` → canlı ATTITUDE yazsın.

**Bitti sayılır eğer:** CLI, SITL'den gelen HEARTBEAT/ATTITUDE/GPS'i yazıyor; SITL kapatılınca "bağlantı koptu" diyor; USB ile gerçek Pixhawk'a da bağlanıyor.

> Durum (10 Kasım 2026):
> - ✅ SITL (Mission Planner) ile doğrulandı: `lunar-cli udp:0.0.0.0:14550` ve `lunar-cli tcp:127.0.0.1:5762` canlı HEARTBEAT/ATTITUDE/POSITION/GPS yazıyor, ~90 paket/sn, kayıp %0; SITL kapatılınca 3 sn sonra "bağlantı koptu".
> - ✅ Seri port bağlantısı, port listeleme (`--list-ports`) ve USB VID/PID ile otopilot algılama (`serial:auto`) yazıldı.
> - ⏳ **Donanım bekliyor:** gerçek Pixhawk/Cube Orange ile USB testi.
> - Sonraki: güvenlik katmanı (MAVLink2 imzalama, ROADMAP 8.3) bağlantı katmanının üstüne eklenecek.

### Aşama 3 — Araç durumu + olay yolu + Uçuş ekranı (1-2 hafta)
1. `vehicle` modülü: gelen mesajları tek bir durum yapısında toplar (attitude, konum, hız, batarya, GPS fix/uydu, mod, arm, EKF durumu, titreşim).
2. **`bus` modülü (olay yolu):** çekirdeğin içindeki her şey telemetriyi ve olayları buradan yayınlar/dinler. Arayüz de, ileride plugin'ler de aynı yoldan beslenecek — plugin sisteminin temeli burası, baştan doğru kur.
3. Tauri olayı ile arayüze 10-20 Hz durum gönder (arayüzü boğma).
4. Fly ekranı: gerçek harita + araç ikonu + home, PFD (yapay ufuk, hız, irtifa, heading), batarya/GPS göstergeleri.
5. STATUSTEXT mesajları ekranda (pre-arm hataları burada görünür — çok önemli).
6. ArduCopter mod numaraları ↔ isim eşlemesi (custom_mode).

**Bitti sayılır eğer:** SITL'de MAVProxy'den uçurduğun aracı senin uygulaman haritada ve PFD'de doğru gösteriyor.

### Aşama 4 — Komutlar (1 hafta)
1. COMMAND_LONG gönderme + COMMAND_ACK bekleme/tekrar deneme/zaman aşımı (genel altyapı, `bus` üzerinden çağrılabilir).
2. Arm/Disarm (onay diyaloglu), mod değiştirme, Kalkış (irtifa seçimli), Land, RTL.
3. Guided modda haritaya tıkla → "buraya git".
4. ACK sonucu reddedildiyse sebebi göster (ör. pre-arm hatası).
5. Her komut "kim gönderdi" bilgisiyle loglanır (kullanıcı / ileride plugin adı).

**Bitti sayılır eğer:** SITL'de uygulamadan arm → kalkış → haritadan nokta → RTL → iniş yapılabiliyor; reddedilen komut ekranda net görünüyor.

### Aşama 5 — Parametreler (1 hafta)
1. PARAM_REQUEST_LIST ile tüm parametreleri indir; eksikleri tek tek tekrar iste; ilerleme çubuğu.
2. PARAM_SET + PARAM_VALUE ile doğrulamalı yazma.
3. ArduPilot parametre metadata'sı (açıklama, birim, aralık, seçenekler) — ArduPilot'un yayınladığı `apm.pdef.xml` dosyasından.
4. Parametre sayfası: arama, değişenleri vurgula, `.param` dosyası kaydet/yükle/karşılaştır.

**Bitti sayılır eğer:** ~1000+ parametre indiriliyor, açıklamalarıyla aranabiliyor, değiştirilen değer araçta kalıcı oluyor.

### Aşama 6 — Kurulum ve kalibrasyonlar (2-3 hafta)
Sırayla:
1. **Çerçeve tipi** (FRAME_CLASS/FRAME_TYPE görselli seçim).
2. **İvmeölçer kalibrasyonu** (6 pozisyon, araçtan gelen yönlendirmelerle) + **Level** (yatay hizalama).
3. **Pusula kalibrasyonu** (araç üstü kalibrasyon: MAG_CAL_PROGRESS / MAG_CAL_REPORT, ilerleme yüzdesi, sonuç kabul).
4. **Kumanda (RC) kalibrasyonu:** RC_CHANNELS'tan canlı kanal çubukları, min/max/orta kaydı, RCMAP (kanal eşleme), ters çevirme → RCx_MIN/MAX/TRIM parametrelerine yaz.
5. **Uçuş modları:** mod kanalı + 6 mod seçimi (FLTMODE1-6), canlı aktif mod gösterimi.
6. **Güç/Batarya monitörü** (voltaj/akım sensör ayarı, kapasite).
7. **Failsafe** ayarları (kumanda kaybı, batarya, GCS kaybı, geofence).
8. **Motor testi** (MAV_CMD_DO_MOTOR_TEST) ve **ESC kalibrasyonu** — ⚠️ pervaneler sökülü uyarısı zorunlu.

**Bitti sayılır eğer:** Sıfırlanmış gerçek bir Pixhawk'ı sadece senin uygulamanla uçmaya hazır hale getirebiliyorsun (Mission Planner açmadan).

### Aşama 7 — Görev planlama (1-2 hafta)
1. Mission protokolü: MISSION_COUNT / MISSION_REQUEST_INT / MISSION_ITEM_INT / MISSION_ACK ile yükleme ve indirme.
2. Plan ekranı: haritaya tıklayarak waypoint, kalkış, loiter, RTL, land; irtifa/hız düzenleme; mesafe/süre tahmini.
3. Geofence ve Rally noktaları.
4. QGC'nin `.plan` dosya formatıyla uyumlu kaydet/yükle (diğer yazılımlarla takas için).
5. AUTO modda aktif waypoint takibi (MISSION_CURRENT).

**Bitti sayılır eğer:** SITL'de görev çizilip yükleniyor, AUTO'da uçuluyor, aynı görev QGC'de açılabiliyor.

### Aşama 8 — Plugin sistemi v1 (2-3 hafta)
1. `plugin.toml` manifest okuyucu + doğrulama.
2. **Bağımlılık çözücü:** isim + yetenek bağımlılıkları, semver kontrolü, döngü tespiti, topolojik başlatma sırası; opsiyonel bağımlılıklar. Bol birim test.
3. Plugin process'lerini başlat/durdur/çökünce yeniden başlat; JSON-RPC protokolü (telemetri aboneliği, servis çağrısı, olay yayını).
4. İzin denetimi (telemetry_read, vehicle_command ...) ve komut loglama.
5. Arayüz: Plugins sekmesi (liste, etkinleştir/kapat, bağımlılık ağacı, "bunu kapatırsan şunlar da kapanır" uyarısı); plugin'lerin panel ekleyebilmesi.
6. `lunar-plugin-sdk` (Rust) + aynı protokolle küçük bir Python SDK.
7. **Deneme plugin'leri:** `ornek-a` (yetenek sunar) ve `ornek-b` (ona bağımlı) — bağımlılık sisteminin testi için.

**Bitti sayılır eğer:** ornek-a kapatılınca ornek-b uyarıyla kapanıyor; ornek-b çökünce uygulama ayakta kalıp plugin yeniden başlıyor; döngülü bağımlılık reddediliyor.

### Aşama 9 — Firmware yükleme (1-2 hafta) ⚠️ dikkatli
1. ArduPilot firmware sunucusundaki manifest'ten kart tipine göre sürüm listesi (stable/beta).
2. Bootloader'daki kartı USB'den algılama.
3. PX4/ArduPilot bootloader protokolü ile `.apj` dosyası silme-yazma-doğrulama (ArduPilot'un `uploader.py` mantığı Rust'a taşınır).
4. Yerel dosyadan yükleme seçeneği.

**Bitti sayılır eğer:** Gerçek bir kart güncellenebiliyor ve yükleme yarıda kesilse bile kart bootloader'da kalıp tekrar yüklenebiliyor.

### Aşama 10 — Android (egui, iki adımda)
*16 Aralık 2026'da Tauri planından egui'ye göre yeniden yazıldı.* Çekirdek (`lunar-core`, `lunar-app`) saf Rust olduğu için Android'de olduğu gibi derlenir; zorluk arayüz ve USB tarafında.

**10a — Wi-Fi/UDP telemetri (sadece Rust):**
1. `eframe` Android hedefi (`android-activity` + `cargo-apk` veya `xbuild`), Android SDK/NDK kurulumu.
2. UDP/TCP bağlantı (telemetri modülünün Wi-Fi'si, companion, SITL) aynen çalışır.
3. Dokunmatik düzen: ≥44 px hedefler, yatay mod, ekran klavyesi, uygulama arka plana gidip gelince çizimin yeniden kurulması, ekran yoğunluğu.
4. Ayarlar ve harita önbelleği uygulama dizininde.

**10b — USB OTG seri:**
1. Android USB seriye Rust'tan doğrudan erişim vermez: küçük bir Kotlin/Java köprüsü (usb-serial-for-android, MIT) + JNI. "Sadece Rust" kuralının tek istisnası.
2. Firmware yükleme Android'de kapalı kalır (masaüstü işi).

**Bitti sayılır eğer:** 10a: telefon Wi-Fi ile SITL'e bağlanıp uçuş ekranı ve görev yükleme çalışıyor. 10b: OTG ile Pixhawk'a bağlanıyor.

### Aşama 11 — Lunar Agent + drone tarafı plugin'ler
1. Companion bilgisayarda **mavlink-router**: Pixhawk seri portunu → GCS'ye (UDP) ve Lunar Agent'a dağıtır.
2. **Lunar Agent** (Rust, systemd servisi): drone tarafı plugin'leri aynı manifest/bağımlılık kurallarıyla çalıştırır; GCS ile ayrı bir kontrol kanalı (Wi-Fi/ağ) ya da MAVLink üzerinden konuşur.
3. GCS'deki Plugins sekmesinden drone tarafı plugin'leri kur/başlat/durdur, loglarını izle.
4. İlk gerçek plugin zinciri: `kamera-akisi` (video-source sunar) → `goruntu-isleme` (OpenCV, object-detection sunar) → `hedef-takip` (vehicle_command izinli).
5. Opsiyonel: ArduPilot **Lua scriptleri**ni MAVFTP ile yükleme/yönetme de bir plugin olarak.

### Aşama 12 — Analiz ve cila
1. MAVFTP / LOG_REQUEST ile DataFlash log indirme; temel grafikler.
2. MAVLink inceleyici (gerçek paketlerle).
3. Offline harita, ses uyarıları ("batarya düşük"), çoklu araç.
4. Kurulum paketleri: Windows MSI/NSIS, Linux AppImage/deb, Android APK; otomatik güncelleme; plugin paket formatı (.lplugin) ve kurulum.

Kabaca toplam: MVP (Aşama 0-7) yarı zamanlı bir öğrenci temposuyla **birkaç ay**. Plugin sistemi + firmware + Android + Agent bunun üstüne.

---

## 5. Vibe coding ile nasıl yürüteceğiz

1. **Her oturum = tek adım.** Claude'a bu dosyayı ve hangi adımda olduğunu ver: "Aşama 2, madde 1-3'ü yap. Bitti kriteri şu."
2. **Claude Code kullan** (Pro aboneliğinde var): doğrudan repo içinde çalışır, derler, test eder. Sohbete kod kopyala-yapıştır yapmaktan çok daha hızlı ve hatasız.
3. **Her adım SITL'de test edilir**, sonra gerçek donanımda (pervanesiz).
4. **Her çalışan adımda git commit.** Bir şey bozulursa geri dönersin.
5. Çekirdek (`lunar-core`) ve bağımlılık çözücü için Claude'dan birim test istemeyi unutma — protokol ve bağımlılık hataları sonradan çok pahalı.

## 6. Güvenlik kuralları (pazarlıksız)
- Araçtan gelmeyen hiçbir onay ekrana yazılmaz.
- Motor testi / ESC kalibrasyonu / arm: önce onay diyaloğu, pervane uyarısı.
- Plugin'ler failsafe/geofence/kritik parametrelere dokunamaz; pilot her an plugin kontrolünü kesip RTL/Land yapabilir.
- Yeni her özellik önce SITL'de.
- Kopan bağlantı ekranda bariz şekilde görünür (kırmızı, sesli).

---

## 7. İlk 3 somut görevin (bu hafta)
1. Aşama 0'daki kurulumları yap, SITL'i çalıştır.
2. Claude Code'a şunu ver: *"Lunar GCS yol haritası Aşama 1'i uygula: Tauri 2 + React + TS, crates/ altında lunar-core, lunar-cli ve boş lunar-plugin-host / lunar-plugin-sdk / lunar-agent yapısı, 7 sekmeli boş arayüz, Windows+Linux GitHub Actions build."*
3. Ardından: *"Aşama 2 madde 1, 4 ve 7: lunar-cli UDP 14550'den SITL'e bağlansın, GCS heartbeat göndersin, gelen HEARTBEAT ve ATTITUDE'u yazsın, 3 sn mesaj gelmezse bağlantı koptu desin."*

---

## 8. Ek kararlar (10 Kasım 2026)

> **11 Kasım 2026 — arayüz teknolojisi değişti:** Tauri/WebView2 bırakılıyor, arayüz saf Rust (egui + walkers) ile yeniden yazılıyor. Aşamalar ve gerekçe: `docs/NATIVE-UI.md`.

- **13 Kasım 2026** — Yetki kontrolü, kullanıcılar ve şifre doğrulama çekirdekte (Yönetici/Moderatör/Seyirci). Giriş varsayılan kapalı (Mission Planner gibi); uzaktan erişim eklentisi açılınca giriş zorunlu olur; ilk sürüm sadece yerel ağ/hotspot, internet üzerinden erişim ileride ve aynı yetki kontrolünü kullanır. Uzak istemci aynı egui arayüzünün WebAssembly derlemesi olacak — HTML/JS yazılmaz.

### 8.1 Öncelik: TEKNOFEST
Şu anki hedef TEKNOFEST'te kullanılacak sağlam bir MVP. Yarışma kategorisi henüz netleşmedi; netleşince plugin öncelikleri (görüntü işleme, payload, otonom görev) ona göre sıralanacak. Mobil (Aşama 10) geriye kaydı. Firmware yükleme (Aşama 9) kullanıcı isteğiyle 11 Kasım 2026'da öne alındı (USB kablo şart; sahte bootloader ile test, gerçek kart donanım bekliyor); Cube Orange elde olmadığı için donanım gerektiren işler (firmware, USB algılama, sensör kalibrasyonu, ESC/motor testi) donanım gelince yapılacak.

### 8.2 Simülasyon: SITL + lunar-sim
- Kendi fizik simülatörümüzü YAZMIYORUZ. Gerçek ArduCopter firmware'ini çalıştıran **ArduPilot SITL** kullanılır (Windows'ta en hızlı yol: Mission Planner → Simulation → Multirotor; sonra WSL2/CachyOS'ta `sim_vehicle.py`).
- **`lunar-sim`** (crates/lunar-sim): SITL'i senaryolu başlatan araç. Senaryolar SITL `SIM_*` parametreleriyle: GPS kaybı, batarya düşüşü, RC kaybı, rüzgâr, pusula hatası, GPS jamming/spoofing benzetimi.
- **ReplayLink**: kayıtlı `.tlog` dosyasını oynatarak SITL'siz arayüz geliştirme.

### 8.3 Güvenlik katmanı (Aşama 2'den itibaren, pazarlıksız)
Gerekçe: 2023 TEKNOFEST'te başka bir ekip telemetri üzerinden araca bağlanıp modunu değiştirdi ve araç düştü.
1. **MAVLink2 imzalama** varsayılan açık: anahtar uçuş öncesi USB'den yüklenir; imzasız bağlantı reddedilir; MAVLink1 kullanan port varsa uyarı ve arm engeli.
2. **Telemetri şifreleme** (opsiyonel donanım): AES destekli modem (ör. RFD900x) veya IP bağlantıda WireGuard.
3. **Mod bekçisi** (Lunar Agent / ArduPilot Lua): imzalı GCS komutu veya RC mod anahtarı dışında mod değişirse güvenli moda geri al + alarm.
4. **Yabancı GCS tespiti**: bağlantıda tanımsız sysid'den HEARTBEAT/komut → kırmızı uyarı.
5. **Jamming tespiti**: RSSI/gürültü/paket kaybı ani değişimi → uyarı + tanımlı eylem.
6. **Failsafe ön kontrolü**: kumanda kaybı, GCS kaybı, EKF, batarya failsafe'leri doğru ayarlı değilse arm'a izin verme.
7. GPS dayanıklılığı (donanım önerisi): ana GPS çift bantlı (Here4, F9P L1/L5), ikinci GPS Here3+ (DroneCAN zinciri: Cube CAN1 → Here3+ → Here4), ground plane, ArduPilot GPS blending.
8. İleri seviye plugin: **GPS'siz dönüş** — companion üzerinde görsel odometri → `VISION_POSITION_ESTIMATE`/`ODOMETRY` → EKF3 kaynak seti 2 → RTL.

### 8.4 Ticari vizyon (ileride)
- Ürün: kendi üretilecek kapalı kaynak İHA'lar + bu GCS + **Lunar Cloud** (merkezi sunucu, MQTT/WebSocket, Firebase bildirim) + mobil izleme (görev ilerlemesi, hata bildirimi, sınırlı güvenli komutlar: duraklat/devam/RTL).
- Lisans kuralı: GCS/bulut/plugin'ler kapalı olabilir; **ArduPilot firmware GPLv3** — firmware'i değiştirip dağıtırsan kaynağını açmak zorundasın. Özel mantık firmware'e değil companion'a (Lunar Agent/plugin) veya Lua scriptlerine konur. Mission Planner (GPLv3) ve QGC kodundan kopyalama YOK; protokol/davranış örnek alınır.
- Mimari etkisi şimdiden: komut kaynağı (kim gönderdi), izinler ve log yapısı uzaktan erişim düşünülerek kurulur.

### 8.5 AI iş bölümü
- **Claude Code** (güncelleme 10 Kasım 2026): mimari kararlar, görev dosyaları, kod incelemesi, test/SITL doğrulaması, entegrasyon. Neredeyse hiç kod yazmaz.
- **Gemini (Antigravity CLI `agy`, alt agent)**: kodun neredeyse tamamı — arayüz, Rust çekirdek, protokoller, güvenlik dahil — görev dosyasına göre. Ayrıntı: `CLAUDE.md` → "Gemini'ye (agy) iş devretme".
- Agent'ların projeyi anlaması için: `CLAUDE.md`, `AGENTS.md`, `docs/`. Kod oluştuktan sonra (Aşama 1+) Graphify (MIT, ücretsiz çekirdek) veya CodeGraph ile kod bilgi grafiği eklenebilir.
