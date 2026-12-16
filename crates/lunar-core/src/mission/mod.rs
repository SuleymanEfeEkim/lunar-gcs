//! Mission planning engine (SPEC 2.7):
//! Waypoints, geofence, rally points, QGC `.plan` format, and validation.

pub mod geo;
pub mod plan_file;
pub mod protocol;

pub use geo::{estimated_time, haversine_distance, route_distance};
pub use plan_file::{PlanError, PlanFile};
pub use protocol::{MissionClient, MissionError, MissionEvent, MissionProgress};

use serde::{Deserialize, Serialize};

/// MAVLink command IDs supported in mission planning.
pub const MAV_CMD_NAV_WAYPOINT: u16 = 16;
pub const MAV_CMD_NAV_LOITER_TIME: u16 = 19;
pub const MAV_CMD_NAV_RETURN_TO_LAUNCH: u16 = 20;
pub const MAV_CMD_NAV_LAND: u16 = 21;
pub const MAV_CMD_NAV_TAKEOFF: u16 = 22;
pub const MAV_CMD_DO_CHANGE_SPEED: u16 = 178;
pub const MAV_CMD_DO_SET_ROI: u16 = 201;
pub const MAV_CMD_DO_JUMP: u16 = 177;
pub const MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION: u16 = 5001;
pub const MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION: u16 = 5002;
pub const MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION: u16 = 5003;
pub const MAV_CMD_NAV_FENCE_CIRCLE_EXCLUSION: u16 = 5004;
pub const MAV_CMD_NAV_RALLY_POINT: u16 = 5100;

/// Default coordinate frame: MAV_FRAME_GLOBAL_RELATIVE_ALT (3).
pub const FRAME_GLOBAL_RELATIVE_ALT: u8 = 3;
/// Global frame (absolute MSL altitude): MAV_FRAME_GLOBAL (0).
pub const FRAME_GLOBAL: u8 = 0;

/// Type of mission transfer (SPEC 2.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum MissionType {
    Mission = 0,
    Fence = 1,
    Rally = 2,
}

impl MissionType {
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn to_mavlink(self) -> mavlink::dialects::ardupilotmega::MavMissionType {
        match self {
            Self::Mission => {
                mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_MISSION
            }
            Self::Fence => mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_FENCE,
            Self::Rally => mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_RALLY,
        }
    }

    pub fn from_mavlink(t: mavlink::dialects::ardupilotmega::MavMissionType) -> Option<Self> {
        use mavlink::dialects::ardupilotmega::MavMissionType;
        match t {
            MavMissionType::MAV_MISSION_TYPE_MISSION => Some(Self::Mission),
            MavMissionType::MAV_MISSION_TYPE_FENCE => Some(Self::Fence),
            MavMissionType::MAV_MISSION_TYPE_RALLY => Some(Self::Rally),
            _ => None,
        }
    }
}

/// A single mission item matching MAVLink `MISSION_ITEM_INT` (SPEC 2.7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionItem {
    pub seq: u16,
    pub frame: u8,
    pub command: u16,
    pub current: u8,
    pub autocontinue: u8,
    pub param1: f32,
    pub param2: f32,
    pub param3: f32,
    pub param4: f32,
    /// Latitude in degrees * 1e7
    pub x: i32,
    /// Longitude in degrees * 1e7
    pub y: i32,
    /// Altitude in meters (relative or MSL depending on frame)
    pub z: f32,
    #[serde(default)]
    pub mission_type: u8,
}

impl MissionItem {
    pub fn lat(&self) -> f64 {
        (self.x as f64) / 1e7
    }

    pub fn lon(&self) -> f64 {
        (self.y as f64) / 1e7
    }

    pub fn alt(&self) -> f32 {
        self.z
    }

    /// Whether this mission item is located at a geographic coordinate.
    pub fn has_location(&self) -> bool {
        matches!(
            self.command,
            MAV_CMD_NAV_WAYPOINT
                | MAV_CMD_NAV_LOITER_TIME
                | MAV_CMD_NAV_TAKEOFF
                | MAV_CMD_NAV_LAND
                | MAV_CMD_DO_SET_ROI
                | MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION
                | MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION
                | MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION
                | MAV_CMD_NAV_FENCE_CIRCLE_EXCLUSION
                | MAV_CMD_NAV_RALLY_POINT
        ) && (self.x != 0 || self.y != 0)
    }

    /// Hold duration in seconds if this item loiters.
    pub fn hold_time(&self) -> Option<f64> {
        if (self.command == MAV_CMD_NAV_LOITER_TIME || self.command == MAV_CMD_NAV_WAYPOINT)
            && self.param1 > 0.0
        {
            Some(self.param1 as f64)
        } else {
            None
        }
    }

    /// Construct a standard relative-altitude WAYPOINT item.
    pub fn waypoint(seq: u16, lat: f64, lon: f64, alt_m: f32) -> Self {
        Self {
            seq,
            frame: FRAME_GLOBAL_RELATIVE_ALT,
            command: MAV_CMD_NAV_WAYPOINT,
            current: 0,
            autocontinue: 1,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat * 1e7).round() as i32,
            y: (lon * 1e7).round() as i32,
            z: alt_m,
            mission_type: MissionType::Mission as u8,
        }
    }

    /// Construct a relative-altitude TAKEOFF item.
    pub fn takeoff(seq: u16, lat: f64, lon: f64, alt_m: f32) -> Self {
        Self {
            seq,
            frame: FRAME_GLOBAL_RELATIVE_ALT,
            command: MAV_CMD_NAV_TAKEOFF,
            current: 0,
            autocontinue: 1,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat * 1e7).round() as i32,
            y: (lon * 1e7).round() as i32,
            z: alt_m,
            mission_type: MissionType::Mission as u8,
        }
    }

    /// Construct an RTL item.
    pub fn rtl(seq: u16) -> Self {
        Self {
            seq,
            frame: FRAME_GLOBAL,
            command: MAV_CMD_NAV_RETURN_TO_LAUNCH,
            current: 0,
            autocontinue: 1,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: 0,
            y: 0,
            z: 0.0,
            mission_type: MissionType::Mission as u8,
        }
    }

    /// Construct a LAND item.
    pub fn land(seq: u16, lat: f64, lon: f64) -> Self {
        Self {
            seq,
            frame: FRAME_GLOBAL_RELATIVE_ALT,
            command: MAV_CMD_NAV_LAND,
            current: 0,
            autocontinue: 1,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat * 1e7).round() as i32,
            y: (lon * 1e7).round() as i32,
            z: 0.0,
            mission_type: MissionType::Mission as u8,
        }
    }

    /// Construct a LOITER_TIME item.
    pub fn loiter_time(seq: u16, lat: f64, lon: f64, alt_m: f32, time_s: f32) -> Self {
        Self {
            seq,
            frame: FRAME_GLOBAL_RELATIVE_ALT,
            command: MAV_CMD_NAV_LOITER_TIME,
            current: 0,
            autocontinue: 1,
            param1: time_s,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat * 1e7).round() as i32,
            y: (lon * 1e7).round() as i32,
            z: alt_m,
            mission_type: MissionType::Mission as u8,
        }
    }

    /// Convert to MAVLink MISSION_ITEM_INT_DATA.
    pub fn to_mavlink_item_int(
        &self,
        target_system: u8,
        target_component: u8,
    ) -> Result<mavlink::dialects::ardupilotmega::MISSION_ITEM_INT_DATA, MissionError> {
        let frame = match self.frame {
            0 => mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_GLOBAL,
            1 => mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_LOCAL_NED,
            2 => mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_MISSION,
            3 => mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            4 => mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_LOCAL_ENU,
            10 => mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_GLOBAL_TERRAIN_ALT,
            other => {
                return Err(MissionError::InvalidItem(format!(
                    "{}: {other}",
                    crate::lang::pick(
                        "Desteklenmeyen koordinat sistemi (frame)",
                        "Unsupported coordinate frame"
                    )
                )));
            }
        };

        let command = match num_traits_mavcmd(self.command) {
            Some(c) => c,
            None => {
                return Err(MissionError::InvalidItem(format!(
                    "{}: {}",
                    crate::lang::pick("Desteklenmeyen görev komutu", "Unsupported mission command"),
                    self.command
                )));
            }
        };

        let mission_type = match self.mission_type {
            0 => mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_MISSION,
            1 => mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_FENCE,
            2 => mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_RALLY,
            _ => mavlink::dialects::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_MISSION,
        };

        Ok(mavlink::dialects::ardupilotmega::MISSION_ITEM_INT_DATA {
            target_system,
            target_component,
            seq: self.seq,
            frame,
            command,
            current: self.current,
            autocontinue: self.autocontinue,
            param1: self.param1,
            param2: self.param2,
            param3: self.param3,
            param4: self.param4,
            x: self.x,
            y: self.y,
            z: self.z,
            mission_type,
        })
    }

    /// Construct from MAVLink MISSION_ITEM_INT_DATA.
    pub fn from_mavlink_item_int(
        data: &mavlink::dialects::ardupilotmega::MISSION_ITEM_INT_DATA,
    ) -> Self {
        Self {
            seq: data.seq,
            frame: data.frame as u8,
            command: data.command as u16,
            current: data.current,
            autocontinue: data.autocontinue,
            param1: data.param1,
            param2: data.param2,
            param3: data.param3,
            param4: data.param4,
            x: data.x,
            y: data.y,
            z: data.z,
            mission_type: data.mission_type as u8,
        }
    }

    /// Construct from legacy MAVLink MISSION_ITEM_DATA.
    #[allow(deprecated)]
    pub fn from_mavlink_item(data: &mavlink::dialects::ardupilotmega::MISSION_ITEM_DATA) -> Self {
        Self {
            seq: data.seq,
            frame: data.frame as u8,
            command: data.command as u16,
            current: data.current,
            autocontinue: data.autocontinue,
            param1: data.param1,
            param2: data.param2,
            param3: data.param3,
            param4: data.param4,
            x: (data.x as f64 * 1e7).round() as i32,
            y: (data.y as f64 * 1e7).round() as i32,
            z: data.z,
            mission_type: data.mission_type as u8,
        }
    }
}

#[allow(deprecated)]
fn num_traits_mavcmd(cmd: u16) -> Option<mavlink::dialects::ardupilotmega::MavCmd> {
    use mavlink::dialects::ardupilotmega::MavCmd;
    match cmd {
        16 => Some(MavCmd::MAV_CMD_NAV_WAYPOINT),
        19 => Some(MavCmd::MAV_CMD_NAV_LOITER_TIME),
        20 => Some(MavCmd::MAV_CMD_NAV_RETURN_TO_LAUNCH),
        21 => Some(MavCmd::MAV_CMD_NAV_LAND),
        22 => Some(MavCmd::MAV_CMD_NAV_TAKEOFF),
        177 => Some(MavCmd::MAV_CMD_DO_JUMP),
        178 => Some(MavCmd::MAV_CMD_DO_CHANGE_SPEED),
        201 => Some(MavCmd::MAV_CMD_DO_SET_ROI),
        5001 => Some(MavCmd::MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION),
        5002 => Some(MavCmd::MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION),
        5003 => Some(MavCmd::MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION),
        5004 => Some(MavCmd::MAV_CMD_NAV_FENCE_CIRCLE_EXCLUSION),
        5100 => Some(MavCmd::MAV_CMD_NAV_RALLY_POINT),
        _ => None,
    }
}

/// Severity of a mission validation issue (SPEC 2.7 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValidationSeverity {
    Danger,
    Warn,
}

/// An issue identified by pre-upload validation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationIssue {
    pub severity: ValidationSeverity,
    pub message_tr: String,
}

/// Validate a list of mission items before upload (SPEC 2.7 §3).
///
/// Returns validation issues with Turkish descriptions:
/// - Danger: blocks upload (no items, invalid altitude, fence doesn't contain home).
/// - Warn: requires user confirmation (waypoint > 2 km from home, first item not TAKEOFF on ground).
pub fn validate_mission(
    items: &[MissionItem],
    home: Option<(f64, f64)>,
    fence_polygons: &[Vec<(f64, f64)>],
    fence_circles: &[((f64, f64), f64)],
    on_ground: bool,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();

    // 1. Reject empty mission
    if items.is_empty() {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Danger,
            message_tr: crate::lang::pick(
                "Görev boş, en az bir nokta ekleyin.",
                "Mission is empty; add at least one waypoint.",
            )
            .to_string(),
        });
        return issues;
    }

    // 2. Validate altitudes. Seq 0 is the home position, stored as AMSL (e.g. 587 m) — never a
    // flight altitude. The 0 / 120 m limits only make sense for heights above home
    // (relative frames 3/6) or above terrain (10/11); AMSL items (frame 0/5) are not checked here.
    for item in items {
        let height_frame = matches!(item.frame, 3 | 6 | 10 | 11);
        if item.seq != 0 && height_frame && item.has_location() && item.command != MAV_CMD_NAV_LAND
        {
            let alt = item.alt();
            if alt <= 0.0 {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Danger,
                    message_tr: if crate::lang::is_english() {
                        format!(
                            "Altitude cannot be 0 or negative (Waypoint #{}: {:.1} m).",
                            item.seq, alt
                        )
                    } else {
                        format!(
                            "İrtifa 0 veya negatif olamaz (Nokta #{}: {:.1} m).",
                            item.seq, alt
                        )
                    },
                });
            } else if alt > 120.0 {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Danger,
                    message_tr: if crate::lang::is_english() {
                        format!(
                            "Altitude cannot exceed the 120 m limit (Waypoint #{}: {:.1} m).",
                            item.seq, alt
                        )
                    } else {
                        format!(
                            "İrtifa azami yasal sınır olan 120 m üzerinde olamaz (Nokta #{}: {:.1} m).",
                            item.seq, alt
                        )
                    },
                });
            }
        }
    }

    // 3. Distance from home > 2 km check
    if let Some((h_lat, h_lon)) = home {
        for item in items {
            if item.has_location() {
                let dist = geo::haversine_distance(h_lat, h_lon, item.lat(), item.lon());
                if dist > 2000.0 {
                    issues.push(ValidationIssue {
                        severity: ValidationSeverity::Warn,
                        message_tr: if crate::lang::is_english() {
                            format!(
                                "Waypoint #{} is more than 2 km away from Home ({:.0} m).",
                                item.seq, dist
                            )
                        } else {
                            format!(
                                "Nokta #{} kalkış noktasından (Home) 2 km'den daha uzak ({:.0} m).",
                                item.seq, dist
                            )
                        },
                    });
                }
            }
        }
    }

    // 4. First item not TAKEOFF when vehicle is on the ground
    if on_ground {
        // Items list: seq 0 might be home or user items start at seq 1 (or index 0 if user list)
        let first_user_item = items.iter().find(|it| it.seq > 0).unwrap_or(&items[0]);
        if first_user_item.command != MAV_CMD_NAV_TAKEOFF {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Warn,
                message_tr: crate::lang::pick(
                    "Araç yerdeyken ilk görev öğesi kalkış (TAKEOFF) olmalıdır.",
                    "First mission item should be TAKEOFF when the vehicle is on the ground.",
                )
                .to_string(),
            });
        }
    }

    // 5. Fence that does not contain home
    if let Some((h_lat, h_lon)) = home {
        let has_fence = !fence_polygons.is_empty() || !fence_circles.is_empty();
        if has_fence {
            let in_any_poly = fence_polygons
                .iter()
                .any(|poly| geo::polygon_contains(poly, (h_lat, h_lon)));
            let in_any_circle = fence_circles
                .iter()
                .any(|&(center, r)| geo::circle_contains(center, r, (h_lat, h_lon)));

            if !in_any_poly && !in_any_circle {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Danger,
                    message_tr: crate::lang::pick(
                        "Geofence güvenli alanı kalkış noktasını (Home) kapsamıyor.",
                        "Geofence inclusion area does not contain the Home location.",
                    )
                    .to_string(),
                });
            }
        }
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validation_empty_mission() {
        let issues = validate_mission(&[], None, &[], &[], false);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity, ValidationSeverity::Danger);
        assert!(issues[0].message_tr.contains("Görev boş"));
    }

    #[test]
    fn test_validation_altitude_limits() {
        let items = vec![
            MissionItem::waypoint(1, 41.0, 29.0, 0.0),   // <= 0
            MissionItem::waypoint(2, 41.0, 29.0, 125.0), // > 120
            MissionItem::waypoint(3, 41.0, 29.0, 50.0),  // ok
        ];
        let issues = validate_mission(&items, None, &[], &[], false);
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].severity, ValidationSeverity::Danger);
        assert_eq!(issues[1].severity, ValidationSeverity::Danger);
        assert!(issues[0].message_tr.contains("0 veya negatif"));
        assert!(issues[1].message_tr.contains("120 m üzerinde"));
    }

    #[test]
    fn test_validation_ignores_home_amsl_altitude() {
        // Found on SITL: the home item (seq 0, AMSL 587 m) was reported as "over 120 m".
        let mut home_item = MissionItem::waypoint(0, 41.0, 29.0, 587.1);
        home_item.frame = 0; // MAV_FRAME_GLOBAL (AMSL)
        let items = vec![home_item, MissionItem::waypoint(1, 41.0001, 29.0, 30.0)];
        let issues = validate_mission(&items, None, &[], &[], false);
        assert!(
            issues.iter().all(|i| !i.message_tr.contains("120 m")),
            "{issues:?}"
        );
    }

    #[test]
    fn test_validation_far_from_home_and_takeoff_warn() {
        let home = Some((41.0, 29.0));
        let items = vec![
            MissionItem::waypoint(1, 41.03, 29.0, 30.0), // ~3.3 km north -> warn
        ];
        // On ground with first item waypoint -> 2 warnings
        let issues = validate_mission(&items, home, &[], &[], true);
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].severity, ValidationSeverity::Warn);
        assert!(issues[0].message_tr.contains("2 km'den daha uzak"));
        assert_eq!(issues[1].severity, ValidationSeverity::Warn);
        assert!(issues[1].message_tr.contains("ilk görev öğesi kalkış"));
    }

    #[test]
    fn test_validation_fence_excluding_home() {
        let home = Some((41.0, 29.0));
        let fence_poly = vec![vec![
            (41.05, 29.05),
            (41.05, 29.06),
            (41.06, 29.06),
            (41.06, 29.05),
        ]];
        let items = vec![MissionItem::takeoff(1, 41.0, 29.0, 30.0)];

        let issues = validate_mission(&items, home, &fence_poly, &[], false);
        let fence_issue = issues.iter().find(|i| i.message_tr.contains("Geofence"));
        assert!(fence_issue.is_some());
        assert_eq!(fence_issue.unwrap().severity, ValidationSeverity::Danger);
    }
}
