# 021 — Plan, Setup, Params, Analyze, Plugins, Settings: apply the design system (visual only)

**Read first and follow strictly:** `docs/design/DESIGN.md` (binding), `.agents/skills/human-made-design/SKILL.md`, `AGENTS.md`, and look at how task 020 restyled the Fly screen (`ui/src/components/fly/TelemetryCard.tsx`, `LinkCard.tsx`, `ui/src/components/ui/*`).
Character: "calm, precise, sunlight-readable flight instrument; no decoration, every pixel carries information." Reference: professional ground stations, not SaaS dashboards.

## Use, do not modify
Tokens in `ui/src/index.css`; components in `ui/src/components/ui/` (`Button`, `StatusBadge`, `TelemetryRow`, `SlideToConfirm`, `InstrumentCell`); `ConfirmDialog.tsx`; `lib/thresholds.ts`; `hooks/useVehicleHealth.ts`; stores' logic.

## Files you MAY edit (styling/markup only — keep all behaviour, props, testids and command calls)
`ui/src/pages/{PlanPage,SetupPage,ParamsPage,AnalyzePage,PluginsPage,SettingsPage}.tsx`, `ui/src/components/{plan,setup,params,analyze,plugins,settings}/**`, i18n files, tests of these files.
**Forbidden:** any logic change in safety flows — motor test, ESC calibration, firmware flash, calibration accept, mission upload/start: keep their confirm dialogs, slide-to-confirm, propeller warnings, disabled conditions and command calls exactly as they are. Only change classes/markup around them. Any other file is forbidden. No new dependencies.

## Rules
1. Only tokens: no hex colours, no `bg-black/*` (use `bg-scrim` for modal backdrops), no `rounded-lg/xl/2xl/full` on panels or buttons (`rounded-ctl` 4px; `rounded-badge` 2px for badges; circles only for status dots), no `shadow-sm/md/lg/xl/2xl` (borders; `shadow-float` only for floating popovers over the map), no `backdrop-blur`, no gradients.
2. Group with spacing + 1px `border` dividers; **no card inside a card**. A page = title row (`text-title`) + content sections separated by dividers. Section labels use the `label-caps` utility (small uppercase); nowhere else uppercase/tracking.
3. Buttons: use `Button` (`primary` only for the one main action of the page/step, e.g. "Yükle", "Kaydet"; `secondary` for others; `ghost` for quiet ones like "Temizle"/"İptal"). Every disabled button gets `disabledReason`.
4. Numbers `tabular-nums`; units muted `text-meta`. Status colour only for meaning (ok/warn/danger/info).
5. Design all states: not connected ("Araç bağlı değil — bağlanınca … yüklenir"), loading (parameters downloading with progress), empty (no mission, no logs, no plugins), error (Turkish text from the store).
6. Setup wizard (SPEC §6): left step list with a tick only for steps that really completed (existing store state), right content, bottom Geri/İleri; below 1100 px the list becomes a select (already exists — restyle).
7. Params table: dense rows (28–32 px), sticky header, changed values marked with `warn` left bar + "değişti" badge, protected params with a lock icon + tooltip; no zebra stripes.
8. Must fit 1024×600 and look right at 1280/1440/1920 in light (default) and dark.
9. No fake data anywhere; no placeholder numbers.

## Verify (only these commands, typed exactly)
'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test', 'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
Keep all existing tests passing (update only selectors that depend on removed decorative markup; never weaken assertions about confirmations, disabled states or command calls).
