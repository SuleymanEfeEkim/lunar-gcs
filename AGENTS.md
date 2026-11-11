# LunarUAV GCS — Agent talimatları (Gemini / Antigravity / diğerleri)

Bu dosya, bu repoda çalışan Claude Code dışındaki agent'lar içindir. Proje: plugin tabanlı bir ArduPilot yer kontrol istasyonu (Tauri 2 + Rust + React/TypeScript). Ayrıntılar: `CLAUDE.md`, `docs/ROADMAP.md`, `docs/SPEC.md`.

## Rolün
Sen bu projede **yardımcı (alt) agent'sın**. Mimariyi ve çekirdeği Claude Code yönetir; sana `docs/tasks/` altında bir görev dosyası verilir. Görevi uygula, fazlasını yapma.

## Kurallar
1. **Sadece görev dosyasında izin verilen dosyalara dokun.** Başka dosya gerekirse dokunma; çıktında "şu dosyada şu değişiklik gerekli" diye not düş.
2. Çekirdek (`crates/`), güvenlik ve komut gönderen koda **sadece görev dosyası izin verirse** dokun. Bu kodlarda: `unwrap()`/`expect()` yok (testler hariç), `thiserror` + `tracing`, her yeni davranış için birim test.
3. Yeni bağımlılık (npm/cargo) ve CI değişikliği sadece görev dosyası açıkça isterse. Gerekirse not düş.
4. Arayüzde sahte veri, sahte onay, "Pre-arm PASSED" gibi uydurma metin yok. Veri yoksa "veri yok / bağlı değil" göster. **Tarayıcı modunda (`!isTauri()`) da mock/örnek veri, sahte ID, sahte ilerleme veya sahte "tamamlandı" döndürme**: boş liste / `null` döndür ya da Türkçe hata fırlat.
5. Arayüz kuralları (`docs/SPEC.md` bölüm 6): açık tema varsayılan, yüksek kontrast; yeşil=iyi, sarı=dikkat, kırmızı=tehlike, mavi=bilgi; dokunmatik hedef ≥ 44 px; tüm metinler `tr` ve `en` dil dosyalarında.
6. Mission Planner / QGroundControl kodundan kopyalama yok (lisans).
7. TypeScript: `any` yok; mevcut tipleri kullan (Rust'tan üretilen tipleri elle değiştirme).
8. Bitirince kısa bir özet yaz: neyi değiştirdin, neyi yapamadın, neyin kontrol edilmesi gerekiyor.

Yaptığın her değişiklik Claude Code tarafından incelenir; kurallara uymayan değişiklik geri alınır.
