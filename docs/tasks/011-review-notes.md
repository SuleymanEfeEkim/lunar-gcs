# 011 — review notes collected from user screenshots (apply in the 011 review round)
1. Nested backdrop-filter renders BLACK corners in WebView2 (dialog overlay blur over the blurred ActionBar). Rule: modal overlays use plain `bg-black/60` (no backdrop-blur); only one blur layer may ever stack.
2. All user-facing errors must be Turkish: map CommandError variants in the bridge to `messageTr` (e.g. PreconditionFailed("vehicle must be armed before takeoff") → "Kalkış için araç önce arm edilmeli"; "must be in GUIDED" → "Kalkış için GUIDED modunda olmalı"). The English detail goes to `detail` only.
3. Toasts: top-centre under the critical strip, solid semantic colours (not pastel), max 2 visible, auto-dismiss 6 s (errors 10 s), never covering the ActionBar or PFD.
4. Map does not fly to the vehicle after reconnect: reset the "first fix" flag on every new connection/vehicleConnected, then fly to z17 on the first position.
5. App window opened taller than the screen (bottom under the Windows taskbar): start maximized (in 011) and clamp the stored size to the monitor work area.
