# LunarUAV GCS — Tasarım sistemi

> **Karakter:** QGroundControl'ün modern hâli — harita her şeyin merkezi, değerler büyük ve bir bakışta okunur, kontroller az ve yerinde; süs yok.
> Referans: **QGroundControl uçuş ekranı** (yerleşim ve iş akışı), glass cockpit (gösterge okunabilirliği). SaaS panelleri, kart yığınları referans **değil**.
> Revizyon 2 (11 Kasım 2026, kullanıcı geri bildirimi): ilk sürüm küçük gri etiketler, monospace log ve panel yığınıyla "AI yapımı" ve okunaksız bulundu.

Bu belge bağlayıcıdır: arayüz kodu yalnızca buradaki token'ları ve bileşen kurallarını kullanır. agy görev dosyaları bu belgeye ve `.claude/skills/human-made-design` kurallarına atıf yapar.

---

## 1. Temalar

- **Varsayılan: koyu (QGC gibi)** — kullanıcı kararı. Açık tema Ayarlar › Genel'den seçilir (güneş altında). Seçim saklanır.
- İki tema aynı token adlarını kullanır; bileşenlerde sabit renk (`#…`, `bg-black/60` vb.) yasak.

## 2. Renk rolleri

Renk yalnızca anlam taşır. Süs rengi, gradyan, renkli ikon yok.

| Token | Rol | Açık | Koyu |
|---|---|---|---|
| `bg` | Uygulama zemini | `#F2F3F5` | `#0E1114` |
| `surface` | Panel, bar | `#FFFFFF` | `#161A1E` |
| `surface-2` | Seçili satır, giriş alanı | `#E9ECEF` | `#1F2429` |
| `border` | Ayraç, kenarlık | `#BCC3CA` | `#2F363D` |
| `fg` | Ana metin, değer | `#0A0D10` | `#E9EDF0` |
| `fg-muted` | Etiket, birim | `#4A5461` | `#98A2AD` |
| `ok` / `ok-bg` | Normal / hazır | `#0B7A2C` / `#E1F3E6` | `#3DCB6C` / `#12301C` |
| `warn` / `warn-bg` | Dikkat (amber) | `#8A5300` / `#FFEFCF` | `#F2B33D` / `#3A2C0E` |
| `danger` / `danger-bg` | Tehlike, bağlantı yok | `#B0121A` / `#FCE2E3` | `#FF5A5F` / `#3D1416` |
| `danger-solid` | Kritik dolgu (üstünde beyaz metin) | `#B0121A` | `#D7262D` |
| `info` / `info-bg` | Bilgi, seçili, birincil eylem | `#0055C0` / `#E1EBFA` | `#4FA3FF` / `#13253D` |
| `map-halo` | Harita çizgisi konturu | `#FFFFFF` | `#0E1114` |

- Tüm metin/zemin çiftleri WCAG AA (≥ 4.5:1; büyük değerler ≥ 3:1). Amber açık temada koyu (`#8A5300`) — sarı metin güneşte okunmaz.
- `danger` (kırmızı) **yalnızca** tehlike ve bağlantı yok için. Yıkıcı ama güvenli eylemler (ör. "Temizle") kırmızı değildir.
- Mavi = bilgi/seçili/birincil eylem. Ekranda tek birincil eylem.

## 3. Yazı

- **Tek aile: Inter** (gömülü). Monospace **hiçbir yerde** yok (log, mesaj, değer dahil) — sayılar `tabular-nums` ile hizalanır. Ham MAVLink/JSON görünümü tek istisna.
- Okunabilirlik önce gelir: en küçük metin 12 px; uçuşta okunan değerler en az 18 px.

| Ad | Boyut | Kullanım |
|---|---|---|
| `meta` | 12 / 16 | Birim, zaman damgası, ikincil açıklama |
| `body` | 14 / 20 | Genel metin, mesaj listesi, tablo |
| `control` | 14 / 18 / 500 | Buton, giriş |
| `label` | 12 / 16 / 500 | Değer etiketi (normal yazım, büyük harf değil) |
| `value` | 18 / 24 / 600 tnum | Liste/araç çubuğu değeri |
| `title` | 18 / 24 / 600 | Sayfa başlığı |
| `instrument` | 28 / 32 / 600 tnum | Gösterge panelindeki ana değerler (irtifa, hız, mesafe) |

- Büyük harf: yalnızca uçuş modu adı (ArduPilot adı) ve gösterge birimleri; etiketlerde yok.
## 4. Boşluk, köşe, derinlik

- **Boşluk adımları:** 4 · 8 · 12 · 16 · 24 · 32 px. Grup içi 4–8, gruplar arası 16–24.
- **Gruplama:** kart yerine 1 px `border` ayraç + boşluk. Paneller kenarlıklı düz yüzeydir; panel içinde iç içe kutu yok.
- **Köşe:** tek strateji — kontroller ve yüzen paneller `4px`, rozet/çip `2px`. Hap (pill) biçimi yalnız durum rozetinde değil, hiçbir yerde yok. 12–16 px yuvarlak köşe yasak.
- **Derinlik:** tek strateji — 1 px kenarlık. Harita üstünde yüzen öğeler (araç çubuğu, harita kontrolleri, açılır menü, diyalog) ek olarak tek gölge token'ı `shadow-float` (`0 1px 3px rgb(0 0 0 / .25)`) kullanır. Blur / glassmorphism yok.
- **Hareket:** yalnız geri bildirim, 120–160 ms. Kritik uyarıda 1 Hz nabız (`prefers-reduced-motion` ise yok).
- Dokunma hedefi ≥ 44 px (görsel öğe küçük olabilir, tıklama alanı değil). Klavye odağı görünür: 2 px `info` halka.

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
