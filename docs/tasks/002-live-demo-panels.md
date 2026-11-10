# 002 — Live connection demo: connection card, telemetry, security alerts, top bar

Read `AGENTS.md` first; its rules apply. The data layer already exists — you only build UI on top of it.

## Goal
Make the Fly page a working demo of the real MAVLink link: connect to a vehicle (SITL), show live
telemetry, link quality, signing state, security alerts and vehicle messages; wire the top bar to
real data. **No fake data anywhere**: when a value is `null`, show "—" (muted, `aria-label` = no data).

## Files you MAY create / edit (nothing else)
- `ui/src/pages/FlyPage.tsx`
- `ui/src/components/layout/TopBar.tsx`
- `ui/src/components/fly/ConnectionCard.tsx`
- `ui/src/components/fly/TelemetryCard.tsx`
- `ui/src/components/fly/LinkCard.tsx`
- `ui/src/components/fly/SecurityAlerts.tsx`
- `ui/src/components/fly/StatusTextLog.tsx`
- `ui/src/components/fly/format.ts` (small pure formatting helpers)
- `ui/src/components/fly/fly.test.tsx`
- `ui/src/i18n/locales/tr.json`, `ui/src/i18n/locales/en.json` (add keys; keep existing ones)

Do NOT touch: `ui/src/store/*`, `ui/src/lib/*`, `ui/src/App.test.tsx`, config files, anything outside `ui/src`. No new dependencies.

## Data you use (read these files, do not change them)
- `ui/src/store/connection.ts` — `useConnection` (Zustand). Fields: `status` (`idle|connecting|waiting|connected|lost`), `link`, `signing`, `keyFingerprint`, `vehicle`, `telemetry`, `stats`, `alerts`, `statusTexts`, `error`; actions `connect(link, keyName)`, `disconnect()`, `clearAlerts()`.
  Use selectors: `useConnection((s) => s.telemetry)`.
- `ui/src/lib/telemetry.ts` — types (`Telemetry`, `LinkStats`, `RejectReason`, `KeyInfo`, `PortInfo`), `listSigningKeys()`, `listSerialPorts()` (both return `[]` outside the desktop app).

## Requirements

### FlyPage
Two-column responsive grid (one column under 1100 px): left = ConnectionCard, LinkCard; right = TelemetryCard, SecurityAlerts, StatusTextLog. Keep the h1 title. Remove the "comes in stage N" line for Fly only.

### ConnectionCard
- Link address input, default `udp:0.0.0.0:14550`. Helper text lists formats: `udp:IP:PORT`, `tcp:HOST:PORT`, `serial:COM5:115200`, `serial:auto`.
- Quick-pick buttons: "SITL UDP 14550" → `udp:0.0.0.0:14550`, "SITL TCP 5762" → `tcp:127.0.0.1:5762`.
- Signing key select: first option "İmzasız (anahtar yok)" / "Unsigned (no key)" = null, then keys from `listSigningKeys()` shown as `name (fingerprint)`. Load on mount.
- Connect button (blue/info) when `status === 'idle'`; Disconnect button (neutral) otherwise; disabled while `connecting`. Buttons ≥ 44 px.
- Status line with a coloured badge: idle = muted "Bağlı değil"; connecting/waiting = warn "Bağlanıyor…" / "Araç bekleniyor…"; connected = ok "Bağlı"; lost = danger "Bağlantı koptu".
- If `error` is set: danger box with `error.messageTr` and `error.detail` in small mono text.
- When connected: vehicle line `sysid {systemId} · {vehicleType} · {autopilot}`.

### LinkCard (link quality + signing)
- Signing: if `signing` → ok badge "İmzalı (anahtar {keyFingerprint})"; else warn badge "İmzasız bağlantı" with one muted line: "Araca komut gönderilmeden önce imzalı bağlantı önerilir."
- Last heartbeat signature (`telemetry.heartbeatSignature`): verified = ok "Doğrulandı", unverified = warn "İmzalı ama doğrulanamadı (anahtar yok)", none = muted "İmzasız".
- Stats (when `stats` not null): received / sent / lost packets, loss % (1 decimal), rate in kB/s (1 decimal), rejected total (sum of 3 rejected counters; danger colour if > 0).

### TelemetryCard
Grid of label/value cells (tabular-nums, mono for numbers):
mode (`modeName` ?? `customMode` number ?? —), armed (`true` → danger "ARMED", `false` → ok "DISARMED"), roll/pitch/yaw (°, 1 decimal), altitude rel (m, 1 dec), heading (°, 0 dec), ground speed (m/s, 1 dec), climb (m/s, 1 dec), lat/lon (7 decimals), GPS fix + satellites + HDOP (2 dec), battery voltage (V, 2 dec), current (A, 1 dec), remaining (%).
GPS fix colour: `NO_GPS`/`NO_FIX` danger, `2D_FIX` warn, anything 3D or better ok.

### SecurityAlerts
- Title "Güvenlik uyarıları" + count; "Temizle" button calls `clearAlerts()`.
- Empty: muted "Uyarı yok".
- Each alert (newest first): danger left border, time `HH:MM:SS`, reason text (TR/EN):
  - unsigned → "İmzasız paket reddedildi" — hint "Yabancı GCS veya anahtarsız araç"
  - badSignature → "Geçersiz imza reddedildi" — hint "Yanlış anahtar, değiştirilmiş veya tekrar gönderilmiş paket"
  - mavlink1 → "MAVLink1 paketi reddedildi" — hint "MAVLink1 imzalanamaz"
  - plus `sysid {systemId} / compid {componentId} · msg {messageId} · ×{count}`.
- Scrollable, max height ~16rem.

### StatusTextLog
Vehicle STATUSTEXT messages, newest first, time + severity tag + text. Severity 0-3 danger, 4 warn, 5-6 info, 7 muted. Empty: "Araç mesajı yok". Scrollable, max height ~16rem.

### TopBar (replace the static "—" values with real data)
- connection: badge by `status` (same texts/colours as ConnectionCard).
- mode: `modeName ?? customMode ?? —`. armed: ARMED (danger) / DISARMED (ok) / —.
- battery: `batteryVoltageV` V and `batteryRemainingPct` % if present.
- GPS: fix short form + `{satellites} sat`.
- link quality: `100 - lossPercent` % when stats present; ok ≥ 95, warn ≥ 80, else danger.
- warnings: number of `alerts`; danger badge if > 0, else muted 0.
- Add a small signing indicator next to connection: lock icon (`Lock` ok colour) when `signing`, `LockOpen` warn colour when link open but unsigned; nothing when idle.

### i18n
All visible strings in both `tr.json` and `en.json` with identical key sets. Suggested namespaces: `fly.*`, `connection.*`, `link.*`, `telemetry.*`, `security.*`, `statustext.*`. Keep all existing keys.

### Tests (`ui/src/components/fly/fly.test.tsx`)
Use `useConnection.setState({...})` to inject state (no Tauri). Test:
1. Idle: ConnectionCard shows Connect button and "Bağlı değil".
2. Connected with telemetry (`modeName: 'GUIDED'`, `armed: false`, `satellites: 10`): TelemetryCard shows GUIDED, DISARMED, 10; TopBar shows GUIDED.
3. Null telemetry fields render "—" (not 0).
4. One `unsigned` alert renders "İmzasız paket reddedildi" and the TopBar warnings count 1.
Reset the store in `afterEach` with `useConnection.setState(useConnection.getInitialState())`.

### Rules recap
Light theme default, semantic colours only (green ok / yellow warn / red danger / blue info), touch targets ≥ 44 px, no `any`, no `@ts-ignore`, named exports, no inline hex colours (use the token classes from `index.css`: `text-ok`, `bg-ok-bg`, `text-warn`, `bg-warn-bg`, `text-danger`, `bg-danger-bg`, `text-info`, `bg-info-bg`, `text-fg`, `text-fg-muted`, `bg-surface`, `bg-surface-2`, `border-border`).

## Acceptance (Claude Code runs these)
`npm --workspace ui run typecheck`, `lint`, `test`, `build` all pass; only the listed files changed.

## When done
Print a short summary: files changed, anything you could not do, anything Claude should check.
