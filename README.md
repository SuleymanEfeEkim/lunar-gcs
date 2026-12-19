<div align="center">

<img src="docs/media/banner.svg" alt="Lunar GCS" width="100%">

<p>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-F97316?style=for-the-badge" alt="License: GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/rust-1.90%2B-0F131C?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 1.90+">
  <img src="https://img.shields.io/badge/ArduPilot-Copter-0F131C?style=for-the-badge" alt="ArduPilot Copter">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-0F131C?style=for-the-badge" alt="Windows | Linux | macOS | Android">
  <img src="https://img.shields.io/badge/status-alpha-C9D6F2?style=for-the-badge" alt="Status: alpha">
</p>

**[🇹🇷 Türkçe](#-türkçe)** &nbsp;·&nbsp; **[🇬🇧 English](#-english)**

</div>

---

## 🇹🇷 Türkçe

<div align="center">

<img src="docs/media/tour-tr.gif" alt="Lunar GCS sayfa turu" width="900">

<sub>Uçuş · Görev · Kurulum · Parametreler · Analiz · Simülasyon · Ayarlar</sub>

</div>

> ### Sıradan ve karmaşık yer istasyonu arayüzlerinden sıkıldın mı?
> O zaman **Lunar GCS** tam sana göre: ekranını widget'larla kendin tasarla, temayı ve dili seç, eksik bulduğun özelliği **eklenti SDK'sıyla** kendin ekle.

**Lunar GCS**, ArduPilot ile uçan çok rotorlu araçlar için yazılmış, **saf Rust** bir yer kontrol istasyonudur. Web motoru yok, Electron yok: tek bir hızlı masaüstü uygulaması. QGroundControl'ün sade uçuş ekranını Mission Planner'ın kurulum ve parametre derinliğiyle birleştirmeyi hedefler. İlk saha hedefi **TEKNOFEST**.

### Neden Lunar GCS?

<table>
<tr>
<td width="25%" valign="top">

#### 🛡️ Önce güvenlik
MAVLink 2 imzalama, yabancı GCS ve jamming tespiti, failsafe kontrolü olmadan arm yok.

</td>
<td width="25%" valign="top">

#### ✅ Asla sahte onay
Ekrandaki her "tamam", araçtan gelen gerçek bir mesaja dayanır. Veri yoksa "veri yok" yazar.

</td>
<td width="25%" valign="top">

#### ⚡ Hafif ve hızlı
Saf Rust + egui. 1024×600 küçük ekranlarda bile kaydırmadan sığar.

</td>
<td width="25%" valign="top">

#### 🧩 Modüler
Sürükle-bırak widget panosu, ayrı süreçte çalışan eklentiler, Türkçe / English.

</td>
</tr>
</table>

### 🎨 Kendine göre özelleştir

<img src="docs/media/theme-tr.gif" alt="Tema geçişi" width="420" align="right">

- **Ekranını sen tasarla:** Uçuş ekranında "Ekranı düzenle" ile panelleri sürükle, köşeden boyutlandır, göster/gizle. Yapay ufuk, pusula, sistem sağlığı, video, mesajlar… istediğin paneli ekle.
- **Birden fazla görünüm:** Test uçuşu, TEKNOFEST görevi, eğitim… her iş için ayrı düzen kaydet, çoğalt, **dışa / içe aktar** ve takım arkadaşlarınla paylaş.
- **Açık / koyu tema**, **Türkçe / English** arayüz, Türkçe ve İngilizce sesli uyarılar; hepsi yeniden başlatmadan.
- **Kendi kumandan:** Joystick / gamepad eşleme, harita kaynağı ve çevrimdışı harita ayarları.

<br clear="right">

### 🧩 Eklenti SDK'sı: kendi özelliğini ekle

Lunar GCS'nin çekirdeğine dokunmadan yeni özellik ekleyebilirsin. Eklentiler **ayrı süreçte** çalışır ve GCS ile `stdin`/`stdout` üzerinden **JSON-RPC 2.0** konuşur; yani **istediğin dilde** (Rust, Python, C++, Go…) yazılabilir. Bir eklenti çökerse GCS ayakta kalır.

```rust
use lunar_plugin_sdk::{run, HostHandle, InitContext, InitResult, Plugin};

struct Merhaba;

impl Plugin for Merhaba {
    fn initialize(&mut self, _ctx: &InitContext) -> Result<InitResult, String> {
        Ok(InitResult::default())
    }
    fn start(&mut self, host: &HostHandle) {
        host.notify_ui("info", "Merhaba Lunar!");
    }
}

fn main() -> std::process::ExitCode {
    run(Merhaba)
}
```

- **Rust SDK:** [`crates/lunar-plugin-sdk`](crates/lunar-plugin-sdk), örnekler: [`plugins/`](plugins)
- **Python SDK:** tek dosya, sadece standart kütüphane: [`sdk/python`](sdk/python) (hazır şablonlar: merhaba-python, pil-gunlugu, eve-uzaklik)
- **Hazır eklentiler:** Uçuş Defteri (**Analiz → Uçuş defteri** sekmesinde toplamlar ve CSV dışa aktarımla görüntülenir), Uyarı Kuralları (örn. 120 m sınırı), Telemetri Kaydedici (CSV). Release sayfasındaki `LunarGCS-plugins-*.zip` paketini `~/.lunaruav/plugins/` altına açman yeterli — [`crates/lunar-plugins-official`](crates/lunar-plugins-official)
- **Tam kılavuz:** [docs/PLUGINS.md](docs/PLUGINS.md) (`plugin.toml`, bağımlılıklar, izinler, tüm RPC metotları)
- **Neler yapabilir:** telemetri okuma, veri yolu (bus) olayları, arayüze bildirim, izin verilirse araç komutu ve parametre yazma; isim ve yetenek (capability) bağımlılıkları, semver, döngü reddi.
- **Güvenlik sınırı:** Eklentiler failsafe, geofence, arming ve kalibrasyon parametrelerini **asla** değiştiremez; her izin kullanıcıya gösterilir.

Yaptığın eklentiyi paylaşmak istersen issue veya PR aç, burada listeleyelim.

### Ekranlar

<table>
<tr>
<td width="50%" valign="top">

**🛰️ Uçuş**<br>
Özelleştirilebilir widget panosu, uydu haritası, yapay ufuk, pusula, hızlı araç kartı (Arm, Kalkış, RTL, İniş) ve sağ tıkla "Buraya git".

<img src="docs/media/fly-dark-tr.png" alt="Uçuş ekranı">

</td>
<td width="50%" valign="top">

**🗺️ Görev planlama**<br>
Waypoint, geofence ve rally noktaları; araca yükleme/indirme; QGroundControl `.plan` dosyası uyumu ve yükleme öncesi kontroller.

<img src="docs/media/plan-dark-tr.png" alt="Görev planlama">

</td>
</tr>
<tr>
<td width="50%" valign="top">

**🛠️ Kurulum sihirbazı**<br>
12 adım, teknik çizimli anlatım. Çerçeve araçtan okunur (`FRAME_CLASS`/`FRAME_TYPE`); motor şeması ArduPilot'un motor tablosuyla birebir çizilir, motor testi ArduPilot'un test sırasını kullanır.

<img src="docs/media/setup-dark-tr.png" alt="Kurulum sihirbazı">

</td>
<td width="50%" valign="top">

**🎛️ Parametreler**<br>
ArduPilot açıklamalarıyla 1400+ parametre, gruplar, favoriler, değişiklik önizlemesi, `.param` karşılaştırma ve kritik parametrelerde ek onay.

<img src="docs/media/params-dark-tr.png" alt="Parametreler">

</td>
</tr>
<tr>
<td width="50%" valign="top">

**🧪 Simülasyon**<br>
Mission Planner'daki gibi tek tıkla ArduPilot SITL: konumu haritadan seç, başlat, otomatik bağlan. **Ağda paylaş** ile takım arkadaşların da aynı simülasyona bağlanır.

<img src="docs/media/sim-dark-tr.png" alt="Simülasyon">

</td>
<td width="50%" valign="top">

**📈 Analiz**<br>
Canlı MAVLink mesaj denetleyicisi (Hz ve mini grafikler), canlı telemetri grafikleri ve araçtan uçuş kaydı indirme.

<img src="docs/media/analysis-dark-tr.png" alt="Analiz">

</td>
</tr>
<tr>
<td width="50%" valign="top">

**🎚️ PID ayarı**<br>
Roll/pitch/yaw hız kontrolcüsü kazançları kaydırıcıyla; değişiklik önce taslak olur, onaydan sonra araca yazılır ve geri okunarak doğrulanır. Arm'lıyken kilitli.

<img src="docs/media/tuning-dark-tr.png" alt="PID ayarı">

</td>
<td width="50%" valign="top">

**⏪ Kayıt ve tekrar oynatma**<br>
Her bağlantı `.tlog` olarak kaydedilir; uçuşu haritada iz, gösterge ve araç mesajlarıyla 1x–10x hızda yeniden izle.

<img src="docs/media/replay-dark-tr.png" alt="Tlog tekrar oynatma">

</td>
</tr>
<tr>
<td width="50%" valign="top">

**🔋 Kurulum çizimleri**<br>
Her adımın çizimi aracın canlı verisiyle çalışır (burada güç modülü: gerçek voltaj ve akım). Veri yoksa "—" yazar; hiçbir zaman uydurma değer göstermez.

<img src="docs/media/battery-dark-tr.png" alt="Güç ve batarya adımı">

</td>
<td width="50%" valign="top">

**🧩 Eklentiler**<br>
Ayrı süreçte çalışan eklentiler, bağımlılık ağacı, izinler ve canlı loglar. Bir eklenti çökse bile GCS ayakta kalır.

<img src="docs/media/plugins-dark-tr.png" alt="Eklentiler">

</td>
</tr>
</table>

<div align="center">

<img src="docs/media/setup-tr.gif" alt="Kurulum sihirbazı adımları" width="720">

<sub>🛠️ Kurulum sihirbazı adımları</sub>

</div>

<div align="center">

<img src="docs/media/theme-tr.gif" alt="Koyu ve açık tema geçişi" width="720">

<sub>🌙 Gece ve ☀️ gündüz temaları, yumuşak geçiş animasyonuyla</sub>

</div>

<details>
<summary><b>🔍 Tüm özellikler (teknik ayrıntı)</b></summary>

#### Bağlantı ve üst bar
- **Bağlantı türleri:** USB/seri (kart otomatik bulunur, uçuş kontrolcüleri listede önce gelir), UDP, UDP-out, TCP; baud seçimi, kayıtlı **bağlantı profilleri** (Ayarlar → Bağlantı profilleri).
- **Bağlantı durumu:** "Bağlı · imzalı / korumasız" çipi, link kalitesi, paket kaybı; MAVLink 2 imza anahtarıyla bağlanma.
- **Üst bar:** sayfa menüsü, uçuş modu menüsü, joystick aç/kapa, tema geçişi, ses aç/kapa, bildirim zili (okunmamış sayısı), ekranı düzenle, araç seçici (birden fazla araç varsa).
- **Mesajlar ve güvenlik uyarıları penceresi:** araç mesajları (STATUSTEXT) ve güvenlik uyarıları; Kritik / Uyarı / Bilgi / GCS filtreleri, arama, dondur, kopyala, dosyaya kaydet.
- **"Yeniden başlatma gerekli" şeridi:** araç bunu söylediğinde her sayfada görünür, araç gerçekten yeniden başlayınca kaybolur.
- **Bildirimler (toast) ve açılış ekranı:** kısa olay bildirimleri; açılış animasyonu `--no-splash` ile kapatılabilir.

#### Uçuş
- **Widget panosu:** düzenleme modunda sürükle-bırak, köşeden boyutlandırma, göster/gizle; panel saydamlığı ayarlanabilir. Araç arm'lıyken düzenleme kilitlenir.
- **Widget'lar:** Harita, Araç kartı, Yapay ufuk, Pusula, Uçuş göstergesi (bağıl irtifa, yer hızı, tırmanma, home mesafesi, uçuş süresi), Sistem sağlığı (EKF, GPS, GNSS bütünlüğü), Mesajlar, Video, Kamera, Teknofest görevi, Test uçuşu telemetrisi, Test uçuşu günlüğü (Kritik / Uyarı / Bilgi filtreli).
- **Düzen profilleri:** Varsayılan, TEKNOFEST, Test uçuşu ve kendi düzenlerin; çoğalt, yeniden adlandır, **dışa / içe aktar**.
- **Araç kartı:** Arm / Disarm, Kalkış, İniş, RTL, Görevi başlat, Duraklat, mod seçimi; her biri onay penceresiyle. Görev başlatmadan önce araçtaki görev taslakla karşılaştırılır, farklıysa uyarır.
- **Harita:** Esri uydu, OpenStreetMap sokak ve OpenTopoMap arazi katmanları, disk önbelleği, araç izi, home noktası, aracı takip et, sağ tıkla `GUIDED` "Buraya git", ADS-B trafik ve hava sahası katmanları.
- **Kamera ve gimbal:** fotoğraf çek, mesafeye bağlı tetikleme aç/kapat, gimbal pitch/yaw açısı, nötr konum, kumandaya (RC) bırak.
- **Video:** RTSP veya UDP/RTP H.264 görüntü, küçük pencere (PiP), tek tıkla harita ile yer değiştirir.
- **Joystick / gamepad:** eksen ve buton eşleme, ters çevirme, ölü bölge, canlı eksen/buton göstergesi; üst bardan aç/kapa.
- **Sesli uyarılar:** Türkçe ve İngilizce; ses seviyesi ve test düğmesi.

#### Görev planlama
- **Sekmeler:** Görev, Geofence, Rally, Alan tarama.
- Waypoint, kalkış, loiter, iniş, RTL; çokgen ve daire geofence (dahil / hariç); rally noktaları.
- **Alan tarama (survey):** çokgen çiz; hat aralığı, açı, irtifa ve hızla otomatik tarama rotası üret. Aralık ve tetik mesafesi kamera sensörü ve bindirme oranından da hesaplanır (GSD gösterilir).
- `MISSION_ITEM_INT` / `MISSION_ACK` ile yükleme, indirme ve temizleme; QGroundControl `.plan` dosyası aç/kaydet.
- Yükleme öncesi kontroller: 2 km'den uzak waypoint, home'u kapsamayan geofence ve hava sahası çakışması uyarıları.

#### Kurulum sihirbazı (12 adım)
- **Adımlar:** Firmware, Çerçeve, İvmeölçer, Seviye ve sensörler (yatay ufuk, jiroskop, barometre), Pusula, Kumanda, Uçuş modları, Güç ve batarya, Servo çıkışları, Failsafe, Motor testi, ESC.
- **Firmware yükleme** (`.apj`, bootloader): ArduPilot listesinden kartına uygun resmi / beta / geliştirici sürümü indirir ya da yerel dosya yükler. Gerçek Cube Orange+ üzerinde doğrulandı (ArduCopter 4.7.3), bootloader'da bekleyen kartı da tanır.
- **Çerçeve:** ArduPilot `AP_MotorsMatrix` ile aynı tablo: Quad/Hexa/Octa/OctaQuad/Y6/Deca/Dodeca, X/+/V/H/BetaFlight/DJI düzenleri. Desteklenmeyen çerçevede tahmini şema yerine "şema yok" yazar.
- **Kalibrasyonlar:** 6 yönlü ivmeölçer, seviye, jiroskop, barometre, pusula (dahili ve harici, ilerleme ve kabul), kumanda kanalları (sınırlar, yön, kanal eşleme), uçuş modu anahtarı.
- **Güç ve batarya:** monitör tipi, kapasite, voltaj çarpanı; çizim canlı voltaj ve akımla çalışır.
- **Servo çıkışları ve röleler:** fonksiyon, sınırlar, ters çevirme, canlı PWM.
- **Motor testi:** araçtaki çerçeveye göre doğru motoru döndürür (SITL'de servo çıkışlarıyla doğrulandı). Motor testi ve ESC kalibrasyonu: zorunlu "pervaneler söküldü" onayı.
- **CompassMot:** motor-pusula etkileşimi ölçümü ve sonuçların kaydı.
- **PID ayarı:** roll/pitch/yaw hız kontrolcüsü kazançları; taslak → onay → araçtan geri okunarak yazma, otomatik yedek. Arm'lıyken kilitli.

#### Parametreler
- ArduPilot açıklamalarıyla 1400+ parametre, gruplar, arama, favoriler.
- Değişiklik önizlemesi, `.param` kaydet / yükle / karşılaştır, kritik parametrelerde ek onay.
- MAVFTP ile saniyeler içinde parametre indirme.

#### Analiz
- **MAVLink denetleyici:** canlı mesaj listesi, Hz ve mini grafikler.
- **Canlı grafik:** seçtiğin telemetri alanlarını gerçek zamanlı çiz.
- **Log grafikleri:** `.bin` loglarda hazır gruplar (Titreşim, Batarya, GPS, EKF, Yükseklik, Tutum), alan arama, mod çizgileri ve **otomatik olay işaretleri** (mod, arm/disarm, titreşim ve clipping, voltaj düşüşü, EKF şerit değişimi ve varyans, failsafe/ERR); olaya tıklayınca grafik oraya gider.
- **Uçuş tekrarı:** her bağlantı `.tlog` olarak kaydedilir; haritada iz, göstergeler, araç mesajları, 1x–10x hız, zaman çubuğunda renkli olay işaretleri ve tıklanabilir olay listesi (link kaybı dahil).
- **Uçuş kayıtları:** araçtaki `.bin` logları listele ve indir (MAVFTP ile hızlı).
- **Dosyalar:** MAVFTP dosya gezgini, Lua betiği yükleme (araç disarm iken).
- **Uçuş defteri:** toplam uçuş sayısı ve süresi, filtreler, sıralanabilir tablo, CSV dışa aktarım, canlı yenileme.

#### Simülasyon
- Resmi ArduCopter SITL dosyalarını indirir (sürüm seçimi), gizli pencerede başlatır ve otomatik bağlanır.
- Başlangıç konumu haritadan veya enlem/boylam/irtifa/yön ile; çerçeve (Quad +, Quad X, Hexa X, Octa +) için fizik modeli ve `FRAME_CLASS`/`FRAME_TYPE` birlikte ayarlanır, her çerçeve kendi EEPROM'unu tutar. Hız çarpanı, sıfırlama, canlı log.
- **Ağda paylaşım:** UDP `14550` (port değiştirilebilir) üzerinden yerel ağdaki herkes (Lunar GCS, QGC, Mission Planner) bağlanabilir.
- Uçtan uca test (`crates/lunar-app/tests/sim_e2e.rs`): SITL indir, başlat, ağda iki istemciyle bağlan, motor sırasını gerçek servo çıkışlarında ölç, GUIDED kalkış yap.

#### Güvenlik
- **MAVLink 2 imzalama:** anahtar oluştur (rastgele veya Mission Planner / QGC uyumlu parola), sil; anahtarlar `~/.lunaruav/keys` altında, arayüzde yalnızca parmak izi görünür.
- **Araç tarafı imza durumu:** hangi telemetri portunun imza açıkken de imzasız komut kabul ettiği (`MAVn_OPTIONS`) gösterilir; imzalı bağlantıdan, onaylı olarak kapatılabilir. USB portu için ayrıca uyarı, GCS sistem ID aralığı ve `MAV_OPTIONS` kilitlenme uyarısı.
- **Yabancı GCS / komut tespiti:** güvenilmeyen sistemlerden gelen heartbeat, mod değiştirme ve komutlar anında bildirilir; bizim istemediğimiz mod değişimleri ayrıca işaretlenir.
- **Jamming ve link bozulması:** paket kaybı sıçramaları ve `RADIO_STATUS` SNR/RSSI düşüşleri izlenir.
- **GNSS bütünlüğü:** konum sıçraması, EKF GPS glitch bayrağı, GPS saat sıçraması, EKF varyansı, baro/GPS irtifa farkı, uydu ve HDOP sıçramalarıyla olası GPS karıştırma veya sahtecilik uyarısı (Normal / Şüpheli / Yüksek şüphe; yalnızca bilgi, araca komut göndermez).
- **Arm kapısı:** imzasız link, MAVLink 1, yabancı GCS, kapalı failsafe gibi durumlarda arm engellenir.
- **Roller ve giriş:** isteğe bağlı şifreli giriş; Seyirci / Moderatör / Yönetici rolleri, kullanıcı ekle/sil, şifre sıfırla ve değiştir (Ayarlar → Kullanıcılar).

#### Eklentiler
- Eklentiler ayrı süreçte çalışır, `stdin`/`stdout` JSON-RPC 2.0 ile konuşur; biri çökerse GCS ayakta kalır.
- SemVer ve yetenek tabanlı bağımlılıklar, döngü tespiti, sıralı başlatma.
- **Eklentiler sayfası:** başlat / durdur / etkinleştir, risk seviyesi, filtreler; detayda Genel, İzinler, Bağımlılıklar, Loglar, Kurallar ve Ayarlar sekmeleri.
- **Ayar düzenleyici:** eklentinin TOML ayar dosyalarını sözdizimi denetimiyle düzenle; Kaydet veya Kaydet ve yeniden başlat.
- **Eklenti uyarıları:** ekranda bildirim ve isteğe bağlı sesli okuma (Ayarlar → Genel).
- **SDK'lar:** Rust ([`crates/lunar-plugin-sdk`](crates/lunar-plugin-sdk)) ve Python ([`sdk/python`](sdk/python), tek dosya, sadece standart kütüphane, 3 hazır şablon).
- **Resmî eklentiler:** Uçuş Defteri, Uyarı Kuralları, Telemetri Kaydedici.
- Eklentiler failsafe, geofence, arming ve kalibrasyon parametrelerine **yazamaz**.

#### Drone tarafı: Lunar Agent
- Yardımcı bilgisayarda (Raspberry Pi / Ubuntu) başsız çalışan servis; `mavlink-router` ile araca bağlanır, kendini yer istasyonu değil **onboard bilgisayar** olarak tanıtır.
- Drone üstünde eklenti çalıştırır (GCS ile aynı protokol). GCS'deki **Eklentiler → Drone Agent** bölümünden TCP `5800` üzerinden, parolayla yönetilir (yalnızca Moderatör ve Yönetici).

#### Ekip ve saha
- **Bağlantıyı ağda paylaş (Ayarlar → Paylaşım):** radyo bir PC'de takılıyken telefon (QGC) veya başka bir Lunar GCS, UDP `14551` üzerinden bağlanır. Varsayılan **salt okunur**: arm, mod, görev ve parametre yazma gibi paketler PC'de durdurulur; uçuşta log/FTP okuması ve yayın hızı değişikliği de engellenir. **Tam kontrol** yalnızca araç disarm iken, onayla açılır.
- **Uzaktan erişim (`lunar-remote`):** yerel ağdan WebSocket (`:8640`) ile rol bazlı telemetri ve komut; Eklentiler sayfasından aç/kapa *(tarayıcı istemcisi yolda)*.
- **Birden fazla araç:** aynı bağlantıdaki araçlar haritada `#2`, `#3` diye görünür; üst bardan seçilen araç komut alır, onay pencereleri araç numarasını yazar.
- **RTK (Ayarlar → RTK):** NTRIP istemcisi (sunucu, mountpoint, kullanıcı, GGA konum gönderme) veya seri baz istasyonu; `GPS_RTCM_DATA` ile araca; veri hızı, RTCM mesaj türleri ve araç GPS durumu canlı.
- **ADS-B:** yakın trafik için uyarılar ve haritada uçaklar.
- **Uçuş havası ve hava sahası (Ayarlar → Hava ve hava sahası; isteğe bağlı, yalnızca bilgi amaçlı):** bağlı aracın GPS konumu için 48 saatlik rüzgâr/hamle/yağış/sıcaklık/görüş, Kp jeomanyetik indeks, SGP4 GNSS uydu sayısı; kendi uçuş limitlerin (rüzgâr, hamle, yağış, sıcaklık, görüş, Kp, uydu) ile uygun / uygun değil göstergesi; açık harita katmanı olarak hava sahası bölgeleri ve görev çakışma uyarıları. Dünya genelinde çalışır, hesap veya API anahtarı gerekmez. Resmî değildir: uçmadan önce bulunduğun ülkenin havacılık otoritesini ve NOTAM'ları kontrol et.
  - **Gizlilik:** Varsayılan olarak kapalıdır; açmadıkça hiçbir istek gitmez. Açıkken hava servisine yalnızca aracın ~1 km'ye yuvarlanmış konumu doğrudan gider (Lunar sunucusu yok, hesap yok, kişisel veri yok). Hava sahası dosyaları ülke bazında indirilip bilgisayarında kontrol edilir; bunun için konum gönderilmez.

#### Ayarlar
- **Genel:** dil, tema, panel saydamlığı, hareketi azalt, irtifa (m / ft) ve hız birimleri, ses seviyesi ve test, eklenti uyarı bildirimleri ve sesli okuma, `.tlog` kaydı aç/kapa, güncelleme kontrolü (ön sürümler dahil isteğe bağlı, "Şimdi kontrol et").
- **Bağlantı profilleri**, **İmza anahtarları**, **Kullanıcılar / Şifre değiştir**, **Paylaşım**, **RTK**, **Hava ve hava sahası**, **Joystick** (yukarıda).
- **Harita:** varsayılan katman (uydu / sokak / arazi), aracı otomatik takip, trafik gösterimi, karo önbelleği boyutu ve temizleme, **çevrimdışı harita**: görünen alanı yakınlaştırma aralığıyla indir, sakla, sil.
- **Video:** akışı aç/kapat, RTSP / UDP adresi, canlı akış durumu.
- **Hakkında:** sürüm, bileşenler ve harita kaynakları lisansları.

#### Platformlar
- **Windows:** kurulum dosyası, `.plan`/`.param` ilişkilendirmesi, isteğe bağlı STM32 DFU sürücüsü.
- **Linux:** AppImage, `.deb`, Arch paketi; USB için udev kuralı.
- **macOS:** evrensel `.dmg` (deneysel).
- **Android:** APK; Wi-Fi (UDP/TCP, PC'den paylaşım) ve USB OTG ile kart bağlantısı, USB tanılama ekranı, Türkçe/İngilizce sesli uyarılar (deneysel).

#### Komut satırı
- **`lunar-cli`:** seri port listesi, imza anahtarı oluştur / araca yükle / kaldır, arm, disarm, mod, kalkış, iniş, RTL, parametre oku / yaz / kaydet / karşılaştır, görev indir / yükle (`.plan`) / temizle, canlı telemetri izleme. `--key` veya `--passphrase` ile imzalı.
- **Uygulama seçenekleri (yalnızca o çalıştırma için):** `--lang`, `--theme`, `--size`, `--connect`, `--connect-key`, `--login`, `--page`, `--plan`, `--log`, `--analysis-tab`, `--settings-tab`, `--setup-step`, `--plugin`, `--plugin-tab`, `--tuning`, `--video`, `--messages`, `--edit-layout`, `--no-splash`, ekran görüntüsü (`--screenshot`, `--screenshot-delay`) ve demo videosu kaydı (`--record`, `--record-fps`, `--record-secs`, `--demo`, `--demo-delay`).

#### Dil
- Türkçe / English: tüm arayüz ve sesli uyarılar, yeniden başlatmadan. Araç mod adları ve parametre adları ArduPilot'taki gibi kalır.

</details>

### 🚀 Hızlı başlangıç

**İndir:** [Releases](../../releases/latest) sayfasından platformuna uygun dosyayı al.

| Platform | Dosya | Not |
|---|---|---|
| Windows 10/11 | `LunarGCS-<sürüm>-setup.exe` | Başlat menüsü kısayolu, `.plan`/`.param` ilişkilendirmesi, isteğe bağlı **STM32 DFU sürücüsü** (Microsoft imzalı, firmware kurtarma için). ArduPilot kartları ek sürücü istemez. |
| Linux (x86_64) | `LunarGCS-<sürüm>-x86_64.AppImage`, `.deb` (Debian/Ubuntu) veya `.pkg.tar.zst` (Arch) | AppImage her dağıtımda çalışır: `chmod +x` ve çalıştır. Arch: `sudo pacman -U lunar-gcs-*.pkg.tar.zst`. `.deb` ve Arch paketi USB için udev kuralını da kurar. Rehber: [scripts/linux/README.md](scripts/linux/README.md) |
| macOS 11+ (Apple Silicon + Intel) | `LunarGCS-<sürüm>-macos-universal.dmg` | **Deneysel, henüz gerçek Mac’te denenmedi.** Uygulamalar klasörüne sürükle. İmzasız: ilk açılışta sağ tık → Aç. USB kartlar `/dev/cu.usbmodem…` olarak görünür. Yerleşik simülasyon yok (ArduPilot macOS için SITL yayınlamıyor). |
| Android (arm64) | `LunarGCS-<sürüm>-android-arm64.apk` | **Deneysel.** Wi-Fi (UDP/TCP veya PC'den paylaşım) ve USB OTG ile bağlanır; USB, telefonda Cube ile test bekliyor. Rehber: [docs/ANDROID.md](docs/ANDROID.md) |

Windows kurulum dosyasını kendin üretmek için: [installer/windows/README.md](installer/windows/README.md).

**Kaynaktan derleme** (Rust 1.90+):

```bash
git clone https://github.com/SuleymanEfeEkim/lunar-gcs.git
cd lunar-gcs
cargo run --release -p lunar-gcs
```

İsteğe bağlı komut satırı seçenekleri (sadece o çalıştırma için, ayarları değiştirmez):

```bash
cargo run --release -p lunar-gcs -- --lang en --theme light --connect tcp:127.0.0.1:5760
```

**Drone olmadan denemek:** uygulamada **Simülasyon** sekmesi → *Simülasyonu başlat*. SITL indirilir ve uygulama otomatik bağlanır. Harici SITL için: [docs/SITL.md](docs/SITL.md).

### 🏗️ Mimari

```mermaid
flowchart LR
    V["ArduPilot / SITL<br/>USB · UDP · TCP"] <-->|"MAVLink v2 + imza"| CORE["lunar-core<br/>link · güvenlik · komut<br/>parametre · görev · log"]
    CORE --> APP["lunar-app<br/>oturum · telemetri · uyarılar<br/>yetki · düzen · simülasyon"]
    APP --> GCS["lunar-gcs<br/>egui · walkers · egui_plot"]
    VID["lunar-video<br/>RTSP / RTP H.264"] --> GCS
    APP <--> PH["lunar-plugin-host<br/>JSON-RPC"] <-->|"stdin/stdout"| PLG["Eklentiler"]
    APP <--> REM["lunar-remote<br/>WebSocket :8640"]
    CORE --> CLI["lunar-cli"]
```

### ⚠️ Güvenlik notu

> [!WARNING]
> Lunar GCS **alfa** aşamasındadır. Gerçek araçta denemeden önce her özelliği SITL'de test edin. Motor testi, ESC kalibrasyonu ve arm işlemlerinden önce **pervaneleri sökün**. Yazılım "olduğu gibi" sunulur; uçuş güvenliği pilotun sorumluluğundadır.

### 🗺️ Yol haritası

- [x] MAVLink v2 bağlantı, imzalama ve güvenlik izleyicisi
- [x] Uçuş panosu, görev planlama, kurulum sihirbazı, parametreler, analiz
- [x] Yerleşik SITL ve ağda paylaşım
- [x] Süreç yalıtımlı eklenti altyapısı
- [x] Türkçe / English arayüz
- [x] Windows kurulum dosyası (Inno Setup, STM32 DFU sürücüsü, LUNAR UAV ikonu)
- [x] Gerçek kartta firmware yükleme ve sensör kalibrasyonu (Cube Orange+ + Here 3+)
- [x] `.bin` log grafikleri ve `.tlog` kaydı / tekrar oynatma (otomatik olay işaretleri: mod, arm, titreşim, voltaj düşüşü, EKF, link kaybı, failsafe)
- [x] CompassMot ve PID ayar ekranı
- [x] Çevrimdışı harita indirme, joystick
- [x] RTK (NTRIP / seri baz istasyonu), ADS-B trafik uyarısı, kamera ve gimbal kontrolü, alan tarama görevi
- [x] Servo / röle çıkışları, MAVFTP (hızlı parametre ve log indirme, dosya gezgini, Lua betikleri)
- [x] Aynı bağlantıda birden fazla araç, bağlantıyı ağda paylaşma (salt okunur / tam kontrol)
- [x] Linux paketleri (AppImage, .deb) ve güncelleme kontrolü
- [x] Drone tarafı **Lunar Agent** v1
- [ ] Android: APK telefonda açılıyor (Wi-Fi/UDP); USB OTG ve Türkçe/İngilizce sesli uyarılar eklendi, telefonda Cube ile test bekliyor
- [ ] Dronda motor / ESC testleri ve gerçek uçuş
- [ ] ArduPilot Lua mod bekçisi

Ayrıntılar: [docs/ROADMAP.md](docs/ROADMAP.md) · [docs/SPEC.md](docs/SPEC.md) · [docs/NEXT-STEPS.md](docs/NEXT-STEPS.md) (sıradaki işler ve donanım test planı)

### 🤝 Katkı

Hata bildirimi ve önerilere açığız. Kod göndermeden önce [AGENTS.md](AGENTS.md) kurallarına bakın: kütüphane kodunda `unwrap()` yok, `cargo fmt`, `cargo clippy -- -D warnings` ve `cargo test` temiz olmalı, araç davranışı değişiyorsa SITL'de test edilmeli. GPLv3 uyumlu projelerden (QGroundControl, Mission Planner) uyarlanan kodda kaynak ve lisans dosya başında belirtilir.

### 📜 Lisans ve teşekkür

[GPL-3.0-or-later](LICENSE). Eklentiler ayrı süreçte çalıştığı için kendi lisanslarını seçebilir.

[ArduPilot](https://ardupilot.org/) (SITL ve parametre tanımları) · [rust-mavlink](https://github.com/mavlink/rust-mavlink) · [egui](https://github.com/emilk/egui) · [walkers](https://github.com/podusowski/walkers) · egui_plot · tokio · axum · openh264 · Phosphor Icons · Plus Jakarta Sans, IBM Plex, JetBrains Mono (OFL) · Harita: Esri World Imagery, © OpenStreetMap katkıcıları · Hava ve hava sahası: Open-Meteo.com (CC BY 4.0), MET Norway (CC BY 4.0), NOAA SWPC, CelesTrak, © openAIP (CC BY-NC 4.0)

---

## 🇬🇧 English

<div align="center">

<img src="docs/media/tour-en.gif" alt="Lunar GCS page tour" width="900">

<sub>Fly · Plan · Setup · Parameters · Analysis · Simulation · Settings</sub>

</div>

> ### Tired of plain, cluttered ground station screens?
> Then **Lunar GCS** is made for you: design your own screen with widgets, pick your theme and language, and add the features you miss with the **plugin SDK**.

**Lunar GCS** is a **pure Rust** ground control station for ArduPilot multicopters. No web engine, no Electron: one fast native desktop app. It aims to combine QGroundControl's clean flight view with Mission Planner's depth in setup and parameters. First field target: **TEKNOFEST** (Türkiye's national technology competition).

### Why Lunar GCS?

<table>
<tr>
<td width="25%" valign="top">

#### 🛡️ Security first
MAVLink 2 signing, rogue GCS and jamming detection, no arming without failsafe checks.

</td>
<td width="25%" valign="top">

#### ✅ Never a fake "OK"
Every confirmation on screen comes from a real message from the vehicle. No data means "no data".

</td>
<td width="25%" valign="top">

#### ⚡ Light and fast
Pure Rust + egui. Fits small 1024×600 field screens without scrolling.

</td>
<td width="25%" valign="top">

#### 🧩 Modular
Drag-and-drop widget dashboard, process-isolated plugins, English / Türkçe.

</td>
</tr>
</table>

### 🎨 Make it yours

<img src="docs/media/theme-en.gif" alt="Theme switch" width="420" align="right">

- **Design your own screen:** use "Edit screen" on the Fly page to drag panels, resize them from the corner, show or hide them. Add the panels you want: attitude indicator, compass, system health, video, messages…
- **Several layouts:** one for test flights, one for the TEKNOFEST mission, one for training… Save, duplicate, **export / import** and share them with your team.
- **Light / dark theme**, **English / Türkçe** UI and voice alerts in both languages, all without restarting.
- **Your own controls:** joystick / gamepad mapping, map source and offline map settings.

<br clear="right">

### 🧩 Plugin SDK: add your own features

Add features without touching the Lunar GCS core. Plugins run as **separate processes** and talk to the GCS with **JSON-RPC 2.0** over `stdin`/`stdout`, so you can write them in **any language** (Rust, Python, C++, Go…). If a plugin crashes, the GCS stays up.

```rust
use lunar_plugin_sdk::{run, HostHandle, InitContext, InitResult, Plugin};

struct Hello;

impl Plugin for Hello {
    fn initialize(&mut self, _ctx: &InitContext) -> Result<InitResult, String> {
        Ok(InitResult::default())
    }
    fn start(&mut self, host: &HostHandle) {
        host.notify_ui("info", "Hello Lunar!");
    }
}

fn main() -> std::process::ExitCode {
    run(Hello)
}
```

- **Rust SDK:** [`crates/lunar-plugin-sdk`](crates/lunar-plugin-sdk), examples: [`plugins/`](plugins)
- **Python SDK:** a single file, standard library only: [`sdk/python`](sdk/python) (ready templates: merhaba-python, pil-gunlugu, eve-uzaklik)
- **Official plugins:** Flight Logbook (viewable in **Analysis → Logbook** with totals and CSV export), Alert Rules (Uyarı Kuralları, e.g. 120 m limit), Telemetry Recorder (Telemetri Kaydedici, CSV). Unzip `LunarGCS-plugins-*.zip` from the release page into `~/.lunaruav/plugins/` — [`crates/lunar-plugins-official`](crates/lunar-plugins-official)
- **Full guide:** [docs/PLUGINS.md](docs/PLUGINS.md) (`plugin.toml`, dependencies, permissions, every RPC method; currently in Turkish)
- **What plugins can do:** read telemetry, receive bus events, notify the UI, and with permission send vehicle commands and write parameters; name and capability dependencies, semver, cycle rejection.
- **Safety boundary:** plugins can **never** change failsafe, geofence, arming or calibration parameters; every permission is shown to the user.

Built a plugin you want to share? Open an issue or PR and we'll list it here.

### Screens

<table>
<tr>
<td width="50%" valign="top">

**🛰️ Fly**<br>
Customizable widget dashboard, satellite map, attitude indicator, compass, quick vehicle card (Arm, Takeoff, RTL, Land) and right-click "Go here".

<img src="docs/media/fly-dark-en.png" alt="Fly view">

</td>
<td width="50%" valign="top">

**🗺️ Mission planning**<br>
Waypoints, geofences and rally points; upload/download to the vehicle; QGroundControl `.plan` compatibility and pre-upload checks.

<img src="docs/media/plan-dark-en.png" alt="Mission planning">

</td>
</tr>
<tr>
<td width="50%" valign="top">

**🛠️ Setup wizard**<br>
12 steps with technical drawings. The frame is read from the vehicle (`FRAME_CLASS`/`FRAME_TYPE`); the motor diagram is drawn from ArduPilot's motor table and the motor test uses ArduPilot's test order.

<img src="docs/media/setup-dark-en.png" alt="Setup wizard">

</td>
<td width="50%" valign="top">

**🎛️ Parameters**<br>
1400+ parameters with ArduPilot docs, groups, favorites, change preview, `.param` diff and extra confirmation for critical parameters.

<img src="docs/media/params-dark-en.png" alt="Parameters">

</td>
</tr>
<tr>
<td width="50%" valign="top">

**🧪 Simulation**<br>
One-click ArduPilot SITL like Mission Planner: pick a spot on the map, start, auto-connect. **Share on LAN** lets teammates join the same simulation.

<img src="docs/media/sim-dark-en.png" alt="Simulation">

</td>
<td width="50%" valign="top">

**📈 Analysis**<br>
Live MAVLink inspector (rates and sparklines), live telemetry charts and onboard flight log download.

<img src="docs/media/analysis-dark-en.png" alt="Analysis">

</td>
</tr>
<tr>
<td width="50%" valign="top">

**🎚️ PID tuning**<br>
Roll/pitch/yaw rate controller gains on sliders; changes stay a draft until confirmed, then are written and read back from the vehicle. Locked while armed.

<img src="docs/media/tuning-dark-en.png" alt="PID tuning">

</td>
<td width="50%" valign="top">

**⏪ Recording and replay**<br>
Every connection is saved as a `.tlog`; replay the flight with its track, instruments and vehicle messages at 1x–10x.

<img src="docs/media/replay-dark-en.png" alt="Tlog replay">

</td>
</tr>
<tr>
<td width="50%" valign="top">

**🔋 Setup drawings**<br>
Every step's drawing is driven by live vehicle data (here the power module: real voltage and current). Missing data shows "—", never a made-up value.

<img src="docs/media/battery-dark-en.png" alt="Power and battery step">

</td>
<td width="50%" valign="top">

**🧩 Plugins**<br>
Plugins run as separate processes with a dependency tree, permissions and live logs. A crashing plugin can't take the GCS down.

<img src="docs/media/plugins-dark-en.png" alt="Plugins">

</td>
</tr>
</table>

<div align="center">

<img src="docs/media/setup-en.gif" alt="Setup wizard steps" width="720">

<sub>🛠️ Setup wizard steps</sub>

</div>

<div align="center">

<img src="docs/media/theme-en.gif" alt="Dark and light theme switch" width="720">

<sub>🌙 Night and ☀️ day themes with a smooth transition</sub>

</div>

<details>
<summary><b>🔍 All features (technical details)</b></summary>

#### Connection and top bar
- **Link types:** USB/serial (the board is found automatically, flight controllers listed first), UDP, UDP-out, TCP; baud selection, saved **connection profiles** (Settings → Connection profiles).
- **Link status:** "Connected · signed / unprotected" chip, link quality, packet loss; connect with a MAVLink 2 signing key.
- **Top bar:** page menu, flight mode menu, joystick on/off, theme switch, mute, notification bell (unread count), edit screen, vehicle selector (when there are several vehicles).
- **Messages and security alerts window:** vehicle messages (STATUSTEXT) and security alerts; Critical / Warning / Info / GCS filters, search, freeze, copy, save to file.
- **"Reboot required" banner:** shown on every page when the vehicle says so, cleared once the vehicle really reboots.
- **Toasts and splash screen:** short event notifications; the startup animation can be skipped with `--no-splash`.

#### Fly
- **Widget board:** drag and drop in edit mode, resize from the corner, show/hide; adjustable panel opacity. Editing is locked while the vehicle is armed.
- **Widgets:** Map, Vehicle card, Attitude indicator, Compass, Flight values (relative altitude, ground speed, climb, home distance, flight time), System health (EKF, GPS, GNSS integrity), Messages, Video, Camera, Teknofest mission, Test flight telemetry, Test flight log (Critical / Warning / Info filters).
- **Layout profiles:** Default, TEKNOFEST, Test flight and your own; duplicate, rename, **export / import**.
- **Vehicle card:** Arm / Disarm, Takeoff, Land, RTL, Start mission, Pause, mode selection; each with a confirmation dialog. Before starting a mission the vehicle's mission is compared with the draft and you are warned if they differ.
- **Map:** Esri satellite, OpenStreetMap street and OpenTopoMap terrain layers, disk cache, vehicle trail, home point, follow vehicle, right-click `GUIDED` "Fly here", ADS-B traffic and airspace layers.
- **Camera and gimbal:** take photo, distance-based triggering on/off, gimbal pitch/yaw angle, neutral position, hand back to RC.
- **Video:** RTSP or UDP/RTP H.264, small picture-in-picture window, swaps with the map in one click.
- **Joystick / gamepad:** axis and button mapping, invert, deadband, live axis/button view; toggle from the top bar.
- **Voice alerts:** Turkish and English; volume and test button.

#### Mission planning
- **Tabs:** Mission, Geofence, Rally, Survey.
- Waypoint, takeoff, loiter, land, RTL; polygon and circle geofences (inclusion / exclusion); rally points.
- **Survey:** draw a polygon; generate a scan route from line spacing, angle, altitude and speed. Spacing and trigger distance can also be derived from the camera sensor and overlap (GSD shown).
- Upload, download and clear with `MISSION_ITEM_INT` / `MISSION_ACK`; open/save QGroundControl `.plan` files.
- Pre-upload checks: warnings for waypoints farther than 2 km, a geofence that does not contain home, and airspace conflicts.

#### Setup wizard (12 steps)
- **Steps:** Firmware, Frame, Accelerometer, Level and sensors (horizon, gyro, barometer), Compass, RC, Flight modes, Power and battery, Servo outputs, Failsafe, Motor test, ESC.
- **Firmware upload** (`.apj`, bootloader): downloads the right official / beta / dev build for your board from the ArduPilot list, or flashes a local file. Verified on a real Cube Orange+ (ArduCopter 4.7.3); also detects a board waiting in its bootloader.
- **Frame:** same table as ArduPilot `AP_MotorsMatrix`: Quad/Hexa/Octa/OctaQuad/Y6/Deca/Dodeca with X/+/V/H/BetaFlight/DJI layouts. Unsupported frames show "no diagram" instead of a guessed one.
- **Calibrations:** 6-position accelerometer, level, gyro, barometer, compass (internal and external, progress and accept), RC channels (limits, reverse, channel mapping), flight mode switch.
- **Power and battery:** monitor type, capacity, voltage multiplier; the drawing uses live voltage and current.
- **Servo outputs and relays:** function, limits, reverse, live PWM.
- **Motor test:** spins the right motor for the vehicle's frame (verified on SITL servo outputs). Motor test and ESC calibration require a "props removed" confirmation.
- **CompassMot:** motor-compass interference measurement and saving the results.
- **PID tuning:** roll/pitch/yaw rate controller gains; draft → confirm → written and read back from the vehicle, automatic backup. Locked while armed.

#### Parameters
- 1400+ parameters with ArduPilot descriptions, groups, search, favourites.
- Change preview, `.param` save / load / compare, extra confirmation for critical parameters.
- Parameter download in seconds over MAVFTP.

#### Analysis
- **MAVLink inspector:** live message list with rates and sparklines.
- **Live plot:** chart any telemetry fields in real time.
- **Log charts:** ready groups for `.bin` logs (Vibration, Battery, GPS, EKF, Altitude, Attitude), field search, mode lines and **automatic event markers** (mode, arm/disarm, vibration and clipping, voltage drop, EKF lane switch and variance, failsafe/ERR); click an event to jump there.
- **Flight replay:** every connection is recorded as `.tlog`; trail on the map, instruments, vehicle messages, 1x–10x speed, coloured event markers on the timeline and a clickable event list (including link loss).
- **Flight logs:** list and download the vehicle's `.bin` logs (fast over MAVFTP).
- **Files:** MAVFTP file browser, Lua script upload (while disarmed).
- **Logbook:** total flight count and time, filters, sortable table, CSV export, live reload.

#### Simulation
- Downloads the official ArduCopter SITL (version selectable), starts it hidden and connects automatically.
- Start location from the map or by latitude/longitude/altitude/heading; frame (Quad +, Quad X, Hexa X, Octa +) sets the physics model and `FRAME_CLASS`/`FRAME_TYPE` together, each frame keeps its own EEPROM. Speed-up, reset, live log.
- **LAN sharing:** anyone on the local network (Lunar GCS, QGC, Mission Planner) can connect over UDP `14550` (port configurable).
- End-to-end test (`crates/lunar-app/tests/sim_e2e.rs`): download SITL, start it, connect two clients over the network, measure motor order on real servo outputs, GUIDED takeoff.

#### Security
- **MAVLink 2 signing:** create keys (random or a Mission Planner / QGC compatible passphrase) and delete them; keys live in `~/.lunaruav/keys`, the UI only shows fingerprints.
- **Vehicle-side signing status:** shows which telemetry ports still accept unsigned commands with signing on (`MAVn_OPTIONS`); closable over a signed link after confirmation. Extra warning for the USB port, GCS system ID range and a `MAV_OPTIONS` lock-out warning.
- **Foreign GCS / command detection:** heartbeats, mode changes and commands from untrusted systems are reported at once; mode changes we did not request are flagged.
- **Jamming and link degradation:** packet-loss spikes and `RADIO_STATUS` SNR/RSSI drops are monitored.
- **GNSS integrity:** warns about possible GPS jamming or spoofing from position jumps, the EKF GPS-glitch flag, GPS time jumps, EKF variance, baro/GPS altitude mismatch, satellite and HDOP jumps (Normal / Suspicious / High; information only, never commands the vehicle).
- **Arm gate:** arming is blocked on unsigned links, MAVLink 1, foreign GCS, disabled failsafes and more.
- **Roles and login:** optional password login; Viewer / Moderator / Admin roles, add/remove users, reset and change passwords (Settings → Users).

#### Plugins
- Plugins run as separate processes and talk JSON-RPC 2.0 over `stdin`/`stdout`; if one crashes, the GCS stays up.
- SemVer and capability dependencies, cycle detection, ordered startup.
- **Plugins page:** start / stop / enable, risk level, filters; detail tabs General, Permissions, Dependencies, Logs, Rules and Settings.
- **Settings editor:** edit a plugin's TOML settings files with syntax checking; Save or Save and restart.
- **Plugin alerts:** on-screen notifications and optional spoken alerts (Settings → General).
- **SDKs:** Rust ([`crates/lunar-plugin-sdk`](crates/lunar-plugin-sdk)) and Python ([`sdk/python`](sdk/python), a single file, standard library only, 3 ready templates).
- **Official plugins:** Flight Logbook, Alert Rules, Telemetry Recorder.
- Plugins can **not** write failsafe, geofence, arming or calibration parameters.

#### Drone side: Lunar Agent
- Headless service on a companion computer (Raspberry Pi / Ubuntu); reaches the vehicle through `mavlink-router` and identifies as an **onboard computer**, not a ground station.
- Runs plugins on the drone (same protocol as the GCS). Managed from **Plugins → Drone Agent** in the GCS over TCP `5800` with a password (Moderator and Admin only).

#### Team and field
- **Share the link on the network (Settings → Sharing):** with the radio on one PC, a phone (QGC) or another Lunar GCS connects over UDP `14551`. **Read-only** by default: arm, mode, mission and parameter writes are stopped on the PC; in flight, log/FTP reads and stream-rate changes are blocked too. **Full control** only while disarmed, after confirmation.
- **Remote access (`lunar-remote`):** role-based telemetry and commands over WebSocket (`:8640`) on the local network; toggled from the Plugins page *(browser client on the way)*.
- **Multiple vehicles:** vehicles on the same link show as `#2`, `#3` on the map; the vehicle picked in the top bar receives commands and confirm dialogs name it.
- **RTK (Settings → RTK):** NTRIP client (server, mountpoint, user, sending GGA position) or a serial base station; sent to the vehicle as `GPS_RTCM_DATA`; data rate, RTCM message types and the vehicle's GPS state shown live.
- **ADS-B:** nearby traffic alerts and aircraft on the map.
- **Flight weather and airspace (Settings → Weather and airspace; optional, information only):** 48-hour wind/gusts/rain/temperature/visibility for the connected vehicle's GPS position, Kp geomagnetic index, SGP4 GNSS satellite count; a go / no-go indicator against your own limits (wind, gusts, rain, temperature, visibility, Kp, satellites); airspace zones as an optional map layer and mission conflict warnings. Works worldwide with no account or API key. Not official: check your national aviation authority and NOTAMs before flying.
  - **Privacy:** off by default; nothing is requested until you turn it on. When on, only the vehicle position rounded to ~1 km goes directly to the weather service (no Lunar server, no account, no personal data). Airspace files are downloaded per country and checked on your computer; no position is sent for that.

#### Settings
- **General:** language, theme, panel opacity, reduce motion, altitude (m / ft) and speed units, volume and test, plugin alert notifications and voice, `.tlog` recording on/off, update check (optionally including pre-releases, "Check now").
- **Connection profiles**, **Signing keys**, **Users / Change password**, **Sharing**, **RTK**, **Weather and airspace**, **Joystick** (see above).
- **Map:** default layer (satellite / street / terrain), auto-follow vehicle, traffic display, tile cache size and clearing, **offline maps**: download the visible area for a zoom range, keep, delete.
- **Video:** stream on/off, RTSP / UDP address, live stream status.
- **About:** version, component and map source licences.

#### Platforms
- **Windows:** installer, `.plan`/`.param` file association, optional STM32 DFU driver.
- **Linux:** AppImage, `.deb`, Arch package; udev rule for USB.
- **macOS:** universal `.dmg` (experimental).
- **Android:** APK; Wi-Fi (UDP/TCP, sharing from a PC) and USB OTG board connection, USB diagnostics, Turkish/English voice alerts (experimental).

#### Command line
- **`lunar-cli`:** list serial ports, create / install on the vehicle / remove signing keys, arm, disarm, mode, takeoff, land, RTL, parameter get / set / save / diff, mission download / upload (`.plan`) / clear, live telemetry monitor. Signed with `--key` or `--passphrase`.
- **App options (for that run only):** `--lang`, `--theme`, `--size`, `--connect`, `--connect-key`, `--login`, `--page`, `--plan`, `--log`, `--analysis-tab`, `--settings-tab`, `--setup-step`, `--plugin`, `--plugin-tab`, `--tuning`, `--video`, `--messages`, `--edit-layout`, `--no-splash`, screenshots (`--screenshot`, `--screenshot-delay`) and demo video recording (`--record`, `--record-fps`, `--record-secs`, `--demo`, `--demo-delay`).

#### Language
- Turkish / English: the whole interface and voice alerts, without restarting. Vehicle mode names and parameter names stay as in ArduPilot.

</details>

### 🚀 Quick start

**Download:** grab the file for your platform from the [Releases](../../releases/latest) page.

| Platform | File | Notes |
|---|---|---|
| Windows 10/11 | `LunarGCS-<version>-setup.exe` | Start menu shortcut, `.plan`/`.param` file associations, optional **STM32 DFU driver** (Microsoft-signed, for firmware recovery). ArduPilot boards need no extra driver. |
| Linux (x86_64) | `LunarGCS-<version>-x86_64.AppImage`, `.deb` (Debian/Ubuntu) or `.pkg.tar.zst` (Arch) | The AppImage runs on any distro: `chmod +x` and run. Arch: `sudo pacman -U lunar-gcs-*.pkg.tar.zst`. The `.deb` and Arch packages also install the udev rule for USB. Guide: [scripts/linux/README.md](scripts/linux/README.md) |
| macOS 11+ (Apple Silicon + Intel) | `LunarGCS-<version>-macos-universal.dmg` | **Experimental, not yet tried on a real Mac.** Drag to Applications. Unsigned: on first start right click → Open. USB boards show up as `/dev/cu.usbmodem…`. No built-in simulation (ArduPilot ships no macOS SITL). |
| Android (arm64) | `LunarGCS-<version>-android-arm64.apk` | **Experimental.** Connects over Wi-Fi (UDP/TCP or sharing from a PC) and USB OTG; USB still awaits an on-phone test with a Cube. Guide: [docs/ANDROID.md](docs/ANDROID.md) |

To build the Windows installer yourself: [installer/windows/README.md](installer/windows/README.md).

**Build from source** (Rust 1.90+):

```bash
git clone https://github.com/SuleymanEfeEkim/lunar-gcs.git
cd lunar-gcs
cargo run --release -p lunar-gcs
```

Optional command-line overrides (this run only, settings are not changed):

```bash
cargo run --release -p lunar-gcs -- --lang tr --theme dark --connect tcp:127.0.0.1:5760
```

**Try it without a drone:** open the **Simulation** tab → *Start simulation*. SITL is downloaded and the app connects automatically. For an external SITL: [docs/SITL.md](docs/SITL.md).

### 🏗️ Architecture

```mermaid
flowchart LR
    V["ArduPilot / SITL<br/>USB · UDP · TCP"] <-->|"MAVLink v2 + signing"| CORE["lunar-core<br/>link · security · commands<br/>params · missions · logs"]
    CORE --> APP["lunar-app<br/>session · telemetry · alerts<br/>auth · layout · simulation"]
    APP --> GCS["lunar-gcs<br/>egui · walkers · egui_plot"]
    VID["lunar-video<br/>RTSP / RTP H.264"] --> GCS
    APP <--> PH["lunar-plugin-host<br/>JSON-RPC"] <-->|"stdin/stdout"| PLG["Plugins"]
    APP <--> REM["lunar-remote<br/>WebSocket :8640"]
    CORE --> CLI["lunar-cli"]
```

### ⚠️ Safety notice

> [!WARNING]
> Lunar GCS is **alpha** software. Test every feature in SITL before using it on a real vehicle. **Remove propellers** before motor tests, ESC calibration and arming on the bench. The software is provided "as is"; flight safety is the pilot's responsibility.

### 🗺️ Roadmap

- [x] MAVLink v2 link, signing and security monitor
- [x] Fly dashboard, mission planning, setup wizard, parameters, analysis
- [x] Built-in SITL with LAN sharing
- [x] Process-isolated plugin system
- [x] English / Türkçe UI
- [x] Windows installer (Inno Setup, STM32 DFU driver, LUNAR UAV icon)
- [x] Firmware flashing and sensor calibration on real hardware (Cube Orange+ + Here 3+)
- [x] `.bin` log charts and `.tlog` recording / replay (automatic event markers: mode, arm, vibration, voltage drop, EKF, link loss, failsafe)
- [x] CompassMot and PID tuning view
- [x] Offline map download, joystick
- [x] RTK (NTRIP / serial base), ADS-B traffic alerts, camera and gimbal control, area survey missions
- [x] Servo / relay outputs, MAVFTP (fast parameter and log download, file browser, Lua scripts)
- [x] Several vehicles on one link, sharing the link on the network (read-only / full control)
- [x] Linux packages (AppImage, .deb) and update check
- [x] Onboard **Lunar Agent** v1
- [ ] Android: APK runs on a phone (Wi-Fi/UDP); USB OTG and Turkish/English voice alerts added, waiting for an on-phone test with a Cube
- [ ] Motor / ESC tests and real flights on a drone
- [ ] ArduPilot Lua mode guard

Details: [docs/ROADMAP.md](docs/ROADMAP.md) · [docs/SPEC.md](docs/SPEC.md) · [docs/NEXT-STEPS.md](docs/NEXT-STEPS.md) (next steps and hardware test plan, Turkish)

### 🤝 Contributing

Bug reports and ideas are welcome. Before sending code, read [AGENTS.md](AGENTS.md): no `unwrap()` in library code, `cargo fmt`, `cargo clippy -- -D warnings` and `cargo test` must be clean, and anything that changes vehicle behavior must be tested in SITL. Code adapted from GPLv3-compatible projects (QGroundControl, Mission Planner) keeps its source and license in the file header.

### 📜 License and credits

[GPL-3.0-or-later](LICENSE). Plugins run as separate processes and may choose their own license.

[ArduPilot](https://ardupilot.org/) (SITL and parameter metadata) · [rust-mavlink](https://github.com/mavlink/rust-mavlink) · [egui](https://github.com/emilk/egui) · [walkers](https://github.com/podusowski/walkers) · egui_plot · tokio · axum · openh264 · Phosphor Icons · Plus Jakarta Sans, IBM Plex, JetBrains Mono (OFL) · Map tiles: Esri World Imagery, © OpenStreetMap contributors · Weather & airspace: Open-Meteo.com (CC BY 4.0), MET Norway (CC BY 4.0), NOAA SWPC, CelesTrak, © openAIP (CC BY-NC 4.0)

<div align="center"><br>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="crates/lunar-gcs/assets/brand/lunar-uav-ikon-beyaz.svg">
  <img src="crates/lunar-gcs/assets/brand/lunar-uav-ikon-siyah.svg" alt="LUNAR UAV" width="56">
</picture>
<br><sub>Made with 🌙 by <b>LUNAR UAV</b></sub></div>
