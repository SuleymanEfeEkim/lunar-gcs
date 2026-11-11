# 026 — Native app: Plan page (N5)

Read `AGENTS.md`, `docs/NATIVE-UI.md`, `docs/design/DESIGN.md`, the native crates, and as the reference to port: `ui/src/pages/PlanPage.tsx`, `ui/src/components/plan/*`, `ui/src/store/mission.ts`, `ui/src/lib/mission.ts`, the `mission_*` commands and `map_mission_error` in `src-tauri/src/bridge.rs`, and `docs/tasks/019-mission-truth.md` (rules about draft vs vehicle mission — binding).

## Files you MAY create / edit
`crates/lunar-app/**`, `crates/lunar-gcs/**`, root `Cargo.toml` (workspace deps). Forbidden: `crates/lunar-core/**`, `src-tauri/**`, `ui/**`. No new dependencies (`rfd`, `serde_json` already allowed).

## lunar-app `mission.rs`
- State: `draft` (mission items, fence, rally, default altitude) and `on_vehicle: Option<Vec<…>>` (`None` = unknown, empty = no mission). Read the vehicle mission once after connect; set `on_vehicle` after a successful download, upload (MISSION_ACK accepted) or clear.
- `upload(confirm_far: bool)`: validation via `lunar_core::mission::validate_mission` first (danger issues block; warn issues need the user's confirmation → then `confirm_far = true`), then mission, fence, rally through `MissionClient`. `download`, `clear`, `missions_equal(draft, vehicle)` (command, frame, lat/lon 1e-7, alt ±0.1, params; home excluded) — port from `ui/src/lib/mission.ts` with its tests.
- QGC `.plan` JSON open/save (port `buildPlanJson` / `parsePlanJson`), Turkish errors (port `map_mission_error`).
- `start_mission_guard()`: re-download; empty → refuse "Araçta görev yok. Önce Plan sayfasından yükleyin."; draft non-empty and different → caller must choose (upload+start / start vehicle's / cancel). Tests with the fake vehicle.

## Plan page
- Map (same walkers setup and tile cache as the Fly map, shared code): click to add a waypoint at the default altitude; drag markers; numbered markers with "N · ALT m" labels; route line with casing and direction arrows; home marker; **live vehicle marker**; fence polygons/circles (inclusion green outline, exclusion red) and rally points in their tabs.
- Left panel: tabs Görev / Geofence / Rally; item list (reorder, delete, edit altitude, command type: Kalkış, Waypoint, Loiter süre, RTL, İniş); summary (toplam mesafe, tahmini süre); status line "Araçta: N nokta / Bilinmiyor" vs "Taslak: M nokta — yüklenmedi / araçtakiyle aynı / taslak boş".
- Toolbar: Varsayılan irtifa, Aç (.plan), Kaydet (.plan), İndir (araçtan), **Yükle** (primary), Temizle (confirm). Validation dialog listing issues in Turkish; progress while transferring.
- Fly page integration: the Fly map draws **only `on_vehicle`** (route, markers, active waypoint from MISSION_CURRENT highlighted); chips "Araçtaki görev bilinmiyor" / "Plan taslağı araca yüklenmedi" (click → Plan page); "Görev" in the fly tools uses `start_mission_guard()` with the three-choice dialog.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
