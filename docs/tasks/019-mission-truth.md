# 019 — Show and start only the mission that is really on the vehicle (P0, found on SITL)

## What happened (SITL, 11 Nov 2026)
The user drew 6 waypoints on the Plan page, never uploaded them, pressed "Görevi başlat" on the Fly page. The vehicle flew an OLD mission stored onboard (a 4-WP box from a test). The Fly map meanwhile showed the user's 6 unuploaded draft points as if they were the mission. The app log shows MISSION_START accepted and no mission upload at all.

Rule violated: the UI must never show something as the vehicle's state that the vehicle did not confirm.

Read `AGENTS.md`, `ui/src/store/mission.ts`, `ui/src/lib/mission.ts`, `ui/src/components/map/FlyMap.tsx` (mission overlay), `ui/src/components/plan/*`, `ui/src/pages/PlanPage.tsx`, `ui/src/components/fly/ActionBar.tsx` (start mission), `ui/src/store/connection.ts`, bridge `mission_download` / `mission_upload`.

## Files you MAY edit
`ui/src/store/mission.ts`, `ui/src/store/connection.ts`, `ui/src/lib/mission.ts`, `ui/src/components/map/FlyMap.tsx`, `ui/src/components/plan/*`, `ui/src/pages/PlanPage.tsx`, `ui/src/components/fly/ActionBar.tsx`, `ui/src/components/fly/ConfirmDialog.tsx` (only if needed), i18n, UI tests. No Rust changes unless a bridge command is missing (then `src-tauri/src/bridge.rs` only).

## Required behaviour
1. **Two separate things in the mission store:** `draft` (what the user edits on the Plan page) and `onVehicle` (items the vehicle confirmed: from a successful download, or from a successful upload that ended with MISSION_ACK accepted). `onVehicle` is `null` = unknown (not read yet), `[]` = vehicle has no mission.
2. **Auto read on connect:** after `vehicleConnected` (and after a reconnect), download the vehicle's mission once and set `onVehicle` (show "Araçtaki görev okunuyor…" in the Plan page header while it runs; on failure keep `null` and show a Turkish warning with a "Tekrar oku" button). Do not overwrite the draft automatically; if the draft is empty, offer "Araçtaki görevi düzenlemek için aç" (copies onVehicle into draft).
3. **Fly map draws `onVehicle` only** (numbered markers + route as today). If `onVehicle` is `null` draw nothing and show a small chip "Araçtaki görev bilinmiyor". If the draft differs from `onVehicle`, show a chip "Plan taslağı araca yüklenmedi" (links to the Plan page). Never draw the draft on the Fly map.
4. **Plan page status line:** "Araçta: N nokta" vs "Taslak: M nokta — yüklenmedi / araçtakiyle aynı". Compare by command, frame, lat/lon (1e-7 int), alt (±0.1 m), params, in order (home item excluded).
5. **Görevi başlat (ActionBar) guard:** before sending MISSION_START:
   - re-download the vehicle mission (fresh truth; on failure refuse with "Araçtaki görev okunamadı, başlatılmadı"),
   - if the vehicle mission is empty → refuse: "Araçta görev yok. Önce Plan sayfasından yükleyin.",
   - if the draft is non-empty and differs from the vehicle mission → in-app ConfirmDialog (portal) titled "Araçtaki görev farklı" showing both counts and three actions: **"Taslağı yükle ve başlat"** (upload with the normal validation/confirm-far flow, start only after MISSION_ACK accepted), **"Araçtakini başlat"**, **"İptal"**,
   - otherwise the existing start confirmation.
   The mission shown to the user at confirm time must be the one that will fly.
6. After upload success, `onVehicle` = uploaded items; after "Görevi temizle" success, `onVehicle = []`.

## Tests (Vitest)
- store: draft vs onVehicle comparison (same / different alt / different order / home ignored).
- Fly map overlay uses onVehicle, not draft (render with draft ≠ onVehicle and check markers count = onVehicle).
- Start guard: empty vehicle → refused, no start call; different → dialog shown, "Araçtakini başlat" calls start, "Taslağı yükle ve başlat" calls upload then start (in that order), "İptal" calls nothing; download failure → refused.
- Auto download on vehicleConnected called once.

## Verify (only these commands, typed exactly)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test'.
