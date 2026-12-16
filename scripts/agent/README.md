# Lunar Agent (Companion Computer Service)

## Türkçe

**Lunar Agent**, drone üzerindeki yardımcı bilgisayarda (Raspberry Pi / Ubuntu) çalışan başsız (headless) bir servistir. `mavlink-router` üzerinden otopilottan gelen MAVLink trafiğini alır (`udp:0.0.0.0:14560`), eklentileri (`requires.companion = true` dahil) çalıştırır ve GCS'nin eklentileri yönetmesi için TCP `5800` portundan parola korumalı JSON-RPC 2.0 kontrol kanalı sunar.

### Kurulum (Raspberry Pi OS / Ubuntu / Debian)

1. `lunar-agent` ikili dosyasını hedef mimari için derleyin (`cargo build --release -p lunar-agent`).
2. Kurulum betiğini çalıştırın:
   ```sh
   sudo sh scripts/agent/install.sh target/release/lunar-agent
   ```
3. Kontrol kanalı parolasını belirleyin (parola olmadan kontrol kanalı güvenlik gereği açılmaz):
   ```sh
   sudo -u lunar /usr/local/bin/lunar-agent set-password --config /etc/lunar-agent/agent.toml
   ```
4. Servisleri başlatın ve günlükleri izleyin:
   ```sh
   sudo systemctl restart mavlink-router.service lunar-agent.service
   sudo journalctl -u lunar-agent -f
   ```

- Yapılandırma dosyası: `/etc/lunar-agent/agent.toml`
- Eklenti dizini: `/opt/lunar-agent/plugins`
- `mavlink-router` yapılandırması: `/etc/mavlink-router/main.conf` (`/dev/serial0` veya `/dev/ttyAMA0`, `921600` baud; GCS için UDP `14550`, Agent için `127.0.0.1:14560`)

---

## English

**Lunar Agent** is a headless companion-computer service (Raspberry Pi / Ubuntu). It receives MAVLink from `mavlink-router` (`udp:0.0.0.0:14560`), runs drone-side plugins (including `requires.companion = true`), and exposes a password-protected JSON-RPC 2.0 control channel on TCP `5800` for Lunar GCS.

### Installation (Raspberry Pi OS / Ubuntu / Debian)

1. Build the `lunar-agent` binary for your target (`cargo build --release -p lunar-agent`).
2. Run the installer:
   ```sh
   sudo sh scripts/agent/install.sh target/release/lunar-agent
   ```
3. Set the control-channel password (without a password, the control channel refuses to start):
   ```sh
   sudo -u lunar /usr/local/bin/lunar-agent set-password --config /etc/lunar-agent/agent.toml
   ```
4. Start the services and follow logs:
   ```sh
   sudo systemctl restart mavlink-router.service lunar-agent.service
   sudo journalctl -u lunar-agent -f
   ```

- Config file: `/etc/lunar-agent/agent.toml`
- Plugins directory: `/opt/lunar-agent/plugins`
- `mavlink-router` config: `/etc/mavlink-router/main.conf` (`/dev/serial0` or `/dev/ttyAMA0` at `921600` baud; UDP `14550` for GCS, `127.0.0.1:14560` for the agent)
