# LunarUAV GCS — Tasarım sistemi

> **Karakter:** Sakin, hassas, güneş altında okunabilen bir uçuş aleti; süs yok, her piksel bir bilgi taşıyor.
> Referans: glass cockpit (PFD/ND), profesyonel yer istasyonları. SaaS panelleri, dashboard şablonları referans **değil**.

Bu belge bağlayıcıdır: arayüz kodu yalnızca buradaki token'ları ve bileşen kurallarını kullanır. agy görev dosyaları bu belgeye ve `.claude/skills/human-made-design` kurallarına atıf yapar.

---

## 1. Temalar

- **Varsayılan: açık (light), yüksek kontrast** (SPEC §6 — dışarıda güneş altında okunabilirlik). Koyu tema Ayarlar › Genel'den seçilir; seçim saklanır. "Sisteme uy" seçeneği yok (sahada tutarlılık).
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

- **Tek aile: Inter** (değişken, OFL-1.1, uygulamaya gömülü — `@fontsource-variable/inter`; internet gerekmez).
- Sayılar her yerde `font-variant-numeric: tabular-nums` + sabit genişlik (değer değişince kayma yok). Ayrı monospace yok; yalnız ham MAVLink/JSON görünümünde sistem monospace.
- Ölçek (px / satır yüksekliği / ağırlık):

| Ad | Boyut | Kullanım |
|---|---|---|
| `label` | 11 / 14 / 600, BÜYÜK HARF, +0.06em | Yalnız küçük bölüm etiketleri (ör. "BATARYA") |
| `meta` | 12 / 16 / 400 | Birim, açıklama, zaman damgası |
| `body` | 13 / 18 / 400 | Genel metin, tablo |
| `control` | 13 / 16 / 500 | Buton, giriş |
| `value` | 15 / 20 / 600 tnum | Telemetri satırı değeri |
| `title` | 17 / 22 / 600 | Sayfa başlığı |
| `instrument` | 20 / 24 / 600 tnum | PFD kutuları (hız, irtifa, yön) |

- Büyük harf + harf aralığı başka hiçbir yerde yok (butonlar, başlıklar normal yazım).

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

## 8. Bileşen kuralları

**Üst bar (her ekranda, 44 px):** `[Bağlantı rozeti] [Mod] [Arm durumu] [Batarya] [GPS] [EKF] [Link] [Uyarı sayısı]` — her öğe `label` + `value`; durum rengi yalnız eşik aşınca. Sağda bağlantı çubuğu. Kritik öğe sol tarafa, rozetin hemen yanına taşınır.

**Telemetri satırı:** `etiket (meta, muted) … değer (value, tnum) birim (meta, muted)`; sol kenarda 3 px durum çubuğu yalnız amber/kırmızıda. Satır 28 px, ayraç 1 px.

**Butonlar (4 tür):**
- *Birincil:* `info` dolgu, beyaz metin — ekranda bir tane (ör. "Bağlan", "Yükle").
- *İkincil:* `surface` + `border`, `fg` metin — çoğu eylem.
- *Riskli:* ikincil görünüm + `warn`/`danger` ikon; tıklayınca onay diyaloğu. Dolgu kırmızı yalnız diyalog içindeki son onay.
- *Sessiz (ghost):* kenarlıksız, `fg-muted` — "Bağlantıyı kes", "Temizle" gibi; onay ister.
- Devre dışı buton her zaman `title`/tooltip ile nedenini söyler ("Önce bağlanın", "Araç arm değil").

**Kaydırarak onay:** Arm, motor testi, firmware yaz, kalibrasyon kaydet, görev başlat. 44 px yükseklik, tutamaç sona varınca tetikler; klavye: odak + Enter 1.5 s basılı tutma. Arm butonu araç çubuğunda en göze çarpan öğe değildir (ikincil görünüm).

**Durum rozeti:** 2 px köşe, `label` boyutu, zemin `*-bg`, metin rolün rengi.

**PFD:** yapay ufuk + hız/irtifa şeritleri (çakışmayan sabit aralıklı ölçek, yalnız tam sayılar, okuma kutusu şeridin önünde), üstte okunur yön şeridi (10° çentik, 30°'de rakam, N/E/S/W). 1280 px'te en az 360×260; oran korunur.

**Harita:** rota 3 px `info` + 2 px `map-halo` kontur; bacak ortasında yön oku; waypoint "3 · 30 m" etiketi; aktif waypoint dolu `info` + halka; araç ikonu 36 px, beyaz gövde + koyu kontur + yön çizgisi; ölçek çubuğu ve kontroller 32 px, sade.

**Boş durumlar:** her panel için tek satırlık gerçek açıklama ("Araç mesajı yok", "Görev araçta yok — Plan'dan yükleyin"). Boş panel yerleşimi kaplamaz.

## 9. Ekran durumları (hepsi tasarlanır)

Bağlı değil · bağlanıyor · araç bekleniyor · bağlı/imzasız · bağlantı koptu · veri yok (eski veri) · parametreler yükleniyor · görev yok · görev araçtakinden farklı · kritik batarya.

## 10. Yasaklar (human-made-design §2)

Gradyan, glassmorphism/blur, her şeyi kart içine alma, 12 px+ yuvarlak köşe her yerde, emoji ikon, süs animasyonu, her etikette büyük harf, tek mavi vurgu her yerde, sahte veri.
