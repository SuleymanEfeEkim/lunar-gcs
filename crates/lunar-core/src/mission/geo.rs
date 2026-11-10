//! Geographic calculations for mission planning (SPEC 2.7):
//! Haversine distance, route distance, estimated flight time,
//! and geofence polygon/circle containment.

use crate::mission::MissionItem;

/// Earth radius in meters (WGS84 spherical mean radius).
pub const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// Default flight speed when none is specified or WPNAV_SPEED is unavailable (5.0 m/s).
pub const DEFAULT_FLIGHT_SPEED_MS: f64 = 5.0;

/// Calculate the great-circle distance between two coordinates in meters using the Haversine formula.
pub fn haversine_distance(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let d_lat = (lat2 - lat1).to_radians();
    let d_lon = (lon2 - lon1).to_radians();
    let lat1_rad = lat1.to_radians();
    let lat2_rad = lat2.to_radians();

    let a =
        (d_lat / 2.0).sin().powi(2) + lat1_rad.cos() * lat2_rad.cos() * (d_lon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());

    EARTH_RADIUS_M * c
}

/// Calculate the total route distance in meters through coordinate-bearing mission items.
pub fn route_distance(items: &[MissionItem]) -> f64 {
    let mut total = 0.0;
    let mut prev: Option<(f64, f64)> = None;

    for item in items {
        if item.has_location() {
            let cur = (item.lat(), item.lon());
            if let Some(p) = prev {
                total += haversine_distance(p.0, p.1, cur.0, cur.1);
            }
            prev = Some(cur);
        }
    }

    total
}

/// Estimate flight duration in seconds given route distance, cruising speed, and loiter delays.
pub fn estimated_time(distance_m: f64, speed_ms: f64, items: &[MissionItem]) -> f64 {
    let speed = if speed_ms > 0.0 {
        speed_ms
    } else {
        DEFAULT_FLIGHT_SPEED_MS
    };
    let flight_time = distance_m / speed;
    let loiter_time: f64 = items.iter().filter_map(|it| it.hold_time()).sum();

    flight_time + loiter_time
}

/// Point-in-polygon test (ray casting algorithm) for latitude/longitude polygons.
/// Coordinates are (lat, lon).
pub fn polygon_contains(polygon: &[(f64, f64)], point: (f64, f64)) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }

    let mut inside = false;
    let (px, py) = (point.1, point.0); // px = lon, py = lat

    let mut j = n - 1;
    for i in 0..n {
        let (yi, xi) = (polygon[i].0, polygon[i].1);
        let (yj, xj) = (polygon[j].0, polygon[j].1);

        let intersect = ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }

    inside
}

/// Check if a circular fence contains a given coordinate point.
pub fn circle_contains(center: (f64, f64), radius_m: f64, point: (f64, f64)) -> bool {
    haversine_distance(center.0, center.1, point.0, point.1) <= radius_m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_haversine_zero_distance() {
        let dist = haversine_distance(41.0, 29.0, 41.0, 29.0);
        assert!(dist < 0.001);
    }

    #[test]
    fn test_haversine_known_distance() {
        // Istanbul (41.0082, 28.9784) to Ankara (39.9334, 32.8597) ~350 km
        let dist = haversine_distance(41.0082, 28.9784, 39.9334, 32.8597);
        let dist_km = dist / 1000.0;
        assert!(dist_km > 345.0 && dist_km < 355.0, "got {dist_km} km");
    }

    #[test]
    fn test_route_distance_and_estimated_time() {
        let wp1 = MissionItem::waypoint(1, 41.0, 29.0, 30.0);
        let wp2 = MissionItem::waypoint(2, 41.001, 29.0, 30.0); // ~111 meters north
        let wp3 = MissionItem::loiter_time(3, 41.001, 29.001, 30.0, 10.0); // ~84 meters east + 10s loiter

        let items = vec![wp1, wp2, wp3];
        let dist = route_distance(&items);
        assert!(dist > 180.0 && dist < 210.0, "got {dist} m");

        // At 10 m/s: ~19.5s flight + 10s loiter ~ 29.5s
        let time = estimated_time(dist, 10.0, &items);
        assert!(time > 28.0 && time < 32.0, "got {time} s");

        // Default speed (5 m/s) when speed <= 0
        let time_def = estimated_time(dist, 0.0, &items);
        assert!(time_def > 46.0 && time_def < 52.0, "got {time_def} s");
    }

    #[test]
    fn test_polygon_contains() {
        let poly = vec![(41.0, 29.0), (41.0, 29.02), (41.02, 29.02), (41.02, 29.0)];

        // Inside
        assert!(polygon_contains(&poly, (41.01, 29.01)));
        // Outside
        assert!(!polygon_contains(&poly, (41.03, 29.01)));
        assert!(!polygon_contains(&poly, (40.99, 29.01)));
    }

    #[test]
    fn test_circle_contains() {
        let center = (41.0, 29.0);
        let radius = 500.0;

        assert!(circle_contains(center, radius, (41.0, 29.0)));
        // ~111 meters north
        assert!(circle_contains(center, radius, (41.001, 29.0)));
        // ~1110 meters north -> outside
        assert!(!circle_contains(center, radius, (41.01, 29.0)));
    }
}
