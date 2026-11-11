# 022 — Fly screen in QGroundControl layout (modern QGC)

User feedback (11 Nov 2026): the current Fly screen still looks "AI-made", panels and the log are hard to read, not practical. Target: **a modern version of QGroundControl's Fly View**. Read `docs/design/DESIGN.md` (rev 2, §3 type scale and §8 layout — binding), `.agents/skills/human-made-design/SKILL.md`, `AGENTS.md`.

## Target layout (DESIGN.md §8)
- **Full-screen map.** No permanent panel column on the right. The default widget layout is EMPTY (no telemetryList/security/link/statusText cards); those stay available in the widget catalog (pencil › add).
- **Left vertical action strip** ("fly tools", like QGC): one column of 56×56 px square buttons (icon 22 px + short label 12 px under it), in this order: Arm/Disarm, Kalkış, İniş, RTL, Görev başlat, Duraklat. Then a mode selector button showing the current mode name that opens the existing mode list. Strip: `bg-surface border border-border rounded-ctl shadow-float`, placed top-left under the map zoom controls (move the map zoom/locate/layer controls to the top-RIGHT corner, small).
  - Implement it by giving the existing `ActionBar` an `orientation="vertical"` layout (or a new `FlyTools.tsx` that reuses the SAME handlers and dialogs). **Do not change any command logic, confirmation dialogs, slide-to-confirm, blockers, disabled conditions or the Arm/Disarm `Button kind="risky"` behaviour.** Only layout/markup.
  - "Duraklat" = set mode BRAKE (ArduCopter mode 17) through the existing mode-change path (`cmdSetMode`), with the existing non-slide confirm dialog; disabled with reason when not armed.
- **Instrument panel (bottom-right, one block, ~420×240 at 1280 px, scales up to ~520 px wide at 1920):** left = attitude indicator (artificial horizon, existing PFD horizon drawing without the side tapes), right = compass rose with heading number and home direction arrow if home is known; below both, a 2×2 grid of large values in `text-instrument` (28 px): Bağıl irtifa (m), Yer hızı (m/s), Home mesafesi (m), Uçuş süresi (mm:ss since armed — from arm state changes in the store; "—" if not armed); one small line under it: Tırmanma m/s · Mod. Labels 12 px normal case (no uppercase). Data via `useFreshTelemetry()` (`ui/src/hooks/useVehicleHealth.ts`) so stale data shows "—".
  - The old big `Pfd` (with speed/alt tapes) stays available as a widget, not in the default layout.
- **No bottom action bar** anymore.
- Critical alert strip (existing `CriticalAlertStrip`) stays at the top centre. Mission chips stay under it.
- Messages/log are in the toolbar bell now (done by Claude) — do not add log panels to the Fly page.

## Files you MAY edit
`ui/src/pages/FlyPage.tsx`, `ui/src/components/fly/ActionBar.tsx` (layout only, see above) or new `ui/src/components/fly/FlyTools.tsx`, new `ui/src/components/fly/InstrumentPanel.tsx`, `ui/src/components/pfd/*` (extract horizon/compass pieces; keep `Pfd` working), `ui/src/components/map/FlyMap.tsx` (controls position only), `ui/src/store/layout.ts` (default layout empty, bump STORAGE_KEY), `ui/src/components/widgets/*` (register `pfd` widget if needed), i18n, tests of these. Everything else forbidden. No new dependencies.

## Readability rules (rev 2)
Text ≥ 12 px; values ≥ 18 px (instrument values 28 px); no monospace; no uppercase labels; numbers `tabular-nums`; tokens only (no hex except inside the SVG instrument drawing where `var(--color-…)` is not possible — then use the same values as the tokens); `rounded-ctl`; one `shadow-float` for floating blocks; no blur; dark theme is the default — check contrast in dark AND light.

## Tests
Default layout has no widgets; FlyTools renders the 6 buttons + mode button and each disabled button has a tooltip reason when not connected; Duraklat sends mode 17 via the existing path after confirm (mock invoke); InstrumentPanel shows "—" without telemetry and values with fresh telemetry. Keep all existing ActionBar safety tests passing (adapt only selectors if markup moved).

## Verify (only these commands, typed exactly)
'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test', 'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
