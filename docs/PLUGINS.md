# LunarUAV Eklenti (Plugin) Geliştirici Kılavuzu

> Durum: manifest okuma, bağımlılık çözümü, süreç başlatma (process start), JSON-RPC yaşam döngüsü (lifecycle), canlılık denetimi (heartbeat) ve lunar-plugin-sdk mevcuttur ve çalışmaktadır. Yaşam döngüsü dışındaki host→eklenti API çağrıları (041e) ve arayüz (UI) panelleri henüz uygulanmamıştır.

Bu belge, LunarUAV Yer Kontrol İstasyonu (GCS) için eklenti geliştirmek isteyen yazılımcılar için temel referans kılavuzudur. Eklenti mimarisi, bildirim dosyası (`plugin.toml`), bağımlılık çözücü, güvenlik izinleri ve JSON-RPC 2.0 protokolü bu belgede ayrıntılı olarak açıklanmıştır.

---

## 1. Eklenti Nedir?

LunarUAV eklenti sistemi, ana yer kontrol istasyonu çekirdeğine dokunmadan yeni özellikler, özel telemetri analizleri, harici donanım entegrasyonları ve otonom görev yetenekleri eklemeyi sağlar.

### Temel Çalışma İlkeleri
- **Ayrı İşletim Sistemi Süreci (Child Process):** Her eklenti LunarUAV ana uygulamasından bağımsız bir işletim sistemi süreci (child process) olarak başlatılır. Eklentide meydana gelen bir çökme (crash) veya bellek sızıntısı GCS uygulamasını etkilemez.
- **Standart Girdi/Çıktı (stdin/stdout):** Ana uygulama (Host) ile eklenti arasındaki iletişim, işletim sistemi boruları (pipes) üzerinden satır satır JSON-RPC 2.0 formatında gerçekleşir. Her mesaj tek bir satırdan (`\n` ile sonlanan) oluşur.
- **Standart Hata (stderr) Log Kanalı:** Eklentinin `stderr` çıktısı ana uygulama tarafından yakalanıp GCS loglama sistemine aktarılır (arayüzde Eklentiler sekmesinden incelenebilir).
- **Yüksek Hacimli Veri ve Akışlar:** Kamera görüntüleri, video akışları veya büyük ikili dosyalar JSON-RPC borusu üzerinden **aktarılmaz**. Video veya veri sağlayıcı eklentiler yerel bir akış adresi yayınlar (örneğin `rtsp://...`, `udp://...` veya paylaşılan bellek/dosya) ve istemciler doğrudan bu adrese bağlanır.

### Güvenlik Sınırları ve Korumalı Parametreler
LunarUAV, uçuş güvenliğini her şeyin üstünde tutar. Eklentilerin yetkileri güvenlik mekanizmalarıyla sınırlandırılmıştır:
- Eklentiler aracın kritik güvenlik ve yapılandırma parametrelerini **asla değiştiremez**.
- Failsafe parametreleri (`FS_*`, `BATT_FS_*`), Coğrafi Çit (Geofence) parametreleri (`FENCE_*`), Başlatma/Arming güvenlik parametreleri (`ARMING_*`) ile sensör kalibrasyon ve firmware yazma parametreleri eklentilerin erişimine tamamen kapalıdır.
- Eklenti `param_write` iznine sahip olsa dahi bu parametreleri yazma talepleri ana uygulama tarafından koşulsuz olarak reddedilir.
- Araç üzerinde hareket veya durum değişikliği oluşturacak tüm komutlar (`vehicle.command`, `vehicle.goto`) yetkilendirme denetiminden geçer ve eklenti kimliğiyle denetim kaydına (audit log) yazılır.

---

## 2. `plugin.toml` Bildirim (Manifest) Referansı

Her eklenti klasörünün kök dizininde bir `plugin.toml` dosyası bulunmak zorundadır. LunarUAV başlangıçta ve tarama sırasında bu dosyaları okuyarak eklentiyi kaydeder ve doğrular.

### Eklenti Konumları
Ana uygulama eklentileri şu arama yollarında otomatik olarak arar:
1. Proje/uygulama çalışma dizinindeki `plugins/` klasörü (örn. `<repo>/plugins/<eklenti-id>/plugin.toml`)
2. Kullanıcı ev dizini altındaki `.lunaruav/plugins/` klasörü:
   - Windows: `%USERPROFILE%\.lunaruav\plugins\<eklenti-id>\plugin.toml`
   - Linux/macOS: `~/.lunaruav/plugins/<eklenti-id>/plugin.toml`

### Alan Referansı

Bir `plugin.toml` dosyası aşağıdaki tabloları ve alanları içerebilir:

#### `[plugin]` Tablosu (Zorunlu)
Eklentinin kimlik ve meta verilerini tanımlar.

| Alan | Tip | Zorunlu mu? | Açıklama ve Kısıtlamalar |
|---|---|---|---|
| `id` | String | **Zorunlu** | Eklentinin benzersiz kimliği. Yalnızca küçük harfler (`a-z`), rakamlar (`0-9`), nokta (`.`), tire (`-`) ve alt çizgi (`_`) içerebilir. Boş bırakılamaz. Örn: `"ornek-a"`, `"lunar.kamera-takip"` |
| `name` | String | **Zorunlu** | Kullanıcı arayüzünde görüntülenecek anlaşılır eklenti adı. Örn: `"Örnek Eklenti A"` |
| `version` | String | **Zorunlu** | SemVer 2.0 formatında sürüm numarası (`MAJOR.MINOR.PATCH`). Örn: `"1.0.0"`, `"0.2.1"` |
| `description` | String | Opsiyonel | Eklentinin amacını anlatan kısa açıklama metni. Varsayılan: `""` |
| `authors` | Array of String | Opsiyonel | Eklenti yazar ve geliştiricilerinin listesi. Varsayılan: `[]` |
| `capabilities` | Array of String | Opsiyonel | Bu eklentinin sisteme sunduğu yetenekler (capabilities). Diğer eklentiler bu yetenek adlarıyla bağımlılık kurabilir. Varsayılan: `[]`. Örn: `["demo-source", "video-stream"]` |
| `permissions` | Array of String | Opsiyonel | Eklentinin talep ettiği izin adları listesi. Varsayılan: `[]` |

#### `[dependencies]` Tablosu (Opsiyonel)
Bu eklentinin çalışabilmesi için gereken diğer eklentileri ve yetenekleri tanımlar. İki farklı biçimde yazılabilir:

1. **Basit Sürüm Kuralı (Zorunlu Bağımlılık):**
   ```toml
   [dependencies]
   diger-eklenti = ">=1.0.0"
   temel-kaynak = "^0.2.0"
   ```
   - Anahtar, bağımlı olunan eklentinin `plugin.id` değeridir.
   - Değer, standart SemVer aralık ifadesidir (`>=`, `^`, `~`, `*`). Bu bağımlılık zorunludur (`optional = false`).

2. **Ayrıntılı Yapılandırma (Opsiyonel veya Yetenek Tabanlı):**
   ```toml
   [dependencies]
   gelismis-modul = { version = "^2.0.0", optional = true }
   kamera-kaynagi = { capability = "video-stream", optional = false }
   ```
   - `version` (String, Opsiyonel): Hedef eklentinin sağlaması gereken SemVer kuralı.
   - `capability` (String, Opsiyonel): Belirli bir eklenti adı yerine, bu yeteneği sunan herhangi bir eklentiye bağımlılık kurulmasını sağlar.
   - `optional` (Boolean, Opsiyonel): `true` ise bağımlılık bulunamadığında eklentinin çalışması engellenmez. Varsayılan: `false`.

#### `[requires]` Tablosu (Opsiyonel)
Sistem ve ortam düzeyindeki gereksinimleri belirtir.

| Alan | Tip | Varsayılan | Açıklama |
|---|---|---|---|
| `companion` | Boolean | `false` | `true` ise bu eklenti yalnızca drone üzerindeki Companion bilgisayarında (Lunar Agent) çalışır. GCS üzerinde yalnızca arayüz paneli yüklenir. |
| `capabilities` | Array of String | `[]` | Eklentinin ihtiyaç duyduğu genel yetenek adları. Listedeki her yetenek için sistemde aktif bir sağlayıcı eklenti bulunmalıdır. |

#### Üst Düzey `permissions` Alanı (Opsiyonel)
İzinler istenirse doğrudan dosyanın en üst seviyesinde de dizi olarak verilebilir:
```toml
permissions = ["telemetry_read", "vehicle_command"]
```
*Not:* Manifest ayrıştırıcı, hem `[plugin.permissions]` hem de üst düzey `permissions` alanlarını okur ve ikisini birleştirerek tek bir liste oluşturur (yinelenenler elenir).

#### `[entrypoint]` Tablosu (Opsiyonel)
Eklentinin çalıştırılma yöntemi ve giriş noktaları.

| Alan | Tip | Varsayılan | Açıklama |
|---|---|---|---|
| `bin` | String | `None` | Derlenmiş ikili (binary) dosya yolu. Eklenti klasörüne göre görelidir. Örn: `"bin/eklenti"` veya `"target/release/eklenti"` |
| `main_py` | String | `None` | Python giriş dosyası yolu. Örn: `"main.py"` |
| `ui` | String | `None` | Ayrılmış alan; yerel masaüstü arayüzünde özel eklenti panelleri henüz desteklenmemektedir. |

#### `[settings]` Tablosu (Opsiyonel)
Eklentinin `data_dir` klasörü içindeki hangi TOML ayar dosyalarının GCS arayüzünden düzenlenebileceğini bildirir.

| Alan | Tip | Varsayılan | Açıklama |
|---|---|---|---|
| `files` | Array of String | `[]` | Eklentinin `data_dir` klasörüne göre yalın göreli `.toml` dosya adları (örn. `["ayarlar.toml"]`). Güvenlik gereği `/`, `\`, `..`, mutlak yol ve `.toml` dışı uzantılar uyarıyla elenir. |

```toml
[settings]
files = ["ayarlar.toml"]
```

### Örnek `plugin.toml`

```toml
[plugin]
id = "lunar.hedef-tespit"
name = "Hedef Tespit Modülü"
version = "1.1.0"
description = "Görüntü işleme akışından hedef tespiti yapar ve araca güdümlü uçuş komutları iletir."
authors = ["LunarUAV Yazılım Takımı <dev@lunaruav.org>"]
capabilities = ["target-tracking"]
permissions = ["telemetry_read", "vehicle_command"]

[dependencies]
kamera-eklentisi = { capability = "video-stream", optional = false }
analiz-araci = { version = ">=0.5.0", optional = true }

[requires]
companion = false
capabilities = ["demo-source"]

[entrypoint]
bin = "target/release/lunar-hedef-tespit"
```

---

## 3. Bağımlılıklar (Dependencies)

LunarUAV Plugin Host (`lunar-plugin-host`), sistemdeki tüm eklentilerin manifestlerini tarar ve bağımlılık grafını çözer.

### Bağımlılık Çözüm Kuralları
1. **İsim ve SemVer ile Çözüm:**
   - Eklenti adı (`id`) sistemde yüklü eklentiler arasında aranır.
   - Eklenti kurulu değilse: Bağımlılık zorunluysa eklenti `MissingDeps(["<id> (kurulu değil)"])` durumuna geçer.
   - Eklenti kurulu ancak kullanıcı tarafından kapatılmışsa: `MissingDeps(["<id> (devre dışı)"])` durumuna geçer.
   - Eklenti kurulu ancak sürümü `version` kuralını sağlamıyorsa: `MissingDeps(["<id> (sürüm uyumsuz: <mevcut> uymuyor <istenen>)"])` durumuna geçer.
2. **Yetenek (Capability) ile Çözüm:**
   - Bir eklenti `capability = "yetenek-adi"` veya `requires.capabilities = ["yetenek-adi"]` bildirdiğinde, host sistemde `plugin.capabilities` listesinde bu yeteneği sunan eklentileri arar.
   - Yeteneği sağlayan ve aktif olan ilk eklenti eşleştirilir.
   - Aktif bir sağlayıcı bulunamazsa ve bağımlılık zorunluysa: `MissingDeps(["yetenek: <ad> (sağlayıcı yok)"])` durumu atanır.
3. **Opsiyonel Bağımlılıklar:**
   - `optional = true` olarak işaretlenen bağımlılıklar sistemde yoksa, devre dışıysa veya sürümü uymuyorsa eklentinin durumunu bozmaz; eklenti `Ready` kalmaya devam eder.

### Döngüsel Bağımlılık Tespiti (Cycle Detection)
Eklentiler birbirine döngüsel bağımlılık içeriyorsa (örneğin A → B, B → C, C → A):
- Bağımlılık grafında Derinlik Öncelikli Arama (DFS) algoritması çalıştırılır.
- Ziyaret durumları (0 = ziyaret edilmedi, 1 = incelenen yolda, 2 = tamamlandı) takip edilerek çevrim yakalanır.
- Döngüye giren **tüm eklentiler** derhal `PluginState::Error("Döngüsel bağımlılık tespit edildi")` durumuna alınır. Döngüdeki hiçbir eklentinin çalışmasına izin verilmez.

### Başlangıç Sıralaması (Topological Sort)
Eklentilerin doğru sırada ayağa kaldırılması için Kahn algoritması kullanılır:
- Eğer A eklentisi B eklentisine bağımlıysa, sistem önce B'yi başlatmalıdır.
- Yalnızca `Ready` veya `Running` durumunda olan eklentiler sıralamaya dahil edilir.
- Giriş derecesi (in-degree) sıfır olan (başka bir eklentiye bağımlı olmayan) eklentilerden başlanarak doğrusal ve güvenli bir `start_order` dizisi üretilir.

### Yaşam Döngüsü ve Zincirleme Etkiler (Cascading)
Host kodunda bağımlılık durumlarının yönetimi şu kurallarla işletilir:
- Eğer bir eklenti kullanıcı tarafından kapatılırsa (`Disabled`), eksik bağımlılığa sahip olursa (`MissingDeps`) veya hata verirse (`Error`):
- Ona bağımlı olan tüm eklentiler otomatik olarak `PluginState::Waiting(...)` durumuna alınır ve bekletilir.
- `Waiting` durumundaki eklentinin detayında hangi bağımlılık yüzünden bekletildiği açıkça belirtilir (örneğin `"ornek-a (devre dışı)"`).
- **Kullanıcı Onayı:** Kullanıcı arayüzde bir eklentiyi kapatmak istediğinde, `active_dependents_of(plugin_id)` çağrılarak bu eklentiye bağımlı olan ve şu an aktif çalışan diğer eklentiler listelenir; kullanıcıya bağımlı eklentilerin de etkileneceğini bildiren onay penceresi sunulur.
- *(Planlanan):* Süreç yürütme aşaması eklendiğinde, eklenti sürecinin çökmesi durumunda da (`Crashed`) bağımlı eklentilerin zincirleme olarak `Waiting` durumuna geçmesi ve kalp atışı (heartbeat / ping) denetimleri devreye alınacaktır. Mevcut kodda `Crashed` enum tipi tanımlıdır ancak henüz eklenti süreçleri başlatılmadığı için çalışma zamanında bu duruma geçiş yapılmamaktadır.

### Eklenti Durumları (`PluginState`)
Host tarafından yönetilen durumlar şunlardır:

| Durum | JSON Tipi (`type`) | Açıklama |
|---|---|---|
| `Disabled` | `"disabled"` | Kullanıcı tarafından arayüzden devre dışı bırakılmış. |
| `MissingDeps` | `"missingDeps"` | Zorunlu bağımlılıklar eksik, sürümü uyumsuz veya devre dışı. |
| `Error` | `"error"` | Bozuk manifest veya döngüsel bağımlılık hatası. |
| `Ready` | `"ready"` | Tüm bağımlılıklar sağlandı, çalışmaya hazır. |
| `Running` | `"running"` | Süreç başlatıldı ve arka planda aktif çalışıyor *(Planlanan — süreç başlatma henüz uygulanmadı)*. |
| `Waiting` | `"waiting"` | Bağımlı olduğu bir eklenti devre dışı bırakıldığı veya eksik olduğu için bekletiliyor. |
| `Crashed` | `"crashed"` | Eklenti süreci beklenmedik bir şekilde sonlandı veya çöktü *(Planlanan — enum türü mevcuttur ancak henüz süreç takibi veya çökme tespiti yapılmamaktadır)*. |

---

## 4. İzinler (Permissions)

Eklentiler sistem kaynaklarına doğrudan erişemez. İhtiyaç duydukları yetkileri `plugin.toml` içinde bildirmelidirler. Ana uygulama, gelen her JSON-RPC isteğinde çağıran eklentinin ilgili izne sahip olup olmadığını denetler.

### Tanımlı İzinler

| İzin Adı | Kapsam ve Açıklama | Açtığı Metotlar |
|---|---|---|
| `telemetry_read` | Araç telemetrisini ve olay yolu (bus) mesajlarını okuma, konulara abone olma izni. | `bus.subscribe`, `telemetry` |
| `vehicle_command` | Araca sınırlı uçuş komutları gönderme ve yönlendirme izni (`set_mode`, `rtl`, `land`, `pause`, `vehicle.goto`). Kritik komutlar (`arm`, `disarm`, `takeoff`, `reboot`, motor test vb.) engellenir. | `vehicle.command`, `vehicle.goto` |
| `param_read` | Aracın mevcut parametre değerlerini sorgulama ve okuma izni. | `param.get` |
| `param_write` | Aracın parametre değerlerini güncelleme izni. *(Korumalı parametreler hariç)* | `param.set` |

### İzin Gerektirmeyen Güvenli Metotlar
Aşağıdaki işlemler genel güvenlik sınırları içinde kaldığı için özel bir izin gerektirmez:
- `bus.publish`: Yalnızca eklentinin kendi ad alanına (`Plugin("<id>/...")`) yayın yapması koşuluyla izin gerektirmez.
- `service.call`: Yalnızca bağımlılık bildiriminde yer alan diğer eklentilerin servislerini çağırmak için kullanılır.
- `ui.notify`: Kullanıcı arayüzünde bilgi/uyarı mesajı göstermek için kullanılır.
- `storage.get` / `storage.set`: Eklentinin kendine ait izole anahtar-değer yapılandırma deposuna erişim sağlar.

---

## 5. JSON-RPC API (041i ile sınırlı araç komutları ve parametre yazma uygulandı)

Bu bölümdeki şemalar ve metot tanımları docs/SPEC.md bölüm 4'ten alınmıştır. 041i aşamasıyla birlikte eklentiler kendi manifest izinleriyle (`vehicle_command`, `param_write`) sınırlı araç komutları (`set_mode`, `rtl`, `land`, `pause` / BRAKE, GUIDED modunda `vehicle.goto`) gönderebilir ve korumasız parametreleri (`param.set`) güncelleyebilir. Pilot onayı gerektiren arm/takeoff gibi komutlar ve korumalı parametreler (`FS_*`, `FENCE_*`, `ARMING_*`, vb.) engellenir; tüm işlemler "eklenti:<id>" kullanıcısıyla denetim kütüğüne (audit log) işlenir.

Host ile eklenti arasındaki iletişim **JSON-RPC 2.0** spesifikasyonuna dayanır.
- Tüm mesajlar `UTF-8` kodlamasında ve tek satırda gönderilir.
- İstekler (`id` alanı içeren), Yanıtlar (`result` veya `error` içeren) ve Bildirimler (`id` alanı içermeyen) olmak üzere 3 mesaj tipi bulunur.

### A. Host → Eklenti (Host Tarafından Çağrılan Metotlar)

#### 1. `initialize` (İstek)
Eklenti süreci başlatıldığında host'un gönderdiği ilk mesajdır. Eklentinin yapılandırma bilgilerini, verilen izinleri ve çözümlenmiş bağımlılık sürümlerini iletir.

- **Host İsteği:**
```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "initialize",
  "params": {
    "core_api": "1",
    "plugin_id": "lunar.hedef-tespit",
    "granted_permissions": ["telemetry_read", "vehicle_command"],
    "dependencies": {
      "ornek-a": "0.1.0"
    },
    "data_dir": "/home/kullanici/.lunaruav/plugin-data/lunar.hedef-tespit/files",
    "lang": "tr"
  }
}
```
- `data_dir`: Eklentinin kalıcı dosya yazabileceği izole veri klasörünün mutlak yolu (`<storage_dir>/<plugin_id>/files`). Host gönderimden önce klasörü oluşturmayı dener.
- `lang`: Kullanıcı arayüzünün aktif dili (`"tr"` veya `"en"`).
- **Eklenti Yanıtı:**
```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "provides": ["target-tracking"],
    "topics": ["detections", "status"]
  }
}
```

#### 2. `start` (Bildirim)
Tüm bağımlılıklar hazır olduğunda eklentinin ana işlevini başlatmasını bildirir.
```json
{
  "jsonrpc": "2.0",
  "method": "start",
  "params": {}
}
```

#### 3. `ping` (İstek / Canlılık Denetimi)
Host her 2 saniyede bir eklentiye `ping` göndererek sürecin kilitlenmediğini doğrular. Üst üste 3 kez yanıt vermeyen eklentiler yanıt vermiyor (unresponsive) kabul edilir.
- **Host İsteği:**
```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "ping",
  "params": {}
}
```
- **Eklenti Yanıtı:**
```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "result": "pong"
}
```

#### 4. `shutdown` (İstek)
Eklentinin güvenli bir şekilde kapatılması için gönderilir. Eklentinin kaynaklarını serbest bırakması ve 5 saniye içinde sonlanması beklenir. 5 saniye içinde çıkmayan süreçler işletim sistemi düzeyinde sonlandırılır.
- **Host İsteği:**
```json
{
  "jsonrpc": "2.0",
  "id": 3,
  "method": "shutdown",
  "params": {
    "reason": "user_requested"
  }
}
```
- **Eklenti Yanıtı:**
```json
{
  "jsonrpc": "2.0",
  "id": 3,
  "result": {
    "clean": true
  }
}
```

#### 5. `bus.event` (Bildirim)
Eklentinin abone olduğu konularda (`"telemetry"`) yeni veri geldiğinde host tarafından iletilen bildirimdir. Bilinmeyen veya henüz alınmamış alanlar `null` olarak gönderilir (`connected` ve `time_unix_ms` her zaman doludur).
```json
{
  "jsonrpc": "2.0",
  "method": "bus.event",
  "params": {
    "topic": "telemetry",
    "data": {
      "connected": true,
      "sysid": 1,
      "armed": true,
      "mode": "GUIDED",
      "lat": 41.015137,
      "lon": 28.97953,
      "alt": 15.4,
      "alt_msl": 125.4,
      "heading": 182.0,
      "groundspeed": 4.2,
      "climb": 0.5,
      "roll": 1.1,
      "pitch": -2.3,
      "gps_fix": "3D_FIX",
      "satellites": 14,
      "hdop": 0.9,
      "battery_voltage": 22.4,
      "battery_current": 12.8,
      "battery_percent": 78,
      "home_lat": 41.015,
      "home_lon": 28.979,
      "dist_home_m": 46.9,
      "ekf_variance_max": 0.12,
      "time_unix_ms": 1797519845000
    }
  }
}
```

##### Telemetri Alanları (`topic = "telemetry"`)

| Anahtar | Tip | Açıklama |
|---|---|---|
| `armed` | `bool \| null` | Araç arm durumu (`true`: arm'lı, `false`: disarm). |
| `mode` | `string \| null` | ArduPilot uçuş modu adı (ör. `"GUIDED"`, `"LOITER"`). |
| `lat` | `f64 \| null` | Enlem (derece). |
| `lon` | `f64 \| null` | Boylam (derece). |
| `alt` | `f32 \| null` | Home noktasına göre bağıl irtifa (metre). |
| `battery_voltage` | `f32 \| null` | Batarya gerilimi (Volt). |
| `battery_percent` | `i8 \| null` | Kalan batarya yüzdesi (`0–100`). |
| `gps_fix` | `string \| null` | GPS kilit türü (ör. `"3D_FIX"`, `"RTK_FIXED"`). |
| `connected` | `bool` | GCS–araç bağlantısı aktif mi (`SessionStatus::Connected`). |
| `sysid` | `u8 \| null` | Aktif aracın MAVLink `system_id` değeri. |
| `alt_msl` | `f32 \| null` | Deniz seviyesine göre irtifa (metre MSL). |
| `heading` | `f32 \| null` | Yönelim / pusula açısı (`0–360` derece). |
| `groundspeed` | `f32 \| null` | Yer hızı (m/s). |
| `climb` | `f32 \| null` | Tırmanma hızı (m/s). |
| `roll` | `f32 \| null` | Yatış açısı (derece). |
| `pitch` | `f32 \| null` | Yunuslama açısı (derece). |
| `satellites` | `u8 \| null` | Görünür GNSS uydu sayısı. |
| `hdop` | `f32 \| null` | Yatay seyreltme katsayısı (HDOP). |
| `battery_current` | `f32 \| null` | Anlık batarya akımı (Amper). |
| `home_lat` | `f64 \| null` | Home noktası enlemi (derece). |
| `home_lon` | `f64 \| null` | Home noktası boylamı (derece). |
| `dist_home_m` | `f32 \| null` | Konum ile Home arası Haversine mesafesi (metre). |
| `ekf_variance_max` | `f32 \| null` | EKF durum raporundaki en yüksek varyans değeri. |
| `time_unix_ms` | `u64` | Host duvar saati (Unix epoch milisaniye). |

---

### B. Eklenti → Host (Eklenti Tarafından Çağrılan Metotlar)

#### 1. `bus.subscribe`
Olay yolu (bus) üzerindeki telemetri ve durum verilerine abone olur.
- **Gerekli İzin:** `telemetry_read`
- **İstek:**
```json
{
  "jsonrpc": "2.0",
  "id": 101,
  "method": "bus.subscribe",
  "params": {
    "topic": "VehicleState",
    "max_hz": 10
  }
}
```
- **Başarılı Yanıt:**
```json
{
  "jsonrpc": "2.0",
  "id": 101,
  "result": {
    "subscribed": true,
    "topic": "VehicleState"
  }
}
```

#### 2. `bus.publish`
Eklentinin kendi konusuna veri yayınlamasını sağlar. Eklentiler yalnızca kendi kimlikleriyle başlayan konulara (`Plugin("<id>/...")`) yayın yapabilir.
- **Gerekli İzin:** Yok (Konu denetimi uygulanır)
- **İstek:**
```json
{
  "jsonrpc": "2.0",
  "id": 102,
  "method": "bus.publish",
  "params": {
    "topic": "lunar.hedef-tespit/detections",
    "data": {
      "target_found": true,
      "confidence": 0.94,
      "bbox": [100, 150, 200, 250]
    }
  }
}
```
- **Başarılı Yanıt:**
```json
{
  "jsonrpc": "2.0",
  "id": 102,
  "result": {
    "published": true
  }
}
```

#### 3. `service.call`
Bağımlı olunan başka bir eklentinin sunduğu servisi çağırmak için kullanılır. Host bu çağrıya aracılık eder.
- **Gerekli İzin:** Yok (Hedef eklenti manifest bağımlılıklarında yer almalıdır)
- **İstek:**
```json
{
  "jsonrpc": "2.0",
  "id": 103,
  "method": "service.call",
  "params": {
    "plugin": "kamera-eklentisi",
    "method": "get_stream_url",
    "params": {}
  }
}
```
- **Başarılı Yanıt:**
```json
{
  "jsonrpc": "2.0",
  "id": 103,
  "result": {
    "url": "rtsp://192.168.1.100:8554/live"
  }
}
```

#### 4. `vehicle.command`
Araca izin verilen sınırlı MAVLink komutlarını gönderir. Yalnızca `"set_mode"` (parametre `{ "mode": u32 }`; sadece AUTO 3, GUIDED 4, LOITER 5, RTL 6, LAND 9, POSHOLD 16, BRAKE 17 — pilot gerektiren STABILIZE/ACRO/FLIP gibi modlar reddedilir), `"rtl"`, `"land"` ve `"pause"` (BRAKE mod 17, GCS Duraklat ile aynı) komutlarına izin verilir. Diğer tüm komutlar (`arm`, `disarm`, `takeoff`, motor test, ESC, kalibrasyon, reboot, firmware, görev yükleme/başlatma vb.) `-32001` (`PERMISSION_DENIED`) kodu ve `"Eklentiler bu komutu gönderemez: <cmd>"` mesajıyla derhal reddedilir. Gönderilen her komut `eklenti:<id>` kullanıcısıyla denetim kütüğüne (audit log) ve GCS olay akışına yazılır.
- **Gerekli İzin:** `vehicle_command`
- **İstek (RTL Örneği):**
```json
{
  "jsonrpc": "2.0",
  "id": 104,
  "method": "vehicle.command",
  "params": {
    "cmd": "rtl"
  }
}
```
- **İstek (set_mode Örneği):**
```json
{
  "jsonrpc": "2.0",
  "id": 104,
  "method": "vehicle.command",
  "params": {
    "cmd": "set_mode",
    "params": {
      "mode": 4
    }
  }
}
```
- **Başarılı Yanıt:**
```json
{
  "jsonrpc": "2.0",
  "id": 104,
  "result": null
}
```

#### 5. `vehicle.goto`
Aracı belirlenen konuma yönlendirir (`SET_POSITION_TARGET_GLOBAL_INT`). Araç mutlaka `GUIDED` modunda olmalıdır; aksi halde `"Buraya git sadece GUIDED modda"` hatası döner. Gönderilen yönlendirme `eklenti:<id>` kullanıcısıyla denetim kütüğüne yazılır.
- **Gerekli İzin:** `vehicle_command`
- **İstek:**
```json
{
  "jsonrpc": "2.0",
  "id": 105,
  "method": "vehicle.goto",
  "params": {
    "lat": 41.015137,
    "lon": 28.979530,
    "alt": 25.0
  }
}
```
- **Başarılı Yanıt:**
```json
{
  "jsonrpc": "2.0",
  "id": 105,
  "result": null
}
```

#### 6. `param.get`
Araçtan belirli bir parametrenin anlık değerini okur.
- **Gerekli İzin:** `param_read`
- **İstek:**
```json
{
  "jsonrpc": "2.0",
  "id": 106,
  "method": "param.get",
  "params": {
    "name": "WPNAV_SPEED"
  }
}
```
- **Başarılı Yanıt:**
```json
{
  "jsonrpc": "2.0",
  "id": 106,
  "result": {
    "name": "WPNAV_SPEED",
    "value": 500.0
  }
}
```

#### 7. `param.set`
Araç üzerindeki korumasız bir parametrenin değerini günceller (`confirm_critical = false`). Değiştirilen parametre `eklenti:<id>` kullanıcısıyla denetim kütüğüne yazılır.
- **Gerekli İzin:** `param_write`
- **Güvenlik Reddi:** Değiştirilmek istenen parametre korumalı listede (`FS_*`, `FENCE_*`, `ARMING_*`, `BATT_FS_*`, `BATT_LOW`, `BATT_CRT`, `INS_*`, `COMPASS_*`, `AHRS_*`, `EK3_*`, `SYSID_*`, `SERIAL*`, `BRD_*`, `SR*`, `MOT_*`, `ESC_*`, `RC*`, `FLTMODE*`) yer alıyorsa çağrı `-32002` (`PROTECTED_PARAM`) hata kodu ve `"Korunan parametre eklentiden yazılamaz: <name>"` mesajıyla derhal reddedilir.
- **İstek:**
```json
{
  "jsonrpc": "2.0",
  "id": 107,
  "method": "param.set",
  "params": {
    "name": "WPNAV_SPEED",
    "value": 600.0
  }
}
```
- **Başarılı Yanıt:**
```json
{
  "jsonrpc": "2.0",
  "id": 107,
  "result": {
    "name": "WPNAV_SPEED",
    "value": 600.0,
    "status": "ACCEPTED"
  }
}
```

#### 8. `ui.notify`
GCS arayüzünde kullanıcıya bilgi, uyarı veya hata bildirimi gösterir.
- **Gerekli İzin:** Yok
- **Göründüğü Yerler:**
  - **Olay Günlüğü (Event Log):** Tüm bildirimler oturum olay günlüğüne (`EventSource::Gcs`) `"<Eklenti Adı>: <metin>"` biçiminde eklenir (manifestteki `plugin.name`, yoksa `plugin.id` kullanılır).
  - **Ekran Bildirimi (Toast):** Tüm sayfalarda ekranın alt orta kısmında açılır uyarı olarak gösterilir (*Ayarlar > Genel > Sesli uyarılar > Eklenti uyarılarını ekranda göster* seçeneğinden kapatılabilir).
  - **Sesli Uyarı (TTS):** Yalnızca `"warning"` ve `"error"` düzeyindeki bildirimlerin metni sesli uyarı motoru tarafından okunur (*Ayarlar > Genel > Sesli uyarılar > Eklenti uyarılarını sesli oku (uyarı ve hata)* seçeneğinden kapatılabilir; üst çubuktaki sessize alma ve `LUNAR_MUTE` kurallarına uyar).
- **Bildirim Düzeyleri (`level`):**
  - `"info"`: Olay günlüğünde Bilgi, ekranda yeşil/normal açılır uyarı olarak görünür; sesli okunmaz. Tanınmayan `level` değerleri de `"info"` kabul edilir.
  - `"warning"`: Olay günlüğünde Uyarı, ekranda kehribar (amber) açılır uyarı olarak görünür ve sesli okunur.
  - `"error"`: Olay günlüğünde Hata, ekranda kırmızı açılır uyarı olarak görünür ve sesli okunur.
- **Sınırlar ve Hız Kısıtları:**
  - **Metin Sınırı:** Kontrol karakterleri temizlenir ve `text` alanı en fazla **200 karakter** (UTF-8 karakter güvenli) ile kırpılır.
  - **Kuyruk Sınırı:** Bekleyen arayüz bildirim kuyruğu en fazla **50** bildirim tutar (dolduğunda en eski kayıt düşürülür).
  - **Ekran Bildirimi Hız Sınırı:** Eklenti başına en fazla **2 saniyede 1** açılır uyarı gösterilir (fazlası olay günlüğüne yazılmaya devam eder).
  - **Sesli Okuma Hız Sınırı:** Eklenti başına en fazla **6 saniyede 1**, tüm eklentiler genelinde en fazla **3 saniyede 1** okuma yapılır; aynı eklentiden gelen özdeş metin **30 saniyede en fazla 1 kez** sesli okunur.
- **İstek:**
```json
{
  "jsonrpc": "2.0",
  "id": 108,
  "method": "ui.notify",
  "params": {
    "level": "info",
    "text": "Hedefe kilitlendi, takip başlatılıyor."
  }
}
```
- **Başarılı Yanıt:**
```json
{
  "jsonrpc": "2.0",
  "id": 108,
  "result": {
    "displayed": true
  }
}
```

#### 9. `storage.get` ve `storage.set`
Eklentinin kalıcı ayarlarını host üzerinden saklamasını ve okumasını sağlar. Veriler eklenti kimliğine göre izole edilmiş bir alanda depolanır.
- **Gerekli İzin:** Yok
- **Kaydetme İsteği (`storage.set`):**
```json
{
  "jsonrpc": "2.0",
  "id": 109,
  "method": "storage.set",
  "params": {
    "key": "confidence_threshold",
    "value": 0.85
  }
}
```
- **Okuma İsteği (`storage.get`):**
```json
{
  "jsonrpc": "2.0",
  "id": 110,
  "method": "storage.get",
  "params": {
    "key": "confidence_threshold"
  }
}
```
- **Okuma Yanıtı:**
```json
{
  "jsonrpc": "2.0",
  "id": 110,
  "result": {
    "key": "confidence_threshold",
    "value": 0.85
  }
}
```

---

### Hata Kodları (Error Codes)

Başarısız JSON-RPC yanıtlarında `error` nesnesi döner:
```json
{
  "jsonrpc": "2.0",
  "id": 107,
  "error": {
    "code": -32001,
    "message": "Korumalı parametre: Eklentiler failsafe parametrelerini değiştiremez.",
    "data": { "param": "FS_THR_ENABLE" }
  }
}
```

Sistemde kullanılan hata kodları tablosu:

| Kod | Tanım | Açıklama |
|---|---|---|
| `-32700` | Parse Error | JSON ayrıştırma hatası. Geçersiz JSON sözdizimi gönderildi. |
| `-32600` | Invalid Request | Gönderilen JSON geçerli bir JSON-RPC 2.0 nesnesi değil veya geçersiz istek durumu (ör. GUIDED olmayan modda `vehicle.goto`). |
| `-32601` | Method Not Found | İstenen metot host tarafından tanınmıyor veya desteklenmiyor. |
| `-32602` | Invalid Params | Metot parametreleri eksik, yanlış tipte veya geçersiz. |
| `-32603` | Internal Error | Host tarafında beklenmeyen bir iç hata oluştu. |
| `-32001` | Permission Denied | Eklenti bu metodu çağırmak için gerekli izne (`vehicle_command`, `param_write`, vb.) sahip değil veya eklentilere izin verilmeyen bir komut (`arm`, `takeoff`, vb.) gönderildi. |
| `-32002` | Protected Param | Güvenlik ihlali: Korumalı parametre (`FS_*`, `FENCE_*`, `ARMING_*`, `BATT_FS_*`, kalibrasyon) değiştirilmeye çalışıldı. |
| `-32003` | Not Connected | Bağlı araç yokken araç komutu veya parametre işlemi çağrıldı. |
| `-32004` | Timeout | Host yanıt zaman aşımı. |

---

## 6. Bugün Bir Eklenti Nasıl Eklenir?

Bugün sisteme yeni bir eklenti eklemek ve çalıştırmak için şu adımları izleyebilirsiniz:

1. Proje kök dizinindeki `plugins/` klasörü altında (veya kullanıcı ev dizinindeki `~/.lunaruav/plugins/` altında) eklentinizin kimliğiyle bir klasör oluşturun: `plugins/<id>/`
2. Klasörün içine bir `plugin.toml` dosyası ekleyerek eklenti meta verilerini, yeteneklerini, bağımlılıklarını ve giriş noktasını (`[entrypoint] bin`) tanımlayın.

Depoda yer alan `plugins/ornek-a` ve `plugins/ornek-b` eklentileri gerçek ve çalışan manifest örnekleridir:

**`plugins/ornek-a/plugin.toml`:**
```toml
[plugin]
id = "ornek-a"
name = "Örnek Eklenti A"
version = "0.1.0"
description = "demo-source yeteneği sunan örnek eklenti"
authors = ["LUNAR UAV"]
capabilities = ["demo-source"]
permissions = ["telemetry_read"]

[entrypoint]
bin = "bin/ornek-a"
```

**`plugins/ornek-b/plugin.toml`:**
```toml
[plugin]
id = "ornek-b"
name = "Örnek Eklenti B"
version = "0.1.0"
description = "demo-source yeteneğine bağımlı örnek eklenti"
authors = ["LUNAR UAV"]
capabilities = []
permissions = ["telemetry_read", "vehicle_command"]

[requires]
capabilities = ["demo-source"]
```

### `ornek-a` İkilisinin Derlenmesi ve Yerleştirilmesi

`ornek-a` eklentisi `crates/lunar-plugin-sdk` içinde tanımlı bir ikili hedeftir (`examples/ornek_a.rs`). Derlemek ve eklenti klasörüne yerleştirmek için:

1. **Eklentiyi derleyin:**
   ```bash
   cargo build -p lunar-plugin-sdk --bin ornek-a --release
   ```
2. **Çalıştırılabilir dosyayı yerleştirin:**
   - **Linux / macOS:**
     ```bash
     mkdir -p plugins/ornek-a/bin
     cp target/release/ornek-a plugins/ornek-a/bin/ornek-a
     ```
   - **Windows (PowerShell):**
     ```powershell
     New-Item -ItemType Directory -Force -Path plugins/ornek-a/bin
     Copy-Item target/release/ornek-a.exe plugins/ornek-a/bin/ornek-a.exe
     ```

### `ornek-a` Davranışları
- **Başlangıç:** Host'tan `start` bildirimi geldiğinde kullanıcı arayüzüne `ui.notify` ile `{ level: "info", text: "Örnek eklenti A çalışıyor" }` bildirimi gönderir.
- **İstek Yanıtlama:** `demo.hello` JSON-RPC isteği aldığında `{ "mesaj": "merhaba" }` yanıtını üretir.

---

## 7. SDK (`lunar-plugin-sdk`)

`crates/lunar-plugin-sdk` kasası, Rust ile senkron, hafif ve hızlı bir şekilde eklenti geliştirmek için tasarlanmıştır. Yalnızca `std` ve `serde_json` bağımlılıklarını kullanır.

### Temel Bileşenler

1. **`Plugin` Trait'i:**
   ```rust
   pub trait Plugin {
       fn initialize(&mut self, ctx: &InitContext) -> Result<InitResult, String>;
       fn start(&mut self, host: &HostHandle) {}
       fn on_event(&mut self, topic: &str, data: &Value, host: &HostHandle) {}
       fn on_request(&mut self, method: &str, params: &Value, host: &HostHandle) -> Result<Value, (i64, String)> {
           Err((METHOD_NOT_FOUND, "method not found".to_string()))
       }
       fn shutdown(&mut self) {}
   }
   ```

2. **`InitContext` ve `Telemetry` Yardımcıları:**
   - `ctx.data_dir: Option<PathBuf>`: Eklentiye ayrılmış veri klasörü.
   - `ctx.lang: String` ve `ctx.is_english() -> bool`: Arayüz dili (`"tr"` / `"en"`).
   - `Telemetry::from_value(data: &Value) -> Option<Telemetry>`: `bus.event` ile gelen JSON verisini tiplenmiş yapıya ayrıştırır (tüm telemetri alanları `Option<_>`, `connected: bool`).
   - `subscribe_telemetry(host, max_hz) -> Result<(), (i64, String)>`: `"telemetry"` konusuna belirtilen frekansta (`0.1–10` Hz) abone olur.

3. **`HostHandle`:**
   - `notify_ui(level, text)`: Kullanıcı arayüzünde bildirim gösterir (`ui.notify`).
   - `publish(topic, data)`: Eklentinin bus konusuna veri yayınlar (`bus.publish`).
   - `call(method, params) -> Result<Value, (i64, String)>`: Host'a istek gönderir ve yanıt gelene kadar bloklar (stdin üzerinden gelen yanıtlarla korelasyon kurulur).
   - `log(text)`: Eklenti loglarını `stderr` kanalına aktarır.

4. **`run(plugin)` Döngüsü:**
   - `stdin` üzerinden satır satır JSON-RPC mesajlarını okur.
   - `initialize`, `ping` ("pong"), `shutdown` isteklerini otomatik yanıtlar ve yaşam döngüsünü yönetir.
   - `start` ve `bus.event` bildirimlerini ilgili trait metotlarına yönlendirir.
   - Bozuk veya geçersiz satırlarda (id biliniyorsa) `PARSE_ERROR` döner; asla paniklemez.

### 15 Satırlık Örnek Eklenti

```rust
use lunar_plugin_sdk::{run, HostHandle, InitContext, InitResult, Plugin};
use serde_json::Value;

struct MyPlugin;

impl Plugin for MyPlugin {
    fn initialize(&mut self, _ctx: &InitContext) -> Result<InitResult, String> {
        Ok(InitResult::default())
    }
    fn start(&mut self, host: &HostHandle) {
        host.notify_ui("info", "My plugin started");
    }
}

fn main() -> std::process::ExitCode {
    run(MyPlugin)
}
```

---

## 8. Resmî eklentiler

`crates/lunar-plugins-official` kasası, yalnızca `telemetry_read` izniyle çalışan (araca hiçbir komut göndermeyen veya parametre yazmayan) üç resmî eklenti sunar:

1. **`ucus-defteri` (`plugins/ucus-defteri/plugin.toml` — Uçuş Defteri)**
   - Telemetriyi 2 Hz'de dinler; araç arm olduğunda uçuşu başlatır, disarm olduğunda veya bağlantı kesildiğinde (`baglanti_koptu` notuyla) kapatır. 5 sn'den kısa ve 1 m'den alçak masaüstü arm/disarm denemelerini kaydetmez.
   - Çıktı dosyası: `<data_dir>/ucus-defteri.csv` (`no,baslangic_utc,sure_sn,maks_irtifa_m,maks_uzaklik_m,yol_m,maks_hiz_ms,batarya_bas_pct,batarya_son_pct,min_voltaj_v,harcanan_mah,sysid,modlar,not`).
   - Başlangıçta toplam uçuş geçmişini, her uçuş sonunda uçuş özetini `ui.notify` ile bildirir. `defter.ozet` JSON-RPC isteğine yanıt verir.
   - Kaydedilen uçuşlar GCS içinde **Analiz → Uçuş defteri** sekmesinde toplam istatistikler, filtreleme/sıralama ve CSV dışa aktarımıyla görüntülenebilir.

2. **`uyari-kurallari` (`plugins/uyari-kurallari/plugin.toml` — Uyarı Kuralları)**
   - `<data_dir>/kurallar.toml` dosyasından özel eşik kurallarını okur (dosya yoksa aktif dilde açıklamalı varsayılanları yazar; 120 m yasal irtifa sınırı, düşük uydu, düşük batarya, yüksek HDOP, evden uzaklaşma).
   - Yükselen kenarda tetiklenir, `tekrar_sn` aralığıyla yinelenir ve 2 ardışık yanlış örnekle yeniden kurulur. Dosya değiştiğinde otomatik yeniden yükler; `kurallar.listele` isteğine aktif kuralları döner.
   - GCS içinde **Eklentiler → Uyarı Kuralları → Kurallar** sekmesinden form ile düzenlenebilir (ekleme, silme, sıralama, varsayılanlara dönme; ayrıştırma hatasında ham TOML düzenleyici açılır). Dosya değiştiğinde eklenti yeniden başlatmaya gerek kalmadan ~5 sn içinde yeni kuralları yükler.

3. **`telemetri-kaydedici` (`plugins/telemetri-kaydedici/plugin.toml` — Telemetri Kaydedici)**
   - Ayarları `<data_dir>/ayarlar.toml` dosyasında saklar (`hz`, `her_zaman`, `en_fazla_dosya`, `udp_hedef`).
   - Kayıtları `<data_dir>/kayitlar/<UTC-zaman>.csv` dosyalarına yazar, limit aşımında en eski dosyaları temizler ve istenirse her örneği UDP üzerinden tek satır JSON olarak yayınlar.
   - `[settings] files = ["ayarlar.toml"]` tanımı sayesinde **Eklentiler → Telemetri Kaydedici → Ayarlar** sekmesinden canlı TOML sözdizimi denetimi ile düzenlenip **Kaydet** veya **Kaydet ve yeniden başlat** ile uygulanabilir.

### Uygulama İçi Ayar Düzenleyiciler
- **Kurallar sekmesi (`uyari-kurallari`):** Alan, karşılaştırma operatörü (`> ≥ < ≤`), eşik değeri, bildirim seviyesi (`Bilgi`/`Uyarı`/`Hata`), mesaj metni, `Sadece havada` ve `Tekrar (sn)` alanlarını satır satır düzenler; atomik yazım yapar ve kaydedilmemiş değişiklikleri sekmeler arasında korur.
- **Ayarlar sekmesi (`[settings].files` bildiren tüm eklentiler):** Her dosya için ayrı alt sekme, eşzamanlı TOML sözdizimi denetimi (satır/sütun hatası), atomik **Kaydet** ve **Kaydet ve yeniden başlat** eylemleri sunar. Dosya henüz oluşturulmamışsa bunu belirtir; bilinen resmî eklenti dosyaları için **Varsayılanı oluştur** seçeneği sunar.

### Derleme ve Kurulum

**Hazır paket (0.3.1 ve sonrası):** her release sayfasında `LunarGCS-plugins-<sürüm>-<windows|linux|macos>.zip` bulunur. İçindeki üç klasörü `~/.lunaruav/plugins/` (Windows: `%USERPROFILE%\.lunaruav\plugins\`) altına kopyalayıp Lunar GCS'yi yeniden başlatın.

Kaynaktan derlemek için:

```sh
# Tüm resmî eklentileri release olarak derle ve plugins/<id>/bin/ altına kopyala
./scripts/plugins/build-official.sh

# Ayrıca ~/.lunaruav/plugins/<id>/ (veya $LUNAR_HOME/plugins/<id>/) altına kur
./scripts/plugins/build-official.sh --install
```

---

## Python ile eklenti (5 dakikada)

Derleme yapmadan, yalnızca Python standart kütüphanesiyle (Python >= 3.8, üçüncü parti paket yok) eklenti yazabilirsiniz. Tek dosyalık SDK: [`sdk/python/lunar_plugin.py`](../sdk/python/lunar_plugin.py).

1. Şablon klasörlerinden birini `~/.lunaruav/plugins/<id>/` (Windows: `%USERPROFILE%\.lunaruav\plugins\<id>\`) altına kopyalayın.
2. `sdk/python/lunar_plugin.py` dosyasını `main.py` dosyasının yanına kopyalayın.
Windows'ta eklenti `py -3` başlatıcısıyla (python.org kurulumu), o yoksa `python` ile çalıştırılır; Linux/macOS'ta `python3`.

3. Lunar GCS'yi yeniden başlatın veya **Eklentiler → Yenile** düğmesine tıklayın.

Hazır şablonlar (tümü yalnızca `telemetry_read` izni kullanır):

- [`merhaba-python`](../sdk/python/examples/merhaba-python/) — Arm/disarm ve mod değişikliklerini günlüğe yazar ve bildirim gönderir.
- [`pil-gunlugu`](../sdk/python/examples/pil-gunlugu/) — Uçuş başına pil verilerini `<data_dir>/pil/<UTC>.csv` dosyasına kaydeder; `[settings]` `pil.toml` (`hucre_sayisi`, `min_hucre_v`) ile düşük hücre uyarısı verir.
- [`eve-uzaklik`](../sdk/python/examples/eve-uzaklik/) — Ev noktasından `[settings]` `uzaklik.toml` (`uyari_m`, varsayılan `400`) sınırını aştığında uyarı verir.

---

## 9. Henüz Uygulanmadı

Mevcut sistemde klasör tarama, manifest ayrıştırma, semver/yetenek tabanlı bağımlılık çözümü, eklenti süreçlerinin başlatılması (process start), JSON-RPC yaşam döngüsü (`initialize`, `start`, `shutdown`), canlılık denetimi (`ping` / heartbeat), salt-okunur host API'leri (`ui.notify`, `storage.get/set`, `param.get`, `bus.subscribe`), sınırlı araç komutları (`set_mode`, `rtl`, `land`, `pause`, GUIDED modunda `vehicle.goto`), korumasız parametre yazma (`param.set`), "eklenti:<id>" denetim kaydı ve Rust SDK (`lunar-plugin-sdk`) tamamlanmıştır (041i). Pilot onayı ve pervane uyarısı gerektiren arm/takeoff gibi kritik işlemler eklentilere tamamen kapalıdır.

Aşağıdaki özellikler ise henüz uygulanmamıştır:

- **Arayüz Panelleri:** Yerel masaüstü uygulamasında eklentilere ait özel arayüz (UI) panellerinin dinamik yüklenmesi henüz desteklenmemektedir.
- **Drone Tarafı Eklentiler (Lunar Agent):** Companion bilgisayarda (Lunar Agent) çalışacak eklentiler ve ajan köprüsü henüz geliştirilmemiştir.
