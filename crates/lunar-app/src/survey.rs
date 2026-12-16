//! Pure lawn-mower (boustrophedon) survey grid generator for area mapping missions.

use lunar_core::mission::geo::{EARTH_RADIUS_M, haversine_distance};
use thiserror::Error;

/// Maximum number of survey waypoints allowed to prevent memory exhaustion and vehicle overflow.
pub const MAX_SURVEY_WAYPOINTS: usize = 2000;

/// Maximum allowed front/side overlap fraction (95%).
pub const MAX_OVERLAP: f32 = 0.95;

/// Camera sensor and lens specification used to derive survey line spacing, trigger distance, and GSD.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSpec {
    pub name: &'static str,
    pub sensor_w_mm: f32,
    pub sensor_h_mm: f32,
    pub image_w_px: u32,
    pub image_h_px: u32,
    pub focal_mm: f32,
}

/// Built-in camera presets (pure data).
pub const CAMERA_PRESETS: &[CameraSpec] = &[
    CameraSpec {
        name: "Sony RX100 III",
        sensor_w_mm: 13.2,
        sensor_h_mm: 8.8,
        image_w_px: 5472,
        image_h_px: 3648,
        focal_mm: 8.8,
    },
    CameraSpec {
        name: "Generic 1/2.3\" 12MP",
        sensor_w_mm: 6.17,
        sensor_h_mm: 4.55,
        image_w_px: 4000,
        image_h_px: 3000,
        focal_mm: 4.5,
    },
];

/// Camera configuration combining a camera spec with desired front and side overlap ratios (`0.0..=0.95`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSurveyConfig {
    pub spec: CameraSpec,
    pub front_overlap: f32,
    pub side_overlap: f32,
}

/// Derived ground footprint, line spacing, trigger distance, and GSD for a camera at a given altitude.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraMetrics {
    pub footprint_w_m: f32,
    pub footprint_h_m: f32,
    pub spacing_m: f32,
    pub trigger_distance_m: f32,
    pub gsd_cm_px: f32,
}

/// Input parameters for survey grid generation.
#[derive(Debug, Clone, PartialEq)]
pub struct SurveyParams {
    /// Polygon vertices as `(lat, lon)` in degrees (at least 3 points).
    pub polygon: Vec<(f64, f64)>,
    /// Survey altitude above home/ground in meters.
    pub altitude_m: f32,
    /// Spacing between parallel survey lines in meters (ignored when `camera` is `Some`).
    pub spacing_m: f32,
    /// Survey line direction in degrees clockwise from North (`0` = North-South lines).
    pub angle_deg: f32,
    /// Extra turnaround distance beyond each polygon edge in meters (default `0.0`).
    pub overshoot_m: f32,
    /// Distance-based camera trigger interval in meters (overridden when `camera` is `Some`).
    pub trigger_distance_m: Option<f32>,
    /// Target flight speed in m/s.
    pub speed_m_s: Option<f32>,
    /// Optional camera specification and overlaps used to derive spacing, trigger distance, and GSD.
    pub camera: Option<CameraSurveyConfig>,
}

/// Generated survey path and summary metrics.
#[derive(Debug, Clone, PartialEq)]
pub struct SurveyResult {
    pub waypoints: Vec<(f64, f64)>,
    pub line_count: usize,
    pub total_length_m: f64,
    pub est_time_s: Option<f64>,
    pub photo_count: Option<u32>,
    pub gsd_cm_px: Option<f32>,
    pub spacing_m: f32,
    pub trigger_distance_m: Option<f32>,
}

/// Errors returned when survey inputs are invalid or exceed limits.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum SurveyError {
    #[error("survey polygon must have at least 3 points")]
    TooFewPoints,
    #[error("survey polygon contains invalid coordinates")]
    InvalidCoordinates,
    #[error("survey polygon has zero area or duplicate consecutive vertices")]
    DegeneratePolygon,
    #[error("survey polygon is self-intersecting")]
    SelfIntersectingPolygon,
    #[error("altitude must be positive and finite")]
    InvalidAltitude,
    #[error("line spacing must be greater than 0")]
    InvalidSpacing,
    #[error("overlap must be between 0.0 and 0.95")]
    InvalidOverlap,
    #[error("camera specification has non-positive dimensions")]
    InvalidCamera,
    #[error("trigger distance must be positive and finite")]
    InvalidTriggerDistance,
    #[error("speed must be positive and finite")]
    InvalidSpeed,
    #[error("overshoot must be non-negative and finite")]
    InvalidOvershoot,
    #[error("line angle must be finite")]
    InvalidAngle,
    #[error("generated {count} waypoints, which exceeds the maximum of {max}")]
    TooManyWaypoints { count: usize, max: usize },
    #[error("no survey lines could be generated inside the polygon")]
    NoLinesGenerated,
}

/// Computes ground footprint, line spacing, trigger distance, and GSD (cm/px) from a camera spec.
pub fn compute_camera_metrics(
    spec: &CameraSpec,
    altitude_m: f32,
    front_overlap: f32,
    side_overlap: f32,
) -> Result<CameraMetrics, SurveyError> {
    if !altitude_m.is_finite() || altitude_m <= 0.0 {
        return Err(SurveyError::InvalidAltitude);
    }
    if !spec.sensor_w_mm.is_finite()
        || !spec.sensor_h_mm.is_finite()
        || !spec.focal_mm.is_finite()
        || spec.sensor_w_mm <= 0.0
        || spec.sensor_h_mm <= 0.0
        || spec.focal_mm <= 0.0
        || spec.image_w_px == 0
        || spec.image_h_px == 0
    {
        return Err(SurveyError::InvalidCamera);
    }
    if !front_overlap.is_finite()
        || !side_overlap.is_finite()
        || !(0.0..=MAX_OVERLAP).contains(&front_overlap)
        || !(0.0..=MAX_OVERLAP).contains(&side_overlap)
    {
        return Err(SurveyError::InvalidOverlap);
    }

    let footprint_w_m = altitude_m * (spec.sensor_w_mm / spec.focal_mm);
    let footprint_h_m = altitude_m * (spec.sensor_h_mm / spec.focal_mm);
    let spacing_m = footprint_w_m * (1.0 - side_overlap);
    let trigger_distance_m = footprint_h_m * (1.0 - front_overlap);
    let gsd_cm_px = (footprint_w_m * 100.0) / (spec.image_w_px as f32);

    Ok(CameraMetrics {
        footprint_w_m,
        footprint_h_m,
        spacing_m,
        trigger_distance_m,
        gsd_cm_px,
    })
}

#[derive(Debug, Clone, Copy)]
struct LocalProjection {
    lat0: f64,
    lon0: f64,
    cos_lat0: f64,
}

impl LocalProjection {
    fn from_polygon(polygon: &[(f64, f64)]) -> Result<Self, SurveyError> {
        if polygon.is_empty() {
            return Err(SurveyError::TooFewPoints);
        }
        let mut sum_lat = 0.0;
        let mut sum_lon = 0.0;
        for &(lat, lon) in polygon {
            if !lat.is_finite()
                || !lon.is_finite()
                || !(-90.0..=90.0).contains(&lat)
                || !(-180.0..=180.0).contains(&lon)
            {
                return Err(SurveyError::InvalidCoordinates);
            }
            sum_lat += lat;
            sum_lon += lon;
        }
        let n = polygon.len() as f64;
        let lat0 = sum_lat / n;
        let lon0 = sum_lon / n;
        let cos_lat0 = lat0.to_radians().cos();
        if cos_lat0.abs() < 1e-6 {
            return Err(SurveyError::InvalidCoordinates);
        }
        Ok(Self {
            lat0,
            lon0,
            cos_lat0,
        })
    }

    fn to_enu(self, lat: f64, lon: f64) -> (f64, f64) {
        let east = (lon - self.lon0).to_radians() * EARTH_RADIUS_M * self.cos_lat0;
        let north = (lat - self.lat0).to_radians() * EARTH_RADIUS_M;
        (east, north)
    }

    fn to_lat_lon(self, east: f64, north: f64) -> (f64, f64) {
        let lat = self.lat0 + (north / EARTH_RADIUS_M).to_degrees();
        let lon = self.lon0 + (east / (EARTH_RADIUS_M * self.cos_lat0)).to_degrees();
        (lat, lon)
    }
}

/// Returns the direction angle (0..180 deg clockwise from North) of the polygon's longest edge.
pub fn longest_edge_angle_deg(polygon: &[(f64, f64)]) -> Option<f32> {
    if polygon.len() < 2 {
        return None;
    }
    let proj = LocalProjection::from_polygon(polygon).ok()?;
    let enu: Vec<(f64, f64)> = polygon
        .iter()
        .map(|&(lat, lon)| proj.to_enu(lat, lon))
        .collect();

    let mut best_len_sq = 0.0_f64;
    let mut best_vec = None;
    for i in 0..enu.len() {
        let a = enu[i];
        let b = enu[(i + 1) % enu.len()];
        let de = b.0 - a.0;
        let dn = b.1 - a.1;
        let len_sq = de * de + dn * dn;
        if len_sq > best_len_sq {
            best_len_sq = len_sq;
            best_vec = Some((de, dn));
        }
    }

    let (de, dn) = best_vec?;
    if best_len_sq < 1e-12 {
        return None;
    }
    let deg = (de.atan2(dn).to_degrees() as f32).rem_euclid(180.0);
    Some(deg)
}

/// Generates a boustrophedon (lawn-mower) survey mission over `params.polygon`.
pub fn generate_survey(params: &SurveyParams) -> Result<SurveyResult, SurveyError> {
    if params.polygon.len() < 3 {
        return Err(SurveyError::TooFewPoints);
    }
    if !params.angle_deg.is_finite() {
        return Err(SurveyError::InvalidAngle);
    }
    if !params.overshoot_m.is_finite() || params.overshoot_m < 0.0 {
        return Err(SurveyError::InvalidOvershoot);
    }
    if let Some(speed) = params.speed_m_s
        && (!speed.is_finite() || speed <= 0.0)
    {
        return Err(SurveyError::InvalidSpeed);
    }

    let (spacing_m, trigger_distance_m, gsd_cm_px) = if let Some(cam) = &params.camera {
        let metrics = compute_camera_metrics(
            &cam.spec,
            params.altitude_m,
            cam.front_overlap,
            cam.side_overlap,
        )?;
        (
            metrics.spacing_m,
            Some(metrics.trigger_distance_m),
            Some(metrics.gsd_cm_px),
        )
    } else {
        if !params.altitude_m.is_finite() || params.altitude_m <= 0.0 {
            return Err(SurveyError::InvalidAltitude);
        }
        if !params.spacing_m.is_finite() || params.spacing_m <= 0.0 {
            return Err(SurveyError::InvalidSpacing);
        }
        if let Some(trig) = params.trigger_distance_m
            && (!trig.is_finite() || trig <= 0.0)
        {
            return Err(SurveyError::InvalidTriggerDistance);
        }
        (params.spacing_m, params.trigger_distance_m, None)
    };

    if !spacing_m.is_finite() || spacing_m <= 0.0 {
        return Err(SurveyError::InvalidSpacing);
    }

    let proj = LocalProjection::from_polygon(&params.polygon)?;
    let enu: Vec<(f64, f64)> = params
        .polygon
        .iter()
        .map(|&(lat, lon)| proj.to_enu(lat, lon))
        .collect();

    validate_simple_polygon(&enu)?;

    // Rotate ENU into (u, v) where v is along the line direction `angle_deg` CW from North
    // and u is perpendicular (East when angle = 0).
    let theta = (params.angle_deg as f64).to_radians();
    let cos_t = theta.cos();
    let sin_t = theta.sin();

    let mut rotated = Vec::with_capacity(enu.len());
    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    for &(e, n) in &enu {
        let u = e * cos_t - n * sin_t;
        let v = e * sin_t + n * cos_t;
        u_min = u_min.min(u);
        u_max = u_max.max(u);
        rotated.push((u, v));
    }

    let span = u_max - u_min;
    if !span.is_finite() || span <= 0.0 {
        return Err(SurveyError::DegeneratePolygon);
    }

    let spacing = spacing_m as f64;
    let est_steps = ((span + 1e-3) / spacing).floor() as usize;
    if est_steps > MAX_SURVEY_WAYPOINTS {
        return Err(SurveyError::TooManyWaypoints {
            count: est_steps * 2,
            max: MAX_SURVEY_WAYPOINTS,
        });
    }

    let overshoot = params.overshoot_m as f64;
    let edge_nudge = (1e-4_f64).min(span * 0.01);

    let mut waypoints = Vec::new();
    let mut line_count = 0usize;
    let mut reverse_dir = false;

    for step in 0..=est_steps {
        let u_line = (u_min + (step as f64) * spacing).min(u_max);
        let u_test = if (u_line - u_min).abs() < 1e-3 {
            u_min + edge_nudge
        } else if (u_line - u_max).abs() < 1e-3 {
            u_max - edge_nudge
        } else {
            u_line
        };

        let segments = clip_scanline(&rotated, u_test);
        if segments.is_empty() {
            continue;
        }

        let ordered_segments: Vec<(f64, f64)> = if reverse_dir {
            segments.into_iter().rev().collect()
        } else {
            segments
        };

        for (v_start, v_end) in ordered_segments {
            let (v0, v1) = if reverse_dir {
                (v_end + overshoot, v_start - overshoot)
            } else {
                (v_start - overshoot, v_end + overshoot)
            };

            for v in [v0, v1] {
                let east = u_line * cos_t + v * sin_t;
                let north = -u_line * sin_t + v * cos_t;
                waypoints.push(proj.to_lat_lon(east, north));
                if waypoints.len() > MAX_SURVEY_WAYPOINTS {
                    return Err(SurveyError::TooManyWaypoints {
                        count: waypoints.len(),
                        max: MAX_SURVEY_WAYPOINTS,
                    });
                }
            }
            line_count += 1;
        }

        reverse_dir = !reverse_dir;
    }

    if waypoints.is_empty() {
        return Err(SurveyError::NoLinesGenerated);
    }

    let mut total_length_m = 0.0;
    for pair in waypoints.windows(2) {
        total_length_m += haversine_distance(pair[0].0, pair[0].1, pair[1].0, pair[1].1);
    }

    let est_time_s = params
        .speed_m_s
        .map(|speed| total_length_m / (speed as f64));
    let photo_count = trigger_distance_m.map(|trig| {
        if total_length_m <= 0.0 {
            0
        } else {
            (total_length_m / (trig as f64)).floor() as u32 + 1
        }
    });

    Ok(SurveyResult {
        waypoints,
        line_count,
        total_length_m,
        est_time_s,
        photo_count,
        gsd_cm_px,
        spacing_m,
        trigger_distance_m,
    })
}

/// Clips a scanline `u = u_test` against the closed polygon in `(u, v)` space,
/// returning sorted `(v_start, v_end)` intervals inside the polygon.
fn clip_scanline(poly: &[(f64, f64)], u_test: f64) -> Vec<(f64, f64)> {
    let n = poly.len();
    let mut hits = Vec::new();
    for i in 0..n {
        let (u1, v1) = poly[i];
        let (u2, v2) = poly[(i + 1) % n];
        let crosses = (u1 <= u_test && u2 > u_test) || (u2 <= u_test && u1 > u_test);
        if crosses {
            let t = (u_test - u1) / (u2 - u1);
            hits.push(v1 + t * (v2 - v1));
        }
    }

    hits.sort_by(|a, b| a.total_cmp(b));

    let mut segments = Vec::new();
    for &[v_start, v_end] in hits.as_chunks::<2>().0 {
        if v_end - v_start >= 1e-3 {
            segments.push((v_start, v_end));
        }
    }
    segments
}

fn validate_simple_polygon(pts: &[(f64, f64)]) -> Result<(), SurveyError> {
    let n = pts.len();
    if n < 3 {
        return Err(SurveyError::TooFewPoints);
    }

    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        if dx * dx + dy * dy < 1e-8 {
            return Err(SurveyError::DegeneratePolygon);
        }
    }

    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let j_end = if i == 0 { n - 1 } else { n };
        for j in (i + 2)..j_end {
            let c = pts[j];
            let d = pts[(j + 1) % n];
            if segments_intersect(a, b, c, d) {
                return Err(SurveyError::SelfIntersectingPolygon);
            }
        }
    }

    let mut twice_area = 0.0_f64;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        twice_area += a.0 * b.1 - b.0 * a.1;
    }

    if (twice_area * 0.5).abs() < 1e-2 {
        return Err(SurveyError::DegeneratePolygon);
    }

    Ok(())
}

fn cross(o: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

fn on_segment(p: (f64, f64), q: (f64, f64), r: (f64, f64), eps: f64) -> bool {
    r.0 >= p.0.min(q.0) - eps
        && r.0 <= p.0.max(q.0) + eps
        && r.1 >= p.1.min(q.1) - eps
        && r.1 <= p.1.max(q.1) + eps
}

fn segments_intersect(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    const EPS: f64 = 1e-6;
    if a.0.max(b.0) < c.0.min(d.0) - EPS
        || c.0.max(d.0) < a.0.min(b.0) - EPS
        || a.1.max(b.1) < c.1.min(d.1) - EPS
        || c.1.max(d.1) < a.1.min(b.1) - EPS
    {
        return false;
    }

    let d1 = cross(c, d, a);
    let d2 = cross(c, d, b);
    let d3 = cross(a, b, c);
    let d4 = cross(a, b, d);

    if ((d1 > EPS && d2 < -EPS) || (d1 < -EPS && d2 > EPS))
        && ((d3 > EPS && d4 < -EPS) || (d3 < -EPS && d4 > EPS))
    {
        return true;
    }

    (d1.abs() <= EPS && on_segment(c, d, a, EPS))
        || (d2.abs() <= EPS && on_segment(c, d, b, EPS))
        || (d3.abs() <= EPS && on_segment(a, b, c, EPS))
        || (d4.abs() <= EPS && on_segment(a, b, d, EPS))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enu_square(lat0: f64, lon0: f64, width_m: f64, height_m: f64) -> Vec<(f64, f64)> {
        let proj = LocalProjection {
            lat0,
            lon0,
            cos_lat0: lat0.to_radians().cos(),
        };
        let hw = width_m * 0.5;
        let hh = height_m * 0.5;
        vec![
            proj.to_lat_lon(-hw, -hh),
            proj.to_lat_lon(hw, -hh),
            proj.to_lat_lon(hw, hh),
            proj.to_lat_lon(-hw, hh),
        ]
    }

    fn enu_from_offsets(lat0: f64, lon0: f64, pts_m: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let proj = LocalProjection {
            lat0,
            lon0,
            cos_lat0: lat0.to_radians().cos(),
        };
        pts_m.iter().map(|&(e, n)| proj.to_lat_lon(e, n)).collect()
    }

    #[test]
    fn test_square_100x100_0_deg_6_lines_alternating() {
        let poly = enu_square(41.0, 29.0, 100.0, 100.0);
        let result = generate_survey(&SurveyParams {
            polygon: poly,
            altitude_m: 30.0,
            spacing_m: 20.0,
            angle_deg: 0.0,
            overshoot_m: 0.0,
            trigger_distance_m: Some(10.0),
            speed_m_s: Some(5.0),
            camera: None,
        })
        .expect("survey should succeed");

        assert_eq!(result.line_count, 6);
        assert_eq!(result.waypoints.len(), 12);

        // Check alternating N-S boustrophedon directions:
        // Line 0: south -> north; Line 1: north -> south; ...
        for line in 0..6 {
            let p0 = result.waypoints[line * 2];
            let p1 = result.waypoints[line * 2 + 1];
            if line % 2 == 0 {
                assert!(p1.0 > p0.0, "line {line} should go south -> north");
            } else {
                assert!(p1.0 < p0.0, "line {line} should go north -> south");
            }
            // Same longitude along each north-south line
            assert!((p0.1 - p1.1).abs() < 1e-7);
        }

        // 6 * 100 m scan + 5 * 20 m turns = 700 m
        assert!(
            (result.total_length_m - 700.0).abs() < 2.0,
            "got {} m",
            result.total_length_m
        );
        let est = result.est_time_s.expect("est_time_s");
        assert!((est - 140.0).abs() < 0.5, "got {est} s");
        assert!(result.photo_count.unwrap_or(0) >= 70);
        assert_eq!(result.gsd_cm_px, None);
    }

    #[test]
    fn test_square_100x100_90_deg_rotates() {
        let poly = enu_square(41.0, 29.0, 100.0, 100.0);
        let result = generate_survey(&SurveyParams {
            polygon: poly,
            altitude_m: 30.0,
            spacing_m: 20.0,
            angle_deg: 90.0,
            overshoot_m: 0.0,
            trigger_distance_m: None,
            speed_m_s: None,
            camera: None,
        })
        .expect("90 deg survey should succeed");

        assert_eq!(result.line_count, 6);
        assert_eq!(result.waypoints.len(), 12);
        assert_eq!(result.est_time_s, None);
        assert_eq!(result.photo_count, None);

        // At 90 deg, lines run East-West (constant latitude along each line, alternating longitude).
        for line in 0..6 {
            let p0 = result.waypoints[line * 2];
            let p1 = result.waypoints[line * 2 + 1];
            assert!((p0.0 - p1.0).abs() < 1e-7, "line {line} lat should match");
            if line % 2 == 0 {
                assert!(p1.1 > p0.1, "line {line} should go west -> east");
            } else {
                assert!(p1.1 < p0.1, "line {line} should go east -> west");
            }
        }
    }

    #[test]
    fn test_concave_u_polygon_produces_split_segments() {
        // U-shape: 100 m wide, 100 m tall, 20 m thick arms and bottom bar.
        let u_poly = enu_from_offsets(
            41.0,
            29.0,
            &[
                (0.0, 0.0),
                (100.0, 0.0),
                (100.0, 100.0),
                (80.0, 100.0),
                (80.0, 20.0),
                (20.0, 20.0),
                (20.0, 100.0),
                (0.0, 100.0),
            ],
        );

        // East-West lines (90 deg) with 20 m spacing cut across the two arms on upper scanlines.
        let result = generate_survey(&SurveyParams {
            polygon: u_poly,
            altitude_m: 30.0,
            spacing_m: 20.0,
            angle_deg: 90.0,
            overshoot_m: 0.0,
            trigger_distance_m: None,
            speed_m_s: None,
            camera: None,
        })
        .expect("concave U survey should succeed");

        // 6 scanlines (N = 100, 80, 60, 40, 20, 0): 5 upper ones split into 2 segments each (10) + 1 bottom bar = 11 segments
        assert!(
            result.line_count > 6,
            "expected split segments (>6), got {}",
            result.line_count
        );
        assert_eq!(result.waypoints.len(), result.line_count * 2);
    }

    #[test]
    fn test_overshoot_extends_lines() {
        let poly = enu_square(41.0, 29.0, 100.0, 100.0);
        let result = generate_survey(&SurveyParams {
            polygon: poly,
            altitude_m: 30.0,
            spacing_m: 20.0,
            angle_deg: 0.0,
            overshoot_m: 10.0,
            trigger_distance_m: None,
            speed_m_s: None,
            camera: None,
        })
        .expect("overshoot survey should succeed");

        // Each of the 6 lines is extended by 10 m on both ends -> 120 m * 6 + 5 * 20 m = 820 m
        assert!(
            (result.total_length_m - 820.0).abs() < 2.0,
            "got {} m",
            result.total_length_m
        );
    }

    #[test]
    fn test_camera_footprint_and_gsd_math() {
        // Sony RX100 III: 13.2 x 8.8 mm, 5472 x 3648 px, 8.8 mm focal
        let sony = CAMERA_PRESETS[0];
        let metrics =
            compute_camera_metrics(&sony, 100.0, 0.80, 0.70).expect("camera metrics should pass");

        // Hand-computed:
        // footprint_w = 100 * (13.2 / 8.8) = 150.0 m
        // footprint_h = 100 * (8.8 / 8.8) = 100.0 m
        // spacing = 150.0 * (1 - 0.70) = 45.0 m
        // trigger = 100.0 * (1 - 0.80) = 20.0 m
        // gsd = (150.0 * 100) / 5472 = 15000 / 5472 = 2.741228 cm/px
        assert!((metrics.footprint_w_m - 150.0).abs() < 1e-4);
        assert!((metrics.footprint_h_m - 100.0).abs() < 1e-4);
        assert!((metrics.spacing_m - 45.0).abs() < 1e-4);
        assert!((metrics.trigger_distance_m - 20.0).abs() < 1e-4);
        let expected_gsd = 15_000.0_f32 / 5472.0_f32;
        assert!((metrics.gsd_cm_px - expected_gsd).abs() < 1e-5);

        // Generic 1/2.3" 12MP: 6.17 x 4.55 mm, 4000 x 3000 px, 4.5 mm focal
        let generic = CAMERA_PRESETS[1];
        let g_metrics = compute_camera_metrics(&generic, 50.0, 0.75, 0.60)
            .expect("generic camera metrics should pass");
        let exp_fw = 50.0 * (6.17 / 4.5);
        let exp_fh = 50.0 * (4.55 / 4.5);
        assert!((g_metrics.footprint_w_m - exp_fw).abs() < 1e-4);
        assert!((g_metrics.footprint_h_m - exp_fh).abs() < 1e-4);
        assert!((g_metrics.spacing_m - exp_fw * 0.40).abs() < 1e-4);
        assert!((g_metrics.trigger_distance_m - exp_fh * 0.25).abs() < 1e-4);
        assert!((g_metrics.gsd_cm_px - (exp_fw * 100.0 / 4000.0)).abs() < 1e-4);

        // End-to-end with camera inside generate_survey
        let poly = enu_square(41.0, 29.0, 200.0, 200.0);
        let res = generate_survey(&SurveyParams {
            polygon: poly,
            altitude_m: 100.0,
            spacing_m: 10.0, // overridden by camera
            angle_deg: 0.0,
            overshoot_m: 0.0,
            trigger_distance_m: None,
            speed_m_s: Some(10.0),
            camera: Some(CameraSurveyConfig {
                spec: sony,
                front_overlap: 0.80,
                side_overlap: 0.70,
            }),
        })
        .expect("camera survey should succeed");

        assert_eq!(res.gsd_cm_px, Some(metrics.gsd_cm_px));
        assert!(res.photo_count.is_some());
        // 200 m width / 45 m spacing -> steps 0, 45, 90, 135, 180 -> 5 lines
        assert_eq!(res.line_count, 5);
    }

    #[test]
    fn test_error_cases() {
        // < 3 points
        let err = generate_survey(&SurveyParams {
            polygon: vec![(41.0, 29.0), (41.001, 29.0)],
            altitude_m: 30.0,
            spacing_m: 20.0,
            angle_deg: 0.0,
            overshoot_m: 0.0,
            trigger_distance_m: None,
            speed_m_s: None,
            camera: None,
        })
        .unwrap_err();
        assert_eq!(err, SurveyError::TooFewPoints);

        // Self-intersecting bowtie polygon
        let bowtie = enu_from_offsets(
            41.0,
            29.0,
            &[(0.0, 0.0), (100.0, 100.0), (100.0, 0.0), (0.0, 100.0)],
        );
        let err = generate_survey(&SurveyParams {
            polygon: bowtie,
            altitude_m: 30.0,
            spacing_m: 20.0,
            angle_deg: 0.0,
            overshoot_m: 0.0,
            trigger_distance_m: None,
            speed_m_s: None,
            camera: None,
        })
        .unwrap_err();
        assert_eq!(err, SurveyError::SelfIntersectingPolygon);

        // Spacing <= 0
        let sq = enu_square(41.0, 29.0, 100.0, 100.0);
        let err = generate_survey(&SurveyParams {
            polygon: sq.clone(),
            altitude_m: 30.0,
            spacing_m: 0.0,
            angle_deg: 0.0,
            overshoot_m: 0.0,
            trigger_distance_m: None,
            speed_m_s: None,
            camera: None,
        })
        .unwrap_err();
        assert_eq!(err, SurveyError::InvalidSpacing);

        let err_neg = generate_survey(&SurveyParams {
            polygon: sq.clone(),
            altitude_m: 30.0,
            spacing_m: -5.0,
            angle_deg: 0.0,
            overshoot_m: 0.0,
            trigger_distance_m: None,
            speed_m_s: None,
            camera: None,
        })
        .unwrap_err();
        assert_eq!(err_neg, SurveyError::InvalidSpacing);

        // > 2000 waypoints (1000 m square with 0.5 m spacing -> 2001 lines = 4002 waypoints)
        let big_sq = enu_square(41.0, 29.0, 1000.0, 1000.0);
        let err_many = generate_survey(&SurveyParams {
            polygon: big_sq,
            altitude_m: 30.0,
            spacing_m: 0.5,
            angle_deg: 0.0,
            overshoot_m: 0.0,
            trigger_distance_m: None,
            speed_m_s: None,
            camera: None,
        })
        .unwrap_err();
        assert!(matches!(err_many, SurveyError::TooManyWaypoints { .. }));
    }

    #[test]
    fn test_longest_edge_angle() {
        // Rectangle 200 m East x 50 m North -> longest edge is East (90 deg)
        let rect = enu_square(41.0, 29.0, 200.0, 50.0);
        let angle = longest_edge_angle_deg(&rect).expect("angle");
        assert!((angle - 90.0).abs() < 0.5, "got {angle}");
    }
}
