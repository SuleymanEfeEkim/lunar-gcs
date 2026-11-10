# 011 — Responsive layout: everything must fit on laptop screens (P0, user-blocking)

The user's laptop runs Windows at 150 % scaling → the app window is about **1280×720 CSS px** (often less). The UI was designed at 1440×900 and breaks badly. Claude audited it at 1280×720 and 1024×640:
- Top bar overflows horizontally (warnings field cut off at 1024 px).
- The Fly widgets have fixed pixel sizes/positions: at 720 px height cards run past the bottom of the window (LinkCard content bottom at 858 px), widgets overlap the PFD, stored layouts land in odd places.
- The idle ConnectionCard does not fit; buttons/inputs are cut off on the right.
- The ConfirmDialog (Arm) was taller than the window (already patched with max-height + scroll; keep that).

## Goal
At **every window size from 1024×600 up to 2560×1440** nothing important is cut off, nothing overlaps the PFD/action bar/map controls, and every panel is reachable (scroll inside the panel, never the whole page).

## Files you MAY edit
`ui/src/index.css`, `ui/src/components/layout/*`, `ui/src/components/fly/*` (not ConfirmDialog's logic), `ui/src/components/widgets/*`, `ui/src/store/layout.ts`, `ui/src/components/pfd/*`, `ui/src/components/map/*` (layout/CSS only), `ui/src/pages/FlyPage.tsx`, `ui/src/pages/SettingsPage.tsx`, `src-tauri/tauri.conf.json` (window size only), their tests. Do NOT touch `ui/src/pages/ParamsPage.tsx`, `ui/src/components/params/*`, `ui/src/store/params.ts`, `ui/src/lib/params.ts`, i18n files (another task is editing them now). No new dependencies.

## Rules to implement
1. **Window**: `tauri.conf.json` default 1280×800, `minWidth` 1024, `minHeight` 600, `center: true`, and `maximized: true` on first start.
2. **Global**: `html, body, #root { height: 100%; overflow: hidden }`; every page root is `h-full min-h-0` and scrolls internally (`overflow-y-auto`) — pages never push the window to scroll. Use `min-w-0`/`min-h-0` on flex children so content can shrink.
3. **Top bar**: one row, never wraps or overflows. Priority order (always visible → hidden first): connection+lock, mode, arm, battery, GPS, link %, warnings. Below 1280 px width hide labels (keep values with an icon + `title` tooltip); below 1100 px hide link % (moves into a "…" popover with the hidden fields). Logo text hides below 1100 px (keep the crescent icon).
4. **Icon rail**: fixed 64 px; labels hide when height < 700 (icons only, `title` tooltips).
5. **PFD**: size from available height: `height = clamp(150px, 26vh, 240px)`, width keeps 16:11 ratio; on height < 680 it collapses to a compact 2-row numeric strip (attitude/alt/speed/heading as numbers) with a button to expand. It always stays above the map attribution and never under widgets (widgets render below the PFD in z-order, reserved zone recalculated from the PFD's real size via ResizeObserver).
6. **ActionBar**: centered at the bottom, `max-width: calc(100% - PFD width - controls width - 48px)`; below that it switches to icon-only buttons with tooltips; never overlaps the PFD or map controls.
7. **Widgets** (keep free placement + corner anchors):
   - Widget size is clamped to the layer: `w ≤ layerW - 2*gap`, `h ≤ layerH - 2*gap`; content of every card scrolls inside the card (`overflow-auto`, thin scrollbar) — no card content may extend past its frame.
   - Positions are clamped into the visible layer **and out of reserved zones** (PFD, action bar, map controls, top-right profile/edit controls) on load, on window resize (ResizeObserver) and after drag/resize.
   - **Default layout is computed from the layer size** (not fixed px): right column width = clamp(280px, 26vw, 380px); value tiles 2×2 on top; the remaining height split between security / link / statusText proportionally (min 140 px each; if it does not fit, statusText is omitted from the default layout and stays available in the catalog).
   - Add an "Ekrana sığdır" (fit to screen) action in the profile menu that re-flows the current profile's widgets into the right column using the same algorithm (keeps which widgets exist and their config).
   - Saved layouts from a much larger window are re-clamped, never off-screen.
8. **Idle ConnectionCard** (centered when not connected): `max-h-[calc(100%-2rem)] overflow-auto`, width `min(480px, 100% - 2rem)`; inputs and buttons `w-full`, buttons stack vertically below 520 px card width.
9. **Settings page**: content column `max-w-2xl` with page-level internal scroll; all sections reachable at 1024×600.

## Tests
- Pure functions (in `store/layout.ts`): `computeDefaultLayout(layerSize, reserved)` returns non-overlapping rects fully inside the layer and outside reserved zones for sizes 1024×560, 1280×640, 1920×1000; `clampIntoLayer(rect, layer, reserved)`.
- Top bar: renders with `window.innerWidth = 1000` mocked and hides labels (assert via `title` attributes present / label text absent).

## Acceptance (Claude runs)
`npm --workspace ui run typecheck|lint|test|build` zero warnings; Claude visually checks 1024×600, 1280×720, 1920×1080 in the browser pane.

## Notes
Do NOT run any terminal commands (blocked; aborts the session). Print a short summary.
