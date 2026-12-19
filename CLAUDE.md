# Lunar GCS — Claude Code talimatları

Bu repo, Süleyman Efe Ekim'in (LUNAR UAV) yer kontrol istasyonu (GCS) projesidir: QGroundControl / Mission Planner seviyesinde, Windows + Linux (+ sonra Android) üzerinde çalışan, plugin tabanlı bir ArduPilot yer istasyonu. Kullanıcı elektrik-elektronik mühendisliği 1. sınıf öğrencisi, deneyimli İHA tasarımcısı ve pilotu; kodu büyük ölçüde AI ile yazdırıyor ("vibe coding"). Açıklamaları Türkçe ve sade yap.

## Önce oku
1. `docs/ROADMAP.md` — aşamalar, "bitti sayılır" kriterleri, **8. bölüm: güncel kararlar** (TEKNOFEST önceliği, güvenlik katmanı, SITL, ticari vizyon, AI iş bölümü).
2. `docs/SPEC.md` — teknik şartname: kütüphaneler, çekirdek yapısı, MAVLink akışları, kalibrasyon tablosu, plugin protokolü, arayüz kuralları, test stratejisi.
3. `lunaruav-drone-framework.zip` — eski Google AI Studio arayüz prototipi. **Sadece görsel referans.** Tüm verisi sahte; kod tabanı olarak KULLANMA, kopyalama.

## Sabit kararlar (değiştirmeden önce kullanıcıya sor)
- **Saf Rust, web motoru yok** (karar 11 Kasım 2026: Edge/WebView2 istenmiyor): Rust (tokio, `mavlink` crate, ardupilotmega dialect, MAVLink v2) + **egui/eframe + walkers** arayüz. Geçiş planı: `docs/NATIVE-UI.md`. Eski Tauri + React uygulaması 14 Kasım 2026'da kullanıcı isteğiyle repodan silindi (git geçmişinde duruyor).
- İlk hedef: **sadece ArduCopter**. PX4 sonra.
- Öncelik: **TEKNOFEST MVP** (bkz. ROADMAP 8.1). Mobil ve firmware yükleme sonra.
- Test: **ArduPilot SITL**. Kendi fizik simülatörü yazılmaz; `lunar-sim` sadece SITL'i senaryolu başlatır.
- Drone tarafı yönlendirici: **mavlink-router** (MAVProxy sadece geliştirme aracı).
- Plugin sistemi: ayrı process, stdin/stdout JSON-RPC, isim + yetenek (capability) bağımlılıkları, semver, döngü reddi, topolojik başlatma (SPEC 4).
- Güvenlik katmanı zorunlu: MAVLink2 imzalama, mod bekçisi, yabancı GCS ve jamming tespiti, failsafe ön kontrolü (ROADMAP 8.3).

## Pazarlıksız kurallar
- Arayüz **asla sahte veri veya sahte onay** göstermez. Her "kabul edildi / tamamlandı" araçtan gelen gerçek mesaja (COMMAND_ACK, STATUSTEXT, PARAM_VALUE, MISSION_ACK...) dayanır.
- Plugin'ler failsafe, geofence, arming ve kalibrasyon parametrelerini değiştiremez.
- Motor testi, ESC kalibrasyonu, arm, firmware yazma: onay diyaloğu + pervane uyarısı.
- **Lisans:** Karar 16 Aralık 2026: proje **açık kaynak, GPL-3.0-or-later** (LICENSE dosyası). Ticari/kapalı kaynak plan iptal. GPLv3 uyumlu kod (QGC GPL seçeneği, Mission Planner) uyarlanabilir: kaynağı ve lisansı dosya başında belirt. Eklenen her bağımlılığın GPLv3 ile uyumlu olduğunu kontrol et (MIT/Apache/BSD/OFL tamam; GPLv2-only, SSPL, proprietary değil). Eklentiler ayrı process olduğu için kendi lisanslarını seçebilir. ArduPilot firmware'ine özel değişiklik yapılmaz; özel mantık companion/plugin/Lua tarafına konur.
- Rust: kütüphane kodunda `unwrap()`/`expect()` yok (testler hariç); `thiserror` + `tracing`.
- Her yeni özellik önce SITL'de test edilir. Çekirdek ve bağımlılık çözücü için birim test zorunlu.

## Çalışma şekli
- Bir seferde **tek aşama / tek madde**. Bitince "bitti sayılır" kriterini doğrula, kullanıcıya kısa özet ver, git commit at.
- Belirsiz ve geri alınması zor kararlarda kullanıcıya sor; geri kalanında makul olanı seç ve söyle.
- Kullanıcıyla Türkçe konuş; kod, commit mesajı ve kod içi yorumlar İngilizce olabilir.
- Cube Orange şu an kullanıcıda değil: donanım gerektiren adımları (firmware, USB algılama, gerçek kalibrasyon, ESC/motor) "donanım bekliyor" diye işaretle, atla.

## Gemini'ye (agy) iş devretme — varsayılan çalışma şekli
Kullanıcının çok sayıda Gemini Pro hesabı var; Claude kotası derslere lazım (karar: 10 Kasım 2026). **Claude neredeyse hiç kod yazmaz.** Kodu (arayüz, Rust çekirdek, protokoller, güvenlik dahil) agy yazar; Claude görev dosyasını tasarlar, sonucu denetler, test eder, SITL'de doğrular ve sadece denetimde çıkan küçük düzeltmeleri kendisi yapar.

**Claude'da kalanlar:** mimari kararlar, görev dosyaları (arayüzler, dosya izin listesi, kabul testleri), kod incelemesi, derleme/test/SITL doğrulaması, commit.
**Güvenlik açısından kritik kod** (imzalama, araca komut gönderen kod, arm, failsafe, kalibrasyon yazma): agy yazabilir, ama Claude satır satır inceler ve SITL testi geçmeden commit atılmaz.

**Akış:**
1. Görev dosyası yaz: `docs/tasks/NNN-kisa-ad.md` — amaç, dokunabileceği dosyalar (dışına çıkmak yasak), kabul kriterleri, uyulacak kurallar (AGENTS.md).
2. Başlatmadan önce `git commit` ile kayıt noktası al (çalışma ağacı temiz olsun).
3. Antigravity CLI'yi (`agy`, `%LOCALAPPDATA%\agy\bin\agy.exe`) güncel PATH ile çalıştır (karar 11 Kasım 2026):
   `agy -p "<görev>" --model gemini-helium-medium --mode accept-edits --settings .agents/agy-settings.json --print-timeout 3000s` (izin kuralları sadece Gemini modellerinde çalışıyor; Sonnet'te her komut reddediliyor — ölçüldü 11 Kasım 2026). Görevden önce `docs/tasks/_files.txt` dosya listesini yenile (agy'nin klasör listeleme aracı yok).
   - `.agents/agy-settings.json` sadece **tam eşleşen** doğrulama komutlarına izin verir (`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` …). agy joker karakter (`*`) desteklemez. Prompt'ta bu komutları birebir kullanmasını, başka komut çalıştırmamasını söyle; izin dışı komut oturumu kapatır.
   - `--dangerously-skip-permissions` **kullanılmaz** (Claude Code güvenlik sistemi de engelliyor).
   - Model: **`gemini-helium-medium`** (karar 19 Aralık 2026: ayak işlerinde hydrogen yerine helium). Bu CLI'de Gemini Pro yok.
   - agy proje dışına yazamaz (headless mod reddeder ve oturum kapanır): prompt'ta "sadece repo içine, göreli yollarla yaz" de.
4. Sonucu **mutlaka denetle**: `git diff`, derleme, testler, lint, kurallara uygunluk. İzin dışı dosyaya dokunduysa veya kural çiğnediyse geri al ve düzelt ya da kendin yap.
5. Ancak denetim geçerse commit at (mesajda `[agy]` etiketi).

## Kurulacak skill'ler (Claude Code tarafı)
Proje klasöründe `.agents/skills/` altında Antigravity için `playwright-cli` ve `web-design-guidelines` zaten var. Claude Code için kullanıcıdan onay alıp kur:
- `npx skills add vercel-labs/agent-skills --skill web-design-guidelines -a claude-code -y`
- `npm install -g @playwright/cli@latest` ve proje kökünde `playwright-cli install --skills`
`taste-skill` bu projeye KURULMAZ (pazarlama sitesi odaklı, GCS'ye uygun değil).
