# Sıradaki işler ve Cube Orange test planı

Güncelleme: 16 Aralık 2026. Kod taraması ve Mission Planner / QGroundControl ile karşılaştırma sonucu.

## 1. Donanım test planı: Cube Orange + Here 3+ (dronsuz masa testi)

Elimizdeki donanım: **Cube Orange** (standart taşıyıcı kart) ve **Here 3+** GPS/pusula (DroneCAN, CAN1 portuna).
Motor, ESC, pil/güç modülü, kumanda alıcısı ve telemetri radyosu **yok**. Kart USB'den beslenir.
Sıra önemli: önce okuma, sonra yazma.

| # | Test | Nasıl | Geçti sayılır |
|---|------|-------|---------------|
| 1 | USB algılama | Kartı tak, Kurulum → Firmware | Kart adı (CubeOrange) ve COM portu görünüyor; Windows ek sürücü istemiyor |
| 2 | Bağlantı | `serial:auto` ile bağlan | HEARTBEAT, ATTITUDE (kartı eğince yapay ufuk dönüyor), link %100 |
| 3 | Parametreler | Parametreler → tümünü indir | ~1000+ parametre, açıklamalı; bir değer yaz → PARAM_VALUE ile doğrulanıyor; kart yeniden başlayınca kalıcı |
| 4 | Firmware yükleme | Kurulum → Firmware → Resmi sürüm (ArduCopter) | Bootloader'a geçiş, silme, yazma, doğrulama; kart yeni sürümle açılıyor. Sonra yarıda kesme: kablo çekilirse kart bootloader'da kalıp tekrar yüklenebiliyor |
| 5 | STM32 DFU sürücüsü | Kurulum dosyasında sürücü seçeneğiyle kur (yönetici izni), kartı DFU'ya al | Aygıt Yöneticisi'nde "STM32 BOOTLOADER" sürücüsüyle görünüyor |
| 6 | Here 3+ (DroneCAN) | `CAN_P1_DRIVER=1`, `CAN_D1_PROTOCOL=1` (DroneCAN), `GPS_TYPE=9`; yeniden başlat | GPS ve harici pusula görünüyor; Here 3+ LED'i durum gösteriyor |
| 7 | GPS | Kartı pencere kenarına/dışarı çıkar | Uydu sayısı, HDOP, 3D fix; harita konumu doğru; GPS sağlık rozeti doğru |
| 8 | Çerçeve | Kurulum → Çerçeve → Quad X | FRAME_CLASS/TYPE yazılıyor; şema: 3 sol ön, 1 sağ ön |
| 9 | İvmeölçer + seviye | 6 pozisyon (kartı elle çevir) | Kartın STATUSTEXT yönergeleri ekranda; "Calibration successful" |
| 10 | Pusula | Here 3+ ile araç üstü kalibrasyon (kartı + GPS'i birlikte çevir) | MAG_CAL_PROGRESS ilerliyor; MAG_CAL_REPORT kabul, kart yeniden başlıyor; harici pusula öncelikli |
| 11 | Jiroskop / barometre | Kurulum → Seviye & sensörler | Komutlar COMMAND_ACK ile kabul ediliyor |
| 12 | Motor testi (motorsuz) | Here 3+ güvenlik düğmesine bas (veya `BRD_SAFETY_DEFLT=0`), her motoru %5 gazla test et | Analiz → MAVLink inspector'da SERVO_OUTPUT_RAW: seçilen motorun çıkışı yükseliyor, sıra şemayla aynı (ESC/motor gerekmez) |
| 13 | Uçuş modları | 6 mod seç, kaydet | FLTMODE1-6 yazılıyor (anahtar testi kumanda gelince) |
| 14 | Arm kapısı | Arm dene | Kart pre-arm hatalarını (pil yok, RC yok...) STATUSTEXT ile bildiriyor; uygulama sahte "armed" göstermiyor |
| 15 | İmzalama | Güvenlik → MAVLink2 anahtarı yükle | İmzasız GCS komutları reddediliyor; bizim komutlar geçiyor |
| 16 | Log indirme | Analiz → Loglar | DataFlash `.bin` iniyor, boyutu kartla aynı |
| 17 | Görev | Plan → yükle, indir | MISSION_ACK; indirilen görev yüklenenle aynı |

**Bu donanımla yapılamayanlar** (dron kurulunca): gerçek motor dönüşü ve yönü, ESC kalibrasyonu, güç modülü voltaj çarpanı, kumanda (RC) kalibrasyonu ve mod anahtarı, failsafe tetikleme, telemetri radyosu menzili, uçuş.

Her testin sonucu ve ekran görüntüsü `docs/hardware-tests/` altına yazılır; başarısız olan için görev dosyası açılır.

## 2. Eksik özellikler (öncelik sırasıyla)

**TEKNOFEST için önemli**
1. **Log analizi:** loglar iniyor ama `.bin` dosyası uygulamada açılıp grafiklenemiyor (titreşim, EKF, batarya, GPS). MP'nin en çok kullanılan özelliği.
2. **Telemetri kaydı ve tekrar oynatma (`.tlog`):** uçuşu kaydedip sonra haritada izleme. Şu an yok.
3. **Pusula-motor etkileşimi (CompassMot):** gerçek dronda pusula hatalarının ana kaynağı; kurulumda yok.
4. **PID ayar ekranı:** sadece parametre listesinden yapılabiliyor; QGC tarzı basit "Tuning" sayfası + AUTOTUNE yönlendirmesi yok.
5. **Survey/grid görev üretici:** `.plan` içindeki survey okunuyor ama uygulamada çizilemiyor (alan tarama görevleri için).

**Saha kullanımı**
6. **Joystick / gamepad** ile uçuş (MANUAL_CONTROL). Yok.
7. **Çevrimdışı harita indirme:** önbellek var ama "bu bölgeyi önceden indir" yok; sahada internet olmayabilir.
8. **ADS-B trafiği** haritada (ADSB_VEHICLE). Yok.
9. **RTK GPS düzeltmesi** (GPS_RTCM_DATA ile baz istasyonu aktarımı). Yok.
10. **Kamera / gimbal kontrolü** (DO_DIGICAM_CONTROL, DO_MOUNT_CONTROL, görevde kamera tetik). Yok.
11. **Servo/röle çıkışları ayarı** (SERVOx_FUNCTION görselli). Yok.

**Dağıtım ve altyapı**
12. **MAVFTP:** parametreleri çok daha hızlı indirme ve Lua script yükleme için gerekli. Yok.
13. **Linux paketi** (AppImage veya .deb) ve **otomatik güncelleme**. Yok.
14. **Çoklu araç** (aynı anda birden fazla sysid). Yok.
15. **Drone tarafı Lunar Agent + mavlink-router**, ArduPilot **Lua mod bekçisi** (yol haritası 8.3). Yok.
16. **Uzaktan izleme web istemcisi** (`lunar-remote` var, tarayıcı arayüzü yok).
17. **Android** (yol haritası Aşama 10).

## 3. Önerilen sıra

1. Cube Orange + Here 3+ masa testi (yukarıdaki tablo) — ilk fırsatta.
2. `.tlog` kaydı + `.bin` log grafikleri (birlikte "Analiz v2").
3. CompassMot + PID ayar ekranı (gerçek uçuş öncesi kurulumu tamamlar).
4. Çevrimdışı harita indirme + joystick (saha).
5. Survey üretici, kamera/gimbal.
6. MAVFTP, Linux paketi, otomatik güncelleme.
