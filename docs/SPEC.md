# LunarUAV GCS — Teknik Şartname

Yol haritasındaki (`docs/ROADMAP.md`) aşamaların "nasıl" yapılacağını tanımlar. Claude Code'a bir aşama verirken bu dosyanın ilgili bölümünü de ver.

---

## 1. Teknoloji seçimleri (sabit)

| Konu | Seçim | Not |
|---|---|---|
| Uygulama kabuğu | Tauri 2 | Windows, Linux, Android |
| Rust async | tokio | Tüm I/O async |
| MAVLink | `mavlink` crate (rust-mavlink), `ardupilotmega` dialect, MAVLink v2 | v1 sadece okuma uyumluluğu |
| Seri port | `serialport` / `tokio-serial` (masaüstü), Android'de Kotlin eklentisi | |
| Hata yönetimi | `thiserror` (kütüphane), `anyhow` (cli/app) | `unwrap()` yasak (testler hariç) |
| Loglama | `tracing` + dosyaya log | Her komut loglanır |
| Ayarlar | TOML dosyası (`~/.lunaruav/config.toml`, Android'de app dizini) | |
| Arayüz | React 19 + TypeScript + Vite + Tailwind + shadcn/ui | |
| Durum yönetimi (UI) | Zustand | Basit, hızlı |
| Harita | MapLibre GL JS | Offline tile sonra |
| Grafik | uPlot (yüksek hızlı telemetri grafikleri) | |
| Test | `cargo test`, SITL entegrasyon testleri, UI için Vitest | |

---

## 2. Çekirdek iç yapısı

### 2.1 Link katmanı (`lunar-core/link`)
```rust
pub enum LinkConfig {
    Udp { bind: SocketAddr },             // varsayılan 0.0.0.0:14550 dinleme
    UdpClient { remote: SocketAddr },
    Tcp { remote: SocketAddr },           // SITL: 127.0.0.1:5760
    Serial { port: String, baud: u32 },   // Pixhawk USB: 115200, telemetri: 57600
}

pub trait Link: Send + Sync {
    async fn recv(&self) -> Result<(MavHeader, MavMessage), LinkError>;
    async fn send(&self, msg: &MavMessage) -> Result<(), LinkError>;
    fn stats(&self) -> LinkStats;
}

pub struct LinkStats {
    pub rx_packets: u64, pub tx_packets: u64,
    pub lost_packets: u64,       // her (sysid,compid) için seq boşluklarından hesaplanır
    pub rx_bytes_per_sec: f32,
    pub last_rx: Option<Instant>,
}
```
- GCS kimliği: `sysid = 255`, `compid = MAV_COMP_ID_MISSIONPLANNER (190)`.
- GCS 1 Hz HEARTBEAT gönderir: `type = MAV_TYPE_GCS`, `autopilot = MAV_AUTOPILOT_INVALID`.
- Araç HEARTBEAT'i 3 sn gelmezse → `LinkEvent::VehicleLost`.
- Seri otomatik algılama: Pixhawk/CubePilot/Holybro USB VID/PID listesi (`link/usb_ids.rs` içinde tablo), bulunursa 115200 ile dene.

### 2.2 Olay yolu (`lunar-core/bus`)
Her şeyin konuştuğu tek merkez. Arayüz de plugin'ler de buradan beslenir.

```rust
pub enum Topic {
    Mavlink(u32),          // ham mesaj id'si ile (ör. 30 = ATTITUDE)
    VehicleState,          // toplanmış araç durumu
    StatusText,            // araçtan gelen yazılı mesajlar
    LinkStatus,
    ParamUpdate,
    MissionUpdate,
    CalibrationProgress,
    Plugin(String),        // plugin'lerin kendi konuları: "lunar.goruntu-isleme/detections"
}
```
- Yayın: `tokio::sync::broadcast` (yüksek hız), son değer için `tokio::sync::watch` (VehicleState).
- Hız sınırlama abonelik tarafında yapılır: `subscribe(topic, max_hz)`.

### 2.3 Araç durumu (`lunar-core/vehicle`)
```rust
pub struct VehicleState {
    pub sysid: u8,
    pub connected: bool,
    pub armed: bool,
    pub mode: CopterMode,
    pub attitude: Attitude,       // rad cinsinden saklanır, UI dereceye çevirir
    pub position: Option<GlobalPos>,  // lat/lon 1e7 int → f64
    pub home: Option<GlobalPos>,
    pub velocity: Ned,            // m/s
    pub alt_rel_m: f32,
    pub heading_deg: f32,
    pub groundspeed: f32, pub airspeed: f32, pub climb: f32,
    pub battery: Battery,         // voltaj, akım, kalan %, mAh
    pub gps: GpsInfo,             // fix tipi, uydu, hdop
    pub ekf_ok: bool,
    pub vibration: [f32; 3],
    pub rc_rssi: Option<u8>,
    pub last_update: Instant,
}
```
Hangi mesajdan beslenir: HEARTBEAT, SYS_STATUS, ATTITUDE, GLOBAL_POSITION_INT, VFR_HUD, GPS_RAW_INT, BATTERY_STATUS, HOME_POSITION, EKF_STATUS_REPORT, VIBRATION, RC_CHANNELS, STATUSTEXT.

İstenen mesaj hızları (`MAV_CMD_SET_MESSAGE_INTERVAL`):
| Mesaj | Hz |
|---|---|
| ATTITUDE | 20 |
| GLOBAL_POSITION_INT, VFR_HUD | 10 |
| SYS_STATUS, GPS_RAW_INT, BATTERY_STATUS, EKF_STATUS_REPORT | 2 |
| VIBRATION | 1 |
| RC_CHANNELS | 5 (kalibrasyon ekranında 20) |

### 2.4 ArduCopter modları (custom_mode)
| No | Mod | No | Mod |
|---|---|---|---|
| 0 | STABILIZE | 15 | AUTOTUNE |
| 1 | ACRO | 16 | POSHOLD |
| 2 | ALT_HOLD | 17 | BRAKE |
| 3 | AUTO | 18 | THROW |
| 4 | GUIDED | 20 | GUIDED_NOGPS |
| 5 | LOITER | 21 | SMART_RTL |
| 6 | RTL | 22 | FLOWHOLD |
| 7 | CIRCLE | 23 | FOLLOW |
| 9 | LAND | 24 | ZIGZAG |
| 11 | DRIFT | 25 | SYSTEMID |
| 13 | SPORT | 27 | AUTO_RTL |
| 14 | FLIP | | |

Mod değiştirme: `MAV_CMD_DO_SET_MODE` (param1 = `MAV_MODE_FLAG_CUSTOM_MODE_ENABLED` = 1, param2 = mod no).

### 2.5 Komut altyapısı
```rust
pub async fn command_long(&self, cmd: MavCmd, params: [f32; 7], opts: CmdOpts)
    -> Result<MavResult, CommandError>;
// CmdOpts { timeout: 1.5 sn, retries: 3, source: CommandSource }
// CommandSource::User | CommandSource::Plugin(String)
```
- Tekrar denemede `confirmation` alanı artırılır.
- `MAV_RESULT_IN_PROGRESS` gelirse zaman aşımı uzatılır (kalibrasyonlar).
- Reddedilirse son 2 sn içindeki STATUSTEXT'ler hata sebebi olarak eklenir (pre-arm mesajları).

Temel komutlar: ARM `MAV_CMD_COMPONENT_ARM_DISARM` (400, param1=1; force için param2=21196 — arayüzde yok, sadece gelişmiş menü), TAKEOFF `MAV_CMD_NAV_TAKEOFF` (22, param7=irtifa; önce GUIDED + arm), LAND (21), RTL (20), Guided git: `SET_POSITION_TARGET_GLOBAL_INT`.

### 2.6 Parametreler
- `PARAM_REQUEST_LIST` → gelen `PARAM_VALUE`'lardan `param_count` öğrenilir → 3 sn yeni gelmezse eksik indeksler `PARAM_REQUEST_READ` ile tek tek istenir (en fazla 5 tur).
- Yazma: `PARAM_SET` → aynı isimli `PARAM_VALUE` gelene kadar bekle (1 sn, 3 deneme) → gelen değer gönderilenle eşleşmiyorsa hata.
- Metadata: ArduPilot'un yayınladığı `apm.pdef.xml` (Copter) uygulamaya gömülü bir kopya + çevrimiçiyken güncelleme. Alanlar: DisplayName, Description, Units, Range, Values, Bitmask, RebootRequired.
- Önbellek: araç başına parametre dosyası (`.lunaruav/cache/<board>-<sysid>.param`).

### 2.7 Görev (Mission) protokolü
Yükleme: `MISSION_COUNT` → araç `MISSION_REQUEST_INT(seq)` ister → `MISSION_ITEM_INT(seq)` gönder → son öğeden sonra `MISSION_ACK`. Her istek için 1.5 sn zaman aşımı, 5 deneme.
İndirme: `MISSION_REQUEST_LIST` → `MISSION_COUNT` → her seq için `MISSION_REQUEST_INT` → `MISSION_ITEM_INT` → sonunda GCS `MISSION_ACK` gönderir.
`mission_type`: MISSION (0), FENCE (1), RALLY (2) — aynı kod, farklı tip.
ArduPilot notu: seq 0 her zaman home'dur; kullanıcı listesi seq 1'den başlar.
Dosya: QGC `.plan` (JSON) okuma/yazma.

### 2.8 Kalibrasyon akışları
| Kalibrasyon | Başlatma | İlerleme | Bitiş |
|---|---|---|---|
| Gyro | `MAV_CMD_PREFLIGHT_CALIBRATION` (241) param1=1 | — | COMMAND_ACK |
| İvmeölçer (6 yön) | 241, param5=1 | Araç `MAV_CMD_ACCELCAL_VEHICLE_POS` (42429) ile pozisyon ister (Level, Left, Right, NoseDown, NoseUp, Back) → kullanıcı aracı koyar → GCS aynı komutu pozisyon no ile geri gönderir | STATUSTEXT "Calibration successful/FAILED" |
| Level (yatay) | 241, param5=2 | — | ACK |
| Barometre | 241, param3=1 | — | ACK |
| Pusula (onboard) | `MAV_CMD_DO_START_MAG_CAL` (42424) param1=0 (tüm pusulalar), param3=1 (otomatik kaydet) | `MAG_CAL_PROGRESS` (% tamamlanma, pusula başına) | `MAG_CAL_REPORT` (fitness, durum) → gerekirse `MAV_CMD_DO_ACCEPT_MAG_CAL` (42425); iptal 42426; sonra yeniden başlatma gerekir |
| Kumanda (RC) | GCS tarafında: `RC_CHANNELS` 20 Hz dinle | Kullanıcı tüm çubukları uç noktalara götürür, min/max kaydedilir; çubuklar ortadayken trim | `RCx_MIN/MAX/TRIM` parametreleri yazılır; `RCMAP_ROLL/PITCH/THROTTLE/YAW` eşleme; ters kanal `RCx_REVERSED` |
| Uçuş modları | `FLTMODE_CH`, `FLTMODE1..6` parametreleri | RC kanalı PWM'ine göre canlı aktif mod | parametre yazımı |
| ESC | `ESC_CALIBRATION` parametresi = 3 + güç döngüsü (kullanıcı talimatı) | — | ⚠️ pervane sökülü onayı zorunlu |
| Motor testi | `MAV_CMD_DO_MOTOR_TEST` (209): param1=motor no, param2=tip (0=yüzde), param3=değer (en fazla %20 varsayılan), param4=süre (sn) | — | ⚠️ pervane sökülü onayı + disarm olmalı |

Kalibrasyon sırasında arayüz "ilerleme olayı"nı `Topic::CalibrationProgress` üzerinden alır; ekranda her zaman "İptal" butonu bulunur.

### 2.9 Firmware yükleyici
- Firmware listesi: ArduPilot firmware sunucusundaki `manifest.json.gz` → `board_id` ve `vehicletype = Copter`, `mav-firmware-version-type` (OFFICIAL/BETA) ile filtrele, `format = apj`.
- `.apj` dosyası: JSON; `image` alanı base64 + zlib sıkıştırılmış ikili; `board_id`, `image_size` alanları.
- Akış: Uygulama çalışan araca `MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN` (param1=3 → bootloader) gönderir veya kullanıcı kartı takar → bootloader USB portu algılanır.
- Bootloader protokolü (ArduPilot/PX4 `uploader.py` ile aynı):

| Bayt | Anlam |
|---|---|
| 0x12 INSYNC, 0x10 OK, 0x13 FAILED, 0x14 INVALID | Yanıtlar |
| 0x20 EOC | Komut sonu |
| 0x21 GET_SYNC | Senkron |
| 0x22 GET_DEVICE | Kart bilgisi (bl_rev, board_id, flash_size) |
| 0x23 CHIP_ERASE | Silme (uzun sürer, ~20 sn zaman aşımı) |
| 0x27 PROG_MULTI | Veri yaz (parça başına en fazla 252 bayt, 4'ün katı) |
| 0x29 GET_CRC | CRC doğrulama |
| 0x30 REBOOT | Yeniden başlat |

- `board_id` eşleşmezse **yükleme yapılmaz** (yanlış firmware kartı bozabilir; zorlama yok).
- Akış sırasında arayüz: sil → yaz (%) → doğrula → yeniden başlat; kablo çıkarma uyarısı.

---

## 3. Tauri köprüsü (Rust ↔ Arayüz)

- **Komutlar (UI → Rust):** `connect(config)`, `disconnect()`, `arm(bool)`, `set_mode(mode)`, `takeoff(alt)`, `land()`, `rtl()`, `goto(lat, lon, alt)`, `param_list()`, `param_set(name, value)`, `mission_upload(plan)`, `mission_download()`, `calib_start(kind)`, `calib_cancel()`, `firmware_list(board)`, `firmware_flash(file)`, `plugins_list()`, `plugin_enable(id, bool)`.
- **Akış (Rust → UI):** `tauri::ipc::Channel` ile `VehicleState` 15 Hz, `StatusText` anında, `LinkStatus` 1 Hz, kalibrasyon/firmware ilerlemesi anında.
- Tüm komutlar `Result<T, UiError>` döner; `UiError` = `{ code, message_tr, detail }` — Türkçe kullanıcı mesajı + teknik ayrıntı.
- TypeScript tipleri Rust'tan otomatik üretilir (`ts-rs` veya `specta`) — elle tip yazma yok, böylece iki taraf hep aynı.

---

## 4. Plugin protokolü (v1)

### 4.1 Taşıma
- Host plugin'i **alt process** olarak başlatır; konuşma **stdin/stdout üzerinden satır satır JSON (JSON-RPC 2.0)**. Her işletim sisteminde aynı çalışır, her dilde kolay.
- stderr → plugin logu (Plugins sekmesinde görünür).
- Video/büyük veri JSON'dan **geçmez**: plugin bir akış adresi yayınlar (ör. `rtsp://...`, `udp://...`, yerel paylaşımlı dosya), diğerleri ona bağlanır.

### 4.2 Yaşam döngüsü
1. Host → `initialize { core_api, plugin_config, granted_permissions, dependencies: { "<id>": "<sürüm>" } }`
2. Plugin → yanıt `{ provides: [...services], topics: [...] }`
3. Host → `start`
4. ... çalışma ...
5. Host → `shutdown` (5 sn içinde çıkmazsa öldürülür)
- Heartbeat: host her 2 sn `ping`; 3 kez yanıt yoksa plugin "yanıt vermiyor" sayılır ve yeniden başlatılır (en fazla 3 kez / 5 dk, sonra kalıcı hata).

### 4.3 Plugin'in çağırabileceği metotlar
| Metot | İzin | Açıklama |
|---|---|---|
| `bus.subscribe { topic, max_hz }` | telemetry_read | Telemetri/olay aboneliği → host `bus.event` bildirimleri gönderir |
| `bus.publish { topic, data }` | — | Sadece kendi `Plugin("<id>/...")` konularına |
| `service.call { plugin, method, params }` | — | Bağımlı olduğu plugin'in servisini çağırır (host aracılık eder) |
| `vehicle.command { cmd, params }` | vehicle_command | Komut altyapısından geçer, plugin adıyla loglanır |
| `vehicle.goto { lat, lon, alt }` | vehicle_command | Sadece GUIDED modda |
| `param.get { name }` | param_read | |
| `param.set { name, value }` | param_write | Korunan liste (FS_*, FENCE_*, ARMING_*, BATT_FS_*, firmware/kalibrasyon parametreleri) **her zaman reddedilir** |
| `ui.notify { level, text }` | — | Ekrana bildirim |
| `storage.get/set` | — | Plugin'e özel ayar deposu |

### 4.4 Bağımlılık çözücü algoritması
1. Tüm `plugin.toml`'ları oku, doğrula (bozuk manifest → plugin "hatalı" listede).
2. Her plugin için zorunlu bağımlılıkları çöz:
   - İsimle: kurulu ve sürümü aralığa uyan plugin var mı?
   - Yetenekle: `capabilities` içinde istenen yeteneği sunan, etkin bir plugin var mı? Birden fazla varsa kullanıcının seçtiği (yoksa ilk bulunan) kullanılır.
   - Çözülemezse plugin "eksik bağımlılık: X" durumunda kalır.
3. Grafikte döngü ara (DFS); döngüdeki tüm plugin'ler "döngüsel bağımlılık" hatası alır.
4. Topolojik sıralama (Kahn algoritması) → bu sırayla başlat.
5. Gereksinim kontrolü: `requires.companion = true` olan plugin sadece Lunar Agent'ta çalışır; GCS'de sadece arayüz kısmı yüklenir.
6. Durumlar: `Disabled | MissingDeps | Error | Starting | Running | Waiting (bağımlılık düştü) | Crashed`.
7. Kapatmada ters topolojik sıra: önce bağımlılar, sonra bağımlı olunan.

Zorunlu birim testleri: basit zincir, elmas (A→B, A→C, B→D, C→D), döngü, sürüm uyumsuzluğu, yetenek ile çözüm, opsiyonel bağımlılık eksik, bağımlılık çalışırken çökme.

### 4.5 Plugin klasör yapısı
```
lunar.goruntu-isleme/
├─ plugin.toml
├─ bin/                 # derlenmiş çalıştırılabilir (platforma göre) veya
├─ main.py              # Python plugin'i (host python yolunu ayarlardan bulur)
├─ ui/                  # opsiyonel: arayüz paneli (derlenmiş JS modülü)
│  └─ panel.js
└─ README.md
```
Arayüz paneli: plugin'in `ui/panel.js` dosyası, host'un verdiği `LunarPluginAPI` nesnesini alan bir React bileşeni dışa aktarır. Panel kendi plugin process'iyle sadece bu API üzerinden konuşur.

---

## 5. Lunar Agent (drone tarafı)

```
Pixhawk ──seri──> mavlink-router ──udp:14550──> GCS (Wi-Fi/telemetri)
                        └──udp:14560──> Lunar Agent ──> drone tarafı plugin'ler
GCS <── kontrol kanalı (TCP 5800, JSON-RPC) ──> Lunar Agent
```
- Agent, mavlink-router'dan MAVLink alır; drone tarafı plugin'lere GCS'deki host ile **aynı protokolü** sunar (plugin kodu iki tarafta da aynı çalışır).
- Kontrol kanalı: plugin listele / kur / başlat / durdur / log izle. İlk sürümde aynı ağda, parola korumalı; sonra TLS.
- Kurulum: tek bir install scripti (Raspberry Pi OS / Ubuntu) → mavlink-router + agent + systemd servisleri.
- Uçuş güvenliği: Agent'ın komutları da çekirdekteki aynı kurallardan geçer; GCS bağlantısı kopsa bile ArduPilot failsafe'leri değişmez.

---

## 6. Arayüz tasarım kuralları

- **Varsayılan koyu tema (QGC gibi), açık tema Ayarlar'dan** — kullanıcı kararı 11 Kasım 2026 (önceki karar açık temaydı). Uçuş ekranı QGC yerleşiminde: tam ekran harita, solda eylem şeridi, sağ altta gösterge paneli, üstte ikonlu durum çubuğu (bkz. docs/design/DESIGN.md).
- Renk anlamları sabit: yeşil = iyi/hazır, sarı = dikkat, kırmızı = tehlike/bağlantı yok, mavi = bilgi/seçili. Başka hiçbir şey için kırmızı kullanma.
- Üst çubuk her ekranda sabit: bağlantı durumu, mod, arm durumu, batarya, GPS, link kalitesi, aktif uyarı sayısı.
- Kritik eylemler (Arm, Motor testi, Firmware yaz, Kalibrasyon kaydet): onay diyaloğu, "kaydırarak onayla" (dokunmatikte yanlışlıkla basmayı önler).
- Dokunmatik hedefler en az 44 px (Android için).
- Birimler ayarlardan: m / ft, m/s / km/h.
- Tüm metinler `tr` ve `en` dil dosyalarında (i18n baştan kurulur, sonradan eklemek zordur).
- Kurulum (Setup) sayfaları sihirbaz düzeninde: solda adım listesi (tamamlananlar yeşil tik), sağda içerik, altta İleri/Geri.
### 6.1 Durum eşikleri (uygulama: `ui/src/lib/thresholds.ts`, ayrıntı: `docs/design/DESIGN.md` §5)

| Değer | Dikkat (amber) | Kritik (kırmızı) |
|---|---|---|
| Batarya gerilimi | ≤ `BATT_LOW_VOLT` | ≤ `BATT_CRT_VOLT` |
| Batarya kalan (yedek, her zaman) | ≤ %30 | ≤ %15 |
| Batarya mAh (`BATT_CAPACITY` × %) | ≤ `BATT_LOW_MAH` | ≤ `BATT_CRT_MAH` |
| Link kaybı (5 s) | %5–20 veya 1,5 s veri yok | > %20 veya araç kayıp |
| GPS | < 8 uydu veya HDOP > 1,4 | 3D fix yok veya HDOP > 2,0 |
| EKF (EKF_STATUS_REPORT en kötü varyans) | ≥ 0,5 | ≥ 0,8 veya gerekli bayrak eksik |

- 3 s'den eski telemetri "veri yok" (gri) gösterilir; son değer asla yeşil kalmaz.
- Kritik: üst barda kırmızı dolgu + öne taşınır + güvenlik uyarısı + sesli uyarı (10 s'de bir) ve konuşma. Dikkat: amber + tek bip.
- İmzasız bağlantı hiçbir zaman yeşil "Bağlı" gösterilmez ("Bağlı · korumasız", amber).

---

## 7. Test stratejisi

| Seviye | Ne | Nasıl |
|---|---|---|
| Birim | Mesaj ayrıştırma, seq/kayıp hesabı, mod eşlemesi, parametre/görev durum makineleri, bağımlılık çözücü | `cargo test`, sahte link (mock) |
| Entegrasyon | Bağlan, parametre indir, görev yükle/indir, arm-kalkış-RTL | ArduPilot SITL'e karşı otomatik test (`tests/sitl/`), CI'da Linux üzerinde |
| Arayüz | Bileşenler | Vitest + React Testing Library |
| Donanım | Kalibrasyonlar, firmware, seri port | Elle, kontrol listesiyle (pervanesiz) |

Sahte link: Kaydedilmiş bir `.tlog` dosyasını oynatan `ReplayLink` — SITL açmadan arayüz geliştirmek için çok işe yarar.
