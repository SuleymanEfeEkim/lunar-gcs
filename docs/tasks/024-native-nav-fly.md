# 024 — Native app: page navigation (all menus), skeleton fixes, flight commands (N2)

Read `AGENTS.md`, `docs/NATIVE-UI.md`, `docs/design/DESIGN.md` (rev 2), then the existing native code in `crates/lunar-app` and `crates/lunar-gcs`, and — as the behavioural reference to port — the old UI: `ui/src/components/fly/FlyTools.tsx`, `ConfirmDialog.tsx`, `ModeMenu.tsx`, `ui/src/components/ui/SlideToConfirm.tsx`, and the command functions in `src-tauri/src/bridge.rs` (`cmd_*`, `get_arm_blockers`, `map_cmd_error`).

## Files you MAY create / edit
`crates/lunar-app/**`, `crates/lunar-gcs/**`, root `Cargo.toml` (workspace deps only). **Forbidden:** `crates/lunar-core/**`, `src-tauri/**`, `ui/**`. No new dependencies except `egui_phosphor` (MIT, icon font) if compatible with the egui version in use.

## A. Fix the skeleton (found by running it on SITL)
1. The **instrument panel is not visible**. Draw it in an `egui::Area` anchored `RIGHT_BOTTOM` with offset (-16,-16), order `Foreground`, so it is always above the map.
2. Window must start maximized (`with_maximized(true)` did not work on Windows: also send `ViewportCommand::Maximized(true)` on the first frame).
3. Labels are normal case, never ALL CAPS ("Mod", "Batarya", "Kalkış" …). GPS fix shown as short text ("RTK", "3D", "Fix yok"), not `RTK_FIXED`.
4. Top bar indicators: icon + large value (no text label; tooltip names it), per DESIGN.md §8. Clicking an indicator opens a small popup with the plain-language status line (texts from `ui/src/components/layout/TopBar.tsx` `SUMMARY`) and the detail rows.

## B. Navigation — all menus
Left **navigation rail** (64 px, icon + small label, selected state): Uçuş, Plan, Kurulum, Parametreler, Analiz, Eklentiler, Ayarlar. `enum Page`; each page is its own module under `crates/lunar-gcs/src/pages/`. In this task only **Uçuş** is implemented; the other six pages render a title and one honest line "Bu sayfa native sürüme taşınıyor" (they are filled by tasks 025–028). The top bar stays on every page.
On the Fly page the **fly-tools strip** is a floating vertical strip over the map's left edge (not the nav rail).

## C. Flight commands (safety-critical — port behaviour exactly, do not invent)
In `lunar-app` add `commands.rs`: thin async wrappers over `lunar_core` `CommandClient` reachable through `Session` (`arm(force=false)`, `disarm`, `set_mode(id)`, `takeoff(alt_m)` = arm-then-takeoff exactly as `cmd_takeoff` in bridge.rs does, `land`, `rtl`, `start_mission`, `goto(lat, lon, alt)`, `arm_blockers()`), each returning `Result<(), UiError>` where `UiError { message_tr, detail }` uses the same Turkish mapping as `map_cmd_error` in bridge.rs (port it with its tests). Commands run on the session's tokio runtime; the UI gets results through a channel/poll (`CommandOutcome { name, result }`) and shows a toast: "Kabul edildi" only when the vehicle's COMMAND_ACK accepted; otherwise the Turkish error. Never show success without the ACK.
`allow_blocked_arm` stays **false** (no dev override in this task).

UI (Fly page):
- Fly-tools strip buttons (56×56, icon + label): Arm/Disarm, Kalkış, İniş, RTL, Görev, Duraklat (BRAKE = mode 17), Mod. Disabled with a hover reason when not connected / not armed / busy (same conditions as FlyTools.tsx).
- **Confirm dialog** (modal `egui::Window`, centred, dims the background): title, consequence text, propeller warning for Arm, blocker list when `arm_blockers()` is non-empty (arm then cannot be confirmed), rejection reasons after a failed arm. Texts from the old UI's Turkish strings (`ui/src/i18n/locales/tr.json`, keys under `commands`).
- **Slide-to-confirm widget** (custom egui widget): drag the handle to ≥ 95 % of the track to confirm; releasing earlier resets; keyboard: when focused, hold Enter/Space 1.5 s. No other way to confirm (no window-wide Enter). Required for: Arm, Kalkış (with altitude field 1–120 m, default 10), Görev başlat. Simple OK/Cancel dialog for: Disarm, İniş, RTL, Duraklat.
- **Mode menu**: popup list with the ArduCopter modes (`lunar_core::vehicle::COPTER_MODES`), primary modes first, each with the Turkish hint from `ModeMenu.tsx`, current mode marked.
- **Görev başlat** in this task: only allowed when armed; shows the confirm dialog; the "vehicle mission differs from draft" check comes with the Plan page (task 026) — until then show in the dialog "Araçta kayıtlı görev başlatılır".
- **Buraya git**: right-click on the map while connected → small menu "Buraya git (irtifa N m)"; enabled only in GUIDED (otherwise shows why); confirm dialog with altitude field, slide to confirm; target marker on the map.
- Unit tests in `lunar-app` with the fake vehicle: arm ACK accepted → Ok; rejected with STATUSTEXT reasons → Err containing the reasons; takeoff sends arm then takeoff; set_mode(17) sent for pause; no vehicle → Turkish "Bağlı araç yok".

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'. Do not run the GUI.
