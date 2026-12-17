//! Shared helpers for the official LunarUAV plugins.

use std::time::{SystemTime, UNIX_EPOCH};

use lunar_plugin_sdk::Telemetry;

const EARTH_RADIUS_M: f64 = 6_371_000.0;
const MAX_NOTIFY_CHARS: usize = 300;

/// Picks Turkish or English text based on `en`.
pub fn t<'a>(en: bool, tr: &'a str, en_s: &'a str) -> &'a str {
    if en { en_s } else { tr }
}

/// Great-circle distance in meters between two WGS84 coordinates using Haversine.
pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let d_lat = (lat2 - lat1).to_radians();
    let d_lon = (lon2 - lon1).to_radians();
    let lat1_rad = lat1.to_radians();
    let lat2_rad = lat2.to_radians();

    let a =
        (d_lat / 2.0).sin().powi(2) + lat1_rad.cos() * lat2_rad.cos() * (d_lon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    EARTH_RADIUS_M * c
}

/// Returns `true` if `(lat, lon)` is finite, in range, and not `(0.0, 0.0)`.
pub fn valid_coords(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && !(lat == 0.0 && lon == 0.0)
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
}

/// Converts days since 1970-01-01 to `(year, month, day)` in the proleptic Gregorian calendar
/// using Howard Hinnant's `civil_from_days` algorithm.
pub fn civil_from_days(days_since_unix_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_unix_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn decompose_unix_ms(unix_ms: u64) -> (i64, u32, u32, u32, u32, u32) {
    let total_secs = (unix_ms / 1000) as i64;
    let days = total_secs.div_euclid(86_400);
    let sod = total_secs.rem_euclid(86_400) as u32;
    let (year, month, day) = civil_from_days(days);
    let hour = sod / 3600;
    let min = (sod % 3600) / 60;
    let sec = sod % 60;
    (year, month, day, hour, min, sec)
}

/// Formats Unix epoch milliseconds as ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn format_utc_iso(unix_ms: u64) -> String {
    let (y, m, d, h, min, s) = decompose_unix_ms(unix_ms);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}Z")
}

/// Formats Unix epoch milliseconds as a filename-safe UTC timestamp (`YYYY-MM-DDTHH-MM-SSZ`).
pub fn format_utc_filesafe(unix_ms: u64) -> String {
    let (y, m, d, h, min, s) = decompose_unix_ms(unix_ms);
    format!("{y:04}-{m:02}-{d:02}T{h:02}-{min:02}-{s:02}Z")
}

/// Returns current wall-clock Unix epoch milliseconds.
pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Returns the telemetry timestamp or falls back to the local system wall clock.
pub fn telemetry_unix_ms(tel: &Telemetry) -> u64 {
    tel.time_unix_ms.unwrap_or_else(now_unix_ms)
}

/// Escapes a single CSV cell if it contains commas, quotes, or newlines.
pub fn csv_escape(cell: &str) -> String {
    if cell.contains([',', '"', '\n', '\r']) {
        let escaped = cell.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        cell.to_string()
    }
}

/// Formats a row of CSV cells separated by commas (no trailing newline).
pub fn csv_row(cells: &[&str]) -> String {
    cells
        .iter()
        .map(|c| csv_escape(c))
        .collect::<Vec<_>>()
        .join(",")
}

/// Splits a single CSV line, respecting double-quoted cells and `""` escapes.
pub fn parse_csv_line(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == ',' {
            cells.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    cells.push(current);
    cells
}

/// Ensures a UI notification fits within the host's 300-character limit.
pub fn clamp_notify_text(text: &str) -> String {
    if text.chars().count() <= MAX_NOTIFY_CHARS {
        return text.to_string();
    }
    let mut out: String = text.chars().take(MAX_NOTIFY_CHARS - 1).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_civil_from_days_and_utc_formatting() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_from_days(20_804), (2026, 12, 17));

        // 2026-12-17T15:04:05Z = 20804 * 86400 + 15*3600 + 4*60 + 5 = 1797519845 s
        let ms = (20_804_u64 * 86_400 + 15 * 3600 + 4 * 60 + 5) * 1000;
        assert_eq!(format_utc_iso(ms), "2026-12-17T15:04:05Z");
        assert_eq!(format_utc_filesafe(ms), "2026-12-17T15-04-05Z");
    }

    #[test]
    fn test_haversine_known_pair() {
        let d = haversine_m(41.0, 29.0, 41.001, 29.0);
        assert!((d - 111.19).abs() < 1.0, "d={d}");
        assert!(haversine_m(41.0, 29.0, 41.0, 29.0) < 0.001);
    }

    #[test]
    fn test_csv_escape_and_parse() {
        assert_eq!(csv_escape("abc"), "abc");
        assert_eq!(csv_escape("a,b"), "\"a,b\"");
        assert_eq!(csv_escape("a\"b"), "\"a\"\"b\"");
        assert_eq!(csv_escape("a\nb"), "\"a\nb\"");

        let row = csv_row(&["12", "AUTO|GUIDED", "a, \"b\"", ""]);
        assert_eq!(row, "12,AUTO|GUIDED,\"a, \"\"b\"\"\",");
        assert_eq!(
            parse_csv_line(&row),
            vec!["12", "AUTO|GUIDED", "a, \"b\"", ""]
        );
    }

    #[test]
    fn test_bilingual_helper_and_notify_clamp() {
        assert_eq!(t(false, "Merhaba", "Hello"), "Merhaba");
        assert_eq!(t(true, "Merhaba", "Hello"), "Hello");

        let long = "a".repeat(350);
        let clamped = clamp_notify_text(&long);
        assert_eq!(clamped.chars().count(), MAX_NOTIFY_CHARS);
        assert!(clamped.ends_with('…'));
    }
}
