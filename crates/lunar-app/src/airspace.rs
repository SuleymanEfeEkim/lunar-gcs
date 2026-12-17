//! Worldwide airspace zones from openAIP daily exports, offline country bbox lookup,
//! compressed disk cache, and point/segment containment checks (information only).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, RwLock};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use lunar_core::mission::geo::{haversine_distance, polygon_contains};
use serde::de::{Deserializer, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{debug, info, warn};

use crate::wx::{HTTP_TIMEOUT, USER_AGENT, current_unix_secs};

/// Required attribution string for openAIP airspace data.
pub const OPENAIP_ATTRIBUTION: &str = "Airspace data © openAIP, CC BY-NC 4.0";

/// Maximum age before a cached country airspace file is refreshed when online (7 days).
pub const AIRSPACE_REFRESH_INTERVAL_SECS: i64 = 7 * 24 * 60 * 60;

/// Default vertical margin (meters) around a flight altitude when filtering airspace layers.
pub const ALTITUDE_MARGIN_M: f64 = 10.0;

const OPENAIP_BASE_URL: &str = "https://s3.openaip.net/openaip-system-exports";
const COUNTRY_BBOX_JSON: &str = include_str!("../assets/country_bbox.json");
const EARTH_DEG_LAT_KM: f64 = 111.32;

/// Errors produced by airspace loading, parsing, or caching.
#[derive(Debug, Error)]
pub enum AirspaceError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("openAIP returned HTTP {status} for {cc}")]
    Status { cc: String, status: u16 },
    #[error("Invalid airspace JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Invalid ISO-2 country code: {0}")]
    InvalidCountryCode(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Background parsing task failed: {0}")]
    Join(String),
}

/// openAIP airspace type classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZoneKind {
    Restricted,
    Danger,
    Prohibited,
    Ctr,
    Tmz,
    Rmz,
    Tma,
    Tra,
    Tsa,
    Fir,
    Uir,
    Adiz,
    Atz,
    Matz,
    Airway,
    Mtr,
    Alert,
    Warning,
    Protected,
    Htz,
    GlidingSector,
    Trp,
    Tiz,
    Tia,
    Mta,
    Cta,
    AccSector,
    AerialSporting,
    LowOverflightRestriction,
    Mrt,
    Tfr,
    VfrSector,
    FisSector,
    Lta,
    Uta,
    Mctr,
    Other(u32),
}

impl ZoneKind {
    /// Maps an openAIP integer `type` code to [`ZoneKind`].
    pub const fn from_openaip_code(code: u32) -> Self {
        match code {
            1 => Self::Restricted,
            2 => Self::Danger,
            3 => Self::Prohibited,
            4 => Self::Ctr,
            5 => Self::Tmz,
            6 => Self::Rmz,
            7 => Self::Tma,
            8 => Self::Tra,
            9 => Self::Tsa,
            10 => Self::Fir,
            11 => Self::Uir,
            12 => Self::Adiz,
            13 => Self::Atz,
            14 => Self::Matz,
            15 => Self::Airway,
            16 => Self::Mtr,
            17 => Self::Alert,
            18 => Self::Warning,
            19 => Self::Protected,
            20 => Self::Htz,
            21 => Self::GlidingSector,
            22 => Self::Trp,
            23 => Self::Tiz,
            24 => Self::Tia,
            25 => Self::Mta,
            26 => Self::Cta,
            27 => Self::AccSector,
            28 => Self::AerialSporting,
            29 => Self::LowOverflightRestriction,
            30 => Self::Mrt,
            31 => Self::Tfr,
            32 => Self::VfrSector,
            33 => Self::FisSector,
            34 => Self::Lta,
            35 => Self::Uta,
            36 => Self::Mctr,
            other => Self::Other(other),
        }
    }

    /// Returns `true` for huge high-altitude / en-route zones dropped for drone operations.
    pub const fn is_dropped_for_drones(&self) -> bool {
        matches!(
            self,
            Self::Fir | Self::Uir | Self::AccSector | Self::Airway | Self::FisSector
        )
    }

    /// Priority rank for airspace warning lists:
    /// Prohibited (0), Restricted (1), Danger/Warning/Alert (2), CTR/ATZ (3), others (4).
    pub const fn sort_priority(&self) -> u8 {
        match self {
            Self::Prohibited => 0,
            Self::Restricted => 1,
            Self::Danger | Self::Warning | Self::Alert => 2,
            Self::Ctr | Self::Atz | Self::Mctr => 3,
            _ => 4,
        }
    }

    /// Short human-readable label.
    pub const fn short_label(&self) -> &'static str {
        match self {
            Self::Restricted => "Restricted",
            Self::Danger => "Danger",
            Self::Prohibited => "Prohibited",
            Self::Ctr => "CTR",
            Self::Tmz => "TMZ",
            Self::Rmz => "RMZ",
            Self::Tma => "TMA",
            Self::Tra => "TRA",
            Self::Tsa => "TSA",
            Self::Fir => "FIR",
            Self::Uir => "UIR",
            Self::Adiz => "ADIZ",
            Self::Atz => "ATZ",
            Self::Matz => "MATZ",
            Self::Airway => "Airway",
            Self::Mtr => "MTR",
            Self::Alert => "Alert",
            Self::Warning => "Warning",
            Self::Protected => "Protected",
            Self::Htz => "HTZ",
            Self::GlidingSector => "Gliding",
            Self::Trp => "TRP",
            Self::Tiz => "TIZ",
            Self::Tia => "TIA",
            Self::Mta => "MTA",
            Self::Cta => "CTA",
            Self::AccSector => "ACC",
            Self::AerialSporting => "Sporting",
            Self::LowOverflightRestriction => "Low Overflight",
            Self::Mrt => "MRT",
            Self::Tfr => "TFR",
            Self::VfrSector => "VFR",
            Self::FisSector => "FIS",
            Self::Lta => "LTA",
            Self::Uta => "UTA",
            Self::Mctr => "MCTR",
            Self::Other(_) => "Other",
        }
    }
}

/// Vertical limit unit in openAIP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LimitUnit {
    Meters,
    Feet,
    FlightLevel,
    Unknown(u8),
}

impl LimitUnit {
    pub const fn from_openaip(code: u8) -> Self {
        match code {
            0 => Self::Meters,
            1 => Self::Feet,
            6 => Self::FlightLevel,
            other => Self::Unknown(other),
        }
    }
}

/// Vertical reference datum in openAIP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReferenceDatum {
    Gnd,
    Msl,
    Std,
    Unknown(u8),
}

impl ReferenceDatum {
    pub const fn from_openaip(code: u8) -> Self {
        match code {
            0 => Self::Gnd,
            1 => Self::Msl,
            2 => Self::Std,
            other => Self::Unknown(other),
        }
    }

    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Gnd => "GND",
            Self::Msl => "MSL",
            Self::Std => "STD",
            Self::Unknown(_) => "?",
        }
    }
}

/// Vertical boundary of an airspace zone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub value: f32,
    pub unit: LimitUnit,
    pub datum: ReferenceDatum,
}

impl Limit {
    /// Converts the vertical limit to approximate meters (`FL * 100 ft`).
    pub fn to_meters_approx(&self) -> f32 {
        match self.unit {
            LimitUnit::Meters => self.value,
            LimitUnit::Feet => self.value * 0.3048,
            LimitUnit::FlightLevel => self.value * 100.0 * 0.3048,
            LimitUnit::Unknown(_) => self.value,
        }
    }

    /// Converts the vertical limit to meters MSL using `ground_msl_m` for `GND` references.
    ///
    /// - `Gnd` → `ground_msl_m + value` (requires finite `ground_msl_m`)
    /// - `Msl` → `value`
    /// - `Std` (including `FlightLevel` × 100 ft) → treated as approximate MSL
    /// - `Feet` → `value * 0.3048`
    /// - Any unknown unit/datum or non-finite value → `None`
    pub fn to_msl_m(&self, ground_msl_m: f64) -> Option<f64> {
        let v = f64::from(self.value);
        if !v.is_finite() {
            return None;
        }
        let meters = match self.unit {
            LimitUnit::Meters => v,
            LimitUnit::Feet => v * 0.3048,
            LimitUnit::FlightLevel => v * 100.0 * 0.3048,
            LimitUnit::Unknown(_) => return None,
        };
        match self.datum {
            ReferenceDatum::Gnd => ground_msl_m.is_finite().then_some(ground_msl_m + meters),
            ReferenceDatum::Msl | ReferenceDatum::Std => Some(meters),
            ReferenceDatum::Unknown(_) => None,
        }
    }

    /// Formats a compact human-readable altitude string (e.g. `"GND"`, `"3500 ft MSL"`, `"FL 100 STD"`).
    pub fn display_string(&self) -> String {
        if self.value == 0.0 && self.datum == ReferenceDatum::Gnd {
            return "GND".to_string();
        }
        let val_str = if (self.value.fract()).abs() < 1e-3 {
            format!("{:.0}", self.value)
        } else {
            format!("{:.1}", self.value)
        };
        match self.unit {
            LimitUnit::Meters => format!("{val_str} m {}", self.datum.as_str()),
            LimitUnit::Feet => format!("{val_str} ft {}", self.datum.as_str()),
            LimitUnit::FlightLevel => format!("FL {val_str} {}", self.datum.as_str()),
            LimitUnit::Unknown(_) => format!("{val_str} {}", self.datum.as_str()),
        }
    }
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display_string())
    }
}

/// Axis-aligned geographic bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BBox {
    pub min_lon: f64,
    pub min_lat: f64,
    pub max_lon: f64,
    pub max_lat: f64,
}

impl BBox {
    /// Returns `true` if `self` overlaps `other`.
    #[inline]
    pub fn intersects(&self, other: &Self) -> bool {
        self.min_lon <= other.max_lon
            && self.max_lon >= other.min_lon
            && self.min_lat <= other.max_lat
            && self.max_lat >= other.min_lat
    }

    /// Returns `true` if `(lat, lon)` lies inside or on the boundary of `self`.
    #[inline]
    pub fn contains_lat_lon(&self, lat: f64, lon: f64) -> bool {
        lon >= self.min_lon && lon <= self.max_lon && lat >= self.min_lat && lat <= self.max_lat
    }
}

/// Reduced airspace zone ready for spatial queries and rendering.
///
/// Outer polygon rings in `polygons` and inner hole rings in `holes` store `(lat, lon)` vertices
/// rounded to 5 decimal places (~1.1 m).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub name: String,
    pub kind: ZoneKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icao_class: Option<u8>,
    #[serde(default)]
    pub country: String,
    pub lower: Limit,
    pub upper: Limit,
    #[serde(default)]
    pub updated_at: String,
    pub polygons: Vec<Vec<(f64, f64)>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Vec<(f64, f64)>>>,
    pub bbox: BBox,
}

impl Zone {
    /// Returns `true` if `(lat, lon)` is inside any outer polygon and not inside any of its holes.
    pub fn contains_point(&self, lat: f64, lon: f64) -> bool {
        if !lat.is_finite() || !lon.is_finite() || !self.bbox.contains_lat_lon(lat, lon) {
            return false;
        }
        for (idx, outer) in self.polygons.iter().enumerate() {
            if polygon_contains(outer, (lat, lon)) {
                let in_hole = self
                    .holes
                    .get(idx)
                    .is_some_and(|hs| hs.iter().any(|h| polygon_contains(h, (lat, lon))));
                if !in_hole {
                    return true;
                }
            }
        }
        false
    }

    /// Returns `true` if the segment from `a = (lat, lon)` to `b = (lat, lon)` enters or crosses `self`.
    pub fn crosses_segment(&self, a: (f64, f64), b: (f64, f64)) -> bool {
        if !a.0.is_finite() || !a.1.is_finite() || !b.0.is_finite() || !b.1.is_finite() {
            return false;
        }
        let seg_box = BBox {
            min_lon: a.1.min(b.1),
            min_lat: a.0.min(b.0),
            max_lon: a.1.max(b.1),
            max_lat: a.0.max(b.0),
        };
        if !self.bbox.intersects(&seg_box) {
            return false;
        }
        if self.contains_point(a.0, a.1) || self.contains_point(b.0, b.1) {
            return true;
        }
        for (idx, outer) in self.polygons.iter().enumerate() {
            if segment_intersects_ring(a, b, outer) {
                return true;
            }
            if let Some(hs) = self.holes.get(idx)
                && hs.iter().any(|h| segment_intersects_ring(a, b, h))
            {
                return true;
            }
        }
        false
    }

    /// Returns `true` if `self`'s vertical extent overlaps `[alt_min_msl - 10 m, alt_max_msl + 10 m]`.
    ///
    /// Unknown limits (`to_msl_m == None`) or non-finite altitudes are kept conservatively (`true`).
    pub fn overlaps_alt_range_msl(
        &self,
        alt_min_msl: f64,
        alt_max_msl: f64,
        ground_msl_m: f64,
    ) -> bool {
        if !alt_min_msl.is_finite() || !alt_max_msl.is_finite() {
            return true;
        }
        let lo = alt_min_msl.min(alt_max_msl);
        let hi = alt_min_msl.max(alt_max_msl);
        let lower_ok = match self.lower.to_msl_m(ground_msl_m) {
            Some(l) => l <= hi + ALTITUDE_MARGIN_M,
            None => true,
        };
        let upper_ok = match self.upper.to_msl_m(ground_msl_m) {
            Some(u) => u >= lo - ALTITUDE_MARGIN_M,
            None => true,
        };
        lower_ok && upper_ok
    }

    /// Returns `true` if `self`'s vertical extent overlaps `alt_msl_m ± 10 m`.
    pub fn overlaps_alt_msl(&self, alt_msl_m: f64, ground_msl_m: f64) -> bool {
        self.overlaps_alt_range_msl(alt_msl_m, alt_msl_m, ground_msl_m)
    }

    /// Returns `true` if the zone's lower limit is strictly above `alt_msl_m + 10 m`.
    /// Returns `false` when the lower limit cannot be converted to MSL.
    pub fn is_above_alt_msl(&self, alt_msl_m: f64, ground_msl_m: f64) -> bool {
        if !alt_msl_m.is_finite() {
            return false;
        }
        self.lower
            .to_msl_m(ground_msl_m)
            .is_some_and(|l| l > alt_msl_m + ALTITUDE_MARGIN_M)
    }
}

#[inline]
fn orient(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.1 - a.1) * (c.0 - a.0) - (b.0 - a.0) * (c.1 - a.1)
}

#[inline]
fn on_segment(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> bool {
    const EPS: f64 = 1e-12;
    p.0 >= a.0.min(b.0) - EPS
        && p.0 <= a.0.max(b.0) + EPS
        && p.1 >= a.1.min(b.1) - EPS
        && p.1 <= a.1.max(b.1) + EPS
}

fn segments_intersect(a1: (f64, f64), a2: (f64, f64), b1: (f64, f64), b2: (f64, f64)) -> bool {
    const EPS: f64 = 1e-12;
    if a1.1.max(a2.1) < b1.1.min(b2.1) - EPS
        || b1.1.max(b2.1) < a1.1.min(a2.1) - EPS
        || a1.0.max(a2.0) < b1.0.min(b2.0) - EPS
        || b1.0.max(b2.0) < a1.0.min(a2.0) - EPS
    {
        return false;
    }
    let o1 = orient(a1, a2, b1);
    let o2 = orient(a1, a2, b2);
    let o3 = orient(b1, b2, a1);
    let o4 = orient(b1, b2, a2);

    if ((o1 > EPS && o2 < -EPS) || (o1 < -EPS && o2 > EPS))
        && ((o3 > EPS && o4 < -EPS) || (o3 < -EPS && o4 > EPS))
    {
        return true;
    }
    if o1.abs() <= EPS && on_segment(a1, a2, b1) {
        return true;
    }
    if o2.abs() <= EPS && on_segment(a1, a2, b2) {
        return true;
    }
    if o3.abs() <= EPS && on_segment(b1, b2, a1) {
        return true;
    }
    if o4.abs() <= EPS && on_segment(b1, b2, a2) {
        return true;
    }
    false
}

fn segment_intersects_ring(a: (f64, f64), b: (f64, f64), ring: &[(f64, f64)]) -> bool {
    if ring.len() < 2 {
        return false;
    }
    for i in 0..ring.len() {
        let p1 = ring[i];
        let p2 = ring[(i + 1) % ring.len()];
        if p1 == p2 {
            continue;
        }
        if segments_intersect(a, b, p1, p2) {
            return true;
        }
    }
    false
}

#[inline]
fn round_coord_5(v: f64) -> f64 {
    let r = (v * 100_000.0).round() / 100_000.0;
    if r == 0.0 { 0.0 } else { r }
}

// --- Zero-Value streaming coordinate deserializer for large openAIP GeoJSON files ---

#[derive(Debug, Clone, Copy)]
struct LonLat(f64, f64);

impl<'de> Deserialize<'de> for LonLat {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct LonLatVisitor;

        impl<'de> Visitor<'de> for LonLatVisitor {
            type Value = LonLat;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a [lon, lat] or [lon, lat, alt] coordinate array")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let lon: f64 = seq
                    .next_element()?
                    .ok_or_else(|| serde::de::Error::invalid_length(0, &self))?;
                let lat: f64 = seq
                    .next_element()?
                    .ok_or_else(|| serde::de::Error::invalid_length(1, &self))?;
                while let Some(serde::de::IgnoredAny) = seq.next_element()? {}
                Ok(LonLat(lon, lat))
            }
        }

        deserializer.deserialize_seq(LonLatVisitor)
    }
}

#[derive(Debug, Deserialize)]
struct RawFeatureCollection {
    #[serde(default)]
    features: Vec<RawFeature>,
}

#[derive(Debug, Deserialize)]
struct RawFeature {
    #[serde(default)]
    properties: Option<RawProperties>,
    #[serde(default)]
    geometry: Option<RawGeometry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawProperties {
    #[serde(default)]
    name: String,
    #[serde(rename = "type", default)]
    kind_code: u32,
    #[serde(default)]
    icao_class: Option<u8>,
    #[serde(default)]
    lower_limit: Option<RawLimit>,
    #[serde(default)]
    upper_limit: Option<RawLimit>,
    #[serde(default)]
    country: String,
    #[serde(default)]
    updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLimit {
    #[serde(default)]
    value: f32,
    #[serde(default)]
    unit: u8,
    #[serde(default)]
    reference_datum: u8,
}

impl From<RawLimit> for Limit {
    fn from(raw: RawLimit) -> Self {
        Self {
            value: if raw.value.is_finite() {
                raw.value
            } else {
                0.0
            },
            unit: LimitUnit::from_openaip(raw.unit),
            datum: ReferenceDatum::from_openaip(raw.reference_datum),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", content = "coordinates")]
enum RawGeometry {
    Polygon(Vec<Vec<LonLat>>),
    MultiPolygon(Vec<Vec<Vec<LonLat>>>),
    #[serde(other)]
    Other,
}

fn convert_ring(ring: Vec<LonLat>) -> Vec<(f64, f64)> {
    ring.into_iter()
        .filter(|p| p.0.is_finite() && p.1.is_finite())
        .map(|p| (round_coord_5(p.1), round_coord_5(p.0)))
        .collect()
}

fn convert_polygon_rings(
    rings: Vec<Vec<LonLat>>,
    out_polygons: &mut Vec<Vec<(f64, f64)>>,
    out_holes: &mut Vec<Vec<Vec<(f64, f64)>>>,
) {
    let mut iter = rings.into_iter();
    let Some(outer_raw) = iter.next() else {
        return;
    };
    let outer = convert_ring(outer_raw);
    if outer.len() < 3 {
        return;
    }
    let holes: Vec<Vec<(f64, f64)>> = iter.map(convert_ring).filter(|h| h.len() >= 3).collect();
    out_polygons.push(outer);
    out_holes.push(holes);
}

fn compute_polygons_bbox(polygons: &[Vec<(f64, f64)>]) -> Option<BBox> {
    let mut min_lon = f64::INFINITY;
    let mut min_lat = f64::INFINITY;
    let mut max_lon = f64::NEG_INFINITY;
    let mut max_lat = f64::NEG_INFINITY;
    let mut any = false;
    for ring in polygons {
        for &(lat, lon) in ring {
            any = true;
            min_lon = min_lon.min(lon);
            min_lat = min_lat.min(lat);
            max_lon = max_lon.max(lon);
            max_lat = max_lat.max(lat);
        }
    }
    any.then_some(BBox {
        min_lon,
        min_lat,
        max_lon,
        max_lat,
    })
}

/// Parses an openAIP GeoJSON export into reduced [`Zone`]s, dropping FIR/UIR/Airway/ACC/FIS zones.
pub fn parse_openaip_geojson(bytes: &[u8], fallback_cc: &str) -> Result<Vec<Zone>, AirspaceError> {
    let fc: RawFeatureCollection = serde_json::from_slice(bytes)?;
    let mut zones = Vec::new();
    let default_limit = Limit {
        value: 0.0,
        unit: LimitUnit::Meters,
        datum: ReferenceDatum::Gnd,
    };

    for feat in fc.features {
        let Some(props) = feat.properties else {
            continue;
        };
        let kind = ZoneKind::from_openaip_code(props.kind_code);
        if kind.is_dropped_for_drones() {
            continue;
        }
        let Some(geom) = feat.geometry else {
            continue;
        };

        let mut polygons = Vec::new();
        let mut holes = Vec::new();
        match geom {
            RawGeometry::Polygon(rings) => {
                convert_polygon_rings(rings, &mut polygons, &mut holes);
            }
            RawGeometry::MultiPolygon(polys) => {
                for rings in polys {
                    convert_polygon_rings(rings, &mut polygons, &mut holes);
                }
            }
            RawGeometry::Other => continue,
        }

        if polygons.is_empty() {
            continue;
        }
        let Some(bbox) = compute_polygons_bbox(&polygons) else {
            continue;
        };

        if holes.iter().all(Vec::is_empty) {
            holes.clear();
        }

        let country = if props.country.trim().is_empty() {
            fallback_cc.to_ascii_uppercase()
        } else {
            props.country.trim().to_ascii_uppercase()
        };

        zones.push(Zone {
            name: props.name,
            kind,
            icao_class: props.icao_class,
            country,
            lower: props.lower_limit.map(Limit::from).unwrap_or(default_limit),
            upper: props.upper_limit.map(Limit::from).unwrap_or(default_limit),
            updated_at: props.updated_at,
            polygons,
            holes,
            bbox,
        });
    }

    Ok(zones)
}

// --- Offline country bounding-box lookup ---

#[derive(Debug, Deserialize)]
struct CountryBboxAsset {
    boxes: Vec<(String, f64, f64, f64, f64)>,
}

#[derive(Debug, Clone)]
struct CountryBox {
    cc: String,
    min_lon: f64,
    min_lat: f64,
    max_lon: f64,
    max_lat: f64,
}

static COUNTRY_BOXES: LazyLock<Vec<CountryBox>> =
    LazyLock::new(
        || match serde_json::from_str::<CountryBboxAsset>(COUNTRY_BBOX_JSON) {
            Ok(asset) => asset
                .boxes
                .into_iter()
                .map(|(cc, min_lon, min_lat, max_lon, max_lat)| CountryBox {
                    cc: cc.to_ascii_lowercase(),
                    min_lon,
                    min_lat,
                    max_lon,
                    max_lat,
                })
                .collect(),
            Err(err) => {
                tracing::error!(error = %err, "Failed to parse embedded country_bbox.json");
                Vec::new()
            }
        },
    );

/// Returns lowercase ISO-2 country codes whose bounding boxes intersect the circle
/// `(lat, lon, radius_km)` (sorted, deduplicated; border areas return neighbouring countries).
pub fn countries_near(lat: f64, lon: f64, radius_km: f64) -> Vec<String> {
    if !lat.is_finite()
        || !lon.is_finite()
        || !radius_km.is_finite()
        || radius_km < 0.0
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
    {
        return Vec::new();
    }

    let radius_m = radius_km * 1000.0;
    let lat_margin = radius_km / EARTH_DEG_LAT_KM + 0.05;
    let mut matches = BTreeSet::new();

    for bx in COUNTRY_BOXES.iter() {
        if lat + lat_margin < bx.min_lat || lat - lat_margin > bx.max_lat {
            continue;
        }
        let clat = lat.clamp(bx.min_lat, bx.max_lat);
        let dist_m = [lon, lon + 360.0, lon - 360.0]
            .into_iter()
            .map(|cand_lon| {
                let clon = cand_lon.clamp(bx.min_lon, bx.max_lon);
                haversine_distance(lat, lon, clat, clon)
            })
            .fold(f64::INFINITY, f64::min);

        if dist_m <= radius_m {
            matches.insert(bx.cc.clone());
        }
    }

    matches.into_iter().collect()
}

// --- Cache & in-memory store ---

/// Serialized per-country cache payload (`~/.lunaruav/airspace/{cc}.json.gz`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedCountryAirspace {
    pub cc: String,
    pub fetched_at_unix: i64,
    #[serde(default)]
    pub no_data: bool,
    pub zones: Vec<Zone>,
}

fn normalize_cc(cc: &str) -> Result<String, AirspaceError> {
    let norm = cc.trim().to_ascii_lowercase();
    if norm.len() == 2 && norm.bytes().all(|b| b.is_ascii_lowercase()) {
        Ok(norm)
    } else {
        Err(AirspaceError::InvalidCountryCode(cc.to_string()))
    }
}

fn read_gz_cache(path: &Path) -> Result<CachedCountryAirspace, AirspaceError> {
    let file = std::fs::File::open(path)?;
    let mut decoder = GzDecoder::new(file);
    let mut json = String::new();
    decoder.read_to_string(&mut json)?;
    Ok(serde_json::from_str(&json)?)
}

fn write_gz_cache(path: &Path, payload: &CachedCountryAirspace) -> Result<(), AirspaceError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec(payload)?;
    let tmp_path = path.with_extension("json.gz.tmp");
    {
        let file = std::fs::File::create(&tmp_path)?;
        let mut encoder = GzEncoder::new(file, Compression::default());
        encoder.write_all(&json)?;
        encoder.finish()?;
    }
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
struct CountryEntry {
    fetched_at_unix: i64,
    no_data: bool,
    zones: Vec<Arc<Zone>>,
}

/// Read-guarded in-memory airspace index supporting zero-copy `&Zone` queries.
#[derive(Debug, Default)]
pub struct AirspaceIndex {
    countries: BTreeMap<String, CountryEntry>,
}

impl AirspaceIndex {
    /// Returns loaded zones whose bounding box overlaps `[min_lon, min_lat, max_lon, max_lat]`.
    pub fn zones_in_bbox(
        &self,
        min_lon: f64,
        min_lat: f64,
        max_lon: f64,
        max_lat: f64,
    ) -> Vec<&Zone> {
        if !min_lon.is_finite()
            || !min_lat.is_finite()
            || !max_lon.is_finite()
            || !max_lat.is_finite()
        {
            return Vec::new();
        }
        let query = BBox {
            min_lon: min_lon.min(max_lon),
            min_lat: min_lat.min(max_lat),
            max_lon: min_lon.max(max_lon),
            max_lat: min_lat.max(max_lat),
        };
        let mut out = Vec::new();
        for entry in self.countries.values() {
            for z in &entry.zones {
                if z.bbox.intersects(&query) {
                    out.push(z.as_ref());
                }
            }
        }
        out
    }

    /// Returns loaded zones containing `(lat, lon)` (bbox prefilter + polygon-with-holes check).
    pub fn zones_at(&self, lat: f64, lon: f64) -> Vec<&Zone> {
        let mut out = Vec::new();
        for entry in self.countries.values() {
            for z in &entry.zones {
                if z.contains_point(lat, lon) {
                    out.push(z.as_ref());
                }
            }
        }
        out
    }

    /// Returns loaded zones containing `(lat, lon)` and overlapping `alt_msl_m ± 10 m`.
    pub fn zones_at_alt(
        &self,
        lat: f64,
        lon: f64,
        alt_msl_m: f64,
        ground_msl_m: f64,
    ) -> Vec<&Zone> {
        let mut out = Vec::new();
        for entry in self.countries.values() {
            for z in &entry.zones {
                if z.contains_point(lat, lon) && z.overlaps_alt_msl(alt_msl_m, ground_msl_m) {
                    out.push(z.as_ref());
                }
            }
        }
        out
    }

    /// Returns loaded zones crossed or entered by the mission leg from `a` to `b` (`(lat, lon)`).
    pub fn zones_crossed(&self, a: (f64, f64), b: (f64, f64)) -> Vec<&Zone> {
        let mut out = Vec::new();
        for entry in self.countries.values() {
            for z in &entry.zones {
                if z.crosses_segment(a, b) {
                    out.push(z.as_ref());
                }
            }
        }
        out
    }

    /// Returns loaded zones crossed by `(a, b)` whose vertical extent overlaps `[alt_a_msl, alt_b_msl] ± 10 m`.
    pub fn zones_crossed_alt(
        &self,
        a: (f64, f64),
        b: (f64, f64),
        alt_a_msl: f64,
        alt_b_msl: f64,
        ground_msl_m: f64,
    ) -> Vec<&Zone> {
        let mut out = Vec::new();
        for entry in self.countries.values() {
            for z in &entry.zones {
                if z.crosses_segment(a, b)
                    && z.overlaps_alt_range_msl(alt_a_msl, alt_b_msl, ground_msl_m)
                {
                    out.push(z.as_ref());
                }
            }
        }
        out
    }

    /// Total number of loaded zones across all countries.
    pub fn total_zones(&self) -> usize {
        self.countries.values().map(|c| c.zones.len()).sum()
    }

    /// Sorted list of country codes currently loaded in memory.
    pub fn loaded_countries(&self) -> Vec<String> {
        self.countries.keys().cloned().collect()
    }

    /// Returns `true` if `cc` is loaded and marked as having no openAIP export (HTTP 403/404).
    pub fn country_has_no_data(&self, cc: &str) -> bool {
        self.countries
            .get(&cc.to_ascii_lowercase())
            .is_some_and(|c| c.no_data)
    }
}

/// Thread-safe, `Arc`-shareable airspace store backed by `~/.lunaruav/airspace/*.json.gz`.
#[derive(Debug, Clone)]
pub struct AirspaceStore {
    inner: Arc<RwLock<AirspaceIndex>>,
    cache_dir: PathBuf,
}

impl Default for AirspaceStore {
    fn default() -> Self {
        Self::new()
    }
}

impl AirspaceStore {
    /// Creates a store backed by the default `~/.lunaruav/airspace` directory.
    pub fn new() -> Self {
        Self::with_cache_dir(lunar_core::paths::lunaruav_home().join("airspace"))
    }

    /// Creates a store backed by an explicit cache directory (for testing).
    pub fn with_cache_dir(cache_dir: PathBuf) -> Self {
        Self {
            inner: Arc::new(RwLock::new(AirspaceIndex::default())),
            cache_dir,
        }
    }

    /// Returns the directory where compressed country caches are stored.
    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Cache file path for a normalized country code.
    pub fn country_cache_path(&self, cc: &str) -> Result<PathBuf, AirspaceError> {
        let norm = normalize_cc(cc)?;
        Ok(self.cache_dir.join(format!("{norm}.json.gz")))
    }

    /// Acquires a read guard to the in-memory [`AirspaceIndex`] for `&Zone` queries.
    pub fn read(&self) -> std::sync::RwLockReadGuard<'_, AirspaceIndex> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Inserts or replaces a country's zones in memory.
    pub fn insert_country(&self, data: CachedCountryAirspace) {
        let cc = data.cc.to_ascii_lowercase();
        let entry = CountryEntry {
            fetched_at_unix: data.fetched_at_unix,
            no_data: data.no_data,
            zones: data.zones.into_iter().map(Arc::new).collect(),
        };
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.countries.insert(cc, entry);
    }

    /// Returns shared `Arc<Zone>` handles overlapping the given bounding box.
    pub fn zones_in_bbox(
        &self,
        min_lon: f64,
        min_lat: f64,
        max_lon: f64,
        max_lat: f64,
    ) -> Vec<Arc<Zone>> {
        if !min_lon.is_finite()
            || !min_lat.is_finite()
            || !max_lon.is_finite()
            || !max_lat.is_finite()
        {
            return Vec::new();
        }
        let query = BBox {
            min_lon: min_lon.min(max_lon),
            min_lat: min_lat.min(max_lat),
            max_lon: min_lon.max(max_lon),
            max_lat: min_lat.max(max_lat),
        };
        let guard = self.read();
        let mut out = Vec::new();
        for entry in guard.countries.values() {
            for z in &entry.zones {
                if z.bbox.intersects(&query) {
                    out.push(Arc::clone(z));
                }
            }
        }
        out
    }

    /// Returns shared `Arc<Zone>` handles containing `(lat, lon)`.
    pub fn zones_at(&self, lat: f64, lon: f64) -> Vec<Arc<Zone>> {
        let guard = self.read();
        let mut out = Vec::new();
        for entry in guard.countries.values() {
            for z in &entry.zones {
                if z.contains_point(lat, lon) {
                    out.push(Arc::clone(z));
                }
            }
        }
        out
    }

    /// Returns shared `Arc<Zone>` handles containing `(lat, lon)` and overlapping `alt_msl_m ± 10 m`.
    pub fn zones_at_alt(
        &self,
        lat: f64,
        lon: f64,
        alt_msl_m: f64,
        ground_msl_m: f64,
    ) -> Vec<Arc<Zone>> {
        let guard = self.read();
        let mut out = Vec::new();
        for entry in guard.countries.values() {
            for z in &entry.zones {
                if z.contains_point(lat, lon) && z.overlaps_alt_msl(alt_msl_m, ground_msl_m) {
                    out.push(Arc::clone(z));
                }
            }
        }
        out
    }

    /// Returns shared `Arc<Zone>` handles crossed by the leg from `a` to `b` (`(lat, lon)`).
    pub fn zones_crossed(&self, a: (f64, f64), b: (f64, f64)) -> Vec<Arc<Zone>> {
        let guard = self.read();
        let mut out = Vec::new();
        for entry in guard.countries.values() {
            for z in &entry.zones {
                if z.crosses_segment(a, b) {
                    out.push(Arc::clone(z));
                }
            }
        }
        out
    }

    /// Returns shared `Arc<Zone>` handles crossed by `(a, b)` and overlapping `[alt_a_msl, alt_b_msl] ± 10 m`.
    pub fn zones_crossed_alt(
        &self,
        a: (f64, f64),
        b: (f64, f64),
        alt_a_msl: f64,
        alt_b_msl: f64,
        ground_msl_m: f64,
    ) -> Vec<Arc<Zone>> {
        let guard = self.read();
        let mut out = Vec::new();
        for entry in guard.countries.values() {
            for z in &entry.zones {
                if z.crosses_segment(a, b)
                    && z.overlaps_alt_range_msl(alt_a_msl, alt_b_msl, ground_msl_m)
                {
                    out.push(Arc::clone(z));
                }
            }
        }
        out
    }

    /// Loads a single country from its disk cache into memory if present.
    pub fn load_cached_country(&self, cc: &str) -> Result<bool, AirspaceError> {
        let path = self.country_cache_path(cc)?;
        if !path.exists() {
            return Ok(false);
        }
        let cached = read_gz_cache(&path)?;
        self.insert_country(cached);
        Ok(true)
    }

    /// Loads all cached `*.json.gz` country files from the cache directory into memory.
    pub fn load_all_cached(&self) -> Result<usize, AirspaceError> {
        if !self.cache_dir.exists() {
            return Ok(0);
        }
        let mut loaded = 0usize;
        for entry in std::fs::read_dir(&self.cache_dir)? {
            let entry = entry?;
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|s| s.to_str())
                && let Some(cc) = name.strip_suffix(".json.gz")
                && normalize_cc(cc).is_ok()
            {
                match read_gz_cache(&path) {
                    Ok(cached) => {
                        self.insert_country(cached);
                        loaded += 1;
                    }
                    Err(err) => {
                        warn!(path = %path.display(), error = %err, "Skipping unreadable airspace cache");
                    }
                }
            }
        }
        Ok(loaded)
    }

    /// Lists cached countries on disk as `(cc, fetched_at_unix, size_bytes)`.
    pub fn cached_countries(&self) -> Vec<(String, i64, u64)> {
        let Ok(entries) = std::fs::read_dir(&self.cache_dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(cc) = name.strip_suffix(".json.gz") else {
                continue;
            };
            let Ok(norm) = normalize_cc(cc) else {
                continue;
            };
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let fetched_at = read_gz_cache(&path).map(|c| c.fetched_at_unix).unwrap_or(0);
            out.push((norm, fetched_at, size_bytes));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Deletes a country's cache file from disk and removes it from memory.
    pub fn delete_country(&self, cc: &str) -> Result<bool, AirspaceError> {
        let norm = normalize_cc(cc)?;
        {
            let mut guard = self
                .inner
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.countries.remove(&norm);
        }
        let path = self.country_cache_path(&norm)?;
        if path.exists() {
            std::fs::remove_file(&path)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn country_fetched_at(&self, cc: &str) -> Option<i64> {
        let guard = self.read();
        guard.countries.get(cc).map(|c| c.fetched_at_unix)
    }
}

/// Sync result for a single country in [`ensure_countries`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CountrySyncStatus {
    UpToDate,
    Downloaded { zones: usize },
    NoData,
    StaleFallback(String),
    Failed(String),
}

/// Per-country outcome returned by [`ensure_countries`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountrySyncOutcome {
    pub cc: String,
    pub status: CountrySyncStatus,
}

/// Ensures every country in `ccs` is loaded into `store`, downloading missing or stale (> 7 days)
/// files from openAIP on background/blocking threads.
///
/// - HTTP 403/404 is treated as "no data for this country" and cached without retrying.
/// - If a refresh fails and a stale cached copy exists, the stale copy is retained.
pub async fn ensure_countries(
    http: &reqwest::Client,
    store: &AirspaceStore,
    ccs: &[String],
    force: bool,
) -> Result<Vec<CountrySyncOutcome>, AirspaceError> {
    let mut normalized = Vec::with_capacity(ccs.len());
    let mut seen = BTreeSet::new();
    for raw_cc in ccs {
        let cc = normalize_cc(raw_cc)?;
        if seen.insert(cc.clone()) {
            normalized.push(cc);
        }
    }

    let now = current_unix_secs();
    let mut outcomes = Vec::with_capacity(normalized.len());

    for cc in normalized {
        let mut has_cached = store.country_fetched_at(&cc).is_some();
        if !has_cached {
            match store.load_cached_country(&cc) {
                Ok(loaded) => has_cached = loaded,
                Err(err) => {
                    warn!(cc = %cc, error = %err, "Failed to read cached airspace file");
                }
            }
        }

        if !force
            && let Some(fetched_at) = store.country_fetched_at(&cc)
            && now.saturating_sub(fetched_at) < AIRSPACE_REFRESH_INTERVAL_SECS
        {
            debug!(cc = %cc, fetched_at, "Airspace cache is fresh");
            outcomes.push(CountrySyncOutcome {
                cc,
                status: CountrySyncStatus::UpToDate,
            });
            continue;
        }

        match download_and_parse_country(http, store, &cc, now).await {
            Ok(status) => outcomes.push(CountrySyncOutcome { cc, status }),
            Err(err) => {
                let msg = err.to_string();
                if has_cached {
                    warn!(cc = %cc, error = %msg, "Airspace refresh failed; keeping stale cache");
                    outcomes.push(CountrySyncOutcome {
                        cc,
                        status: CountrySyncStatus::StaleFallback(msg),
                    });
                } else {
                    warn!(cc = %cc, error = %msg, "Airspace download failed");
                    outcomes.push(CountrySyncOutcome {
                        cc,
                        status: CountrySyncStatus::Failed(msg),
                    });
                }
            }
        }
    }

    Ok(outcomes)
}

async fn download_and_parse_country(
    http: &reqwest::Client,
    store: &AirspaceStore,
    cc: &str,
    now_unix: i64,
) -> Result<CountrySyncStatus, AirspaceError> {
    let url = format!("{OPENAIP_BASE_URL}/{cc}_asp.geojson");
    let resp = http
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .timeout(HTTP_TIMEOUT)
        .send()
        .await?;

    let status_code = resp.status().as_u16();
    if status_code == 403 || status_code == 404 {
        let cache_path = store.country_cache_path(cc)?;
        let payload = CachedCountryAirspace {
            cc: cc.to_string(),
            fetched_at_unix: now_unix,
            no_data: true,
            zones: Vec::new(),
        };
        let payload_clone = payload.clone();
        tokio::task::spawn_blocking(move || write_gz_cache(&cache_path, &payload_clone))
            .await
            .map_err(|e| AirspaceError::Join(e.to_string()))??;
        store.insert_country(payload);
        info!(cc = %cc, status = status_code, "No openAIP export available for country");
        return Ok(CountrySyncStatus::NoData);
    }

    if !resp.status().is_success() {
        return Err(AirspaceError::Status {
            cc: cc.to_string(),
            status: status_code,
        });
    }

    let bytes = resp.bytes().await?;
    let cc_owned = cc.to_string();
    let cache_path = store.country_cache_path(cc)?;

    let payload =
        tokio::task::spawn_blocking(move || -> Result<CachedCountryAirspace, AirspaceError> {
            let zones = parse_openaip_geojson(&bytes, &cc_owned)?;
            let payload = CachedCountryAirspace {
                cc: cc_owned,
                fetched_at_unix: now_unix,
                no_data: false,
                zones,
            };
            write_gz_cache(&cache_path, &payload)?;
            Ok(payload)
        })
        .await
        .map_err(|e| AirspaceError::Join(e.to_string()))??;

    let zone_count = payload.zones.len();
    store.insert_country(payload);
    info!(cc = %cc, zones = zone_count, "Downloaded and cached openAIP airspace");
    Ok(CountrySyncStatus::Downloaded { zones: zone_count })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_OPENAIP: &str = include_str!("../tests/fixtures/openaip_sample.geojson");

    #[test]
    fn test_parse_openaip_fixture_and_drops_enroute_types() {
        let zones = parse_openaip_geojson(FIXTURE_OPENAIP.as_bytes(), "tr")
            .expect("openAIP sample geojson should parse");
        // 5 features in fixture: CTR (keep), Prohibited MultiPolygon (keep), FIR (drop), Airway (drop), Unknown 99 (keep)
        assert_eq!(zones.len(), 3);

        let ctr = &zones[0];
        assert_eq!(ctr.name, "TEST ANKARA CTR");
        assert_eq!(ctr.kind, ZoneKind::Ctr);
        assert_eq!(ctr.icao_class, Some(3));
        assert_eq!(ctr.polygons.len(), 1);
        assert_eq!(ctr.holes.len(), 1);
        assert_eq!(ctr.holes[0].len(), 1);
        assert_eq!(ctr.lower.display_string(), "GND");
        assert_eq!(ctr.upper.display_string(), "3500 ft MSL");
        assert!((ctr.upper.to_meters_approx() - 3500.0 * 0.3048).abs() < 0.01);

        let multi = &zones[1];
        assert_eq!(multi.kind, ZoneKind::Prohibited);
        assert_eq!(multi.polygons.len(), 2);
        assert_eq!(multi.upper.display_string(), "FL 100 STD");
        assert!((multi.upper.to_meters_approx() - 100.0 * 100.0 * 0.3048).abs() < 0.01);

        let custom = &zones[2];
        assert_eq!(custom.kind, ZoneKind::Other(99));
        assert_eq!(custom.lower.display_string(), "50 m GND");
    }

    #[test]
    fn test_point_in_polygon_with_hole_and_multipolygon() {
        let zones = parse_openaip_geojson(FIXTURE_OPENAIP.as_bytes(), "tr").unwrap();
        let store = AirspaceStore::with_cache_dir(std::env::temp_dir().join("lunaruav_asp_unused"));
        store.insert_country(CachedCountryAirspace {
            cc: "tr".to_string(),
            fetched_at_unix: 1_797_500_000,
            no_data: false,
            zones,
        });

        let idx = store.read();
        // Inside CTR outer ring, outside hole: (39.85, 32.60)
        let inside_ctr = idx.zones_at(39.85, 32.60);
        assert_eq!(inside_ctr.len(), 1);
        assert_eq!(inside_ctr[0].name, "TEST ANKARA CTR");

        // Inside CTR hole: (40.00, 32.80) -> excluded!
        assert!(idx.zones_at(40.00, 32.80).is_empty());

        // MultiPolygon first island: (41.05, 28.95)
        let m1 = idx.zones_at(41.05, 28.95);
        assert_eq!(m1.len(), 1);
        assert_eq!(m1[0].name, "TEST PROHIBITED MULTI");

        // Gap between the two islands of MultiPolygon: (41.05, 29.10)
        assert!(idx.zones_at(41.05, 29.10).is_empty());

        // MultiPolygon second island: (41.05, 29.25)
        let m2 = idx.zones_at(41.05, 29.25);
        assert_eq!(m2.len(), 1);
        assert_eq!(m2[0].name, "TEST PROHIBITED MULTI");
    }

    #[test]
    fn test_zones_crossed_and_bbox() {
        let zones = parse_openaip_geojson(FIXTURE_OPENAIP.as_bytes(), "tr").unwrap();
        let store =
            AirspaceStore::with_cache_dir(std::env::temp_dir().join("lunaruav_asp_unused2"));
        store.insert_country(CachedCountryAirspace {
            cc: "tr".to_string(),
            fetched_at_unix: 1_797_500_000,
            no_data: false,
            zones,
        });

        let idx = store.read();
        // Leg crossing right through TEST ANKARA CTR from outside West to outside East
        let crossed = idx.zones_crossed((40.00, 32.40), (40.00, 33.20));
        assert_eq!(crossed.len(), 1);
        assert_eq!(crossed[0].name, "TEST ANKARA CTR");

        // Leg completely inside the CTR hole (doesn't touch solid ring): (39.98, 32.75) -> (40.02, 32.85)
        assert!(idx.zones_crossed((39.98, 32.75), (40.02, 32.85)).is_empty());

        // Leg passing strictly south of all zones
        assert!(idx.zones_crossed((36.00, 30.00), (36.50, 31.00)).is_empty());

        // BBox query around Istanbul MultiPolygon
        let in_box = idx.zones_in_bbox(28.80, 40.95, 29.40, 41.15);
        assert_eq!(in_box.len(), 1);
        assert_eq!(in_box[0].name, "TEST PROHIBITED MULTI");
    }

    #[test]
    fn test_countries_near() {
        // Ankara -> includes "tr"
        let ankara = countries_near(39.93, 32.86, 50.0);
        assert!(ankara.contains(&"tr".to_string()), "got {ankara:?}");

        // TR-GR border near Edirne / Ipsala (40.92, 26.38) -> both "tr" and "gr"
        let border = countries_near(40.92, 26.38, 30.0);
        assert!(
            border.contains(&"tr".to_string()) && border.contains(&"gr".to_string()),
            "got {border:?}"
        );

        // Mid-Atlantic (30.0, -40.0) -> empty
        let ocean = countries_near(30.0, -40.0, 100.0);
        assert!(ocean.is_empty(), "got {ocean:?}");
    }

    #[test]
    fn test_cache_roundtrip_list_and_delete() {
        let dir = std::env::temp_dir().join(format!(
            "lunaruav_airspace_cache_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let store = AirspaceStore::with_cache_dir(dir.clone());
        let zones = parse_openaip_geojson(FIXTURE_OPENAIP.as_bytes(), "tr").unwrap();
        let payload = CachedCountryAirspace {
            cc: "tr".to_string(),
            fetched_at_unix: 1_797_500_000,
            no_data: false,
            zones,
        };
        let path = store.country_cache_path("tr").unwrap();
        write_gz_cache(&path, &payload).unwrap();

        assert_eq!(store.load_all_cached().unwrap(), 1);
        assert_eq!(store.read().total_zones(), 3);

        let listed = store.cached_countries();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].0, "tr");
        assert_eq!(listed[0].1, 1_797_500_000);
        assert!(listed[0].2 > 0);

        assert!(store.delete_country("tr").unwrap());
        assert_eq!(store.read().total_zones(), 0);
        assert!(store.cached_countries().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn make_box_zone(name: &str, kind: ZoneKind, lower: Limit, upper: Limit) -> Zone {
        let poly = vec![(39.8, 32.7), (39.8, 33.0), (40.1, 33.0), (40.1, 32.7)];
        let bbox = BBox {
            min_lon: 32.7,
            min_lat: 39.8,
            max_lon: 33.0,
            max_lat: 40.1,
        };
        Zone {
            name: name.to_string(),
            kind,
            icao_class: None,
            country: "TR".to_string(),
            lower,
            upper,
            updated_at: String::new(),
            polygons: vec![poly],
            holes: Vec::new(),
            bbox,
        }
    }

    #[test]
    fn test_limit_to_msl_m_and_vertical_filtering() {
        let gnd = Limit {
            value: 0.0,
            unit: LimitUnit::Meters,
            datum: ReferenceDatum::Gnd,
        };
        assert_eq!(gnd.to_msl_m(900.0), Some(900.0));
        assert_eq!(gnd.to_msl_m(f64::NAN), None);

        let tma_lower = Limit {
            value: 4500.0,
            unit: LimitUnit::Feet,
            datum: ReferenceDatum::Msl,
        };
        assert!((tma_lower.to_msl_m(900.0).unwrap() - 1371.6).abs() < 0.01);

        let fl245 = Limit {
            value: 245.0,
            unit: LimitUnit::FlightLevel,
            datum: ReferenceDatum::Std,
        };
        assert!((fl245.to_msl_m(900.0).unwrap() - 7467.6).abs() < 0.01);

        let unk_unit = Limit {
            value: 100.0,
            unit: LimitUnit::Unknown(99),
            datum: ReferenceDatum::Msl,
        };
        assert_eq!(unk_unit.to_msl_m(900.0), None);

        let unk_datum = Limit {
            value: 100.0,
            unit: LimitUnit::Feet,
            datum: ReferenceDatum::Unknown(99),
        };
        assert_eq!(unk_datum.to_msl_m(900.0), None);

        let tma = make_box_zone("ANKARA TMA", ZoneKind::Tma, tma_lower, fl245);
        let ctr = make_box_zone(
            "ESENBOGA CTR",
            ZoneKind::Ctr,
            gnd,
            Limit {
                value: 4000.0,
                unit: LimitUnit::Feet,
                datum: ReferenceDatum::Msl,
            },
        );
        let unknown_lim = make_box_zone(
            "UNKNOWN LIMIT ZONE",
            ZoneKind::Restricted,
            unk_unit,
            unk_datum,
        );

        let store =
            AirspaceStore::with_cache_dir(std::env::temp_dir().join("lunaruav_asp_vert_test"));
        store.insert_country(CachedCountryAirspace {
            cc: "tr".to_string(),
            fetched_at_unix: 1_797_500_000,
            no_data: false,
            zones: vec![tma, ctr, unknown_lim],
        });

        // 40 m AGL at 900 m ground -> 940 m MSL: TMA (4500 ft MSL - FL245) excluded, CTR & unknown included.
        let at_40m = store.zones_at_alt(39.95, 32.85, 940.0, 900.0);
        let names_40m: Vec<&str> = at_40m.iter().map(|z| z.name.as_str()).collect();
        assert_eq!(names_40m, vec!["ESENBOGA CTR", "UNKNOWN LIMIT ZONE"]);

        // Above FL245 (7500 m MSL): TMA excluded, CTR excluded, unknown included.
        let above_fl245 = store.zones_at_alt(39.95, 32.85, 7500.0, 900.0);
        let names_high: Vec<&str> = above_fl245.iter().map(|z| z.name.as_str()).collect();
        assert_eq!(names_high, vec!["UNKNOWN LIMIT ZONE"]);

        // Inside TMA (e.g. 2000 m MSL): TMA included, CTR excluded, unknown included.
        let in_tma = store.zones_at_alt(39.95, 32.85, 2000.0, 900.0);
        let names_tma: Vec<&str> = in_tma.iter().map(|z| z.name.as_str()).collect();
        assert_eq!(names_tma, vec!["ANKARA TMA", "UNKNOWN LIMIT ZONE"]);

        // Leg crossing horizontally at 940 -> 960 m MSL: TMA excluded, CTR & unknown included.
        let low_leg = store.zones_crossed_alt((39.95, 32.60), (39.95, 33.10), 940.0, 960.0, 900.0);
        let low_leg_names: Vec<&str> = low_leg.iter().map(|z| z.name.as_str()).collect();
        assert_eq!(low_leg_names, vec!["ESENBOGA CTR", "UNKNOWN LIMIT ZONE"]);

        // Climbing leg from 940 m to 1400 m MSL crosses TMA floor (1371.6 m): all 3 included.
        let climb_leg =
            store.zones_crossed_alt((39.95, 32.60), (39.95, 33.10), 940.0, 1400.0, 900.0);
        assert_eq!(climb_leg.len(), 3);
    }
}
