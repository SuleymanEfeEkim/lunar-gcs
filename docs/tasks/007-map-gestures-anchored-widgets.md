# 007 — Trackpad gestures, map overzoom, corner-anchored widgets, widget polish

Read `AGENTS.md`, task 006 and the current code in `ui/src/components/map/FlyMap.tsx`, `ui/src/components/widgets/*`, `ui/src/store/layout.ts`, `ui/src/components/fly/*`. All issues below come from the user testing the desktop app (Windows 11, precision touchpad, WebView2).

## Files you MAY edit / create
`ui/src/components/map/*`, `ui/src/components/widgets/*`, `ui/src/store/layout.ts`, `ui/src/components/fly/*.tsx` (+ tests), `ui/src/pages/FlyPage.tsx`, `ui/src/i18n/locales/tr.json`, `en.json`. No new dependencies, no Rust.

## 1. Trackpad / mouse gestures (Google-Maps-like)
Users expect: **two-finger move = pan**, **pinch = zoom**, **mouse wheel = zoom**, drag = pan.
- Disable MapLibre's built-in `scrollZoom` and attach our own `wheel` listener (passive: false) on the map container:
  - `event.ctrlKey === true` (this is how Windows/WebView2 delivers a touchpad **pinch**) → zoom around the cursor: `map.zoomTo(map.getZoom() - event.deltaY * 0.01, { around: map.unproject([x, y]), duration: 0 })`; `preventDefault()` so the webview does not page-zoom.
  - Otherwise decide touchpad vs mouse wheel: treat as **mouse wheel** when `deltaMode === 1` (lines) OR (`deltaX === 0` AND `Math.abs(deltaY) >= 50` AND `Number.isInteger(deltaY)`); mouse wheel → zoom by ±0.5 per notch around the cursor (`easeTo` 120 ms).
  - Everything else = **touchpad two-finger scroll** → `map.panBy([deltaX, deltaY], { duration: 0 })`.
  - Put the classification in a pure exported function `classifyWheel(e: Pick<WheelEvent,'deltaX'|'deltaY'|'deltaMode'|'ctrlKey'>): 'pinch' | 'mouseWheel' | 'pan'` in `ui/src/components/map/gestures.ts` and unit-test it.
- Map container CSS `touch-action: none; overscroll-behavior: contain;`.
- Keyboard: `+`/`-` zoom, arrows pan (MapLibre keyboard handler on).
- Any user pan/zoom turns off "Araca kilitle".

## 2. Overzoom instead of blank map
- Satellite (Esri) raster source `maxzoom: 17`; street (OSM) source `maxzoom: 19`. Map `maxZoom: 21`. MapLibre then scales the last available tile instead of going blank.
- If a tile request fails (`map.on('error')` with a tile source), keep showing the parent tiles; never show an empty canvas. Log once via `console.warn`.

## 3. Corner-anchored widgets (window resize must not scramble them)
- Layout item becomes `{ id, type, config?, anchorX: 'left' | 'right', anchorY: 'top' | 'bottom', offsetX, offsetY, w, h }` — offsets are px from the anchored edges of the widget layer.
- On drag/resize stop: choose the nearest horizontal edge (left/right) and vertical edge (top/bottom) by the widget's centre and store offsets from those edges.
- Render position = computed from current layer size and anchors; clamp so the widget is fully visible (if the layer is smaller than the widget, pin to the anchored edge).
- Migrate old saved layouts (absolute x/y): convert using the layer size at load time; bump storage key to `lunaruav.layout.v2`, ignore v1 on parse errors.
- Default layout: everything anchored **right/top**, stacked from the top-right with 12 px gaps; value tiles 2×2 block at the top; security, link, statusText below. Nothing overlaps the map controls zone (bottom-right 160×260) or the PFD zone (bottom-left 360×260) at 1280×800 and larger; at smaller sizes widgets may overlap the map but never each other in the default layout.
- Tests: anchoring math (pure functions `toAnchored(rect, layerSize)` / `fromAnchored(item, layerSize)` in `ui/src/store/layout.ts`), and a resize of the layer keeps right-anchored widgets at the same distance from the right edge.

## 4. Widget polish
- Frame title = the widget's real title: value tiles show only the field label (e.g. "BAĞIL İRTİFA") — remove the generic "DEĞER KUTUCUĞU" header; cards show their own title once (remove the duplicated inner header from SecurityAlerts/LinkCard/StatusTextLog/TelemetryCard when rendered inside a frame — add a `framed` prop).
- Value tile decimals per field: altRelM 1, groundspeedMs 1, climbMs 1, headingDeg 0 (+ "°"), satellites 0, hdop 2, batteryVoltageV 2, batteryCurrentA 1, batteryRemainingPct 0, lossPercent 1, rxBytesPerSec as kB/s 1. Never ellipsize numbers; shrink font if needed (clamp 20–40 px by tile size).
- Value tile sublabel: GPS satellites shows the fix type short form ("RTK", "3D", "2D", "YOK"), not "RTKED".
- SecurityAlerts in a frame: count badge next to the title, "Temizle" as a small text button in the title bar; list fills the rest and scrolls.
- In locked mode, widget title bars are subtle (no drag cursor); in edit mode they show the drag handle.

## Acceptance (Claude runs)
`npm --workspace ui run typecheck|lint|test|build` pass with zero lint warnings; only listed files changed.

## Notes
Do NOT run any terminal commands (blocked; aborts the session). Print a short summary.
