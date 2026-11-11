# SITL kanıtı — tasarım yenileme (11 Kasım 2026)

Gerçek uygulama (Tauri, `npm run tauri dev`) ArduCopter SITL'e bağlı; ekran görüntüleri uygulamanın kendi WebView2 penceresinden (yerel geliştirme hata ayıklama portu) alındı. Veri araçtan geldi; tarayıcıda elle veri verilmedi.

| Dosya | Senaryo | Nasıl |
|---|---|---|
| `1-connected-unsigned.png` | İmzasız bağlantı → "Bağlı · korumasız" (amber); SITL bataryası gerçekten %6 → kritik | UDP 14550 → aktarıcı → uygulama |
| `2-battery-low-voltage.png` | `SIM_BATT_VOLTAGE=10.3` ≤ `BATT_LOW_VOLT` 10.5 → gerilim satırı amber | `lunar-cli params set` (tcp:5762) |
| `3-battery-critical-voltage.png` | `BATT_CRT_VOLT=10.0`, `SIM_BATT_VOLTAGE=9.8` → gerilim kritik, araç "low voltage failsafe" STATUSTEXT'i olay günlüğünde | aynı |
| `4-link-lost.png` | Aktarıcı durduruldu → "Bağlantı koptu (N s)", Link kritik, eski değerler "—", PFD "VERİ YOK", araç ikonunda kırmızı halka | aktarıcıda `pause` dosyası |
| `5-link-recovered.png` | Aktarıcı devam → "Bağlı · korumasız", olay günlüğünde "Link normale döndü" | `pause` silindi |

Test sonrası `SIM_BATT_VOLTAGE=12.6`, `BATT_CRT_VOLT=0` geri yüklendi.
