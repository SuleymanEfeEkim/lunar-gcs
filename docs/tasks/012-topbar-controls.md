# 012 — Top bar: layout profile + edit (pencil) and a connection menu

Read `AGENTS.md`. The user (Windows, ~1040–1280 px wide window) wants:
1. The profile select + "Düzenle" button moved out of the map area into the **top bar**, as a **pencil icon button**, visible **only on the Fly (Uçuş) page**.
2. A **connection menu** in the top bar: disconnect, reconnect, connection options.

## Files you MAY edit / create
`ui/src/components/layout/TopBar.tsx`, `ui/src/components/layout/AppShell.tsx` (only to pass the active tab to TopBar), `ui/src/components/layout/ConnectionMenu.tsx` (new), `ui/src/components/layout/LayoutMenu.tsx` (new), `ui/src/components/widgets/WidgetLayer.tsx` (remove its own top-right controls), `ui/src/store/layout.ts` (only if the edit-mode flag is not in the store yet: add `isEditing` + `setEditing`), `ui/src/store/connection.ts` (add `lastLink`/`lastKeyName` remembered from the last successful connect + `reconnect()`), `ui/src/i18n/locales/tr.json`, `en.json`, related tests. No new dependencies. Do not touch Rust.

## 1. LayoutMenu (pencil)
- Top bar, right side, only when the active tab is `fly`: an icon button (lucide `PencilRuler` or `Pencil`, 44×44, `aria-label` "Düzeni düzenle", `aria-pressed` = edit mode).
- Click opens a small popover (anchored under the button, right-aligned, solid `bg-surface`, NO backdrop-blur): profile radio list (Varsayılan / TEKNOFEST görev / Test uçuşu), then actions: "Düzenle" (toggles edit mode; label "Bitti" while editing), "Ekrana sığdır", "Varsayılana sıfırla" (in-app confirm inside the popover — never `window.confirm`).
- While editing, the pencil button shows the info colour and a small "Düzenleniyor" pill so the user knows; Esc exits edit mode.
- Remove the old floating profile select / Düzenle button from `WidgetLayer.tsx` and remove their reserved zone (`getDefaultReservedZones` item 1 — top-right controls) so the widget column starts 12 px under the top of the map.
- The catalog drawer ("Widget ekle") must still open in edit mode (keep it in WidgetLayer).

## 2. ConnectionMenu
- The existing connection badge in the top bar becomes a button opening a popover (same style as above):
  - Status line (badge colour as today), link string (`link`), signing state with key fingerprint, packet loss % and rate from `stats`.
  - Buttons: **Bağlantıyı kes** (when not idle; neutral style), **Yeniden bağlan** (uses the last link + key; when idle and a last link exists, primary style), **Bağlantı ayarları…** (opens the existing `ConnectionCard` in a centred modal rendered with `createPortal(…, document.body)` — plain `bg-black/60` overlay, no blur, `max-h-[calc(100vh-2rem)] overflow-auto`).
- Keyboard: Esc closes popovers; clicking outside closes them; focus returns to the trigger.
- Popovers must stay inside the window at 1024×600 (right-align to the trigger, max-width `min(320px, 100vw - 16px)`).

## 3. Rules
- Turkish + English strings in i18n files.
- Never `window.confirm` / `alert`.
- Popovers and modals via portal to `document.body` (fixed positioning inside transformed parents is broken in this app).
- Keep all existing tests passing; add tests: pencil only visible on fly tab; edit toggle; connection menu shows disconnect when connected and reconnect when idle with a last link.

## Verify (only these commands, typed exactly)
`npm --workspace ui run typecheck`, `npm --workspace ui run lint`, `npm --workspace ui run test`. Fix until all pass with zero lint warnings.
