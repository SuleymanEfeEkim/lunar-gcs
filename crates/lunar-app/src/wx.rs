//! Flight weather, geomagnetic Kp index, visible GNSS satellites, sun times,
//! and go/no-go flight assessment (UI-independent, information only).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{debug, info, warn};

/// HTTP User-Agent sent with all weather/GNSS requests (no user/device identifiers).
pub const USER_AGENT: &str = concat!(
    "LunarGCS/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/SuleymanEfeEkim/lunar-gcs)"
);

/// Request timeout for external weather/GNSS API calls.
pub const HTTP_TIMEOUT: Duration = Duration::from_secs(15);

/// Minimum interval between automatic CelesTrak GNSS TLE refreshes (24 hours).
pub const TLE_REFRESH_INTERVAL_SECS: i64 = 24 * 60 * 60;

/// Default elevation mask for visible GNSS satellite counting (degrees).
pub const DEFAULT_GNSS_MIN_ELEV_DEG: f64 = 10.0;

const OPEN_METEO_BASE_URL: &str = "https://api.open-meteo.com/v1/forecast";
const MET_NORWAY_BASE_URL: &str = "https://api.met.no/weatherapi/locationforecast/2.0/complete";
const NOAA_KP_URL: &str =
    "https://services.swpc.noaa.gov/products/noaa-planetary-k-index-forecast.json";
const CELESTRAK_GNSS_TLE_URL: &str =
    "https://celestrak.org/NORAD/elements/gp.php?GROUP=gnss&FORMAT=tle";

/// Errors produced by weather, Kp, GNSS, or sun calculations.
#[derive(Debug, Error)]
pub enum WxError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("{provider} returned HTTP {status}")]
    Status { provider: &'static str, status: u16 },
    #[error("Invalid JSON response: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Invalid coordinates: lat={lat}, lon={lon}")]
    InvalidCoordinates { lat: f64, lon: f64 },
    #[error("Invalid response format: {0}")]
    InvalidResponse(String),
    #[error("Invalid TLE data: {0}")]
    InvalidTle(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Builds a shared `reqwest::Client` configured with the LunarGCS User-Agent and 15s timeout.
pub fn build_http_client() -> Result<reqwest::Client, WxError> {
    Ok(reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(HTTP_TIMEOUT)
        .build()?)
}

/// Rounds a latitude or longitude coordinate to 0.01° (~1 km) to protect privacy and aid caching.
pub fn round_coord_01(val: f64) -> f64 {
    let rounded = (val * 100.0).round() / 100.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn validate_lat_lon(lat: f64, lon: f64) -> Result<(f64, f64), WxError> {
    if !lat.is_finite()
        || !lon.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
    {
        return Err(WxError::InvalidCoordinates { lat, lon });
    }
    Ok((round_coord_01(lat), round_coord_01(lon)))
}

/// Current Unix timestamp in seconds.
pub fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Weather forecast data provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WxSource {
    OpenMeteo,
    MetNorway,
}

impl WxSource {
    /// Attribution string required by the provider license.
    pub const fn attribution(&self) -> &'static str {
        match self {
            Self::OpenMeteo => "Weather data by Open-Meteo.com",
            Self::MetNorway => "Weather data by MET Norway",
        }
    }
}

/// Sunrise, sunset, and civil twilight timestamps for a calendar day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SunTimes {
    pub date_unix: i64,
    pub sunrise_unix: Option<i64>,
    pub sunset_unix: Option<i64>,
    pub civil_dawn_unix: Option<i64>,
    pub civil_dusk_unix: Option<i64>,
}

/// Single hourly weather sample. Every measurement field is optional; missing values remain `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WxHour {
    pub time_unix: i64,
    pub wind_10m_ms: Option<f32>,
    pub wind_80m_ms: Option<f32>,
    pub wind_120m_ms: Option<f32>,
    pub gust_10m_ms: Option<f32>,
    pub wind_dir_deg: Option<f32>,
    pub precip_prob_pct: Option<f32>,
    pub precip_mm: Option<f32>,
    pub temp_c: Option<f32>,
    pub visibility_m: Option<f32>,
    pub cloud_low_pct: Option<f32>,
    pub weather_code: Option<f32>,
}

/// Multi-day hourly weather forecast with provenance and fetch timestamp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WxForecast {
    pub source: WxSource,
    pub fetched_at_unix: i64,
    pub lat: f64,
    pub lon: f64,
    pub utc_offset_secs: i32,
    pub hours: Vec<WxHour>,
    #[serde(default)]
    pub sun_days: Vec<SunTimes>,
}

impl WxForecast {
    /// Returns sun times for the local date containing `time_unix`, falling back to offline
    /// `sunrise` calculations when the provider omitted daily sun times.
    pub fn sun_for_timestamp(&self, time_unix: i64) -> Option<SunTimes> {
        let local_secs = time_unix + i64::from(self.utc_offset_secs);
        let local_day = local_secs.div_euclid(86_400);
        if let Some(found) = self.sun_days.iter().find(|s| {
            let s_day = (s.date_unix + i64::from(self.utc_offset_secs)).div_euclid(86_400);
            s_day == local_day
        }) {
            return Some(*found);
        }
        let (year, month, day) = civil_from_days(local_day);
        compute_sun_times(self.lat, self.lon, year, month, day)
    }
}

/// Computes sunrise, sunset, and civil twilight timestamps for a calendar date (works offline).
pub fn compute_sun_times(lat: f64, lon: f64, year: i32, month: u32, day: u32) -> Option<SunTimes> {
    let _coords = sunrise::Coordinates::new(lat, lon)?;
    let date_days = days_from_civil(i64::from(year), month, day);
    let date_unix = date_days * 86_400;

    // `sunrise::SolarDay::new` requires `chrono::NaiveDate` directly, while `sunrise_sunset`
    // takes `(year, month, day)` without requiring `chrono` as a direct dependency.
    #[allow(deprecated)]
    let (sunrise_unix, sunset_unix) = if lat.abs() < 65.0 {
        let (sr, ss) = sunrise::sunrise_sunset(lat, lon, year, month, day);
        if sr < ss {
            (Some(sr), Some(ss))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    let (civil_dawn_unix, civil_dusk_unix) = solar_events_for_zenith(lat, lon, date_days, 96.0);

    Some(SunTimes {
        date_unix,
        sunrise_unix,
        sunset_unix,
        civil_dawn_unix,
        civil_dusk_unix,
    })
}

fn solar_events_for_zenith(
    lat_deg: f64,
    lon_deg: f64,
    unix_days: i64,
    zenith_deg: f64,
) -> (Option<i64>, Option<i64>) {
    // Days since J2000.0 (2000-01-01 is Unix day 10957).
    let n = (unix_days - 10_957) as f64;
    let j_star = n - lon_deg / 360.0;
    let m_deg = (357.5291 + 0.985_600_28 * j_star).rem_euclid(360.0);
    let m_rad = m_deg.to_radians();
    let c_deg = 1.9148 * m_rad.sin() + 0.0200 * (2.0 * m_rad).sin() + 0.0003 * (3.0 * m_rad).sin();
    let lambda_deg = (m_deg + c_deg + 180.0 + 102.9372).rem_euclid(360.0);
    let lambda_rad = lambda_deg.to_radians();
    let j_transit = 2_451_545.0 + j_star + 0.0053 * m_rad.sin() - 0.0069 * (2.0 * lambda_rad).sin();
    let sin_dec = lambda_rad.sin() * 23.4397_f64.to_radians().sin();
    let cos_dec = (1.0 - sin_dec * sin_dec).sqrt();
    let lat_rad = lat_deg.to_radians();
    let denom = lat_rad.cos() * cos_dec;
    if denom.abs() < 1e-12 {
        return (None, None);
    }
    let cos_omega = (zenith_deg.to_radians().cos() - lat_rad.sin() * sin_dec) / denom;
    if !(-1.0..=1.0).contains(&cos_omega) {
        return (None, None);
    }
    let omega_deg = cos_omega.acos().to_degrees();
    let j_rise = j_transit - omega_deg / 360.0;
    let j_set = j_transit + omega_deg / 360.0;
    let to_unix = |jd: f64| ((jd - 2_440_587.5) * 86_400.0).round() as i64;
    (Some(to_unix(j_rise)), Some(to_unix(j_set)))
}

#[derive(Debug, Deserialize)]
struct OpenMeteoResponse {
    #[serde(default)]
    latitude: Option<f64>,
    #[serde(default)]
    longitude: Option<f64>,
    #[serde(default)]
    utc_offset_seconds: i32,
    hourly: OpenMeteoHourly,
    #[serde(default)]
    daily: Option<OpenMeteoDaily>,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoHourly {
    time: Vec<String>,
    #[serde(default)]
    wind_speed_10m: Vec<Option<f32>>,
    #[serde(default)]
    wind_speed_80m: Vec<Option<f32>>,
    #[serde(default)]
    wind_speed_120m: Vec<Option<f32>>,
    #[serde(default)]
    wind_gusts_10m: Vec<Option<f32>>,
    #[serde(default)]
    wind_direction_10m: Vec<Option<f32>>,
    #[serde(default)]
    precipitation_probability: Vec<Option<f32>>,
    #[serde(default)]
    precipitation: Vec<Option<f32>>,
    #[serde(default)]
    temperature_2m: Vec<Option<f32>>,
    #[serde(default)]
    visibility: Vec<Option<f32>>,
    #[serde(default)]
    cloud_cover_low: Vec<Option<f32>>,
    #[serde(default)]
    weather_code: Vec<Option<f32>>,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoDaily {
    #[serde(default)]
    time: Vec<String>,
    #[serde(default)]
    sunrise: Vec<Option<String>>,
    #[serde(default)]
    sunset: Vec<Option<String>>,
}

fn get_opt(vec: &[Option<f32>], idx: usize) -> Option<f32> {
    vec.get(idx).copied().flatten().filter(|v| v.is_finite())
}

/// Parses an Open-Meteo `/v1/forecast` JSON response into [`WxForecast`].
pub fn parse_open_meteo(
    json: &str,
    lat: f64,
    lon: f64,
    fetched_at_unix: i64,
) -> Result<WxForecast, WxError> {
    let raw: OpenMeteoResponse = serde_json::from_str(json)?;
    if raw.hourly.time.is_empty() {
        return Err(WxError::InvalidResponse(
            "Open-Meteo hourly.time is empty".to_string(),
        ));
    }

    let offset = raw.utc_offset_seconds;
    let mut hours = Vec::with_capacity(raw.hourly.time.len());
    for (i, ts) in raw.hourly.time.iter().enumerate() {
        let time_unix = parse_timestamp_secs(ts, offset).ok_or_else(|| {
            WxError::InvalidResponse(format!("invalid Open-Meteo timestamp: {ts}"))
        })?;
        hours.push(WxHour {
            time_unix,
            wind_10m_ms: get_opt(&raw.hourly.wind_speed_10m, i),
            wind_80m_ms: get_opt(&raw.hourly.wind_speed_80m, i),
            wind_120m_ms: get_opt(&raw.hourly.wind_speed_120m, i),
            gust_10m_ms: get_opt(&raw.hourly.wind_gusts_10m, i),
            wind_dir_deg: get_opt(&raw.hourly.wind_direction_10m, i),
            precip_prob_pct: get_opt(&raw.hourly.precipitation_probability, i),
            precip_mm: get_opt(&raw.hourly.precipitation, i),
            temp_c: get_opt(&raw.hourly.temperature_2m, i),
            visibility_m: get_opt(&raw.hourly.visibility, i),
            cloud_low_pct: get_opt(&raw.hourly.cloud_cover_low, i),
            weather_code: get_opt(&raw.hourly.weather_code, i),
        });
    }

    let resp_lat = raw.latitude.unwrap_or(lat);
    let resp_lon = raw.longitude.unwrap_or(lon);
    let mut sun_days = Vec::new();
    if let Some(daily) = &raw.daily {
        for (i, date_str) in daily.time.iter().enumerate() {
            if let Some(date_unix) = parse_timestamp_secs(date_str, offset) {
                let sunrise_unix = daily
                    .sunrise
                    .get(i)
                    .and_then(|s| s.as_deref())
                    .and_then(|s| parse_timestamp_secs(s, offset));
                let sunset_unix = daily
                    .sunset
                    .get(i)
                    .and_then(|s| s.as_deref())
                    .and_then(|s| parse_timestamp_secs(s, offset));
                let local_day = (date_unix + i64::from(offset)).div_euclid(86_400);
                let (y, m, d) = civil_from_days(local_day);
                let offline = compute_sun_times(resp_lat, resp_lon, y, m, d);
                sun_days.push(SunTimes {
                    date_unix,
                    sunrise_unix: sunrise_unix.or_else(|| offline.and_then(|o| o.sunrise_unix)),
                    sunset_unix: sunset_unix.or_else(|| offline.and_then(|o| o.sunset_unix)),
                    civil_dawn_unix: offline.and_then(|o| o.civil_dawn_unix),
                    civil_dusk_unix: offline.and_then(|o| o.civil_dusk_unix),
                });
            }
        }
    }

    Ok(WxForecast {
        source: WxSource::OpenMeteo,
        fetched_at_unix,
        lat: resp_lat,
        lon: resp_lon,
        utc_offset_secs: offset,
        hours,
        sun_days,
    })
}

#[derive(Debug, Deserialize)]
struct MetNorwayResponse {
    properties: MetNorwayProperties,
}

#[derive(Debug, Deserialize)]
struct MetNorwayProperties {
    timeseries: Vec<MetNorwayStep>,
}

#[derive(Debug, Deserialize)]
struct MetNorwayStep {
    time: String,
    data: MetNorwayData,
}

#[derive(Debug, Deserialize)]
struct MetNorwayData {
    #[serde(default)]
    instant: Option<MetNorwayInstant>,
    #[serde(default)]
    next_1_hours: Option<MetNorwayHorizon>,
    #[serde(default)]
    next_6_hours: Option<MetNorwayHorizon>,
}

#[derive(Debug, Deserialize)]
struct MetNorwayInstant {
    #[serde(default)]
    details: MetNorwayInstantDetails,
}

#[derive(Debug, Default, Deserialize)]
struct MetNorwayInstantDetails {
    air_temperature: Option<f32>,
    cloud_area_fraction_low: Option<f32>,
    wind_from_direction: Option<f32>,
    wind_speed: Option<f32>,
    wind_speed_of_gust: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct MetNorwayHorizon {
    #[serde(default)]
    details: MetNorwayHorizonDetails,
}

#[derive(Debug, Default, Deserialize)]
struct MetNorwayHorizonDetails {
    precipitation_amount: Option<f32>,
    probability_of_precipitation: Option<f32>,
}

fn finite_opt(v: Option<f32>) -> Option<f32> {
    v.filter(|x| x.is_finite())
}

/// Parses a MET Norway Locationforecast 2.0 `complete` JSON response into [`WxForecast`].
pub fn parse_met_norway(
    json: &str,
    lat: f64,
    lon: f64,
    fetched_at_unix: i64,
) -> Result<WxForecast, WxError> {
    let raw: MetNorwayResponse = serde_json::from_str(json)?;
    if raw.properties.timeseries.is_empty() {
        return Err(WxError::InvalidResponse(
            "MET Norway timeseries is empty".to_string(),
        ));
    }

    let mut hours = Vec::with_capacity(raw.properties.timeseries.len());
    for step in raw.properties.timeseries {
        let time_unix = parse_timestamp_secs(&step.time, 0).ok_or_else(|| {
            WxError::InvalidResponse(format!("invalid MET Norway timestamp: {}", step.time))
        })?;
        let inst = step.data.instant.map(|i| i.details).unwrap_or_default();
        let next1 = step.data.next_1_hours.map(|h| h.details);
        let next6 = step.data.next_6_hours.map(|h| h.details);

        let precip_mm = next1
            .as_ref()
            .and_then(|d| finite_opt(d.precipitation_amount));
        let precip_prob_pct = next1
            .as_ref()
            .and_then(|d| finite_opt(d.probability_of_precipitation))
            .or_else(|| {
                next6
                    .as_ref()
                    .and_then(|d| finite_opt(d.probability_of_precipitation))
            });

        hours.push(WxHour {
            time_unix,
            wind_10m_ms: finite_opt(inst.wind_speed),
            wind_80m_ms: None,
            wind_120m_ms: None,
            gust_10m_ms: finite_opt(inst.wind_speed_of_gust),
            wind_dir_deg: finite_opt(inst.wind_from_direction),
            precip_prob_pct,
            precip_mm,
            temp_c: finite_opt(inst.air_temperature),
            visibility_m: None,
            cloud_low_pct: finite_opt(inst.cloud_area_fraction_low),
            weather_code: None,
        });
    }

    Ok(WxForecast {
        source: WxSource::MetNorway,
        fetched_at_unix,
        lat,
        lon,
        utc_offset_secs: 0,
        hours,
        sun_days: Vec::new(),
    })
}

/// Fetches a 3-day hourly weather forecast for `(lat, lon)` (rounded to 0.01°).
///
/// Queries Open-Meteo first; falls back to MET Norway Locationforecast only if Open-Meteo fails.
pub async fn fetch_forecast(
    http: &reqwest::Client,
    lat: f64,
    lon: f64,
) -> Result<WxForecast, WxError> {
    let (rlat, rlon) = validate_lat_lon(lat, lon)?;
    match fetch_open_meteo(http, rlat, rlon).await {
        Ok(forecast) => Ok(forecast),
        Err(primary_err) => {
            warn!(
                error = %primary_err,
                lat = rlat,
                lon = rlon,
                "Open-Meteo forecast failed; falling back to MET Norway"
            );
            fetch_met_norway(http, rlat, rlon).await
        }
    }
}

async fn fetch_open_meteo(
    http: &reqwest::Client,
    lat: f64,
    lon: f64,
) -> Result<WxForecast, WxError> {
    let url = format!(
        "{OPEN_METEO_BASE_URL}?latitude={lat:.2}&longitude={lon:.2}\
         &hourly=wind_speed_10m,wind_speed_80m,wind_speed_120m,wind_gusts_10m,\
         wind_direction_10m,precipitation_probability,precipitation,temperature_2m,\
         visibility,cloud_cover_low,weather_code\
         &daily=sunrise,sunset&forecast_days=3&timezone=auto&wind_speed_unit=ms"
    );
    let resp = http
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .timeout(HTTP_TIMEOUT)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(WxError::Status {
            provider: "Open-Meteo",
            status: status.as_u16(),
        });
    }
    let body = resp.text().await?;
    let now = current_unix_secs();
    let forecast = parse_open_meteo(&body, lat, lon, now)?;
    info!(
        lat,
        lon,
        hours = forecast.hours.len(),
        "Fetched Open-Meteo forecast"
    );
    Ok(forecast)
}

async fn fetch_met_norway(
    http: &reqwest::Client,
    lat: f64,
    lon: f64,
) -> Result<WxForecast, WxError> {
    let url = format!("{MET_NORWAY_BASE_URL}?lat={lat:.2}&lon={lon:.2}");
    let resp = http
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .timeout(HTTP_TIMEOUT)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(WxError::Status {
            provider: "MET Norway",
            status: status.as_u16(),
        });
    }
    let body = resp.text().await?;
    let now = current_unix_secs();
    let forecast = parse_met_norway(&body, lat, lon, now)?;
    info!(
        lat,
        lon,
        hours = forecast.hours.len(),
        "Fetched MET Norway fallback forecast"
    );
    Ok(forecast)
}

/// Planetary geomagnetic Kp index point (3-hour window).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KpPoint {
    pub time_unix: i64,
    pub kp: f32,
    pub observed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum KpScalar {
    Num(f32),
    Str(String),
}

impl KpScalar {
    fn as_f32(&self) -> Option<f32> {
        match self {
            Self::Num(v) if v.is_finite() => Some(*v),
            Self::Num(_) => None,
            Self::Str(s) => s.trim().parse::<f32>().ok().filter(|v| v.is_finite()),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ObservedVal {
    Bool(bool),
    Str(String),
}

impl ObservedVal {
    fn is_observed(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Str(s) => s.trim().eq_ignore_ascii_case("observed"),
        }
    }
}

#[derive(Debug, Deserialize)]
struct KpObjectRow {
    time_tag: String,
    kp: KpScalar,
    #[serde(default)]
    observed: Option<ObservedVal>,
}

/// Parses NOAA SWPC Kp forecast JSON (supports both array-of-objects and array-of-arrays).
pub fn parse_kp(json: &str) -> Result<Vec<KpPoint>, WxError> {
    let val: serde_json::Value = serde_json::from_str(json)?;
    let arr = val
        .as_array()
        .ok_or_else(|| WxError::InvalidResponse("Kp JSON root is not an array".to_string()))?;

    if arr.is_empty() {
        return Ok(Vec::new());
    }

    if arr[0].is_object() {
        let rows: Vec<KpObjectRow> = serde_json::from_value(val)?;
        let mut points = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(time_unix) = parse_timestamp_secs(&row.time_tag, 0) else {
                continue;
            };
            let Some(kp) = row.kp.as_f32() else {
                continue;
            };
            let observed = row.observed.as_ref().is_some_and(ObservedVal::is_observed);
            points.push(KpPoint {
                time_unix,
                kp,
                observed,
            });
        }
        return Ok(points);
    }

    if arr[0].is_array() {
        let header = arr[0]
            .as_array()
            .ok_or_else(|| WxError::InvalidResponse("Kp array header is invalid".to_string()))?;
        let mut time_idx = 0usize;
        let mut kp_idx = 1usize;
        let mut obs_idx = 2usize;
        for (i, col) in header.iter().enumerate() {
            if let Some(name) = col.as_str() {
                match name.trim().to_ascii_lowercase().as_str() {
                    "time_tag" => time_idx = i,
                    "kp" | "kp_index" => kp_idx = i,
                    "observed" => obs_idx = i,
                    _ => {}
                }
            }
        }

        let mut points = Vec::with_capacity(arr.len().saturating_sub(1));
        for item in arr.iter().skip(1) {
            let Some(row) = item.as_array() else {
                continue;
            };
            let Some(ts) = row.get(time_idx).and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(time_unix) = parse_timestamp_secs(ts, 0) else {
                continue;
            };
            let kp = match row.get(kp_idx) {
                Some(serde_json::Value::Number(n)) => n.as_f64().map(|x| x as f32),
                Some(serde_json::Value::String(s)) => s.trim().parse::<f32>().ok(),
                _ => None,
            }
            .filter(|v| v.is_finite());
            let Some(kp) = kp else {
                continue;
            };
            let observed = match row.get(obs_idx) {
                Some(serde_json::Value::Bool(b)) => *b,
                Some(serde_json::Value::String(s)) => s.trim().eq_ignore_ascii_case("observed"),
                _ => false,
            };
            points.push(KpPoint {
                time_unix,
                kp,
                observed,
            });
        }
        return Ok(points);
    }

    Err(WxError::InvalidResponse(
        "Unrecognized NOAA Kp JSON row shape".to_string(),
    ))
}

/// Fetches the NOAA SWPC planetary Kp forecast.
pub async fn fetch_kp(http: &reqwest::Client) -> Result<Vec<KpPoint>, WxError> {
    let resp = http
        .get(NOAA_KP_URL)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .timeout(HTTP_TIMEOUT)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(WxError::Status {
            provider: "NOAA SWPC",
            status: status.as_u16(),
        });
    }
    let body = resp.text().await?;
    let points = parse_kp(&body)?;
    info!(count = points.len(), "Fetched NOAA Kp forecast");
    Ok(points)
}

/// Finds the Kp value nearest to `time_unix` within a 3-hour window.
pub fn kp_for_timestamp(points: &[KpPoint], time_unix: i64) -> Option<f32> {
    points
        .iter()
        .filter(|p| (p.time_unix - time_unix).abs() <= 10_800)
        .min_by_key(|p| (p.time_unix - time_unix).abs())
        .map(|p| p.kp)
}

/// GNSS satellite constellation identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Constellation {
    Gps,
    Glonass,
    Galileo,
    Beidou,
    Other,
}

/// Classifies a CelesTrak GNSS satellite name into its constellation.
pub fn classify_constellation(name: &str) -> Constellation {
    let upper = name.to_ascii_uppercase();
    if upper.contains("GPS") || upper.contains("NAVSTAR") {
        Constellation::Gps
    } else if upper.contains("COSMOS") || upper.contains("GLONASS") {
        Constellation::Glonass
    } else if upper.contains("GALILEO") || upper.contains("GSAT") {
        Constellation::Galileo
    } else if upper.contains("BEIDOU") || upper.contains("BD-") {
        Constellation::Beidou
    } else {
        Constellation::Other
    }
}

/// Parsed and SGP4-initialized GNSS satellite element set.
#[derive(Debug, Clone)]
pub struct GnssSat {
    pub name: String,
    pub constellation: Constellation,
    pub epoch_unix: f64,
    pub constants: sgp4::Constants,
}

/// Visible satellite counts above the elevation mask, grouped by constellation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GnssCounts {
    pub gps: u32,
    pub glonass: u32,
    pub galileo: u32,
    pub beidou: u32,
    pub total: u32,
}

impl GnssCounts {
    fn add(&mut self, c: Constellation) {
        match c {
            Constellation::Gps => self.gps += 1,
            Constellation::Glonass => self.glonass += 1,
            Constellation::Galileo => self.galileo += 1,
            Constellation::Beidou => self.beidou += 1,
            Constellation::Other => {}
        }
        self.total += 1;
    }
}

/// Cached GNSS TLE dataset with fetch age information.
#[derive(Debug, Clone)]
pub struct CachedGnssTle {
    pub fetched_at_unix: i64,
    pub sats: Vec<GnssSat>,
    pub stale: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct GnssTleCacheFile {
    fetched_at_unix: i64,
    tle: String,
}

fn parse_tle_epoch_unix(line1: &str) -> Option<f64> {
    let bytes = line1.as_bytes();
    if bytes.len() < 32 {
        return None;
    }
    let yy_str = std::str::from_utf8(&bytes[18..20]).ok()?.trim();
    let doy_str = std::str::from_utf8(&bytes[20..32]).ok()?.trim();
    let yy: i64 = yy_str.parse().ok()?;
    let doy_frac: f64 = doy_str.parse().ok()?;
    if !doy_frac.is_finite() || !(1.0..=367.0).contains(&doy_frac) {
        return None;
    }
    let year = if yy < 57 { 2000 + yy } else { 1900 + yy };
    let jan1_days = days_from_civil(year, 1, 1);
    Some((jan1_days as f64 + (doy_frac - 1.0)) * 86_400.0)
}

/// Parses 3-line TLE text (`name`, `1 ...`, `2 ...`) into SGP4-ready [`GnssSat`] entries.
pub fn parse_tle_text(tle: &str) -> Result<Vec<GnssSat>, WxError> {
    let lines: Vec<&str> = tle
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();

    if lines.is_empty() {
        return Err(WxError::InvalidTle("empty TLE text".to_string()));
    }

    let mut sats = Vec::with_capacity(lines.len() / 3);
    let mut i = 0usize;
    while i + 2 < lines.len() {
        let name_line = lines[i].trim();
        let line1 = lines[i + 1].trim();
        let line2 = lines[i + 2].trim();

        if !line1.starts_with("1 ") || !line2.starts_with("2 ") {
            i += 1;
            continue;
        }

        match (
            parse_tle_epoch_unix(line1),
            sgp4::Elements::from_tle(
                Some(name_line.to_string()),
                line1.as_bytes(),
                line2.as_bytes(),
            ),
        ) {
            (Some(epoch_unix), Ok(elements)) => match sgp4::Constants::from_elements(&elements) {
                Ok(constants) => {
                    sats.push(GnssSat {
                        name: name_line.to_string(),
                        constellation: classify_constellation(name_line),
                        epoch_unix,
                        constants,
                    });
                }
                Err(err) => {
                    warn!(sat = name_line, error = ?err, "Failed to initialize SGP4 constants");
                }
            },
            (_, Err(err)) => {
                warn!(sat = name_line, error = ?err, "Failed to parse TLE triple");
            }
            (None, Ok(_)) => {
                warn!(sat = name_line, "Failed to parse TLE epoch");
            }
        }
        i += 3;
    }

    if sats.is_empty() {
        return Err(WxError::InvalidTle(
            "no valid GNSS TLE triples found".to_string(),
        ));
    }
    Ok(sats)
}

#[derive(Debug, Clone, Copy)]
struct ObserverGeo {
    obs_x: f64,
    obs_y: f64,
    obs_z: f64,
    sin_lat: f64,
    cos_lat: f64,
    sin_lon: f64,
    cos_lon: f64,
}

impl ObserverGeo {
    fn new(lat_deg: f64, lon_deg: f64, alt_m: f64) -> Self {
        const WGS84_A_KM: f64 = 6378.137;
        const WGS84_F: f64 = 1.0 / 298.257_223_563;
        const WGS84_E2: f64 = WGS84_F * (2.0 - WGS84_F);

        let lat = lat_deg.to_radians();
        let lon = lon_deg.to_radians();
        let alt_km = alt_m / 1000.0;
        let sin_lat = lat.sin();
        let cos_lat = lat.cos();
        let sin_lon = lon.sin();
        let cos_lon = lon.cos();
        let n = WGS84_A_KM / (1.0 - WGS84_E2 * sin_lat * sin_lat).sqrt();

        Self {
            obs_x: (n + alt_km) * cos_lat * cos_lon,
            obs_y: (n + alt_km) * cos_lat * sin_lon,
            obs_z: (n * (1.0 - WGS84_E2) + alt_km) * sin_lat,
            sin_lat,
            cos_lat,
            sin_lon,
            cos_lon,
        }
    }

    #[inline]
    fn elevation_deg(&self, r_teme: [f64; 3], cos_g: f64, sin_g: f64) -> f64 {
        let x_ecef = cos_g * r_teme[0] + sin_g * r_teme[1];
        let y_ecef = -sin_g * r_teme[0] + cos_g * r_teme[1];
        let z_ecef = r_teme[2];

        let dx = x_ecef - self.obs_x;
        let dy = y_ecef - self.obs_y;
        let dz = z_ecef - self.obs_z;

        let east = -self.sin_lon * dx + self.cos_lon * dy;
        let north = -self.sin_lat * self.cos_lon * dx - self.sin_lat * self.sin_lon * dy
            + self.cos_lat * dz;
        let up =
            self.cos_lat * self.cos_lon * dx + self.cos_lat * self.sin_lon * dy + self.sin_lat * dz;

        let horiz = (east * east + north * north).sqrt();
        up.atan2(horiz).to_degrees()
    }
}

#[inline]
fn gmst_sin_cos(time_unix: i64) -> (f64, f64) {
    let jd = 2_440_587.5 + (time_unix as f64) / 86_400.0;
    let d_j2000 = jd - 2_451_545.0;
    let t = d_j2000 / 36_525.0;
    let gmst_deg = (280.460_618_37 + 360.985_647_366_29 * d_j2000 + 0.000_387_933 * t * t
        - (t * t * t) / 38_710_000.0)
        .rem_euclid(360.0);
    let rad = gmst_deg.to_radians();
    (rad.cos(), rad.sin())
}

/// Computes the topocentric elevation angle (degrees) of a single GNSS satellite at `time_unix`.
pub fn satellite_elevation_deg(
    sat: &GnssSat,
    lat_deg: f64,
    lon_deg: f64,
    alt_m: f64,
    time_unix: i64,
) -> Option<f64> {
    if !lat_deg.is_finite()
        || !lon_deg.is_finite()
        || !alt_m.is_finite()
        || !(-90.0..=90.0).contains(&lat_deg)
        || !(-180.0..=180.0).contains(&lon_deg)
    {
        return None;
    }
    let obs = ObserverGeo::new(lat_deg, lon_deg, alt_m);
    let (cos_g, sin_g) = gmst_sin_cos(time_unix);
    let minutes = (time_unix as f64 - sat.epoch_unix) / 60.0;
    let pred = sat
        .constants
        .propagate(sgp4::MinutesSinceEpoch(minutes))
        .ok()?;
    let elev = obs.elevation_deg(pred.position, cos_g, sin_g);
    elev.is_finite().then_some(elev)
}

/// Counts visible GNSS satellites above `min_elev_deg` at `time_unix`.
pub fn visible_counts(
    elements: &[GnssSat],
    lat: f64,
    lon: f64,
    alt_m: f64,
    time_unix: i64,
    min_elev_deg: f64,
) -> GnssCounts {
    let mut counts = GnssCounts::default();
    if !lat.is_finite()
        || !lon.is_finite()
        || !alt_m.is_finite()
        || !min_elev_deg.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
    {
        return counts;
    }
    let obs = ObserverGeo::new(lat, lon, alt_m);
    let (cos_g, sin_g) = gmst_sin_cos(time_unix);
    let t_f64 = time_unix as f64;
    for sat in elements {
        let minutes = (t_f64 - sat.epoch_unix) / 60.0;
        if let Ok(pred) = sat.constants.propagate(sgp4::MinutesSinceEpoch(minutes)) {
            let elev = obs.elevation_deg(pred.position, cos_g, sin_g);
            if elev.is_finite() && elev >= min_elev_deg {
                counts.add(sat.constellation);
            }
        }
    }
    counts
}

/// Computes visible GNSS satellite counts for every timestamp in `times_unix`.
pub fn hourly_counts(
    elements: &[GnssSat],
    lat: f64,
    lon: f64,
    alt_m: f64,
    times_unix: &[i64],
    min_elev_deg: f64,
) -> Vec<(i64, GnssCounts)> {
    if !lat.is_finite()
        || !lon.is_finite()
        || !alt_m.is_finite()
        || !min_elev_deg.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
    {
        return times_unix
            .iter()
            .map(|&t| (t, GnssCounts::default()))
            .collect();
    }

    let obs = ObserverGeo::new(lat, lon, alt_m);
    let mut out = Vec::with_capacity(times_unix.len());
    for &time_unix in times_unix {
        let (cos_g, sin_g) = gmst_sin_cos(time_unix);
        let t_f64 = time_unix as f64;
        let mut counts = GnssCounts::default();
        for sat in elements {
            let minutes = (t_f64 - sat.epoch_unix) / 60.0;
            if let Ok(pred) = sat.constants.propagate(sgp4::MinutesSinceEpoch(minutes)) {
                let elev = obs.elevation_deg(pred.position, cos_g, sin_g);
                if elev.is_finite() && elev >= min_elev_deg {
                    counts.add(sat.constellation);
                }
            }
        }
        out.push((time_unix, counts));
    }
    out
}

/// Default path for the cached CelesTrak GNSS TLE file.
pub fn gnss_tle_cache_path() -> PathBuf {
    lunar_core::paths::lunaruav_home()
        .join("wx")
        .join("gnss_tle.json")
}

/// Returns GNSS TLEs using a 24h disk cache at `~/.lunaruav/wx/gnss_tle.json`.
///
/// If refreshing fails and a stale cache exists on disk, returns the stale data with `stale = true`.
pub async fn fetch_gnss_tle_cached(
    http: &reqwest::Client,
    force: bool,
) -> Result<CachedGnssTle, WxError> {
    let path = gnss_tle_cache_path();
    fetch_gnss_tle_cached_at(http, &path, force).await
}

/// Path-parameterized version of [`fetch_gnss_tle_cached`] for testing.
pub async fn fetch_gnss_tle_cached_at(
    http: &reqwest::Client,
    cache_path: &Path,
    force: bool,
) -> Result<CachedGnssTle, WxError> {
    let now = current_unix_secs();
    let cached = read_tle_cache_file(cache_path);

    if !force
        && let Some((fetched_at_unix, sats)) = &cached
        && now.saturating_sub(*fetched_at_unix) < TLE_REFRESH_INTERVAL_SECS
    {
        debug!(
            fetched_at_unix,
            count = sats.len(),
            "Using fresh cached GNSS TLEs"
        );
        return Ok(CachedGnssTle {
            fetched_at_unix: *fetched_at_unix,
            sats: sats.clone(),
            stale: false,
        });
    }

    match fetch_gnss_tle_remote(http).await {
        Ok(tle_text) => {
            let sats = parse_tle_text(&tle_text)?;
            if let Err(err) = write_tle_cache_file(cache_path, now, &tle_text) {
                warn!(error = %err, "Failed to persist GNSS TLE cache");
            }
            info!(
                count = sats.len(),
                "Downloaded fresh GNSS TLEs from CelesTrak"
            );
            Ok(CachedGnssTle {
                fetched_at_unix: now,
                sats,
                stale: false,
            })
        }
        Err(err) => {
            if let Some((fetched_at_unix, sats)) = cached {
                warn!(
                    error = %err,
                    fetched_at_unix,
                    "GNSS TLE refresh failed; keeping stale cache"
                );
                Ok(CachedGnssTle {
                    fetched_at_unix,
                    sats,
                    stale: true,
                })
            } else {
                Err(err)
            }
        }
    }
}

async fn fetch_gnss_tle_remote(http: &reqwest::Client) -> Result<String, WxError> {
    let resp = http
        .get(CELESTRAK_GNSS_TLE_URL)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .timeout(HTTP_TIMEOUT)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(WxError::Status {
            provider: "CelesTrak",
            status: status.as_u16(),
        });
    }
    Ok(resp.text().await?)
}

fn read_tle_cache_file(path: &Path) -> Option<(i64, Vec<GnssSat>)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let cache: GnssTleCacheFile = serde_json::from_str(&raw).ok()?;
    let sats = parse_tle_text(&cache.tle).ok()?;
    Some((cache.fetched_at_unix, sats))
}

fn write_tle_cache_file(path: &Path, fetched_at_unix: i64, tle: &str) -> Result<(), WxError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let payload = GnssTleCacheFile {
        fetched_at_unix,
        tle: tle.to_string(),
    };
    let json = serde_json::to_string(&payload)?;
    std::fs::write(path, json)?;
    Ok(())
}

/// Flight weather threshold limits for go/no-go assessment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WxLimits {
    pub max_wind_ms: f32,
    pub max_gust_ms: f32,
    pub max_precip_prob_pct: f32,
    pub min_temp_c: f32,
    pub max_temp_c: f32,
    pub min_visibility_m: f32,
    pub max_kp: f32,
    pub min_sats: u32,
}

impl Default for WxLimits {
    fn default() -> Self {
        Self::teknofest()
    }
}

impl WxLimits {
    /// Conservative TEKNOFEST competition preset.
    pub const fn teknofest() -> Self {
        Self {
            max_wind_ms: 10.0,
            max_gust_ms: 14.0,
            max_precip_prob_pct: 30.0,
            min_temp_c: -5.0,
            max_temp_c: 40.0,
            min_visibility_m: 3000.0,
            max_kp: 5.0,
            min_sats: 8,
        }
    }

    /// Tighter preset for small multirotors.
    pub const fn small_quad() -> Self {
        Self {
            max_wind_ms: 7.0,
            max_gust_ms: 10.0,
            max_precip_prob_pct: 20.0,
            min_temp_c: 0.0,
            max_temp_c: 35.0,
            min_visibility_m: 3000.0,
            max_kp: 4.0,
            min_sats: 8,
        }
    }

    /// Returns a built-in preset by name (`"small_quad"` or `"teknofest"`).
    pub fn from_preset_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "small_quad" => Self::small_quad(),
            _ => Self::teknofest(),
        }
    }
}

/// Overall go/no-go status for a flight hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlightLevel {
    Go,
    Caution,
    NoGo,
    Unknown,
}

/// Weather/space-weather parameter checked in [`assess`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WxField {
    Wind,
    Gust,
    PrecipProb,
    Temp,
    Visibility,
    Kp,
    Sats,
}

/// Explanation for a single non-Go check in [`Assessment`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reason {
    pub field: WxField,
    pub level: FlightLevel,
    pub value: Option<f32>,
    pub limit: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_min: Option<f32>,
}

/// Result of evaluating a forecast hour against [`WxLimits`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assessment {
    pub level: FlightLevel,
    pub wind_alt_used_m: Option<u16>,
    pub reasons: Vec<Reason>,
}

fn select_wind_for_alt(hour: &WxHour, flight_alt_m: f32) -> (Option<f32>, Option<u16>) {
    let alt = if flight_alt_m.is_finite() {
        flight_alt_m.max(0.0)
    } else {
        10.0
    };
    let bands = [
        (10.0_f32, 10_u16, hour.wind_10m_ms),
        (80.0_f32, 80_u16, hour.wind_80m_ms),
        (120.0_f32, 120_u16, hour.wind_120m_ms),
    ];
    let closest = bands
        .iter()
        .min_by(|a, b| (a.0 - alt).abs().total_cmp(&(b.0 - alt).abs()));
    if let Some(&(_, band_m, Some(val))) = closest {
        return (Some(val), Some(band_m));
    }
    if let Some(val) = hour.wind_10m_ms {
        return (Some(val), Some(10));
    }
    (None, None)
}

fn check_upper(field: WxField, value: Option<f32>, max_limit: f32) -> Option<Reason> {
    let Some(v) = value.filter(|x| x.is_finite()) else {
        return Some(Reason {
            field,
            level: FlightLevel::Unknown,
            value: None,
            limit: max_limit,
            limit_min: None,
        });
    };
    if v > max_limit {
        Some(Reason {
            field,
            level: FlightLevel::NoGo,
            value: Some(v),
            limit: max_limit,
            limit_min: None,
        })
    } else if max_limit > 0.0 && v >= 0.8 * max_limit {
        Some(Reason {
            field,
            level: FlightLevel::Caution,
            value: Some(v),
            limit: max_limit,
            limit_min: None,
        })
    } else {
        None
    }
}

fn check_lower(field: WxField, value: Option<f32>, min_limit: f32) -> Option<Reason> {
    let Some(v) = value.filter(|x| x.is_finite()) else {
        return Some(Reason {
            field,
            level: FlightLevel::Unknown,
            value: None,
            limit: min_limit,
            limit_min: None,
        });
    };
    if v < min_limit {
        Some(Reason {
            field,
            level: FlightLevel::NoGo,
            value: Some(v),
            limit: min_limit,
            limit_min: None,
        })
    } else if min_limit > 0.0 && (v * 0.8) <= min_limit {
        Some(Reason {
            field,
            level: FlightLevel::Caution,
            value: Some(v),
            limit: min_limit,
            limit_min: None,
        })
    } else {
        None
    }
}

fn check_temp(value: Option<f32>, min_c: f32, max_c: f32) -> Option<Reason> {
    let Some(v) = value.filter(|x| x.is_finite()) else {
        return Some(Reason {
            field: WxField::Temp,
            level: FlightLevel::Unknown,
            value: None,
            limit: max_c,
            limit_min: Some(min_c),
        });
    };
    if v < min_c || v > max_c {
        let limit = if v < min_c { min_c } else { max_c };
        return Some(Reason {
            field: WxField::Temp,
            level: FlightLevel::NoGo,
            value: Some(v),
            limit,
            limit_min: Some(min_c),
        });
    }
    let half_span = (max_c - min_c) * 0.5;
    if half_span > 0.0 {
        let mid = (min_c + max_c) * 0.5;
        if (v - mid).abs() >= 0.8 * half_span {
            let limit = if v < mid { min_c } else { max_c };
            return Some(Reason {
                field: WxField::Temp,
                level: FlightLevel::Caution,
                value: Some(v),
                limit,
                limit_min: Some(min_c),
            });
        }
    }
    None
}

fn combine_level(a: FlightLevel, b: FlightLevel) -> FlightLevel {
    use FlightLevel::{Caution, Go, NoGo, Unknown};
    match (a, b) {
        (NoGo, _) | (_, NoGo) => NoGo,
        (Unknown, _) | (_, Unknown) => Unknown,
        (Caution, _) | (_, Caution) => Caution,
        (Go, Go) => Go,
    }
}

/// Evaluates whether a single forecast hour satisfies `limits` at `flight_alt_m`.
///
/// Missing required measurements never pass as `Go` (they yield `Unknown`, unless another
/// known measurement exceeds its limit, which yields `NoGo`).
pub fn assess(
    hour: &WxHour,
    kp: Option<f32>,
    sats: Option<u32>,
    limits: &WxLimits,
    flight_alt_m: f32,
) -> Assessment {
    let (wind_ms, wind_alt_used_m) = select_wind_for_alt(hour, flight_alt_m);
    let mut reasons = Vec::new();

    if let Some(r) = check_upper(WxField::Wind, wind_ms, limits.max_wind_ms) {
        reasons.push(r);
    }
    if let Some(r) = check_upper(WxField::Gust, hour.gust_10m_ms, limits.max_gust_ms) {
        reasons.push(r);
    }
    if let Some(r) = check_upper(
        WxField::PrecipProb,
        hour.precip_prob_pct,
        limits.max_precip_prob_pct,
    ) {
        reasons.push(r);
    }
    if let Some(r) = check_temp(hour.temp_c, limits.min_temp_c, limits.max_temp_c) {
        reasons.push(r);
    }
    if let Some(r) = check_lower(
        WxField::Visibility,
        hour.visibility_m,
        limits.min_visibility_m,
    ) {
        reasons.push(r);
    }
    if let Some(r) = check_upper(WxField::Kp, kp, limits.max_kp) {
        reasons.push(r);
    }
    if let Some(r) = check_lower(
        WxField::Sats,
        sats.map(|s| s as f32),
        limits.min_sats as f32,
    ) {
        reasons.push(r);
    }

    let mut level = FlightLevel::Go;
    for r in &reasons {
        level = combine_level(level, r.level);
    }

    Assessment {
        level,
        wind_alt_used_m,
        reasons,
    }
}

/// Days since 1970-01-01 for a Gregorian calendar date.
pub(crate) fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = i64::from(m) + if m > 2 { -3 } else { 9 };
    let doy = (153 * m_adj + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `(year, month, day)` from days since 1970-01-01.
pub(crate) fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    (year as i32, m as u32, d as u32)
}

/// Parses ISO-8601 / NOAA timestamps into Unix seconds.
///
/// If the string lacks a timezone suffix (`Z` or `±HH:MM`), `default_utc_offset_secs` is
/// subtracted so local Open-Meteo timestamps convert cleanly to UTC Unix seconds.
pub(crate) fn parse_timestamp_secs(raw: &str, default_utc_offset_secs: i32) -> Option<i64> {
    let s = raw.trim();
    if s.len() < 10 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    if s.as_bytes().get(4) != Some(&b'-') || s.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let days = days_from_civil(year, month, day);
    if s.len() == 10 {
        return Some(days * 86_400 - i64::from(default_utc_offset_secs));
    }

    let sep = *s.as_bytes().get(10)?;
    if sep != b'T' && sep != b't' && sep != b' ' {
        return None;
    }
    let rest = s.get(11..)?;
    if rest.len() < 5 || rest.as_bytes().get(2) != Some(&b':') {
        return None;
    }
    let hour: i64 = rest.get(0..2)?.parse().ok()?;
    let minute: i64 = rest.get(3..5)?.parse().ok()?;
    let mut pos = 5usize;
    let second: i64 = if rest.as_bytes().get(5) == Some(&b':') {
        let sec: i64 = rest.get(6..8)?.parse().ok()?;
        pos = 8;
        if rest.as_bytes().get(pos) == Some(&b'.') {
            pos += 1;
            while rest.as_bytes().get(pos).is_some_and(u8::is_ascii_digit) {
                pos += 1;
            }
        }
        sec
    } else {
        0
    };

    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=60).contains(&second) {
        return None;
    }

    let tz = rest.get(pos..).unwrap_or("").trim();
    let offset_secs: i64 = if tz.is_empty() {
        i64::from(default_utc_offset_secs)
    } else if tz.eq_ignore_ascii_case("z") {
        0
    } else if tz.starts_with('+') || tz.starts_with('-') {
        let sign = if tz.starts_with('-') { -1_i64 } else { 1_i64 };
        let digits = &tz[1..];
        let (oh, om) = if let Some((h, m)) = digits.split_once(':') {
            (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)
        } else if digits.len() == 4 {
            (
                digits[0..2].parse::<i64>().ok()?,
                digits[2..4].parse::<i64>().ok()?,
            )
        } else if digits.len() == 2 {
            (digits.parse::<i64>().ok()?, 0)
        } else {
            return None;
        };
        sign * (oh * 3600 + om * 60)
    } else {
        return None;
    };

    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_OPEN_METEO: &str = include_str!("../tests/fixtures/open_meteo.json");
    const FIXTURE_MET_NORWAY: &str = include_str!("../tests/fixtures/met_norway.json");
    const FIXTURE_KP_OBJECTS: &str = include_str!("../tests/fixtures/noaa_kp_objects.json");
    const FIXTURE_KP_ARRAYS: &str = include_str!("../tests/fixtures/noaa_kp_arrays.json");
    const FIXTURE_GNSS_TLE: &str = include_str!("../tests/fixtures/gnss_gps.tle");

    #[test]
    fn test_round_coord_01() {
        assert!((round_coord_01(39.9334) - 39.93).abs() < 1e-9);
        assert!((round_coord_01(-0.001) - 0.0).abs() < 1e-9);
        assert!(!round_coord_01(-0.001).is_sign_negative());
    }

    #[test]
    fn test_parse_open_meteo_fixture() {
        let fc = parse_open_meteo(FIXTURE_OPEN_METEO, 39.93, 32.86, 1_797_500_000)
            .expect("open_meteo fixture should parse");
        assert_eq!(fc.source, WxSource::OpenMeteo);
        assert_eq!(fc.utc_offset_secs, 10800);
        assert_eq!(fc.hours.len(), 3);

        // 2026-12-17T12:00 at +03:00 -> 2026-12-17T09:00:00Z
        let expected_h0 = parse_timestamp_secs("2026-12-17T09:00:00Z", 0).unwrap();
        assert_eq!(fc.hours[0].time_unix, expected_h0);
        assert_eq!(fc.hours[0].wind_10m_ms, Some(3.5));
        assert_eq!(fc.hours[0].wind_80m_ms, Some(5.1));
        assert_eq!(fc.hours[0].wind_120m_ms, Some(6.0));
        assert_eq!(fc.hours[0].visibility_m, Some(10000.0));
        assert_eq!(fc.hours[1].visibility_m, None);
        assert_eq!(fc.sun_days.len(), 1);
        assert!(fc.sun_days[0].sunrise_unix.is_some());
        assert!(fc.sun_days[0].sunset_unix.is_some());
    }

    #[test]
    fn test_parse_met_norway_fixture() {
        let fc = parse_met_norway(FIXTURE_MET_NORWAY, 39.93, 32.86, 1_797_500_000)
            .expect("met_norway fixture should parse");
        assert_eq!(fc.source, WxSource::MetNorway);
        assert_eq!(fc.hours.len(), 2);
        assert_eq!(fc.hours[0].wind_10m_ms, Some(4.2));
        assert_eq!(fc.hours[0].gust_10m_ms, Some(7.9));
        assert_eq!(fc.hours[0].temp_c, Some(7.4));
        assert_eq!(fc.hours[0].precip_prob_pct, Some(12.0));
        assert_eq!(fc.hours[0].wind_80m_ms, None);
        assert_eq!(fc.hours[0].wind_120m_ms, None);
        assert_eq!(fc.hours[0].visibility_m, None);
        assert_eq!(fc.hours[1].gust_10m_ms, None);
        assert_eq!(fc.hours[1].precip_prob_pct, None);
    }

    #[test]
    fn test_parse_noaa_kp_both_shapes() {
        let obj_pts = parse_kp(FIXTURE_KP_OBJECTS).expect("kp objects should parse");
        let arr_pts = parse_kp(FIXTURE_KP_ARRAYS).expect("kp arrays should parse");
        assert_eq!(obj_pts.len(), 3);
        assert_eq!(arr_pts, obj_pts);
        assert!(obj_pts[0].observed);
        assert!(!obj_pts[1].observed);
        assert!(!obj_pts[2].observed);
        assert!((obj_pts[1].kp - 4.33).abs() < 1e-4);
    }

    #[test]
    fn test_sunrise_offline_ankara() {
        let sun = compute_sun_times(39.93, 32.86, 2026, 12, 17).expect("sun times");
        let sr = sun.sunrise_unix.expect("sunrise");
        let ss = sun.sunset_unix.expect("sunset");
        assert!(sr < ss);
        let dawn = sun.civil_dawn_unix.expect("civil dawn");
        let dusk = sun.civil_dusk_unix.expect("civil dusk");
        assert!(dawn < sr && ss < dusk);
    }

    #[test]
    fn test_gnss_tle_parsing_and_visibility() {
        let sats = parse_tle_text(FIXTURE_GNSS_TLE).expect("GNSS TLE fixture should parse");
        assert_eq!(sats.len(), 3);
        assert!(sats.iter().all(|s| s.constellation == Constellation::Gps));

        assert_eq!(
            classify_constellation("COSMOS 2516 (GLONASS)"),
            Constellation::Glonass
        );
        assert_eq!(
            classify_constellation("GSAT0101 (GALILEO-PFM)"),
            Constellation::Galileo
        );
        assert_eq!(classify_constellation("BEIDOU-3 M1"), Constellation::Beidou);
        assert_eq!(classify_constellation("QZS-1"), Constellation::Other);

        let fixed_time = parse_timestamp_secs("2026-12-17T12:00:00Z", 0).unwrap();
        for sat in &sats {
            let elev = satellite_elevation_deg(sat, 39.93, 32.86, 850.0, fixed_time)
                .expect("elevation should propagate");
            assert!(elev.is_finite());
            assert!((-90.0..=90.0).contains(&elev));
        }

        let c1 = visible_counts(&sats, 39.93, 32.86, 850.0, fixed_time, 10.0);
        let c2 = visible_counts(&sats, 39.93, 32.86, 850.0, fixed_time, 10.0);
        assert_eq!(c1, c2);
        assert!(c1.total <= 3);

        let masked_90 = visible_counts(&sats, 39.93, 32.86, 850.0, fixed_time, 90.0);
        assert_eq!(masked_90.total, 0);
    }

    fn clear_hour() -> WxHour {
        WxHour {
            time_unix: 1_797_500_000,
            wind_10m_ms: Some(3.0),
            wind_80m_ms: Some(4.5),
            wind_120m_ms: Some(6.0),
            gust_10m_ms: Some(5.0),
            wind_dir_deg: Some(180.0),
            precip_prob_pct: Some(10.0),
            precip_mm: Some(0.0),
            temp_c: Some(18.0),
            visibility_m: Some(10_000.0),
            cloud_low_pct: Some(10.0),
            weather_code: Some(0.0),
        }
    }

    #[test]
    fn test_assess_go_caution_nogo_unknown() {
        let limits = WxLimits::teknofest();

        // All clear -> Go
        let go = assess(&clear_hour(), Some(2.0), Some(15), &limits, 60.0);
        assert_eq!(go.level, FlightLevel::Go);
        assert_eq!(go.wind_alt_used_m, Some(80));
        assert!(go.reasons.is_empty());

        // Wind within 80% of 10 m/s (8.5 m/s) -> Caution
        let mut h_caution = clear_hour();
        h_caution.wind_80m_ms = Some(8.5);
        let caution = assess(&h_caution, Some(2.0), Some(15), &limits, 60.0);
        assert_eq!(caution.level, FlightLevel::Caution);
        assert_eq!(caution.reasons.len(), 1);
        assert_eq!(caution.reasons[0].field, WxField::Wind);

        // Gust over 14 m/s -> NoGo
        let mut h_nogo = clear_hour();
        h_nogo.gust_10m_ms = Some(15.0);
        let nogo = assess(&h_nogo, Some(2.0), Some(15), &limits, 60.0);
        assert_eq!(nogo.level, FlightLevel::NoGo);
        assert_eq!(nogo.reasons[0].field, WxField::Gust);

        // Missing visibility (e.g. MET Norway) -> Unknown (never Go)
        let mut h_unknown = clear_hour();
        h_unknown.visibility_m = None;
        let unknown = assess(&h_unknown, Some(2.0), Some(15), &limits, 60.0);
        assert_eq!(unknown.level, FlightLevel::Unknown);
        assert_eq!(unknown.reasons[0].field, WxField::Visibility);
        assert_eq!(unknown.reasons[0].value, None);

        // Missing Kp + high gust -> NoGo wins over Unknown
        let nogo_plus_unknown = assess(&h_nogo, None, Some(15), &limits, 60.0);
        assert_eq!(nogo_plus_unknown.level, FlightLevel::NoGo);
    }

    #[test]
    fn test_assess_altitude_band_selection_and_fallback() {
        let limits = WxLimits::teknofest();
        let mut hour = clear_hour();
        hour.wind_10m_ms = Some(4.0);
        hour.wind_80m_ms = Some(6.0);
        hour.wind_120m_ms = Some(11.0); // over limit at 120m only

        // 20m -> closest is 10m (4.0) -> Go
        let a20 = assess(&hour, Some(2.0), Some(12), &limits, 20.0);
        assert_eq!(a20.wind_alt_used_m, Some(10));
        assert_eq!(a20.level, FlightLevel::Go);

        // 60m -> closest is 80m (6.0) -> Go
        let a60 = assess(&hour, Some(2.0), Some(12), &limits, 60.0);
        assert_eq!(a60.wind_alt_used_m, Some(80));
        assert_eq!(a60.level, FlightLevel::Go);

        // 110m -> closest is 120m (11.0) -> NoGo
        let a110 = assess(&hour, Some(2.0), Some(12), &limits, 110.0);
        assert_eq!(a110.wind_alt_used_m, Some(120));
        assert_eq!(a110.level, FlightLevel::NoGo);

        // When 80m/120m are None (MET Norway), falls back to 10m
        hour.wind_80m_ms = None;
        hour.wind_120m_ms = None;
        let fallback = assess(&hour, Some(2.0), Some(12), &limits, 90.0);
        assert_eq!(fallback.wind_alt_used_m, Some(10));
        assert_eq!(fallback.level, FlightLevel::Go);
    }
}
