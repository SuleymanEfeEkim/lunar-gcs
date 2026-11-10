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

## Sıradaki adımlar (8.3)
- [ ] Arayüzde güvenlik alarmı (kırmızı şerit) ve imza durumu göstergesi (Aşama 3 ile)
- [ ] İmzasız bağlantıda arm engeli (Aşama 4 komutlarıyla)
- [ ] Mod bekçisi (Lunar Agent / Lua)
- [ ] Yabancı GCS tespiti (tanımsız sysid'den HEARTBEAT/komut)
- [ ] Jamming tespiti (RSSI/gürültü/paket kaybı ani değişimi)
- [ ] Failsafe ön kontrolü
