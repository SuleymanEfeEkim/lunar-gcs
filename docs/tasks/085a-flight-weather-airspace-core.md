# 085a — Flight weather + airspace: core logic (lunar-app, no UI)

## Goal
UAV-Forecast-style "can I fly?" information, **worldwide, free, no API key, no account**:
weather (wind at 10/80/120 m, gusts, rain, temperature, visibility, cloud), Kp index, visible GNSS
satellites, sunrise/sunset, and airspace zones (prohibited / restricted / danger / CTR / TMA) from
openAIP. This task builds only the UI-independent logic + tests in `crates/lunar-app`. The UI is task 085b.

Hard rules (AGENTS.md + CLAUDE.md):
- **Information only.** Nothing here sends anything to the vehicle, and nothing changes geofence,
  failsafe, arming or any parameter.
- **No fake data.** Every value carries its source and fetch time. If a fetch fails, the result is
  an error / "no data" — never a made-up or default number. Stale cached data is returned with its age.
- No `unwrap()`/`expect()` outside tests. `thiserror` errors, `tracing` logs.
- HTTP: reuse the workspace `reqwest` (rustls). Every request sends
  `User-Agent: LunarGCS/<CARGO_PKG_VERSION> (+https://github.com/SuleymanEfeEkim/lunar-gcs)` and nothing
  else identifying (no user name, no email, no device id). 15 s timeout.
- Networking must be async and never block the UI thread (the UI will call these from a tokio task).

## Allowed files (do not touch anything else)
- `crates/lunar-app/src/wx.rs` (new) — weather, Kp, GNSS, sun, go/no-go
- `crates/lunar-app/src/airspace.rs` (new) — openAIP zones, country lookup, cache, point/segment checks
- `crates/lunar-app/src/lib.rs` — add `pub mod wx; pub mod airspace;` and re-exports if useful
- `crates/lunar-app/src/settings.rs` — new settings fields (see below), with `#[serde(default)]`
- `crates/lunar-app/Cargo.toml` — add `sgp4 = "2.4"` (MIT) and `sunrise = "3"` (MIT); `flate2` from
  workspace if you gzip the cache. No other new dependencies.
- `crates/lunar-app/assets/country_bbox.json` — already present, read-only (see below)
- `crates/lunar-app/tests/fixtures/` (new) — small test fixtures you write by hand

## 1. Weather (`wx.rs`)
Primary: **Open-Meteo** (free non-commercial tier, no key, CC BY 4.0; attribution "Weather data by Open-Meteo.com").
`GET https://api.open-meteo.com/v1/forecast?latitude=..&longitude=..&hourly=wind_speed_10m,wind_speed_80m,wind_speed_120m,wind_gusts_10m,wind_direction_10m,precipitation_probability,precipitation,temperature_2m,visibility,cloud_cover_low,weather_code&daily=sunrise,sunset&forecast_days=3&timezone=auto&wind_speed_unit=ms`
- Round lat/lon to 0.01° (~1 km) before requesting, so caching works and we never send a precise position.
- Parse into `WxForecast { source: WxSource, fetched_at_unix, lat, lon, utc_offset_secs, hours: Vec<WxHour> }`,
  `WxHour { time_unix, wind_10m_ms, wind_80m_ms, wind_120m_ms, gust_10m_ms, wind_dir_deg, precip_prob_pct,
  precip_mm, temp_c, visibility_m, cloud_low_pct, weather_code }` — every field `Option<f32>` (missing stays None).
Fallback: **MET Norway Locationforecast** (free, no key, CC BY 4.0, requires the User-Agent above):
`GET https://api.met.no/weatherapi/locationforecast/2.0/complete?lat=..&lon=..` (lat/lon max 4 decimals; we use 2).
Map what exists (wind_speed → wind_10m, wind_speed_of_gust → gust, air_temperature, precipitation_amount,
probability_of_precipitation, cloud_area_fraction_low, wind_from_direction); 80/120 m wind and visibility
are `None` for this source. Use the fallback only when Open-Meteo errors/times out.
- `pub async fn fetch_forecast(http, lat, lon) -> Result<WxForecast, WxError>` tries primary then fallback.

## 2. Kp index
NOAA SWPC (public domain, no key): `GET https://services.swpc.noaa.gov/products/noaa-planetary-k-index-forecast.json`
(array of objects `{time_tag, kp, observed, noaa_scale}`; be tolerant: also accept the older array-of-arrays
form with a header row). Return `Vec<KpPoint { time_unix, kp, observed: bool }>`.

## 3. Visible GNSS satellites
CelesTrak (free, no key): `GET https://celestrak.org/NORAD/elements/gp.php?GROUP=gnss&FORMAT=tle` (~25 KB, ~150 sats).
- Parse TLE triples (name line + 2 element lines) with the `sgp4` crate; classify constellation from the
  name (GPS / GLONASS (COSMOS) / Galileo / BeiDou / other).
- `pub fn visible_counts(elements, lat, lon, alt_m, time_unix, min_elev_deg) -> GnssCounts { gps, glonass, galileo, beidou, total }`
  computing look angles (TEME → ECEF via GMST → topocentric elevation). Default mask 10°.
- `pub fn hourly_counts(...)` for the forecast hours. Must be fast (target < 20 ms for 72 h × 150 sats in release).
- TLEs are cached and refreshed at most every 24 h (CelesTrak asks clients not to poll often).

## 4. Sun
`sunrise` crate: sunrise/sunset/civil dusk for the date + location (works offline). Use it if the weather
response has no daily sun times.

## 5. Go / no-go (pure function, heavily unit-tested)
`WxLimits { max_wind_ms, max_gust_ms, max_precip_prob_pct, min_temp_c, max_temp_c, min_visibility_m, max_kp, min_sats }`
with two presets: `teknofest()` (e.g. wind 10, gust 14, rain 30 %, −5..40 °C, vis 3000 m, Kp 5, sats 8)
and `small_quad()` (wind 7, gust 10, rain 20 %, 0..35 °C, vis 3000, Kp 4, sats 8). Values are user-editable later.
`pub fn assess(hour: &WxHour, kp: Option<f32>, sats: Option<u32>, limits: &WxLimits, flight_alt_m: f32) -> Assessment`
- Pick the wind field closest to `flight_alt_m` (10/80/120 m; fall back to 10 m).
- `Assessment { level: Go | Caution | NoGo | Unknown, reasons: Vec<Reason> }`, each reason names the
  field, value and limit. Caution = within 80 % of a limit; NoGo = over a limit; Unknown when a required
  value is missing (never treat missing as fine).

## 6. Airspace (`airspace.rs`)
Source: **openAIP daily exports** (CC BY-NC 4.0, attribution "Airspace data © openAIP, CC BY-NC 4.0"),
public bucket, no key: `https://s3.openaip.net/openaip-system-exports/{cc}_asp.geojson` (cc = lowercase ISO-2).
Some countries have no file → treat HTTP 403/404 as "no data for this country" (not an error to retry).
- Parse features: `name`, `type` (int), `icaoClass`, `lowerLimit`/`upperLimit` `{value, unit, referenceDatum}`,
  `country`, `updatedAt`, geometry Polygon/MultiPolygon. Keep only what we need:
  `Zone { name, kind: ZoneKind, lower: Limit, upper: Limit, updated_at, polygons: Vec<Vec<(f64,f64)>>, bbox }`.
  openAIP type codes: 0 Other, 1 Restricted, 2 Danger, 3 Prohibited, 4 CTR, 5 TMZ, 6 RMZ, 7 TMA,
  8 TRA, 9 TSA, 10 FIR, 11 UIR, 12 ADIZ, 13 ATZ, 14 MATZ, 15 Airway, 16 MTR, 17 Alert, 18 Warning,
  19 Protected, 20 HTZ, 21 Gliding sector, 22 TRP, 23 TIZ, 24 TIA, 25 MTA, 26 CTA, 27 ACC sector,
  28 Aerial sporting/recreational, 29 Low overflight restriction, 30 MRT, 31 TFR, 32 VFR sector,
  33 FIS sector, 34 LTA, 35 UTA, 36 MCTR. Unknown codes → `ZoneKind::Other(code)`.
  Drop FIR/UIR/ACC sector/Airway/FIS sector (huge, not useful for drones). Units: 1 = ft, 6 = FL, 0 = m;
  datum 0 = GND, 1 = MSL, 2 = STD. Provide `Limit::to_meters_approx()` (FL×100 ft) and a display string.
- **Country lookup**: `assets/country_bbox.json` (Natural Earth 1:50m, public domain) is
  `{ "source": "...", "boxes": [[cc, minLon, minLat, maxLon, maxLat], ...] }` (several boxes per country).
  Embed with `include_str!`. `pub fn countries_near(lat, lon, radius_km) -> Vec<String>` returns every cc whose
  box intersects the circle (so border areas load neighbours). Over-inclusion is fine.
- **Cache**: `~/.lunaruav/airspace/{cc}.json.gz` storing the *reduced* zones (coords rounded to 5 decimals)
  plus `fetched_at`. Refresh when older than 7 days (only when online); if refresh fails keep the old copy.
  A country file can be large (US ≈ 30 MB GeoJSON): parse on a blocking thread (`spawn_blocking`), stream
  nothing to the UI until done, keep peak memory reasonable.
- `AirspaceStore` (in-memory, `Arc`-shareable): loaded zones per country, `zones_in_bbox(min_lon,min_lat,max_lon,max_lat)`
  (bbox prefilter, for drawing), `zones_at(lat, lon) -> Vec<&Zone>` (bbox prefilter + point-in-polygon with
  holes), `zones_crossed(a, b)` for a mission leg (sample every ≤ 50 m or proper segment/polygon intersection),
  `cached_countries() -> Vec<(cc, fetched_at, size_bytes)>`, `delete_country(cc)`.
- `pub async fn ensure_countries(http, store, ccs, force)` downloads missing/stale ones.

## 7. Settings (`settings.rs`, all `#[serde(default)]`, defaults shown)
- `wx_enabled: bool = true` (user can turn off all weather/airspace network access)
- `wx_limits_preset: String = "teknofest"`, `wx_limits: Option<WxLimits>` (custom override)
- `wx_flight_alt_m: f32 = 60.0`
- `wind_unit: WindUnit = Ms` (Ms | Kmh | Kn), `temp_unit: TempUnit = C` (C | F)
- `airspace_enabled: bool = true`, `airspace_auto_download: bool = true`

## 8. Tests (required, `cargo test -p lunar-app`, no network)
- Open-Meteo, MET Norway, NOAA Kp (both shapes), openAIP feature parsing from small hand-written fixtures.
- `assess`: go / caution / no-go / unknown cases, altitude band selection.
- point-in-polygon incl. hole and antimeridian-free MultiPolygon; `zones_crossed`; `countries_near`
  (Ankara → tr; a point near the TR–GR border → both; mid-Atlantic → empty).
- GNSS: parse a fixture of 2–3 real GPS TLEs; check elevation of a sat is finite and the count is
  deterministic for a fixed time; `visible_counts` with min_elev 90° returns 0.
- Settings round-trip with the new fields; old settings JSON without them still loads.

## Done when
`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` all pass.
No UI changes in this task.
