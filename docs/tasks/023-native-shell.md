# 023 — Native UI skeleton (egui): window, map, SITL telemetry, instruments — READ ONLY

Decision: the app leaves Tauri/WebView2. The UI is rewritten in pure Rust with **egui/eframe** and the **walkers** map widget. Read `docs/NATIVE-UI.md` (architecture, stage N1), `docs/design/DESIGN.md` (rev 2: QGC layout, dark default, readable type, plain language), `AGENTS.md`.

This task is stage **N1**: a native window that connects to ArduCopter SITL and shows live data. **No vehicle commands at all** in this task (no arm, no mode change, no parameter write) — read-only.

## Files you MAY create / edit
- `crates/lunar-app/**` (new library crate)
- `crates/lunar-gcs/**` (new binary crate, package name `lunar-gcs`, binary name `lunaruav-gcs-native`)
- root `Cargo.toml`: only add `lunar-app` to `[workspace.dependencies]` and new shared dependency versions.
- **Forbidden:** `crates/lunar-core/**`, `src-tauri/**`, `ui/**`, everything else. Do not delete anything.

Allowed new dependencies (check they are MIT/Apache/BSD): `eframe`, `egui`, `egui_extras`, `walkers`, `image` (png/jpeg only), `directories`. Use versions that `walkers` latest is compatible with (walkers pins an egui version — match it). Nothing else.

## Crate `lunar-app` (UI-independent, fully unit-tested)
1. `telemetry.rs`: `Telemetry` snapshot struct (same fields as `Telemetry` in `src-tauri/src/bridge.rs`: mode, armed, attitude, lat/lon, alt, heading, groundspeed, climb, GPS fix/sats/hdop, battery V/A/%, home, EKF worst variance + flags, heartbeat signature) and `fn apply(&mut Telemetry, &lunar_core::link::Frame) -> bool` — port the logic from `bridge.rs::apply` (read that function; you may copy it since it is this project's own code).
2. `health.rs`: port `ui/src/lib/thresholds.ts` **exactly** (same constants, same functions `battery_level`, `link_level`, `gps_level`, `ekf_level`, `worst`, `fresh`, `STALE_MS = 3000`) with `enum HealthLevel { Unknown, Ok, Warn, Crit }`, and port every test case from `ui/src/lib/thresholds.test.ts`.
3. `conn_state.rs`: port `ui/src/lib/connectionState.ts` (three states: connected+signed = ok "Bağlı · imzalı"; connected+unsigned = warn "Bağlı · korumasız"; not connected/lost = danger) with tests.
4. `session.rs`: `Session` that owns a tokio runtime on a background thread and a `lunar_core::connection::Connection`:
   - `Session::new(repaint: impl Fn() + Send + Sync + 'static)`; `connect(link: &str)` (parses `LinkConfig`, opens with `ConnectionOptions { request_streams: true, auto_param_pull: false, ..Default::default() }`, no signing in this task), `disconnect()`.
   - Shared state readable from the UI thread without blocking: `status` (Idle / Connecting / Waiting / Connected / Lost), latest `Telemetry`, `telemetry_at: Option<Instant>`, link stats, last error as Turkish text, a bounded event log (`VecDeque`, max 200: time, severity, text, source Vehicle/Gcs) fed from STATUSTEXT and connection events. Use `std::sync::Mutex`/`RwLock` only for short copies, **never held across `.await`**; call `repaint()` when state changes (throttle to ≤ 30 Hz).
   - Turkish error text for failures, including "Bu port başka bir program tarafından kullanılıyor…" for `AddrInUse` (see `map_link_error` in bridge.rs).
   - Tests with a fake vehicle over UDP on localhost (see the fake vehicle helpers in `crates/lunar-core/src/command.rs` tests for the pattern): connect → heartbeat → status Connected and telemetry mode set; silence → Lost.
5. No `unwrap()`/`expect()` outside tests; `thiserror` + `tracing`.

## Crate `lunar-gcs` (egui app, thin)
- `main.rs`: `eframe::run_native`, window title "LunarUAV GCS", 1280×800, min 1024×600, maximized; `#![windows_subsystem = "windows"]` in release only.
- `theme.rs`: colours from DESIGN.md §2 as constants for **dark (default)** and light; one `apply(ctx, theme)` that sets egui `Visuals`, spacing, 4 px corner radius, and text sizes (body 14, value 18, instrument 28, small 12). Load a UI font at runtime if present (`C:\Windows\Fonts\segoeui.ttf` + `segoeuib.ttf`; on other systems keep egui's default) — must render Turkish characters (ğ ü ş ı ö ç İ).
- Layout (DESIGN.md §8):
  - **Top bar (56 px):** connection badge (text + colour from `conn_state`), then indicators Mod, Arm, Batarya (% and V), GPS (sats + fix), EKF, Link — big value, colour from `health` levels only (Warn = amber text, Crit = red filled background), "—" when unknown/stale. Right side: a link text field (default `udp:0.0.0.0:14550`), **Bağlan** / **Bağlantıyı kes** button, and a small status text for errors.
  - **Central area: full map** (`walkers`): two tile sources — satellite `https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}` (attribution "Esri, Maxar, Earthstar Geographics", max zoom 17) and street `https://tile.openstreetmap.org/{z}/{x}/{y}.png` (attribution "© OpenStreetMap contributors", max zoom 19) with a small Uydu/Sokak toggle top-right; enable walkers' on-disk HTTP cache in the user cache dir (`directories`). Start centred on Türkiye (39.0, 35.0) zoom 5; on the first valid vehicle position jump to it at zoom 17, then keep following unless the user drags the map (a "Aracı izle" button re-enables following). Draw: vehicle marker (white arrow with dark outline rotated by heading, red ring when Lost), home marker "H", and the flown track (last 2000 points, blue line with a dark casing). Attribution text always visible bottom-right.
  - **Instrument panel (bottom-right, ~440×300, on top of the map):** artificial horizon (roll/pitch, sky/ground, pitch ladder, fixed aircraft symbol) and compass rose with heading number, drawn with `egui::Painter`; below a 2×2 grid of large values: Bağıl irtifa (m), Yer hızı (m/s), Home mesafesi (m), Uçuş süresi (mm:ss since armed); one small line: Tırmanma · Mod. Stale/missing → "—" and the horizon shows "VERİ YOK".
  - **Left tools strip:** render the 7 buttons (Arm, Kalkış, İniş, RTL, Görev, Duraklat, Mod) as **disabled** with hover text "Komutlar bir sonraki aşamada (N2)" — layout only.
  - A collapsible **Mesajlar** window (button with unread count in the top bar) listing the event log: time, level (Kritik/Uyarı/Bilgi/GCS coloured), text; normal proportional font.
- All visible text Turkish. No fake data: everything comes from `Session`.
- `lunar-gcs` must not depend on `tauri` or any web view.

## Verify (only these commands, typed exactly; they take minutes — run in the foreground and wait)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'.
Do NOT run the GUI (`cargo run`) — Claude runs and checks it on SITL.
