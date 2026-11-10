# 005 — Fly screen: real map, fixed safety layer, live PFD

Read `AGENTS.md`, `docs/design/fly-screen.md` and look at `docs/design/fly-mockup.html` (approved visual direction — match its look: top bar, slim icon rail, alert strip, PFD, map controls). Widgets come in task 006: here the existing cards just sit in a fixed right-hand column over the map.

## Files you MAY create / edit
- `ui/src/pages/FlyPage.tsx`
- `ui/src/components/map/FlyMap.tsx`, `ui/src/components/map/mapStyle.ts`, `ui/src/components/map/vehicleIcon.ts`
- `ui/src/components/pfd/Pfd.tsx` (+ `ui/src/components/pfd/pfd.test.tsx`)
- `ui/src/components/fly/CriticalAlertStrip.tsx`
- `ui/src/components/layout/AppShell.tsx`, `ui/src/components/layout/TabNav.tsx`, `ui/src/components/layout/TopBar.tsx`
- `ui/src/store/track.ts` (new: vehicle track + home, derived from telemetry)
- `ui/src/lib/telemetry.ts`, `ui/src/store/connection.ts` (only to add the home fields below)
- `src-tauri/src/bridge.rs` (home position), `crates/lunar-core/src/connection.rs` (one line, see below)
- `ui/src/i18n/locales/tr.json`, `en.json`, `ui/src/App.test.tsx` (update if layout changes break it), `ui/src/components/fly/fly.test.tsx`
Already installed (do not install anything): `maplibre-gl` 6.x (import `maplibre-gl/dist/maplibre-gl.css` in FlyMap), `react-rnd` (not needed here).

## 1. Layout
- Fly page fills the whole area under the top bar; the map is the full-bleed background.
- **TabNav** becomes a slim icon rail (~64 px wide, icon + tiny label under it, like the mockup) on all pages. Keep the existing a11y (tablist, arrows) and tests.
- **TopBar**: keep all real-data fields; add the LunarUAV logo (inline SVG thin crescent + "LunarUAV" text) on the left like the mockup; compact it to 44–48 px height.
- Existing cards (ConnectionCard, TelemetryCard, LinkCard, SecurityAlerts, StatusTextLog) go into a right column (~380 px, scrollable, gap 12 px), each wrapped in a semi-transparent panel (`bg-surface/90 backdrop-blur`) so the map shows through. When `status === 'idle'`, show ConnectionCard centred in the map area as a larger card instead of in the column.

## 2. Map (`FlyMap.tsx`)
- MapLibre GL, raster sources (no API key):
  - Satellite: `https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}` attribution "Esri, Maxar, Earthstar Geographics".
  - Street: `https://tile.openstreetmap.org/{z}/{x}/{y}.png` attribution "© OpenStreetMap contributors".
  - Default satellite; toggle (bottom-right, segmented "Uydu | Sokak"). maxzoom 19.
- Vehicle: HTML marker with an arrow SVG rotated by `headingDeg` (fallback `yawDeg`); only shown when `lat/lon` are non-null. Colour: info blue; red ring when status is `lost`.
- Home: "H" marker at home position when known.
- Track: line of the last 2 minutes of positions (store/track.ts keeps points with timestamps; drop older; skip points closer than 0.5 m to the previous). Cleared on disconnect.
- Controls bottom-right: zoom +/−, "Araca kilitle" toggle (when on, map follows the vehicle; any manual drag turns it off), layer toggle. Scale bar bottom-left-ish (above PFD is fine) via MapLibre ScaleControl (metric).
- Initial view: if no position yet, centre on Türkiye (39.0, 35.0) zoom 5; on first position fly to it at zoom 17.
- No fake data: nothing drawn for unknown values.

## 3. Home position (core + bridge)
- `crates/lunar-core/src/connection.rs`: add `(242, 0.2)` (HOME_POSITION every 5 s) to `DEFAULT_STREAM_RATES` with comment. Update the stream-rate test only if it enumerates the list (it iterates it, so it should keep passing).
- `src-tauri/src/bridge.rs`: `Telemetry` gets `home_lat: Option<f64>, home_lon: Option<f64>, home_alt_m: Option<f32>` from `MavMessage::HOME_POSITION(h)` (`latitude`/`longitude` are i32 ×1e7, `altitude` i32 mm). Mirror in `telemetry.ts` (`homeLat`, `homeLon`, `homeAltM`).

## 4. Critical alert strip
Centred under the top bar, solid `bg-danger` with white text (strong, not pastel), shows the newest **danger** alert from the store (signing reject, foreignGcs, foreignCommand, linkDegraded, radioInterference) and `status === 'lost'` ("Bağlantı koptu — {n} sn"). Close × hides that alert only. 150 ms slide-in. Hidden when nothing is active.

## 5. PFD (`Pfd.tsx`)
SVG, ~320×220, bottom-left over the map, always dark instrument style (independent of theme). Inputs from telemetry: rollDeg, pitchDeg, headingDeg (fallback yawDeg), groundspeedMs, altRelM, climbMs, armed, modeName.
- Horizon (sky/ground) rotated by roll and shifted by pitch (e.g. 4 px/°), pitch ladder every 5°, roll arc with ticks 10/20/30/45/60 and pointer, fixed aircraft symbol.
- Left speed tape, right altitude tape with boxed current value, small climb indicator, heading band on top with boxed value.
- Footer row: ARM state and mode.
- **When roll or pitch is null:** draw a neutral grey background and the text "VERİ YOK" — never a default horizon.
- Test: renders "VERİ YOK" when telemetry is null; renders the boxed altitude "42.3" for altRelM 42.3.

## Rules
Semantic colours only, light theme default, ≥ 44 px targets, i18n for every string, no `any`/`@ts-ignore`. MapLibre must not crash tests: in Vitest (jsdom) render a placeholder instead of creating the map (detect `typeof window.WebGLRenderingContext === 'undefined'` or `import.meta.env.MODE === 'test'`).

## Acceptance (Claude runs)
cargo fmt/clippy/test; `npm --workspace ui run typecheck|lint|test|build` pass; only listed files changed.

## Notes
Do NOT run any terminal commands (blocked; aborts the session). Print a short summary at the end.
