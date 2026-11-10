# 006 — Free-floating widgets on the map + fixes from user testing

Read `AGENTS.md`, `docs/design/fly-screen.md` (§2 widget system; decision: widgets float **freely over the map**), the approved mockup `docs/design/fly-mockup.html` (edit mode, catalog drawer, profile selector), and the current code from task 005 (`ui/src/pages/FlyPage.tsx`, `ui/src/components/map/FlyMap.tsx`, `ui/src/components/fly/*`).

## Part A — fixes from user testing (do these first)
1. **Touchpad/mouse map control does not work.** Something layered over the map captures pointer/wheel events. Rule: every full-size overlay container above the map gets `pointer-events-none`; only actual interactive children (cards, buttons, PFD) get `pointer-events-auto`. Verify the map receives wheel (two-finger scroll), ctrl+wheel (pinch), drag pan, and that `dragRotate`/`touchPitch` are disabled (keep north-up, 2D). Enable `cooperativeGestures: false`, `scrollZoom: { around: 'center' }` is NOT wanted — zoom around the cursor (default).
2. **First position zoom:** on the first valid vehicle position fly to zoom 17 (currently stays far out, scale shows 20 km). Only once per connection.
3. **Tile loading speed:** set MapLibre `maxTileCacheSize: 512`, `fadeDuration: 100`, `refreshExpiredTiles: false`; raster sources `tileSize: 256`; satellite `maxzoom: 19`. Do not request tiles beyond source maxzoom (overzoom instead).
4. **Scrollbars:** app-wide thin themed scrollbar in `ui/src/index.css` (`scrollbar-width: thin; scrollbar-color: var(--color-border) transparent;` plus `::-webkit-scrollbar` 8 px, rounded thumb using `--color-border`, hover `--color-fg-muted`, no arrow buttons).
5. **Critical alert strip** must be strong: solid danger background (use a fixed strong red `#c81e1e` light / `#b91c1c` dark via new tokens `--color-danger-strong` in both themes) with white text — not the pastel `bg-danger` used in dark theme.
6. **TelemetryCard overflow:** values like lat/lon overflow cells. Cells must wrap/shrink (min-width 0, `truncate` with full value in `title`), and the card must adapt to its widget size (container queries or fewer columns when narrow).

## Part B — widget system (react-rnd, already installed; MIT)
### Files you MAY create / edit
- `ui/src/components/widgets/*` (new: `WidgetLayer.tsx`, `WidgetFrame.tsx`, `WidgetCatalog.tsx`, `ValueTile.tsx`, `registry.ts`, `widgets.test.tsx`)
- `ui/src/store/layout.ts` (new)
- `ui/src/pages/FlyPage.tsx`, `ui/src/components/map/FlyMap.tsx`, `ui/src/components/fly/*.tsx`, `ui/src/components/fly/fly.test.tsx`, `ui/src/components/fly/CriticalAlertStrip.tsx`
- `ui/src/index.css` (scrollbar + new tokens only), `ui/src/i18n/locales/tr.json`, `en.json`, `ui/src/App.test.tsx` (only if layout changes break it)
No Rust changes. No new dependencies.

### Behaviour
- `WidgetLayer` covers the map area (under the top bar, right of the icon rail) with `pointer-events-none`; each widget is an `Rnd` with `pointer-events-auto`, `bounds="parent"`, `dragGrid`/`resizeGrid` 8 px, min size per widget type.
- **Locked by default.** Top-right controls (over the map): profile select + "Düzenle" button. In edit mode: dashed outline, drag handle bar on top of each widget (only the handle drags — content stays interactive), resize handle bottom-right, remove ×, and a right-side drawer "Widget ekle" with the catalog (name, one-line description, "Ekle"). Adding places the widget at a free spot near the top-right (simple cascade). Button text "Bitti" exits edit mode. Esc also exits.
- Widgets render with the existing card content inside a frame: `bg-surface/90 backdrop-blur rounded-[10px] shadow`, title bar with the widget name (visible in both modes; in locked mode it is not draggable).
- **Catalog (registry.ts)** — id, i18n name/description, component, default size (px), min size:
  - `valueTile` — 160×88 default, 120×72 min. Config: which field. Fields: altRelM, groundspeedMs, climbMs, headingDeg, satellites, hdop, batteryVoltageV, batteryCurrentA, batteryRemainingPct, lossPercent (from stats), rxBytesPerSec. Big mono number + unit + small uppercase label, "—" when null. In edit mode a small select changes the field. Multiple instances allowed.
  - `telemetry` (TelemetryCard), `link` (LinkCard), `security` (SecurityAlerts), `statusText` (StatusTextLog), `connection` (ConnectionCard) — one instance each.
- **Fixed, never widgets:** top bar, CriticalAlertStrip, PFD, map controls. Widgets must not be droppable over the PFD area or the map controls: keep a reserved zone (PFD bottom-left 340×240, controls bottom-right 160×220); if a drop ends overlapping, snap it out of the zone.
- **Default layout ("Varsayılan" profile)** like the mockup: on the right: 4 value tiles in a 2×2 block (altRelM, groundspeedMs, satellites, batteryRemainingPct), then security, link, statusText stacked; `connection` widget shown only while not connected (when idle, render ConnectionCard centred as today instead of as a widget).
- **Profiles:** "Varsayılan", "TEKNOFEST görev", "Test uçuşu" (the two extra start as copies of default). Selecting switches layout; layouts persist to `localStorage` key `lunaruav.layout.v1` (wrap reads/writes in try/catch; fall back to defaults on any parse error). "Varsayılana sıfırla" item at the bottom of the profile select (with confirm()).
- Window resize: keep widgets inside bounds (clamp positions).
- Keyboard/a11y: Düzenle button `aria-pressed`; drawer `role="dialog"` with label; remove buttons labelled.

### Tests (`widgets.test.tsx`)
- default layout renders 4 value tiles + security + link + statusText titles;
- edit mode shows the catalog and adding a `valueTile` increases tile count;
- removing a widget hides it;
- a valueTile shows "—" for null and "42.3" for altRelM 42.3;
- layout persists: after add, a new store instance reading localStorage has the widget.

## Acceptance (Claude runs)
`npm --workspace ui run typecheck|lint|test|build` all pass with **zero lint warnings**; only listed files changed.

## Notes
Do NOT run any terminal commands (blocked; aborts the session). Print a short summary at the end.
