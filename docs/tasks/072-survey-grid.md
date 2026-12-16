# 072 — Survey (area scan) mission generator

Read `AGENTS.md` first. Pure Rust, no new crates.

## Goal
On the Plan page, draw a polygon and get a lawn-mower survey as ordinary mission items
(QGC's "Survey" for TEKNOFEST mapping tasks). The result is plain waypoints so upload,
download, `.plan` save and the vehicle all work with what already exists.

## Generator (pure, in `crates/lunar-app/src/survey.rs`, unit-tested)
`pub fn generate_survey(params: &SurveyParams) -> Result<SurveyResult, SurveyError>`
- `SurveyParams { polygon: Vec<(f64,f64)> /*lat,lon ≥3*/, altitude_m: f32,
  spacing_m: f32 /*line spacing*/, angle_deg: f32 /*line direction, 0 = north*/,
  overshoot_m: f32 /*turnaround beyond the edge, default 0*/,
  trigger_distance_m: Option<f32> /*camera trigger*/, speed_m_s: Option<f32> }`
- Or derive spacing/trigger from a camera: `CameraSpec { sensor_w_mm, sensor_h_mm,
  image_w_px, image_h_px, focal_mm }` + `front_overlap`, `side_overlap` (0..0.95) +
  altitude → ground footprint → `spacing = footprint_w*(1-side)`,
  `trigger = footprint_h*(1-front)`; also report GSD (cm/px). Two presets: "Sony
  RX100 III" (13.2×8.8 mm, 5472×3648, 8.8 mm) and "Generic 1/2.3\" 12MP" (6.17×4.55 mm,
  4000×3000, 4.5 mm); presets are data, not hard-coded logic.
- Algorithm: project to a local ENU plane (equirectangular around the polygon centroid is
  fine for areas < 10 km), rotate by `-angle`, sweep parallel lines `spacing` apart over the
  bounding box, clip each line against the (possibly concave) polygon (keep every inside
  segment; for concave shapes multiple segments per line are fine), extend by overshoot,
  alternate direction (boustrophedon), rotate back, unproject.
- Output: `SurveyResult { waypoints: Vec<(f64,f64)>, line_count, total_length_m,
  est_time_s (if speed), photo_count (if trigger), gsd_cm_px (if camera) }`.
- Errors: < 3 points, self-intersecting polygon, spacing ≤ 0, > 2000 waypoints.
- Tests: square 100×100 m at 0° with 20 m spacing → 6 lines alternating; 90° rotates;
  concave "U" polygon produces split segments; footprint/GSD math against a hand-computed
  value; error cases.

## Mission items produced (appended to the draft)
`DO_CHANGE_SPEED` (if speed) → `DO_SET_CAM_TRIGG_DIST(trigger)` (if trigger) →
`NAV_WAYPOINT` for each point (relative altitude frame, same as existing waypoints) →
`DO_SET_CAM_TRIGG_DIST(0)` (if trigger). Use the existing draft helpers/frames.

## UI (`pages/plan.rs`)
- New tool "Alan tarama / Survey": click to add polygon vertices on the map, close it,
  drag vertices to edit (same feel as the geofence polygon tool; reuse its code).
- Side panel: altitude, angle (slider + "fit to longest edge" button), spacing **or**
  camera preset + overlaps, overshoot, speed; live preview of the lines on the map and the
  stats (lines, length, time, photos, GSD). "Göreve ekle" appends the items; "İptal"
  discards. Fits 1024x600, TR + EN.

## Files you may change
`crates/lunar-app/src/{survey.rs,lib.rs,mission.rs}`, `crates/lunar-gcs/src/pages/plan.rs`,
`crates/lunar-gcs/src/widgets/map_view.rs` (drawing only), `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`.

## Acceptance
fmt / clippy `-D warnings` / `cargo test --workspace` pass; no `unwrap()`/`expect()`
outside tests.
