# LunarUAV GCS — Claude Code talimatları

Bu repo, Süleyman Efe Ekim'in (LUNAR UAV) yer kontrol istasyonu (GCS) projesidir: QGroundControl / Mission Planner seviyesinde, Windows + Linux (+ sonra Android) üzerinde çalışan, plugin tabanlı bir ArduPilot yer istasyonu. Kullanıcı elektrik-elektronik mühendisliği 1. sınıf öğrencisi, deneyimli İHA tasarımcısı ve pilotu; kodu büyük ölçüde AI ile yazdırıyor ("vibe coding"). Açıklamaları Türkçe ve sade yap.

## Önce oku
1. `docs/ROADMAP.md` — aşamalar, "bitti sayılır" kriterleri, **8. bölüm: güncel kararlar** (TEKNOFEST önceliği, güvenlik katmanı, SITL, ticari vizyon, AI iş bölümü).
2. `docs/SPEC.md` — teknik şartname: kütüphaneler, çekirdek yapısı, MAVLink akışları, kalibrasyon tablosu, plugin protokolü, arayüz kuralları, test stratejisi.
3. `lunaruav-drone-framework.zip` — eski Google AI Studio arayüz prototipi. **Sadece görsel referans.** Tüm verisi sahte; kod tabanı olarak KULLANMA, kopyalama.

## Sabit kararlar (değiştirmeden önce kullanıcıya sor)
- Tauri 2 + Rust (tokio, `mavlink` crate, ardupilotmega dialect, MAVLink v2) + React/TypeScript/Vite/Tailwind/shadcn/ui.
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
- **Lisans:** Mission Planner (GPLv3) ve QGC kodundan kopyalama yok; protokolü ve davranışı örnek al. Eklenen her bağımlılığın lisansını kontrol et (ileride kapalı kaynak ticari kullanım planlanıyor). ArduPilot firmware'ine özel değişiklik yapılmaz; özel mantık companion/plugin/Lua tarafına konur.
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
2. Antigravity CLI'yi (`agy`, `%LOCALAPPDATA%\agy\bin\agy.exe`) etkileşimsiz çalıştır:
   `agy -p "Read AGENTS.md and docs/tasks/NNN-kisa-ad.md, then implement the task. Do NOT run any terminal commands; only read/write the files the task allows. Print a short summary." --mode accept-edits --print-timeout 900s`
   - Headless modda terminal komutu izni yok; komut çalıştırmaya kalkarsa çıktısız durur. Bu yüzden komut yasağını prompt'ta açıkça yaz; derleme/test/lint'i Claude çalıştırır.
   - `--dangerously-skip-permissions` kullanma. Model ve hesap seçimini kullanıcıya bırak.
3. Sonucu **mutlaka denetle**: `git diff`, derleme, testler, lint, kurallara uygunluk. İzin dışı dosyaya dokunduysa veya kural çiğnediyse geri al ve düzelt ya da kendin yap.
4. Ancak denetim geçerse commit at (mesajda `[gemini]` etiketi).

## Kurulacak skill'ler (Claude Code tarafı)
Proje klasöründe `.agents/skills/` altında Antigravity için `playwright-cli` ve `web-design-guidelines` zaten var. Claude Code için kullanıcıdan onay alıp kur:
- `npx skills add vercel-labs/agent-skills --skill web-design-guidelines -a claude-code -y`
- `npm install -g @playwright/cli@latest` ve proje kökünde `playwright-cli install --skills`
`taste-skill` bu projeye KURULMAZ (pazarlama sitesi odaklı, GCS'ye uygun değil).
