# 085c — Airspace review fixes (after Claude's SITL test of 085a/085b)

Same rules as 085a/085b (information only, no vehicle commands, no unwrap/expect outside tests, TR+EN, 1024×600).

## Allowed files
- `crates/lunar-app/src/airspace.rs`
- `crates/lunar-gcs/src/pages/plan.rs`
- `crates/lunar-gcs/src/pages/weather.rs`
- `crates/lunar-gcs/src/widgets/shared.rs`
- `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`

## 1. Vertical filtering (most important)
Today every zone whose polygon contains a waypoint is reported, even when the zone starts far above the
drone (e.g. "ANKARA TMA 4500 ft MSL – FL245" for a waypoint at 40 m AGL with home at 900 m MSL). That makes
most warnings noise.
- In `airspace.rs` add `Limit::to_msl_m(ground_msl_m: f64) -> Option<f64>` (GND → ground_msl_m; MSL → value;
  STD/FL → FL×100 ft converted, treated as MSL approx; ft→m 0.3048). Unknown unit/datum → `None`.
- Add `zones_at_alt(lat, lon, alt_msl_m, ground_msl_m)` and `zones_crossed_alt(a, b, alt_a_msl, alt_b_msl, ground_msl_m)`
  that keep a zone only if `lower_msl <= alt + 10 m` and `upper_msl >= alt - 10 m`. If a limit is `None`, keep
  the zone (conservative). Unit tests: TMA 4500 ft MSL vs 40 m AGL at 900 m ground → excluded; CTR GND–4000 ft → included;
  FL245 upper handled; unknown limit → included.
- Plan page: waypoint MSL = home MSL (planned home altitude, or vehicle home if known) + waypoint relative altitude
  (respect the frame: relative / AMSL; terrain frame → treat as relative and keep conservative). Legs use both ends.
  If home altitude is unknown, fall back to the 2D check and add a note "irtifa bilinmiyor, tüm katmanlar gösterildi".
- Weather page "Airspace at this position": show all zones at the point, but mark the ones above the flight altitude
  setting (`wx_flight_alt_m` above the vehicle's ground) as muted with "(uçuş irtifasının üstünde)" / "(above flight altitude)".

## 2. Plan page layout bug
With a long warning list the map panel on the right is pushed down (its top starts ~250 px lower than the left
column) and the map's attribution text overlaps the bottom map controls. The map panel must always start at the
same top as the left column and keep its full height; the warning card must never change the map's position or size.

## 3. Shorter warning list
- Group by zone: one row per zone with the affected points/legs, e.g. "LT-D20 ANKARA / MÜRTED (Tehlikeli, GND–12000 ft): 3. nokta, 2–3 bacağı".
- Sort: Prohibited, Restricted, Danger/Warning/Alert, CTR/ATZ, others.
- Show at most 4 rows; if more, a "+N daha" / "+N more" toggle expands the rest inside a small scroll area
  (max ~160 px). Card height stays bounded.

## Done when
`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass.
