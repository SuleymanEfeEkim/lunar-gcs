# 074 — ADS-B traffic on the map

Read `AGENTS.md` first. Read-only feature (no commands). No new crates.

## Data
- Parse `ADSB_VEHICLE` (msg 246) in `lunar-app` telemetry into
  `traffic: HashMap<u32 /*ICAO*/, TrafficTarget { callsign, lat, lon, alt_m (geometric if
  valid else baro), heading_deg, hor_speed_m_s, ver_speed_m_s, emitter_type, squawk,
  last_seen }>` honouring the `flags` validity bits (ignore fields whose valid flag is
  not set; skip targets without valid lat/lon).
- Drop targets not seen for 20 s. Cap at 200 targets (drop the oldest).
- Proximity: for each target compute horizontal distance and altitude difference to our
  vehicle (only when our position is valid). **Alert** (existing alert system,
  severity warning) when a target is within 1000 m horizontally **and** 150 m vertically;
  **danger** within 300 m / 60 m. One alert per ICAO, updated in place, cleared when it
  moves away. Thresholds as constants with unit tests.

## UI
- Map (Fly + Plan): aircraft icon rotated by heading, colour by threat (normal / warning /
  danger theme colours), small label "CALLSIGN  +120 m" (relative altitude) — label hidden
  below zoom 11 to avoid clutter. Hover tooltip: callsign, ICAO hex, altitude, speed,
  distance, squawk.
- Fly page: a small "Trafik" badge in the map's top-right showing the count (only when
  > 0); clicking it lists targets sorted by distance.
- Settings → Map: toggle "ADS-B trafiğini göster" (default on).

## SITL check (Claude runs it)
`SIM_ADSB_COUNT=10`, `SIM_ADSB_RADIUS=10000`, `SIM_ADSB_TX=1`, `ADSB_TYPE=1` → targets
appear; with a small radius an alert fires.

## Files you may change
`crates/lunar-app/src/{telemetry.rs,alerts.rs,session.rs,settings.rs}`,
`crates/lunar-gcs/src/widgets/{map_view.rs,shared.rs}`, `crates/lunar-gcs/src/pages/{fly.rs,plan.rs,settings.rs}`,
`crates/lunar-gcs/src/icons.rs`, `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`.

## Acceptance
fmt / clippy `-D warnings` / `cargo test --workspace` pass; unit tests for parsing with
validity flags, expiry, cap and both proximity thresholds; no `unwrap()`/`expect()`
outside tests; fits 1024x600; TR + EN.
