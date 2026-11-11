# Native arayüze geçiş (Tauri/WebView2 → saf Rust)

**Karar (kullanıcı, 11 Kasım 2026):** Uygulama Edge/WebView2 üzerinde çalışmayacak. Arayüz tamamen Rust'ta, web motoru olmadan yazılır.

## Seçim: egui + eframe + walkers

| Konu | Karar | Neden |
|---|---|---|
| UI kütüphanesi | `egui` / `eframe` (MIT/Apache-2.0) | Kapalı kaynak ticari kullanıma uygun; tek exe; Windows, Linux, Android. Slint GPL ya da atıf şartlı lisans istiyor. |
| Harita | `walkers` (MIT) | egui için karo harita; özel karo kaynağı (Esri uydu, OSM), disk önbelleği → çevrimdışı harita. |
| Göstergeler | egui `Painter` ile elle çizim | PFD, pusula, şeritler. |
| Ses | `rodio` (MIT/Apache) + `tts` (MIT) | Uyarı tonu ve konuşma. |
| Video | `lunar-video` (RTP/RTSP) + H.264 çözücü | WebCodecs gidiyor; çözücü seçimi açık konu (aşağıda). |

## Mimari

```
crates/lunar-core   protokol, güvenlik, komut, parametre, görev      (değişmez)
crates/lunar-app    arayüzden bağımsız uygulama katmanı               (YENİ)
                    oturum (bağlan/kes), telemetri özeti, sağlık eşikleri,
                    bağlantı durumu, Türkçe hata metinleri, olay günlüğü
crates/lunar-gcs    egui uygulaması (ince katman)                     (YENİ)
src-tauri/, ui/     eski Tauri + React uygulaması — eşitlik sağlanınca SİLİNİR
```

- tokio çalışma zamanı arka plan iş parçacığında; arayüz ana iş parçacığında. Aralarında kanal + `ctx.request_repaint()`.
- Arayüzde mantık yok: eşikler, durumlar, metinler `lunar-app` içinde ve birim testli. `ui/src/lib/thresholds.ts` buraya taşınır (aynı testlerle).
- Tasarım kuralları aynen geçerli: `docs/design/DESIGN.md` (QGC düzeni, koyu varsayılan, sade dil, sahte veri yok).

## Aşamalar

| # | İçerik | Bitti sayılır |
|---|---|---|
| N1 | **İskelet (görev 023):** pencere, tema, üst çubuk, harita (uydu/sokak), SITL'e bağlanma, araç işareti, gösterge paneli. Komut yok (salt okunur). | WebView2 olmadan açılıyor; SITL telemetrisi haritada ve göstergelerde. |
| N2 | Uçuş komutları: sol eylem şeridi, onay pencereleri, kaydırarak onay, mod menüsü, arm kapısı, "Buraya git". | SITL'de GUIDED → arm → kalkış → RTL. |
| N3 | Uyarılar: sağlık eşikleri, güvenlik uyarıları, mesajlar, ses + konuşma, imzalama. | SITL'de düşük batarya / link kopması / imzasız bağlantı kanıtı. |
| N4 | Parametreler (tablo, arama, yazma, failsafe kontrolü). | 1434 parametre akıcı; yazma PARAM_VALUE ile doğrulanıyor. |
| N5 | Plan (görev/geofence/rally, yükle/indir, .plan). | SITL'de 4 noktalı AUTO uçuş. |
| N6 | Kurulum (kalibrasyonlar, RC, modlar, motor testi, firmware). | SITL testleri + sahte bootloader. |
| N7 | Analiz, Eklentiler, Ayarlar, düzen profilleri, kamera. | — |
| N8 | Eski `src-tauri/` ve `ui/` silinir; kurulum paketi (NSIS ya da cargo-packager) native exe ile. | Kurulumda WebView2 yok. |

Her aşama: görev dosyası → agy → Claude denetimi → SITL → commit. Güvenlik açısından kritik kod (komut, arm, kalibrasyon yazma) satır satır denetlenir.

## Açık konular

- **H.264 çözücü:** `openh264` (BSD-2; patent lisansı yalnız Cisco'nun hazır ikilisiyle kapsanıyor) ya da Windows Media Foundation / VA-API donanım çözücü. N7'de karar.
- **Yazı tipi:** Inter (OFL) uygulamaya gömülecek; iskelette sistem yazı tipi (Segoe UI) çalışma anında yüklenir.
- **Erişilebilirlik:** egui AccessKit desteği açılacak.
- **Android:** eframe destekliyor; dokunmatik hedefler (≥44 px) baştan gözetilir.
- **Kurulum paketi:** Tauri'nin NSIS paketleyicisi gidiyor; yerine `cargo-packager` ya da elle NSIS.
