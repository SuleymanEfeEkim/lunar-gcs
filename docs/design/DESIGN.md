# Lunar GCS — Tasarım sistemi

> **Karakter:** Ay ışığıyla aydınlanan havaalanı gece gökyüzü — koyu mavi-arduvaz (veya ay tozu açık) zemin üzerinde net hiyerarşi, tek sıcak turuncu eylem vurgusu, ikincil ay ışığı (`moon`) odak/bilgi vurgusu, sabit genişlikli (mono) sayılar, tek çubuklu telemetri şeridi.
> Referans: **QGroundControl uçuş ekranı** (yerleşim ve iş akışı), glass cockpit (gösterge okunabilirliği). SaaS panelleri, kalabalık dekoratif grafikler referans **değil**.
> Revizyon 7 (Marka ve mühendislik çizimleri): gerçek LUNAR UAV simgesi (`lunar-uav-ikon-beyaz.svg`, `draw_lunar_mark` ile tek renk `fg`, arka plan kutusu olmadan; pencere/exe ikonu `#1A2236 → #0B0F1A` yuvarlatılmış kare üzerinde), kompakt giriş kartı (`360 px` genişlik, `24 px` iç boşluk, `12 px` köşe, `36 px` giriş/butonlar), kurulum adım listesinde kutusuz `2 px` turuncu alt çizgi + yumuşak parıltı ve teknik çizim / gösterge paneli kurulum şemaları.

Bu belge bağlayıcıdır: arayüz kodu yalnızca buradaki token'ları ve bileşen kurallarını kullanır. agy görev dosyaları bu belgeye ve `.claude/skills/human-made-design` kurallarına atıf yapar.

---

## 1. Temalar

- **Varsayılan: koyu** — koyu kontrol odası yüzeyleri. Açık tema Ayarlar › Genel'den seçilir (güneş altında). Seçim saklanır.
- İki tema aynı token adlarını kullanır; bileşenlerde sabit renk (`#…`, `bg-black/60` vb.) yasak.

## 2. Renk rolleri

Renk yalnızca anlam taşır. Süs rengi, gradyan, renkli dekoratif ikon yok.

| Token | Rol | Açık | Koyu |
|---|---|---|---|
| `bg` | Uygulama zemini | `#EEF0F4` | `#07090F` |
| `surface` | Kartlar, paneller | `#FAFBFC` | `#0F131C` |
| `surface2` | Girişler, pasif butonlar, segmente kapsayıcı | `#E6E9EF` | `#171C28` |
| `surface_hover` | Üzerine gelinen kart ve satırlar | `#F1F3F7` | `#141924` |
| `border` | Ayraç, kenarlık | `#D5DAE3` | `#232A3A` |
| `fg` | Ana metin, değer | `#141821` | `#E8ECF4` |
| `fg_muted` | Etiket, birim, meta | `#5A6275` | `#8B93A7` |
| `fg_on_solid` | Katı dolgu üstü metin | `#FFFFFF` | `#FFFFFF` |
| `accent` | Ana vurgu (sıcak turuncu — eylem) | `#EA580C` | `#F97316` |
| `accent_fg` | Vurgu dolgu üstü metin | `#FFFFFF` | `#07090F` |
| `moon` | İkinci vurgu (ay ışığı — odak, seçim, aktif sekme, bilgi) | `#4A5A80` | `#C9D6F2` |
| `moon_soft` | Ay ışığı yumuşak dolgu (~%10 alfa) | `#4A5A80` (%10) | `#C9D6F2` (%10) |
| `ok` / `ok_bg` | Normal / hazır | `#15803D` / `#DCFCE7` | `#4ADE80` / `#092917` |
| `warn` / `warn_bg` | Dikkat (amber) | `#B45309` / `#FEF3C7` | `#FBBF24` / `#3B1F06` |
| `danger` / `danger_bg` | Tehlike, bağlantı yok | `#B91C1C` / `#FEE2E2` | `#F87171` / `#2A1215` |
| `danger_solid` | Kritik dolgu (onay pencerelerinde beyaz metinle) | `#B91C1C` | `#DC2626` |
| `info` / `info_bg` | Bilgi rozeti (`moon` tonunda) | `#4A5A80` / `#E4E9F5` | `#C9D6F2` / `#161E30` |
| `map_halo` | Harita çizgisi konturu | `#FAFBFC` | `#07090F` |
| `attitude_sky` | Yapay ufuk gökyüzü | `#2B6CB0` | `#2A5F86` |
| `attitude_ground` | Yapay ufuk yeryüzü | `#7B582F` | `#6B4A26` |
| `attitude_symbol` | Uçak ve yön simgesi | `#B45309` | `#FBBF24` |
| `plot_alt` | Grafik: irtifa (`accent`) | `#EA580C` | `#F97316` |
| `plot_speed` | Grafik: yer hızı (`ok`) | `#15803D` | `#4ADE80` |
| `plot_climb` | Grafik: tırmanma | `#6D28D9` | `#A78BFA` |
| `plot_roll` | Grafik: roll açısı (`fg_muted`) | `#5A6275` | `#8B93A7` |
| `plot_pitch` | Grafik: pitch açısı | `#BE185D` | `#F472B6` |
| `plot_battery` | Grafik: batarya (`warn`) | `#B45309` | `#FBBF24` |
| `plot_loss` | Grafik: paket kaybı (`danger`) | `#B91C1C` | `#F87171` |

- Tüm metin/zemin çiftleri WCAG AA (≥ 4.5:1; büyük değerler ve grafik çizgileri ≥ 3:1). Amber açık temada koyu (`#B45309`) — açık sarı metin güneşte okunmaz.
- `danger` (kırmızı) **yalnızca** tehlike ve bağlantı yok için. Yıkıcı ama güvenli eylemler (ör. "Temizle") kırmızı değildir.
- **Vurgu kuralı — turuncu = eylem, ay ışığı (`moon`) = odak / bilgi:**
  - Ana vurgu rengi (`accent`, sıcak turuncu) **yalnızca** eylem ve aktif araç için kullanılır: ekranın birincil eylemi (Arm / Yükle / İleri / Bağlan), haritada araç işareti ve rota çizgisi, aktif kurulum adımı alt çizgisi ve şemalardaki tek vurgu öğesi.
  - İkinci vurgu (`moon` / `moon_soft`) **yalnızca** şu beş yerde kullanılır: seçim halkaları, klavye odak çerçeveleri, etkin gezinme sekmesinin (`pill_nav_item`) metin ve alt çizgi parıltısı, üst KPI çubuğu ayraçlarının tepe vurgusu ve `info` tonu (artı koyu temada kartların 1 px üst iç parlaması ve pencere arka planının sağ-üst köşeden yayılan çok yumuşak radyal parıltısı).
  - Segmente anahtarlar, harita kontrolleri ve ikincil butonlar nötrdür.

## 3. Yazı

- **Gömülü yazı tipleri: Plus Jakarta Sans + JetBrains Mono** (`PlusJakartaSans-Regular.ttf`, `PlusJakartaSans-SemiBold.ttf`, `JetBrainsMono-SemiBold.ttf`). Sistem yazı tipi bağımlılığı kaldırılmıştır.
- Canlı telemetri, gösterge sayıları, KPI değerleri ve tablo sayıları sabit genişlikli **JetBrains Mono** ile çizilir; böylece değişen sayılar titreme yapmaz (jitter yok).
- Okunabilirlik önce gelir: en küçük metin 11.5 px; uçuşta okunan değerler en az 16 px.

| Ad | Boyut / Aile | Kullanım |
|---|---|---|
| `meta` | 11.5 Proportional | Birim, zaman damgası, ikincil açıklama, rozetler, KPI etiketi |
| `body` | 13 Proportional | Genel metin, mesaj listesi, açıklamalar |
| `control` / `button` | 13 Proportional | Butonlar, giriş alanları |
| `label` | 11.5 Proportional | Değer etiketi (normal yazım, büyük harf değil) |
| `heading` | 18 semibold | Bölüm başlıkları |
| `value` | 16 Monospace (JetBrains Mono) | Liste/araç çubuğu/KPI telemetri değerleri (geniş KPI ≥ 180 px ise 20) |
| `value-small` | 13 Monospace (JetBrains Mono) | Tablo içi sayısal veriler |
| `title` | 18 semibold | Sayfa başlığı |
| `instrument` | 24 Monospace (JetBrains Mono) | Gösterge panelindeki ana değerler (irtifa, hız, mesafe) |

- Büyük harf: yalnızca uçuş modu adı (ArduPilot adı) ve gösterge birimleri; etiketlerde yok.

## 4. Boşluk, köşe, derinlik ve paylaşılan bileşenler

- **Boşluk adımları:** 4 · 8 · 12 · 16 px. `item_spacing` (8, 6), `button_padding` (12, 6), `interact_size` (40, 30).
- **Gruplama ve ay ışığı parıltısı:** Net hiyerarşili kartlar (`card_frame`, `section_card`) — `surface` dolgu, 1 px `border` kenarlık, 10 px köşe yarıçapı, 12 px iç boşluk. Harita üstünde yüzen kartlar (`float_card_frame`) hafif yarı saydam `surface` (~%89 koyuda / ~%92 açıkta) + yumuşak gölge kullanır. Koyu temada kartlar ve yüzen paneller üst iç kenarda `moon` (%8 alfa) ile 1 px ince tepe parlaması alır; pencere zemini sağ-üst köşeden `moon_soft` ile çok hafif bir radyal parıltı taşır. Ekstra kutular yerine ince 1 px ayraç çizgileri kullanılır.
- **Köşe yarıçapı:** kartlar ve pencereler (`card_frame`, `float_card_frame`, `callout`, `modal`) `10px`, harita üstü kontrol grupları `8px`, kontroller (butonlar, girişler, seçiciler, `icon_button`, `tab_bar`) `6px`, çipler ve küçük etiketler (`toast_banner`, harita atıf/waypoint çipleri) `4px`, tam yuvarlak (`full`) **yalnızca** `pill_nav_item` ve `status_badge` içindir.
- **Derinlik ve gölgeler:** 1 px `border` kenarlık + pencerelerde/açılır menülerde/harita kartlarında yumuşak gölge (`offset [0, 4]`, `blur 16`, koyuda alpha ~40 / açıkta alpha ~18). Pasif kontroller `surface2` dolgulu ve kenarlıksız; üzerine gelindiğinde `surface_hover` + `border` kenarlık; aktif/seçili durumda nötr yükseltilmiş yüzey (`surface2` koyuda / `surface` açıkta + `1 px border`); turuncu yalnızca birincil eylem ve etkin gezinme içindir; seçim vurgusu `%35` alpha `accent` dolgu + `accent` kenarlık.
- **Paylaşılan bileşen kuralları (`shared.rs`):**
  - `primary_button`: `accent` dolgu, `accent_fg` metin, semibold 13, 6 px köşe, min yükseklik 32 px.
  - `secondary_button`: `surface2` dolgu, kenarlıksız, `fg` metin, 6 px köşe, min yükseklik 32 px.
  - `danger_button`: `danger_bg` dolgu, `danger` metin, semibold 13, 6 px köşe, min yükseklik 32 px (katı kırmızı `danger_solid` yalnızca onay pencerelerinde kullanılır).
  - `icon_button`: 32×32 px kontrol (6 px köşe), `surface` dolgu, 1 px `border` kenarlık.
  - `status_badge`: tam yuvarlak hap (pill), 20 px yükseklik, ton arka planı + ton metni, metinden önce 6 px nokta.
  - `section_card` / `section_card_with_meta`: `surface` dolgu, 1 px `border`, 10 px köşe, 12 px iç boşluk; başlık `13 semibold fg_muted` + isteğe bağlı sağa yaslı 11.5 mono `fg_muted` meta, 8 px boşluk.
  - `tab_bar`: 6 px köşeli segmentli kontrol — kapsayıcı koyuda `surface` (+ `1 px border`) / açıkta `surface2`, 3 px iç boşluk; aktif sekme koyuda `surface2` / açıkta `surface` (+ `1 px border`, `4 px` köşe) ve `fg` metin; pasif sekmeler `fg_muted`.
  - `callout`: tam kullanılabilir genişlik, 10 px köşe, ton arka planı, ton ikonu, `fg` metin (13 body, sarar), sol çubuk yok.
  - `card_frame` / `float_card_frame`: `surface` (veya harita üstünde yarı saydam `surface` + koyuda 1 px üst iç parlama + yumuşak gölge), 1 px `border`, 10 px köşe, 12 px iç boşluk.
  - `pill_nav_item`: tam yuvarlak buton; aktifken `moon_soft` dolgu + `moon` semibold metin + `moon` alt çizgi parıltısı, pasifken şeffaf + `fg_muted`, üzerine gelindiğinde `surface2`.
  - `kpi_card` (ve üst gösterge çubuğu): üst şerit 6 ayrı kutu yerine `10 px` köşeli tek `surface` çubuktur; 6 hücre 1 px `border` dikey ayraçla bölünür (ayraç tepesinde `moon` vurgusu); üstte `11 px fg_muted` etiket, altta `mono` değer + satır içi `fg_muted` alt bilgi; ton yalnızca değeri renklendirir (`warn`/`danger` durumunda solda 3 px dikey çizgi). Diğer sayfalarda 32 px yüksekliğinde kompakt satır varyantı kullanılır.
  - `empty_state`: Başlık fontu `font_body_semibold()`.
- **Hareket:** Yalnız geri bildirim, 120–160 ms. Kritik uyarıda 1 Hz nabız (`prefers-reduced-motion` ise yok).
- Dokunma hedefi ≥ 40 px. Klavye odağı görünür: 2 px `moon` halka.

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

Gradyan, glassmorphism/blur, aşırı iç içe kart yığınları, emoji ikon, süs animasyonu, her etikette büyük harf, tek mavi vurgu her yerde, sahte veri.
