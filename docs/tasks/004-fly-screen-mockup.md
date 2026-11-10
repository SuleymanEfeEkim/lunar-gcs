# 004 — Static HTML mockup of the new Fly screen

Read `docs/design/fly-screen.md` (the design decisions — follow them closely) and `docs/SPEC.md` §6 (UI rules).

## Goal
One self-contained static HTML file that shows how the new Fly screen will look, so the user can approve the direction before we implement it. It is a **visual mockup only**: not part of the app, no build, no npm.

## File you MAY create (nothing else)
- `docs/design/fly-mockup.html`

## Requirements
- Single file: inline `<style>` and `<script>`. External resources allowed only: Google Fonts (Inter + JetBrains Mono) and nothing else. No images from the internet — draw the map as an SVG/CSS illustration (terrain-like greens/browns, a road, field patches, a flight track polyline, a home "H" marker and a vehicle arrow icon), clearly stylised.
- A visible corner ribbon/label: **"TASLAK — örnek değerler"** so nobody mistakes the numbers for real data.
- Viewport 1440×900 primary; must still look sane at 1280×800.
- Use the colour tokens from `ui/src/index.css` (copy the CSS variables, light theme default + dark theme via `[data-theme='dark']`). Add a small theme toggle button (Açık / Koyu) in the mockup's top bar.
- Layers exactly as in the design doc:
  1. Full-bleed map illustration.
  2. Top bar (logo with a thin crescent-moon mark + "LunarUAV"; connection badge "Bağlı" + lock icon; mode "LOITER"; "DISARMED"; battery "15.8V 82%"; GPS "3D · 14 sat"; link "98%"; warnings badge "1"). Left slim icon rail with the 7 tabs (Uçuş selected).
  3. Critical alert strip under the top bar, centred, red: "Yabancı komut tespit edildi — sysid 250 araca DO_SET_MODE gönderdi" with a close ×.
  4. PFD bottom-left (~320×220): drawn in SVG — sky/ground horizon rotated by a small roll (~8°), pitch ladder, roll arc with pointer, left speed tape (5.2 m/s), right altitude tape (42.3 m), heading band on top (087°). Instrument look: dark background regardless of theme, white/amber markings.
  5. Widget column on the right (~35% width) on a 12-column grid, semi-transparent cards with backdrop blur:
     - two "value tiles" (2×1): "İRTİFA 42.3 m", "YER HIZI 5.2 m/s"; two more: "UYDU 14", "KALAN 82 %"
     - "Güvenlik uyarıları" card (one danger item, one warn "Mod değişti: GUIDED → LOITER")
     - "Link & imza" card (İmzalı · anahtar 11ef1de0, paket kaybı 0.4 %, 3.6 kB/s)
     - "Araç mesajları" card (3 lines, e.g. "EKF3 IMU0 is using GPS", "Throttle disarmed")
  6. Top-right of the widget column: profile selector ("Varsayılan ▾") and a "Düzenle" button.
- **Edit mode** (toggle with the Düzenle button, pure JS): cards get a dashed outline, a drag handle (⋮⋮) and a resize corner; a right-side drawer "Widget ekle" slides in listing the catalog from the design doc (name + one-line description + "Ekle"). Button text becomes "Bitti". No real drag needed — visual only.
- Map controls bottom-right: zoom +/−, "Araca kilitle", layer switch (Uydu/Sokak).
- Typography: numbers in JetBrains Mono, tabular, large and bold; labels small uppercase with letter-spacing. Semantic colours only (green ok, yellow warn, red danger, blue info/selected). Touch targets ≥ 44 px. Must look like a polished, professional aviation tool — not a generic admin dashboard.

## Acceptance
Opens directly in a browser (file:// or served), no console errors, theme toggle and edit-mode toggle work.

## Notes
Do NOT run any terminal commands. When done, print a one-paragraph summary.
