# Uzaktan erişim (yerel ağ / hotspot) — tasarım

Karar tarihi: 14 Kasım 2026. Kararları Claude verdi (kullanıcı: "soru sorma, kendin yap"); değiştirmek istenirse bu belge güncellenir.

## Amaç
GCS bilgisayarının açtığı hotspot'a **ve** bilgisayarın bağlı olduğu yerel ağa (aynı Wi-Fi/modem) bağlanan başka cihazlar, kendi kullanıcı adı/şifresiyle girip rolüne göre (Seyirci / Moderatör / Yönetici) uçuşu izler ve izin verilen komutları gönderir. İnternet üzerinden erişim sonra (aynı protokol, araya sunucu).

## Kararlar
1. **Yerleşik özellik, eklenti değil.** Uzak kullanıcıların her komutu çekirdekteki rol kontrolünden kendi kimliğiyle geçmeli ve düşük gecikmeli telemetri gerekiyor; JSON-RPC eklenti API'si (041) bunu taşımıyor. **Eklentiler ekranında** yerleşik "Uzaktan erişim" satırından (yalnız Yönetici) açılıp kapatılır (kullanıcı kararı, 14 Kasım 2026). Açılınca kullanıcı girişi zorunlu olur (`set_auth_required(true)`).
2. **Yeni crate `lunar-remote`:** tokio + axum (MIT) HTTP sunucusu, varsayılan port 8640, tüm arayüzlerde (`0.0.0.0`) dinler: hotspot ve bilgisayarın bağlı olduğu yerel ağ birlikte. Kapatılınca bağlı istemciler hemen düşürülür. Windows güvenlik duvarı ilk açılışta izin sorabilir. Uç noktalar: `GET /` (istemci dosyaları, 042c'ye kadar basit bir "istemci henüz yok" sayfası), `GET /ws` (WebSocket).
3. **Protokol (WebSocket, JSON metin mesajları):**
   - İstemci → `{"t":"login","user","pass"}` → `{"t":"login_ok","role"}` | `{"t":"login_err","msg"}` (aynı 5 deneme / 60 sn kilidi, `UserStore::verify`).
   - Sunucu → giriş sonrası 5 Hz `{"t":"telemetry", ...}` (yalnız gerçek değerler, yoksa null) ve her yeni olayda `{"t":"event", ...}`.
   - İstemci → `{"t":"cmd","id","name","args"}` → `{"t":"cmd_result","id","ok","msg"}`. `name`: start_mission, pause, rtl, land, arm, disarm, set_mode, takeoff, goto. Sonuç araçtan gelen gerçek yanıta dayanır (CommandOutcome).
4. **Her bağlantının kendi aktörü var.** `Session::authorize_as(actor: &User, perm, action)` eklenir; uzak komutlar `Session::remote_command(actor, name, args)` üzerinden geçer, yerel GCS'de oturum açmış kullanıcıdan bağımsızdır. Denetim kaydı: "uzak:<kullanıcı> (<rol>)".
5. **Güvenlik:** şifre yalnız giriş mesajında; ilk sürüm HTTP (hotspot WPA2 ile korunur) — TLS internet sürümünde zorunlu. Oturum belirteci yok; bağlantı koparsa yeniden giriş. En fazla 8 eşzamanlı bağlantı. Mesaj boyutu ≤ 64 KB. Seyirci hiçbir komut gönderemez.
6. **İstemci:** aynı egui arayüzünün WebAssembly derlemesi (042c, ayrı iş; wasm32 hedefi ve paketleme aracı gerekiyor). O gelene kadar protokol testlerle ve basit bir CLI istemcisiyle doğrulanır.

## Görevler
- 042a — `Session::authorize_as` + `remote_command` + testler.
- 042b — `lunar-remote` sunucu: WebSocket giriş, telemetri yayını, komutlar, sınırlar; testler gerçek WebSocket istemcisiyle.
- 042c — WASM istemci (sonra).
- 042d — Eklentiler ekranında yerleşik "Uzaktan erişim" satırı (aç/kapat, hotspot ve yerel ağ adresleri, bağlı kullanıcılar listesi).
