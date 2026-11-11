# 020 — Fly screen redesign (visual only)

**Read first and follow strictly:** `docs/design/DESIGN.md` (binding), `.agents/skills/human-made-design/SKILL.md`, `AGENTS.md`.
Character: "calm, precise, sunlight-readable flight instrument; no decoration, every pixel carries information."
Reference: glass cockpits and professional ground stations — NOT SaaS dashboards.

## Already done by Claude — USE, do not modify
- Tokens in `ui/src/index.css` (colours `bg surface surface-2 border fg fg-muted ok warn danger danger-solid info *-bg map-halo`, text sizes `text-label/meta/body/control/value/title/instrument`, `rounded-ctl` 4px, `rounded-badge` 2px, `shadow-float`, utility `label-caps`, `pulse-critical`).
- Components in `ui/src/components/ui/`: `Button` (kinds primary/secondary/risky/ghost, `disabledReason`), `StatusBadge`, `TelemetryRow`, `InstrumentCell`, `SlideToConfirm`, `ConnectionStateBadge`.
- Health levels: `useVehicleHealth()` from `ui/src/hooks/useVehicleHealth.ts` returns `battery/link/gps/ekf` as `'unknown'|'ok'|'warn'|'crit'`. **Only display these levels; never compute your own thresholds.**
- Top bar (`TopBar.tsx`), `ConfirmDialog.tsx`, the Arm/Disarm block in `ActionBar.tsx`, `DisconnectButton.tsx`, `HealthMonitor.tsx`, `lib/thresholds.ts`, `store/connection.ts`.

## Files you MAY edit
`ui/src/pages/FlyPage.tsx`, `ui/src/components/fly/{TelemetryCard,LinkCard,SecurityAlerts,StatusTextLog,CriticalAlertStrip,format}.tsx|.ts`, `ui/src/components/fly/ActionBar.tsx` (**everything except the Arm/Disarm `<Button kind="risky">` block and command/confirm logic**), `ui/src/components/pfd/*`, `ui/src/components/map/{FlyMap.tsx,vehicleIcon.ts,mapStyle.ts}`, `ui/src/components/widgets/*`, `ui/src/store/layout.ts` (default layout only), `ui/src/components/layout/{TabNav,LayoutMenu}.tsx`, i18n files, and tests of these. **Any other file is forbidden.** No new dependencies.

## Rules (from DESIGN.md — check every one)
- Only tokens. No hex colours, no `bg-black/60`, no `rounded-xl/2xl/lg`, no `shadow-md/lg/xl/2xl`, no `backdrop-blur`, no gradients, no `uppercase tracking-*` except via `label-caps` on small section labels.
- Group with 1px `border` dividers and spacing, not nested cards. Floating map overlays: `bg-surface border border-border rounded-ctl shadow-float`.
- Numbers: `tabular-nums`, fixed widths, unit in `text-fg-muted text-meta`.
- Colour only from health levels / semantic meaning. Missing data = "—" muted.
- Every disabled control has a tooltip saying why (use `Button` `disabledReason`).
- No fake data. Everything shown comes from the stores.
- Touch targets ≥ 44px; visible focus ring.

## Work items
1. **Remove duplication:** the four big value tiles on the right (altitude, ground speed, GPS, battery) duplicate the PFD/top bar. Default layout gets ONE compact **Telemetri** panel instead (new widget type `telemetryList` using `TelemetryRow`): Batarya (V, A, %), GPS (fix · uydu, HDOP), EKF (en kötü varyans), Home mesafesi (from vehicle lat/lon and home; "—" if unknown), Tırmanma (m/s), Uçuş modu. Levels from `useVehicleHealth()` (battery→battery rows, gps→GPS rows, ekf→EKF row). Keep `valueTile` available in the widget catalog but not in the default layout.
2. **Link panel (`LinkCard`) with real data only:** Alınan paket, Kayıp paket, Kayıp %, Gelen kB/s, Reddedilen (imzasız / hatalı imza / MAVLink1) from `stats`; signing state line using `ConnectionStateBadge`. No latency row (not measured). No empty boxes.
3. **Security alerts vs event log:** `SecurityAlerts` shows only threats (store already filters; also render health kinds `batteryCritical/linkCritical/gpsCritical/ekfCritical` with their `text`). Danger rows: 3px `danger` left bar; warn rows: `warn`. `StatusTextLog` becomes **"Olay günlüğü"**: entries with `source: 'gcs'` show a small "GCS" tag, vehicle STATUSTEXT shows severity colour only for severity ≤ 3 (danger) / 4 (warn). Empty states: one muted line ("Uyarı yok", "Olay yok").
4. **PFD (`components/pfd/Pfd.tsx`):** fix overlapping numbers on speed/altitude tapes (fixed tick spacing, labels only on major ticks, readout box drawn above the tape and masking ticks under it); add a readable **heading tape** at the top (10° ticks, numbers every 30°, N/E/S/W letters, current heading box); scale with the container (keep aspect), readable at 1280 px (min 360×260). Use theme tokens via CSS variables for chrome; sky/ground may stay instrument colours but muted (no saturated blue/brown blocks).
5. **Map (`FlyMap.tsx`, `vehicleIcon.ts`):** route line 3px `info` over a wider `map-halo` casing layer; direction arrows on each leg (symbol layer along the line, or small chevrons at leg midpoints); waypoint markers with label "N · ALT m" (alt from the item); active waypoint (`currentSeq`) filled `info` + ring, others `surface` with `info` border; vehicle icon 36px: white body, dark outline, heading line ahead — clearly visible on satellite; zoom/locate/layer controls 32px in one compact vertical group (`rounded-ctl`, `shadow-float`); scale bar small and plain; replace the attribution "i" button with a small always-visible text line (required by Esri/OSM terms) in `text-meta text-fg-muted`.
6. **Action bar:** restyle with `Button` (secondary for Kalkış/İniş/RTL/Görevi başlat, mode select styled like a secondary control), one row, `bg-surface border rounded-ctl shadow-float`, no `rounded-xl`. Every disabled button gets `disabledReason` (e.g. "Önce araca bağlanın", "Araç arm değil", "Önce GUIDED moduna alın"). Do not touch the Arm/Disarm block.
7. **Labels:** TabNav — no truncated labels ("Parame…" → use "Param." or a two-line label that fits; tooltip with full name); LayoutMenu pencil button gets a visible tooltip "Ekran düzenini değiştir".
8. **States:** design and render: not connected (map + centred connection card already exists — restyle with tokens, no blur), waiting for vehicle, connected, link lost (map dims slightly, red "Bağlantı koptu" chip top-centre), no telemetry yet ("—" everywhere), no mission on vehicle (chip already exists — restyle).
9. Light theme is the default; check both `[data-theme="dark"]` and light for contrast.

## Verify (only these commands, typed exactly)
'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test', 'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
Update/extend tests for changed components (layout default has a `telemetryList` widget and no `valueTile`; LinkCard shows real stat numbers; StatusTextLog GCS tag; Pfd renders heading tape).
