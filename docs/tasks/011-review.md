# 011 — review round 1 (same allow-list as 011; do NOT touch params/i18n/bridge files)

## A. Measured in the browser at 1280×720 (layout storage cleared, connected state)
Default layout is broken:
- Only 4 widgets exist: BAĞIL İRTİFA (x 210, y 112), GPS UYDU (x 210, y 535) on the LEFT, YER HIZI and KALAN BATARYA both at (1130, 100) on the RIGHT — **exactly on top of each other**.
- Security / Link / StatusText cards are **missing** from the default layout.
Expected (spec §7): right column width clamp(280px, 26vw, 380px) anchored right/top under the profile controls; 2×2 value tiles on top with 12 px gaps; then security, link, statusText stacked, heights split proportionally (min 140 px), nothing overlapping, nothing in reserved zones. Fix `computeDefaultLayout` and how `WidgetLayer` converts its rects to anchored positions (the right-anchored offset math is likely inverted: offsetX must be distance from the RIGHT edge to the widget's right side).

## B. Failing tests (fix code to satisfy them unless they contradict the 011 spec)
- store/layout.test.ts › has all widgets anchored right/top
- store/layout.test.ts › arranges 2x2 value tiles with 12 px gaps and cards below with 12 px gaps
- components/fly/fly.test.tsx › one unsigned alert renders "İmzasız paket reddedildi" and the TopBar warnings count 1 (top bar may now hide the label; assert via title/aria-label instead, keep the count visible)

## C. Lint warnings to remove
- WidgetLayer.tsx:71 exhaustive-deps (clampWidgets) — wrap in useCallback or move inside the effect.
- ConfirmDialog.tsx:46 and FlyMap.tsx:329 set-state-in-effect — derive during render / update from the event.
- SettingsPage.tsx:30 exhaustive-deps.

## D. From user screenshots
1. Nested backdrop-filter renders BLACK rounded corners in WebView2 (modal overlay blur over the blurred ActionBar). Modal overlays: plain `bg-black/60`, no backdrop-blur. Never stack two blur layers.
2. Toasts: top-centre under the critical strip, solid semantic colours (not pastel), max 2 visible, auto-dismiss 6 s (errors 10 s), never over the ActionBar/PFD.
3. Map does not fly to the vehicle after reconnect: reset the first-fix flag on every new connection / vehicleConnected, then fly to z17 on the first position.
4. Map attribution overlaps the Uydu/Sokak toggle bottom-right: move the toggle up or use the compact attribution above it.
