# Uçuş ekranı + widget sistemi — tasarım kararları (taslak v1)

Amaç: "ruhu olan", sahada güneş altında okunabilen, pilotun kritik bilgiyi asla kaçırmadığı bir uçuş ekranı. Widget'lar özelleştirilebilir, güvenlik çekirdeği sabit.

## 1. Katmanlar (alttan üste)
1. **Harita (tam ekran zemin)** — MapLibre GL. Araç ikonu (yön oklu), home "H", iz (son 2 dk), haritayı araca kilitle düğmesi. Uydu/sokak katman seçici (sağ alt köşe, küçük).
2. **Sabit güvenlik katmanı (kaldırılamaz, taşınamaz):**
   - Üst çubuk (mevcut): bağlantı + kilit, mod, arm, batarya, GPS, link %, uyarı sayısı.
   - **Kritik uyarı şeridi:** üst çubuğun hemen altında, ortalanmış, kırmızı; sadece danger olaylarında (bağlantı koptu, yabancı komut, imza reddi, link bozuluyor). Tıklayınca uyarı paneli açılır. Yoksa hiç görünmez.
   - **PFD (yapay ufuk)**: sol alt, ~320×220 px. Ufuk + pitch merdiveni + roll ölçeği, solda hız şeridi, sağda irtifa şeridi, üstte heading bandı. Veri yoksa gri "VERİ YOK" çizgisi; asla sahte ufuk çizilmez.
3. **Widget katmanı:** sağ tarafta (ekranın ~%35'i), 12 kolonluk ızgara, kartlar yarı saydam (`surface` %88 + backdrop blur), harita arkadan görünür.
4. **Eylem çubuğu** (alt orta): Aşama 4'te gelir (Arm, Kalkış, Mod, RTL, Land). Şimdi yer ayrılmaz, gösterilmez.

## 2. Widget sistemi
- **Düzenle modu:** üstte "Düzenle" düğmesi → kartlarda sürükleme tutamacı ve boyut köşesi görünür, "+ Widget ekle" çekmecesi açılır (katalog, kısa açıklama, önizleme ikonu), her kartta "kaldır (×)". "Bitti" ile kilitlenir. Uçuşta yanlışlıkla bozulmasın diye varsayılan kilitli.
- **Katalog v1:**
  | Widget | Varsayılan boyut | Not |
  |---|---|---|
  | Değer kutucuğu | 2×1 | Kullanıcı alan seçer (irtifa, hız, tırmanma, uydu, HDOP, voltaj, akım, kalan %, mesafe…), büyük rakam + birim; QGC "instrument value" gibi |
  | Telemetri ızgarası | 6×3 | Mevcut TelemetryCard |
  | Link & imza | 6×3 | Mevcut LinkCard |
  | Güvenlik uyarıları | 6×3 | Mevcut SecurityAlerts |
  | Araç mesajları | 6×2 | Mevcut StatusTextLog |
  | Bağlantı | 6×3 | Mevcut ConnectionCard (bağlı değilken varsayılan açık) |
- **Profiller:** "Varsayılan", "TEKNOFEST görev", "Test uçuşu" — düzen kaydedilir (şimdilik localStorage, sonra `~/.lunaruav/config.toml`). Profil seçici Düzenle düğmesinin yanında.
- **Plugin'ler** ileride aynı katalogdan widget ekler (SPEC 4.5 panel API'si buna bağlanacak).
- Kütüphane: `react-grid-layout` (MIT) — sürükle/boyutlandır/ızgara.

## 3. Bağlantı yokken
Harita + ortada büyük "Araca bağlan" kartı (adres, hızlı SITL düğmeleri, anahtar seçimi). Bağlanınca kart küçülüp widget'a döner. PFD "VERİ YOK" gösterir.

## 4. Görsel dil ("ruh")
- Marka: **LunarUAV** — logo solda üst çubukta, ince ay hilali işareti. Marka rengi sadece logoda (soluk gümüş-mavi); arayüz renkleri anlamsal kalır (yeşil/sarı/kırmızı/mavi).
- Sayılar: tabular, mono, büyük ve kalın; etiketler küçük, büyük harf, aralıklı.
- Kartlar: 10 px köşe, ince kenar yok (koyu temada ton farkı), hafif gölge sadece harita üstünde okunurluk için.
- Hareket: değer değişiminde animasyon yok (dikkat dağıtır); sadece kritik şerit belirirken 150 ms kayma.
- Açık tema varsayılan (güneş), koyu tema gece. İkisi de harita üstünde okunur olmalı.
- Dokunmatik: tüm düğmeler ≥ 44 px.

## 5. Açık kararlar (kullanıcıya sorulacak)
- ~~Uydu görüntüsü kaynağı~~ **Karar (10 Kasım 2026):** ticari kaygı şimdilik yok, proje odaklı. Uydu: Esri World Imagery, sokak: OpenStreetMap (atıf gösterilir). Lisans konusu ürünleşmede yeniden ele alınır; offline tile Aşama 12.
- ~~Widget alanı~~ **Karar (10 Kasım 2026):** widget'lar **harita üstünde serbest** (sürükle + boyutlandır, 8 px ızgaraya yapışır, ekran dışına taşamaz). Varsayılan düzen taslaktaki gibi sağ kolon. Kütüphane: `react-rnd` (MIT) — `react-grid-layout` yerine.
