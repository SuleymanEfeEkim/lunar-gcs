# LunarUAV GCS — Tasarım sistemi

> **Karakter:** Sakin, hassas aviyonik gösterge — grafit yüzeyler, tek siyan vurgu, sabit genişlikli (mono) sayılar, gölge yerine kenarlıklar, kutusuz gruplama.
> Referans: **QGroundControl uçuş ekranı** (yerleşim ve iş akışı), glass cockpit (gösterge okunabilirliği). SaaS panelleri, kart yığınları referans **değil**.
> Revizyon 3 (15 Kasım 2026, tasarım sistemi v2): gömülü IBM Plex yazı tipleri, grafit aviyonik paleti, kutusuz bölüm düzeni.

Bu belge bağlayıcıdır: arayüz kodu yalnızca buradaki token'ları ve bileşen kurallarını kullanır. agy görev dosyaları bu belgeye ve `.claude/skills/human-made-design` kurallarına atıf yapar.

---

## 1. Temalar

- **Varsayılan: koyu ("graphite")** — aviyonik grafit yüzeyler. Açık tema ("paper") Ayarlar › Genel'den seçilir (güneş altında). Seçim saklanır.
- İki tema aynı token adlarını kullanır; bileşenlerde sabit renk (`#…`, `bg-black/60` vb.) yasak.

## 2. Renk rolleri

Renk yalnızca anlam taşır. Süs rengi, gradyan, renkli ikon yok.

| Token | Rol | Açık ("paper") | Koyu ("graphite") |
|---|---|---|---|
| `bg` | Uygulama zemini | `#F1F2EF` | `#0F1211` |
| `surface` | Panel, bar | `#FAFAF8` | `#151917` |
| `surface2` | Seçili/hover satır, kontrol zemini | `#E7E9E5` | `#1C211F` |
| `border` | Ayraç, kenarlık | `#C5CAC4` | `#2A302D` |
| `fg` | Ana metin, değer | `#121513` | `#E4E7E2` |
| `fg-muted` | Etiket, birim | `#4B534D` | `#949C96` |
| `fg-on-solid` | Katı dolgu üstü metin | `#FFFFFF` | `#FFFFFF` |
| `accent` | Ana vurgu (siyan) | `#00707D` | `#57C7D4` |
| `accent-fg` | Vurgu dolgu üstü metin | `#FFFFFF` | `#07191C` |
| `ok` / `ok-bg` | Normal / hazır | `#0B7A3A` / `#E0F2E6` | `#45CC7E` / `#112A1C` |
| `warn` / `warn-bg` | Dikkat (amber) | `#8A5300` / `#FBEFD2` | `#F0B43C` / `#33270E` |
| `danger` / `danger-bg` | Tehlike, bağlantı yok | `#B0121A` / `#FBE3E2` | `#FF5B57` / `#361615` |
| `danger-solid` | Kritik dolgu (üstünde beyaz metin) | `#B0121A` | `#C42F2B` |
| `info` / `info-bg` | Bilgi rozeti, seçim (= accent) | `#00707D` / `#DDEFF1` | `#57C7D4` / `#11272A` |
| `map-halo` | Harita çizgisi konturu | `#FFFFFF` | `#0F1211` |
| `attitude-sky` | Yapay ufuk gökyüzü | `#2B6CB0` | `#2A5F86` |
| `attitude-ground` | Yapay ufuk yeryüzü | `#7B582F` | `#6B4A26` |
| `attitude-symbol` | Uçak ve yön simgesi | `#8A5300` | `#F0B43C` |
| `plot-alt` | Grafik: irtifa | `#00707D` | `#57C7D4` |
| `plot-speed` | Grafik: yer hızı | `#0B7A3A` | `#45CC7E` |
| `plot-climb` | Grafik: tırmanma | `#6D28D9` | `#C9A0FF` |
| `plot-roll` | Grafik: roll açısı | `#4B534D` | `#A3ACA5` |
| `plot-pitch` | Grafik: pitch açısı | `#9333EA` | `#E879F9` |
| `plot-battery` | Grafik: batarya | `#8A5300` | `#F0B43C` |
| `plot-loss` | Grafik: paket kaybı | `#B0121A` | `#FF5B57` |

- Tüm metin/zemin çiftleri WCAG AA (≥ 4.5:1; büyük değerler ≥ 3:1). Amber açık temada koyu (`#8A5300`) — sarı metin güneşte okunmaz.
- `danger` (kırmızı) **yalnızca** tehlike ve bağlantı yok için. Yıkıcı ama güvenli eylemler (ör. "Temizle") kırmızı değildir.
- Vurgu rengi (`accent`) tek birincil siyan renktir; `info` aynı tonu kullanır.

## 3. Yazı

- **Gömülü yazı tipleri: IBM Plex ailesi** (`IBMPlexSans-Regular.ttf`, `IBMPlexSans-SemiBold.ttf`, `IBMPlexMono-Medium.ttf`). Sistem yazı tipi bağımlılığı kaldırılmıştır.
- Canlı telemetri, gösterge sayıları ve tablo sayıları sabit genişlikli **IBM Plex Mono** ile çizilir; böylece değişen sayılar titreme yapmaz (jitter yok).
- Okunabilirlik önce gelir: en küçük metin 12 px; uçuşta okunan değerler en az 18 px.

| Ad | Boyut / Aile | Kullanım |
|---|---|---|
| `meta` | 12 Proportional | Birim, zaman damgası, ikincil açıklama, rozetler |
| `body` | 14 Proportional | Genel metin, mesaj listesi, açıklamalar |
| `control` / `button` | 14 Proportional | Butonlar, giriş alanları |
| `label` | 12 Proportional | Değer etiketi (normal yazım, büyük harf değil) |
| `heading` | 18 semibold | Bölüm başlıkları |
| `value` | 18 Monospace (Plex Mono) | Liste/araç çubuğu telemetri değerleri |
| `value-small` | 14 Monospace (Plex Mono) | Tablo içi sayısal veriler |
| `title` | 20 semibold | Sayfa başlığı |
| `instrument` | 28 Monospace (Plex Mono) | Gösterge panelindeki ana değerler (irtifa, hız, mesafe) |

- Büyük harf: yalnızca uçuş modu adı (ArduPilot adı) ve gösterge birimleri; etiketlerde yok.

## 4. Boşluk, köşe, derinlik ve paylaşılan bileşenler

- **Boşluk adımları:** 4 · 8 · 12 · 16 · 20 · 24 px. `item_spacing` (8, 6), `button_padding` (12, 6), `interact_size` (40, 30).
- **Gruplama:** Kutu kartlar yerine boşluk ve 1 px `border` ayraçlar (`section_card`). Paneller kenarlıklı düz yüzeydir; iç içe kutu yığınları yok.
- **Köşe yarıçapı:** Tek strateji — kontroller (butonlar, girişler, açılır kutular) `3px`, pencereler ve menüler `4px`, durum rozetleri ve bildirimler `2px`.
- **Derinlik ve gölgeler:** Tek strateji — 1 px kenarlıklar (`border`). Pencerelerde gölge yok (`window_shadow` kapalı); menülerde ve açılır listelerde hafif ipucu (`popup_shadow`: offset [0, 2], blur 6, alpha 60).
- **Paylaşılan bileşen kuralları (`shared.rs`):**
  - `primary_button`: `accent` dolgu, `accent_fg` metin, semibold 14, 3 px köşe, min yükseklik 32 px.
  - `secondary_button`: dolgusuz (şeffaf), 1 px `border` kenarlık, `fg` metin, 3 px köşe, min yükseklik 32 px.
  - `danger_button`: `danger_solid` dolgu, `fg_on_solid` metin, 3 px köşe, min yükseklik 32 px.
  - `icon_button`: şeffaf dolgu, 1 px `border` kenarlık, 32×32 px, 3 px köşe.
  - `status_badge`: 2 px köşe, 20 px yükseklik, ton arka planı, dış kenarlık çizgisi yok.
  - `section_card`: Kutu kart değil. İsteğe bağlı başlık (14 semibold, `fg`), 6 px boşluk, genişlik boyunca 1 px `border` ayracı, 10 px boşluk, içerik; 0 dolgu, 0 kenarlık, 0 iç kenar boşluğu ve bölüm sonrasında 20 px boşluk.
  - `tab_bar`: Aktif sekmede 2 px `accent` alt çizgi; aktif olmayan sekmeler düz sönük (`fg_muted`) metin, dolgusuz.
  - `callout`: Tam kullanılabilir genişlik, ton arka plan dolgusu, dış kenarlıksız, sol kenarda 3 px dikey ton çubuğu, iç kenar boşluğu (12, 8), ton renginde ikon, `fg` renginde metin (14 body, sarar), 2 px köşe.
  - `empty_state`: Başlık fontu `font_body_semibold()` (değer fontu artık mono olduğu için).
- **Hareket:** Yalnız geri bildirim, 120–160 ms. Kritik uyarıda 1 Hz nabız (`prefers-reduced-motion` ise yok).
- Dokunma hedefi ≥ 40 px. Klavye odağı görünür: 2 px `accent` halka.

## 5. Durum renkleri ve eşikler

Eşikler araç parametrelerinden okunur; parametre yoksa (0 = kapalı) yedek değer kullanılır. Değer eşiği aşınca: **renk değişir + üst barda öne çıkar + uyarı verir** (kritikte ses). Eşikler SPEC §6.1'e de yazılır.

| Değer | Normal (yeşil) | Dikkat (amber) | Kritik (kırmızı) |
|---|---|---|---|
| Batarya gerilimi | > `BATT_LOW_VOLT` | ≤ `BATT_LOW_VOLT` | ≤ `BATT_CRT_VOLT` |
| Batarya kalan % (param yoksa / ek kontrol) | > %30 | ≤ %30 | ≤ %15 |
| Batarya mAh (param > 0 ise) | kalan > `BATT_LOW_MAH` | kalan ≤ `BATT_LOW_MAH` | kalan ≤ `BATT_CRT_MAH` |
| Link kaybı (5 s pencere) | < %5 | %5–20 veya 1.5 s paket yok | > %20 veya araç kayıp (3 s) |
| GPS | 3D+ fix, ≥ 8 uydu, HDOP ≤ 1.4 | 3D fix ama < 8 uydu veya HDOP 1.4–2.0 | fix < 3D veya HDOP > 2.0 |
| EKF (EKF_STATUS_REPORT varyansları, en kötüsü) | < 0.5 | 0.5–0.8 | ≥ 0.8 veya EKF bayrağı hatalı |

- Veri gelmiyorsa değer `—` ve gri (`fg-muted`); asla son değer yeşil kalmaz (eskime: 3 s).
- **Kritik** durumda: üst bardaki öğe `danger-solid` dolgu + beyaz metin, 1 Hz nabız; sesli uyarı (iki tonlu bip, 10 s'de bir) + ilk girişte konuşma ("Batarya kritik"). Ses Ayarlar'dan kısılabilir, kapatılamaz değil — kapatmak ayrı onay ister.
- **Dikkat** durumunda: değer `warn` rengi + `warn-bg` zemin, ses yok (ilk girişte tek kısa bip).
- Eşik mantığı Claude tarafından yazılır (agy'ye verilmez).

## 6. Bağlantı ve imza durumu

Üst barın en solunda tek rozet, üç durum:

| Durum | Görünüm |
|---|---|
| Bağlı + imzalı | `ok` nokta + "Bağlı · imzalı" |
| Bağlı + imzasız | `warn` zemin + "Bağlı · **korumasız**" (asla yeşil değil) |
| Bağlı değil / koptu | `danger` + "Bağlı değil" / "Bağlantı koptu (Ns)" |

İmza bilgisi rozetin içinde; ayrı kilit ikonu tek başına anlam taşımaz.

## 7. Uyarılar ve olaylar

- **Güvenlik uyarıları** (sağ panel, kırmızı/amber): yetkisiz mod değişimi (bizim istemediğimiz), yabancı GCS, jamming şüphesi, failsafe, kritik batarya, link kritik. Aynı tür gruplanır (sayaç + son zaman).
- **Olay günlüğü** (ayrı, nötr renk): kullanıcının kendi komutları ve sonuçları (mod değişimi, arm, kalkış), STATUSTEXT bilgi mesajları, görev ilerlemesi.
- "GCS isteği ile mod değişti" bir güvenlik uyarısı **değildir** → olay günlüğü.

## 8. Uçuş ekranı (QGC yerleşimi) ve bileşenler

```
┌ Durum çubuğu (48 px): [≡ menü] [bağlantı rozeti] [✈ mod ▾] [⏻ arm] [🔋 %·V] [GPS sat·fix] [EKF] [📶 link] … [🔔 mesajlar N] [bağlantı] ┐
│ ┌──┐                                                                                                     │
│ │⏻ │ Arm / Disarm                                                                                        │
│ │⬆ │ Kalkış            TAM EKRAN HARİTA (rota, araç, home, görev)                                         │
│ │⬇ │ İniş                                                                                                │
│ │⌂ │ RTL                                                              ┌──────────────────────────────┐  │
│ │▶ │ Görev                                                            │ yapay ufuk │ pusula (yön)    │  │
│ │⏸ │ Duraklat (BRAKE)                                                 │ İrtifa 30.2 m   Hız 5.1 m/s  │  │
│ └──┘                                                                  │ Mesafe 120 m    Uçuş 04:12   │  │
│                                                                       └──────────────────────────────┘  │
└─────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

**Durum çubuğu:** her öğe ikon + değer (etiket yazısı yok, ikon ve tooltip yeterli); eşik aşılınca renk + kritikte kırmızı dolgu. Her öğe tıklanınca ayrıntı açılır (batarya: V, A, %, eşikler; GPS: fix, uydu, HDOP; link: paket, kayıp, kB/s, imza). **Mesajlar (🔔):** güvenlik uyarıları + araç mesajları + olay günlüğü tek açılır listede, normal yazı tipiyle, seviye renk şeridiyle; yeni kritik mesaj ayrıca ekranın üstünde şerit olarak görünür. Ekranda kalıcı log paneli yok.

**Eylem şeridi (sol, dikey):** QGC "fly tools" gibi; 56 px kare butonlar, ikon + kısa etiket. Bağlam yoksa devre dışı ve neden tooltip'te. Arm, Kalkış, Görev başlat, Duraklat, RTL, İniş → onay (kritiklerde kaydırarak).

**Gösterge paneli (sağ alt, tek parça):** yapay ufuk + pusula/yön göstergesi yan yana, altında 2×2 büyük değer (`instrument` boyutu): Bağıl irtifa, yer hızı, home mesafesi, uçuş süresi; tırmanma hızı küçük. Veri yoksa "—".

**Widget'lar:** isteğe bağlı (kalem › ekle): kamera, telemetri listesi, link ayrıntısı, değer kutuları. Varsayılan düzende yok.

**Butonlar (4 tür):** primary (tek ana eylem), secondary, risky (onaylı), ghost. Devre dışı buton nedenini söyler.

**Kaydırarak onay:** Arm, motor testi, firmware, kalibrasyon kaydet, görev başlat (sürükle veya odaklıyken Enter 1,5 sn).

**Harita:** rota 3 px `info` + kontur, bacaklarda yön oku, waypoint "N · ALT m", aktif waypoint vurgulu, araç ikonu belirgin, kontroller küçük.
## 9. Ekran durumları (hepsi tasarlanır)

Bağlı değil · bağlanıyor · araç bekleniyor · bağlı/imzasız · bağlantı koptu · veri yok (eski veri) · parametreler yükleniyor · görev yok · görev araçtakinden farklı · kritik batarya.

## 10. Yasaklar (human-made-design §2)

Gradyan, glassmorphism/blur, her şeyi kart içine alma, 12 px+ yuvarlak köşe her yerde, emoji ikon, süs animasyonu, her etikette büyük harf, tek mavi vurgu her yerde, sahte veri.
