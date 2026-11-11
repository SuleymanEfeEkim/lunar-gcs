# 017 — Mission Planner style connection bar (one click to connect)

User feedback: connecting is "çok karışık ve zor". Today the user must click the status badge, then "Bağlantı ayarları", then type an address like `udp:0.0.0.0:14550`. Replace that with a connection bar in the top bar that works like Mission Planner's: **port dropdown + baud dropdown + Bağlan button**, no typing for the common cases.

Read `AGENTS.md`, `ui/src/components/layout/TopBar.tsx`, `ui/src/components/layout/ConnectionMenu.tsx`, `ui/src/components/fly/ConnectionCard.tsx`, `ui/src/store/connection.ts`, `ui/src/store/settings.ts` (connection profiles), `crates/lunar-core/src/link/{config.rs,usb_ids.rs}`, and the `list_ports` / connect code in `src-tauri/src/bridge.rs`.

## Files you MAY edit / create
`ui/src/components/layout/*`, `ui/src/components/fly/ConnectionCard.tsx`, `ui/src/components/connection/*` (new), `ui/src/store/connection.ts`, `ui/src/store/settings.ts`, `ui/src/lib/*`, i18n, UI tests, `src-tauri/src/bridge.rs` (port listing details only), `crates/lunar-core/src/link/usb_ids.rs` (port classification + tests). No new dependencies.

## The bar (top bar, right side, always visible on every page)
`[ Port ▾ ] [ Baud ▾ ] [ Bağlan ]` and, once connected, `[ ● COM5 · 115200 · imzalı 🔒 ] [ Bağlantıyı kes ]`.

### Port dropdown (refreshes the list every time it opens and every 2 s while the bar is idle, so plugging in a USB cable shows up without restarting)
Entries, in this order:
1. **OTOMATİK** — picks the first port classified as an autopilot (USB VID/PID from `usb_ids`), else the first telemetry radio; if nothing is found shows "Araç bulunamadı" in a toast (no fake success).
2. Every serial port the OS reports, with a friendly label and icon:
   - autopilot by USB id → `COM5 — CubePilot (USB)` (USB icon),
   - FTDI / CP210x / CH340 USB-serial (SiK, RFD900 radios, ESP adapters) → `COM7 — Telemetri radyosu (USB-seri)` (radio icon). Add these vendor ids in `usb_ids.rs`: FTDI 0x0403, Silicon Labs CP210x 0x10C4, WCH CH340 0x1A86, Prolific 0x067B,
   - Windows "Standard Serial over Bluetooth link" / ports whose description contains "Bluetooth" (Linux `/dev/rfcomm*`) → `COM9 — Bluetooth` (bluetooth icon),
   - anything else → `COM3 — <product or "Seri port">`.
3. **UDP** (dinle) — default `0.0.0.0:14550` (SITL, Wi-Fi telemetry modules, mavlink-router).
4. **UDP (gönder)** — `udpout:` to an address, default `192.168.4.1:14550` (ESP8266/ESP32 Wi-Fi bridge).
5. **TCP** — default `127.0.0.1:5760`; quick choices `127.0.0.1:5762` (SITL ek port) and `192.168.4.1:5760` (ESP Wi-Fi).
6. Saved connection profiles from Settings (by name).

When UDP / UDP (gönder) / TCP is selected, the Baud dropdown is replaced by a small address field pre-filled with the default (or the last used value for that type, persisted). Validate the host:port before connecting and show a Turkish inline error.

### Baud dropdown (serial only)
`115200` (default for USB autopilot), `57600` (default when a telemetry radio is selected), `921600`, `460800`, `230400`, `38400`, `19200`, `9600`. Remember the last baud per port name.

### Bağlan button
- One click connects with the selection. The selected signing key (if any) comes from Settings › İmza anahtarları; show a small 🔒/🔓 toggle next to the button only if at least one key exists. Never display the secret.
- States from the real connection store: `Bağlanıyor…` (spinner), `Araç bekleniyor…` (link open, no heartbeat yet, show elapsed seconds and a "İptal" button), `Bağlı` (green dot, shows vehicle type + sysid in a tooltip), `Bağlantı koptu` (red, auto-retries if the store already does; "Bağlantıyı kes" stops).
- Errors as Turkish toasts using the bridge `UiError.messageTr` (e.g. port busy: "COM5 başka bir program tarafından kullanılıyor (Mission Planner açık olabilir)").
- Keyboard: Enter on the bar connects.

### Fit
Must fit 1024×600 together with the existing top-bar indicators: below 1200 px width the bar collapses to `[ Port ▾ ] [ Bağlan ]` with baud/address in a popover (portal). Never overflow; never wrap the top bar to two lines.

### Remove the old flow
- The status-badge popover keeps only details (link, loss, rate, signing) — it no longer needs a "Bağlantı ayarları" modal. Delete the modal and the free-text address field from `ConnectionCard` (keep an "Gelişmiş" text field in Settings › Bağlantı profilleri for custom strings like `serial:/dev/ttyUSB0:57600`).
- The Fly page connection widget, if present, uses the same bar component.

## Tests
- `usb_ids.rs`: classification of autopilot / radio (FTDI, CP210x, CH340) / bluetooth / other.
- UI: port list renders friendly labels; selecting TCP shows the address field with default; baud default switches to 57600 for a radio; Bağlan calls `connect` with the right link string (`serial:COM5:115200`, `udp:0.0.0.0:14550`, `udpout:192.168.4.1:14550`, `tcp:127.0.0.1:5760`); OTOMATİK with no autopilot shows the toast; collapsed layout below 1200 px.

## Verify (only these commands, typed exactly)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test'.
