# Güvenlik katmanı

ROADMAP 8.3'ün uygulaması. Gerekçe: 2023 TEKNOFEST'te başka bir ekip telemetri üzerinden araca bağlanıp modunu değiştirdi.

## 1. MAVLink2 imzalama (✅ uygulandı)

Anahtar yüklü araç, telemetri portlarından **sadece doğru anahtarla imzalanmış** paketleri kabul eder. Anahtarı olmayan bir GCS aracı göremez değil, ama **komut veremez** (mod değiştiremez, arm edemez, parametre yazamaz).

SITL'de doğrulandı (`crates/lunar-core/tests/sitl_signing.rs`): imzasız GCS'nin GUIDED komutu → mod değişmedi, ACK yok; imzalı GCS → mod değişti, ACK geldi.

### Kullanım (CLI)
```
lunar-cli key new takim                         # rastgele anahtar → ~/.lunaruav/keys/takim.key
lunar-cli key new takim --passphrase "..."      # paroladan (Mission Planner/QGC ile aynı: SHA-256)
lunar-cli key list                              # anahtarlar + parmak izi
lunar-cli key install serial:auto takim         # aracı USB'ye tak, anahtarı yükle ve doğrula
lunar-cli udp:0.0.0.0:14550 --key takim         # imzalı bağlantı
lunar-cli key remove serial:auto takim          # araçta imzalamayı kapat
lunar-cli key remove serial:auto --from-zero-key   # aracı "sıfır anahtar" durumundan kurtar
```

### Kurallar
- Anahtar araca **USB kablosuyla** yüklenir: `SETUP_SIGNING` mesajı anahtarı şifresiz taşır. CLI telsiz/ağ bağlantısından yüklemeyi reddeder (SITL/tezgâh testi için `--insecure-link`).
- Anahtar dosyası gizlidir: elinde olan aracı yönetebilir. Git'e girmez (`*.key` `.gitignore`'da). Ekranda yalnızca parmak izi gösterilir.
- İmzalı bağlantıda reddedilenler: imzasız paket, yanlış anahtar, değiştirilmiş paket, tekrar gönderilen (replay) paket, MAVLink1. Hepsi **güvenlik alarmı** olarak raporlanır (kaynak sysid/compid, mesaj, adet; kaynak başına en fazla 5 sn'de bir).
- İstisna: telemetri modemlerinin imzasız `RADIO_STATUS` mesajı kabul edilir (ArduPilot ile aynı).

### ArduPilot davranışı (kaynak koddan doğrulandı)
- USB (kanal 0) imzasız paketi **her zaman** kabul eder — güvenli kabul edilen kablo. Diğer portlar imza ister.
- Araç **arm iken** anahtar değişikliğini reddeder.
- İmzalamayı kapatmak için anahtar **ve** `initial_timestamp` sıfır olmalı. Sadece anahtar sıfırlanırsa araç "sıfır anahtarla" imzalamaya devam eder → `--from-zero-key` ile kurtarılır.
- ArduPilot portlar arası yönlendirme yapar: başka bir porttaki GCS'nin paketleri bizim bağlantıda da görünür; imzasızsa alarm verir (beklenen davranış).

## 2. Güvenlik izleyicisi (✅ uygulandı, `security::monitor`)
SITL'de doğrulandı (10 Kasım 2026): başka porttan (TCP 5762) bağlanan "saldırgan" GCS aracı GUIDED'a aldığında, UDP 14550'deki izleyici `ForeignGcs` (sysid 250), `ModeChanged 0→4 expected=false` ve geri dönüşü yakaladı; Mission Planner'ın yönlendirilen komutu `ForeignCommand` olarak göründü.

Önemli gözlem: ArduPilot, **bizimle aynı sysid'yi (255) kullanan** başka bir GCS'nin HEARTBEAT'ini bizim porta iletmiyor. Böyle bir saldırgan heartbeat'iyle görünmez; ama **mod değişikliği ve yönlendirilen komutları** ile yakalanır. Kalıcı çözüm imzalamadır (saldırganın komutu hiç uygulanmaz).

## Sıradaki adımlar (8.3)
- [x] Arayüzde güvenlik alarmı (kırmızı şerit) ve imza durumu göstergesi (Aşama 3 ile)
  `SecurityAlerts` paneli üzerinden yabancı GCS, yetkisiz komut, beklenmeyen mod değişimi, bağlantı bozulması ve telsiz paraziti uyarıları durum renkleriyle gösterildi.
- [x] İmzasız bağlantıda arm engeli (Aşama 4 komutlarıyla)
  `security::arm_gate` modülü ile imzasız link, doğrulanmamış araç, MAVLink 1 varlığı, aktif yabancı GCS ve bozulmuş link durumlarında arm engel kuralları tanımlandı.
- [ ] Mod bekçisi (Lunar Agent / Lua)
- [x] Yabancı GCS tespiti (tanımsız sysid'den HEARTBEAT/komut)
  `security::monitor` ile güvenilmeyen kaynaklardan gelen GCS HEARTBEAT ve araca yönelik yetkisiz komutlar (COMMAND_LONG, SET_MODE vb.) tespit edilip adet bilgisiyle raporlandı.
- [x] Jamming tespiti (RSSI/gürültü/paket kaybı ani değişimi)
  `LinkStats` yuvarlanan penceresinde paket kaybı artışı (`LinkDegraded`/`LinkRecovered`) ve `RADIO_STATUS` üzerinden düşük sinyal marjı ile ani RSSI düşüşleri tespit edildi.
- [ ] Failsafe ön kontrolü
