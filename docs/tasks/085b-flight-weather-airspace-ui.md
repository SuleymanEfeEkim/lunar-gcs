# 085b — Flight weather + airspace: UI (lunar-gcs)

Builds on 085a (`lunar_app::wx`, `lunar_app::airspace`, new settings fields). Read 085a first.
Same hard rules: **information only** (never sends anything to the vehicle, never touches geofence /
failsafe / arming / params), **no fake data**, no `unwrap`/`expect` outside tests, TR + EN strings via i18n,
everything fits a **1024×600** window, light and dark themes both readable.

## Allowed files
- `crates/lunar-gcs/src/pages/weather.rs` (new), `crates/lunar-gcs/src/pages/mod.rs` (new `Page::Weather`)
- `crates/lunar-gcs/src/app.rs` (page routing, `parse_page_name` accepts `weather`/`wx`, background state wiring)
- `crates/lunar-gcs/src/widgets/nav_rail.rs`, `crates/lunar-gcs/src/widgets/top_bar.rs` (nav entry, demo mark `nav.weather`)
- `crates/lunar-gcs/src/widgets/map_view.rs` (airspace layer on the Fly map + toggle chip)
- `crates/lunar-gcs/src/pages/plan.rs` (airspace layer on the Plan map + mission warnings)
- `crates/lunar-gcs/src/pages/fly.rs` (small "conditions" chip only)
- `crates/lunar-gcs/src/pages/settings.rs` (new section)
- `crates/lunar-gcs/src/widgets/shared.rs` (a `WxUiState` like the existing `UpdateUiState` pattern)
- `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
- `README.md` (attribution lines + short feature mention, TR and EN sections, plus a short **privacy note**:
  off by default; when on, only the rounded (~1 km) vehicle position goes directly to the weather service —
  no Lunar server, no account, no personal data; airspace files are downloaded per country and checked locally,
  so the position is not sent for airspace)

## Background state (`WxUiState` in shared.rs)
Same pattern as `UpdateUiState`: tokio task + unbounded channel, UI polls each frame, `request_repaint` on arrival.

**User decision — opt-in:** the whole feature is **off by default** (`wx_enabled` and `airspace_enabled`
default to `false`; if 085a set them to `true`, change the defaults to `false` and update its tests). While off:
no network requests at all, the Fly chip and the map's airspace toggle are hidden, and the Weather page shows
one short explanation (what it does, which free sources it contacts, that the vehicle's rounded position is
sent to the weather service) with a single "Aç / Turn on" button that sets `wx_enabled = true` and saves settings.
Turning it on also enables the airspace layer; both can be switched off again in Settings.

**User decision (overrides anything below that conflicts):** these features are only needed once a vehicle
is connected and has a position. Keep it simple:
- **Location = the connected vehicle's GPS position only** (valid 3D fix). No map-centre fallback, no manual point.
  Before that, every weather/airspace UI element is shown **dimmed/disabled** with
  "Araç bağlanıp konum alınca gösterilir" / "Available once a vehicle is connected with a GPS fix".
- **No internet → dimmed/disabled** with "İnternet bağlantısı yok" / "No internet connection" (detect by the
  fetch failing / timing out; retry quietly every 60 s). No offline mode, no stale-data display, no
  "download countries for offline use" UI. (The on-disk cache from 085a may still be used internally to avoid
  re-downloading big country files, but the UI never presents old weather as current.)
- Fetch once when the vehicle first gets a fix, then refresh weather + Kp every 30 min or when the vehicle
  moves > 5 km, plus a manual "Yenile" button; TLE every 24 h.
- Airspace: when `airspace_enabled`, ensure `countries_near(vehicle_position, 50 km)` after the first fix.
- If `wx_enabled == false`: no network at all; the elements say it is turned off in settings.
- Never placeholders: a value that is not available is "—".

## Weather page (`Page::Weather`, nav label "Hava" / "Weather", icon e.g. phosphor `CLOUD_SUN`)
Layout for 1024×600 (scroll vertically if needed, no horizontal overflow):
1. **Verdict card** for the current hour: big Go / Caution / No-Go / Unknown (green/amber/red/grey) using
   `wx::assess`, with the reasons list ("Hamle 12.3 m/s > 10 m/s"). Preset selector (TEKNOFEST / Küçük quad /
   Özel) and flight altitude input. Under it, always visible, small text:
   TR: "Öneridir, resmî değildir. Uçmadan önce bulunduğun ülkenin havacılık otoritesini ve NOTAM'ları kontrol et."
   EN: "Advisory only, not official. Check your local aviation authority and NOTAMs before flying."
   When the location is in Turkey (`countries_near` contains `tr`), add a link button to SHGM
   (`https://iha.shgm.gov.tr`), opened with the existing safe browser-open helper.
2. **Now** tiles: wind 10/80/120 m + direction arrow, gust, rain %, temp, visibility, low cloud, Kp,
   visible satellites (GPS/GLONASS/Galileo/BeiDou), sunrise/sunset. Missing value → "—".
3. **Hourly table** (next 24–48 h, compact rows, each row coloured by its assessment).
4. **Airspace here**: zones at the location (name, kind badge, lower–upper limit), or "Bu konumda bilinen
   bölge yok (veri: openAIP, tarih)". Never say "uçuş serbest" / "free to fly".
5. Footer: sources with fetch time — "Hava: Open-Meteo.com (CC BY 4.0)" or "MET Norway (CC BY 4.0)",
   "Kp: NOAA SWPC", "Uydu: CelesTrak", "Hava sahası: © openAIP (CC BY-NC 4.0)".
Units from settings (m/s | km/h | kn; °C | °F; altitude unit already exists).

## Airspace map layer (Fly + Plan maps)
- Toggle chip "Hava sahası" next to the existing map controls (state in settings `airspace_enabled`).
- Draw only zones whose bbox intersects the visible map rect (use `zones_in_bbox`), translucent fill +
  outline by kind: Prohibited red, Restricted/Danger/Warning/Alert orange, CTR/ATZ/MCTR blue,
  TMA/CTA light blue, others grey. Skip drawing when zoomed out far (e.g. zoom < 6) to keep it fast;
  frame time must not visibly drop with the US loaded.
- Hover/tap on a zone shows a small tooltip: name, kind, limits, "© openAIP".
- Attribution text "© openAIP" in the map's attribution corner when the layer is on.

## Plan page mission check
- After any mission edit, check each waypoint (`zones_at`) and each leg (`zones_crossed`) against loaded zones.
- Show a warning row in the mission panel: "3. nokta: LT-R11 AKAVAK (kısıtlı, 0–1500 ft)" etc., and an amber
  marker ring on affected waypoints. It is a **warning only**: upload is still allowed, no confirm dialog changes.
- If no airspace data is loaded (no vehicle fix yet, no internet, or no openAIP file for the country), say so plainly and dim the check.

## Fly page chip
A small chip in the top-right info area (or the existing tools strip): verdict colour dot + wind + Kp + sats,
click → Weather page. Hidden when `wx_enabled == false`. Must not overlap existing widgets at 1024×600.

## Settings section "Hava ve hava sahası"
- Toggles: weather/airspace network access (`wx_enabled`), airspace layer, auto-download.
- Wind unit, temperature unit, preset + custom limits editor, flight altitude.
- (No offline-download UI: user decision, see Background state.)
- Attribution lines (same as the page footer).

## Done when
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass.
- `--page weather --screenshot out.png` renders without panics at 1024×600 in TR and EN, dark and light.
- No vehicle command paths added or changed (Claude will grep the diff).
