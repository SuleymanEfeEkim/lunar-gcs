# 013 — Fix round: all parameters visible, auto pull, Turkish errors, alert grouping

Read `AGENTS.md`, `docs/tasks/009-parameters.md`, `docs/tasks/011-review-notes.md` (items 2, 6–9). UI must work from 1024×600 up (panels scroll internally; dialogs/popovers via `createPortal(…, document.body)`; no `window.confirm`; no backdrop-blur on overlays).

## Files you MAY edit
`src-tauri/src/bridge.rs`, `src-tauri/src/lib.rs`, `crates/lunar-core/src/params/*`, `crates/lunar-core/src/connection.rs` (only for the auto pull trigger), `ui/src/**` (params page/components/stores, connection store, SecurityAlerts, ActionBar toasts, map worker setup), i18n, tests. No new dependencies.

## 1. Parameters page must show ALL parameters (user requirement)
- After a pull, the table lists every parameter the vehicle reported (SITL has 1434). Virtualised list, fixed row height, internal scroll; search box filters by name/description; counts shown ("1434 parametre, 12 değişti").
- Parameters download **automatically** once after `vehicleConnected` (progress bar in the page and a small progress pill in the top bar while pulling). Manual "Yeniden indir" button stays.
- Metadata (description, units, range, enum values) from the bundled `apm.pdef.xml` must actually show for known params; unknown params still listed.
- Editing: inline edit → "Yaz (N)" → per-row result from the real PARAM_VALUE echo. Protected params need the in-app confirm.
- Test: store with 1434 synthetic params renders, search narrows, virtualisation renders < 100 DOM rows.

## 2. Turkish errors everywhere
- Bridge maps every `CommandError`/`ParamError`/`LinkError` to `UiError { messageTr, detail }` with clear Turkish text (e.g. PreconditionFailed("vehicle must be armed before takeoff") → "Kalkış için araç önce arm edilmeli"; Rejected with reasons → "Araç reddetti: <reasons joined>"; Timeout → "Araç yanıt vermedi (zaman aşımı)"). English only in `detail`.

## 3. Alert grouping
- SecurityAlerts groups identical alerts (same kind + source + message/command) into one row with a counter and "son: HH:MM:SS"; the top bar warnings count = number of groups, not raw events. Mission Planner's periodic REQUEST_MESSAGE no longer floods the list.

## 4. Dev arm override UX (011-review-notes 6–8)
- Arm dialog: when blocked, button "Geliştirici ayarlarını aç" (navigates to Settings › Geliştirici). Rejection reasons from the vehicle shown inside the toast, Turkish prefix.

## 5. Map worker error
- The console logs "Worker failed to load" for MapLibre in the Tauri webview. Fix the worker setup for Vite (e.g. `import maplibreWorkerUrl from 'maplibre-gl/dist/maplibre-gl-csp-worker.js?url'` + `maplibregl.setWorkerUrl(...)` with the CSP build, or the documented Vite approach) so tiles decode in workers. Keep CSP in `src-tauri/tauri.conf.json` compatible (`worker-src 'self' blob:`) — you may edit that file for CSP only.

## Verify (only these commands, typed exactly)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test'.

## 0. (P0, safety — found on SITL) Far waypoints must be blocked in the core
The first SITL mission test used Istanbul coordinates while the vehicle was in Australia; the upload was accepted and the copter flew off towards a 15 000 km leg. Validation is currently only a UI warning.
- MissionClient::upload (core) must run the same validation and **refuse** items farther than 2 km (configurable max_distance_m) from home / vehicle position unless the caller passes confirm_far: true; a fence that does not contain home stays a hard block.
- Bridge + Plan page: the warn dialog passes confirm_far: true only after the user confirms.
- Unit test: far item refused without the flag, accepted with it.
