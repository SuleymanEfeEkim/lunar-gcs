# SITL kurulumu (Windows, Mission Planner yolu)

Gerçek drone olmadan test için ArduPilot SITL (gerçek ArduCopter firmware'i, bilgisayarda sanal araç).

## Başlatma
1. Mission Planner'ı aç → üst menüden **SIMULATION** (Türkçe arayüzde **SİMULASYON**).
2. **Extra command line** kutusuna:
   ```
   --serial2=udpclient:127.0.0.1:14550
   ```
3. **Multirotor** → sürüm olarak Stable. Konsol penceresi açılır, Mission Planner araca kendi bağlantısıyla bağlanır.

## Portlar
| Port | Kim kullanıyor | Not |
|---|---|---|
| TCP 5760 (SERIAL0) | Mission Planner | Otomatik bağlanır |
| TCP 5762 (SERIAL1) | Boş | Kendi GCS'miz TCP ile de bağlanabilir |
| UDP 14550 (SERIAL2, udpclient) | Lunar GCS / QGC | SITL bu porta **gönderir**; GCS 14550'yi dinler |

Not: 14550'yi aynı anda tek program dinleyebilir (ör. QGC açıksa LunarUAV dinleyemez).

## Sık sorunlar
- **Konsol başlığında "Seç" / "Select" yazıyor ve her şey donmuş:** konsolun içine tıklanınca Windows seçim moduna geçer ve SITL durur. Konsola tıklayıp **Esc**. Kalıcı çözüm: konsol başlığına sağ tık → Özellikler → "Hızlı Düzenleme Modu" kapat.
- **14550'den sadece HEARTBEAT geliyor:** normal. Diğer mesajları GCS `SET_MESSAGE_INTERVAL` ile ister (Aşama 2).

## Hızlı doğrulama
SITL açıkken 14550'ye gelen HEARTBEAT'leri sayan PowerShell kontrolü: `lunar-cli` hazır olana kadar Claude Code bunu elle çalıştırır. Aşama 2'den sonra: `lunar-cli udp:0.0.0.0:14550`.

## macOS

ArduPilot macOS için hazır SITL yayınlamadığından Lunar GCS'nin Simülasyon sekmesi macOS'ta kapalı. SITL'i ArduPilot kaynağından derle ([resmi rehber](https://ardupilot.org/dev/docs/building-setup-mac.html)):

```sh
git clone --recurse-submodules https://github.com/ArduPilot/ardupilot.git
cd ardupilot && Tools/environment_install/install-prereqs-mac.sh -y
./waf configure --board sitl && ./waf copter
build/sitl/bin/arducopter --model + --speedup 1 --defaults Tools/autotest/default_params/copter.parm -I0
```

Sonra Lunar GCS'de üst çubuktan `tcp:127.0.0.1:5760` adresine bağlan.
