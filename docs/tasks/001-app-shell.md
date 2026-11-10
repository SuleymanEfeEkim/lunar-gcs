# 001 — App shell: top status bar + 7 empty tabs

Stage: ROADMAP Aşama 1, madde 3. Read `AGENTS.md` first; its rules apply.

## Goal
Replace the placeholder `ui/src/App.tsx` with the empty main layout of the GCS:
a fixed top status bar, a tab navigation with 7 tabs, and one empty page per tab.
No vehicle data exists yet (the MAVLink link arrives in stage 2), so **every status field shows "no data"**.

## Files you MAY create / edit (nothing else)
- `ui/src/App.tsx`
- `ui/src/App.test.tsx`
- `ui/src/components/layout/AppShell.tsx`
- `ui/src/components/layout/TopBar.tsx`
- `ui/src/components/layout/TabNav.tsx`
- `ui/src/pages/FlyPage.tsx`, `PlanPage.tsx`, `SetupPage.tsx`, `ParamsPage.tsx`, `AnalyzePage.tsx`, `PluginsPage.tsx`, `SettingsPage.tsx`
- `ui/src/i18n/locales/tr.json`, `ui/src/i18n/locales/en.json`

Do NOT touch: `package.json`, `vite.config.ts`, `tsconfig*.json`, `index.css`, `src/lib/*`, `src/i18n/index.ts`, anything outside `ui/src`. Do not add dependencies. Do not run `npm install`.

## Available (already installed / existing)
- React 19, TypeScript (strict), Tailwind CSS v4, `lucide-react` icons, `react-i18next` (`useTranslation`), `clsx`/`tailwind-merge` via `cn()` in `@/lib/utils`.
- `@/lib/tauri`: `getAppInfo(): Promise<AppInfo | null>` (returns null outside Tauri).
- Path alias `@/` → `ui/src/`.
- Theme tokens from `ui/src/index.css`, usable as Tailwind classes: `bg-bg`, `bg-surface`, `bg-surface-2`, `border-border`, `text-fg`, `text-fg-muted`, `text-ok`/`bg-ok-bg`, `text-warn`/`bg-warn-bg`, `text-danger`/`bg-danger-bg`, `text-info`/`bg-info-bg`, `min-h-touch`/`min-w-touch` (44 px), `font-mono`.

## Requirements
1. **Tabs** (in this order), ids and lucide icons:
   `fly` (Plane), `plan` (Map), `setup` (Wrench), `params` (SlidersHorizontal), `analyze` (Activity), `plugins` (Puzzle), `settings` (Settings).
   Tab state with `useState` in `AppShell` (no router). Default tab: `fly`.
2. **TabNav**: a vertical left sidebar. Each item = icon + translated label, height ≥ 44 px.
   Accessibility: `role="tablist"` with `aria-orientation="vertical"`, items `role="tab"` + `aria-selected` + `aria-controls`; page container `role="tabpanel"`. Arrow Up/Down moves between tabs. Selected tab uses `info` colours (blue = selected), never red/green.
3. **TopBar** (always visible, one row, height ≥ 44 px). Left: app name. Then these fields, each a label + value:
   connection, mode, armed, battery, GPS, link quality, warnings.
   - Connection value: "Not connected" / "Bağlı değil" in **danger** style (red = link lost — correct use).
   - All other values: "—" in `text-fg-muted` with `aria-label` = translated "no data".
   - Never show invented values (no fake voltage, no "Armed", no "GPS 3D Fix", no "Pre-arm PASSED").
4. **Pages**: each page shows its translated title (h1) and one muted line: "This screen arrives in stage N." with N: fly 3, plan 7, setup 6, params 5, analyze 12, plugins 8.
   **SettingsPage** additionally has:
   - Language select (Türkçe / English) calling `i18n.changeLanguage`, also setting `document.documentElement.lang`.
   - Theme select (Light / Dark) setting `document.documentElement.dataset.theme` to `light`/`dark`.
   - "About" block: app version and core version from `getAppInfo()`; if it returns null show "—" (running outside the desktop app).
5. **i18n**: every visible string comes from `tr.json`/`en.json`, both with identical key sets. Keep the existing `app.name` key. Suggested structure: `tabs.*`, `topbar.*`, `pages.<id>.title`, `pages.comingInStage` (with `{{stage}}`), `settings.*`, `common.noData`.
6. Layout: full window height, TopBar on top, sidebar left, page fills the rest and scrolls on its own. Light theme default, high contrast, no decorative gradients/shadows.
7. **Test** `ui/src/App.test.tsx` (Vitest + @testing-library/react, imports from `vitest`):
   - renders 7 tabs; the `fly` tab is selected by default;
   - clicking "Parametreler"/params tab shows the params page heading;
   - top bar shows the not-connected text;
   - `tr.json` and `en.json` have exactly the same (deep) key set.
8. TypeScript: no `any`, no `@ts-ignore`, no unused code. Named exports for components (default export only for `App`).

## Acceptance (Claude Code will run these)
- `npm --workspace ui run typecheck`, `npm --workspace ui run lint`, `npm --workspace ui run test`, `npm --workspace ui run build` all pass.
- Only the files listed above changed.

## When done
Print a short summary: files changed, anything you could not do, anything Claude should check.
