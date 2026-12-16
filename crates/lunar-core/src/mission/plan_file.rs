//! QGroundControl `.plan` JSON file compatibility (SPEC 2.7 §2).
//!
//! Parses and generates `.plan` files containing `mission`, `geoFence`,
//! and `rallyPoints`. Unknown complex items (e.g. Survey, StructureScan)
//! produce an explicit error listing what is unsupported.

use serde::{Deserialize, Serialize};

use crate::mission::{
    FRAME_GLOBAL, FRAME_GLOBAL_RELATIVE_ALT, MAV_CMD_NAV_FENCE_CIRCLE_EXCLUSION,
    MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION, MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION,
    MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION, MAV_CMD_NAV_RALLY_POINT, MissionItem, MissionType,
};

#[derive(Debug)]
pub enum PlanError {
    Json(serde_json::Error),
    InvalidFileType(String),
    UnsupportedVersion(u32),
    UnsupportedItem(String),
    InvalidData(String),
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::lang::{is_english, pick};
        match self {
            Self::Json(e) => write!(
                f,
                "{}: {e}",
                pick("Geçersiz .plan JSON biçimi", "Invalid .plan JSON format")
            ),
            Self::InvalidFileType(s) => {
                if is_english() {
                    write!(f, "Unsupported file type: '{s}' (expected: 'Plan')")
                } else {
                    write!(f, "Desteklenmeyen dosya türü: '{s}' (beklenen: 'Plan')")
                }
            }
            Self::UnsupportedVersion(v) => {
                write!(
                    f,
                    "{}: {v}",
                    pick("Desteklenmeyen sürüm", "Unsupported version")
                )
            }
            Self::UnsupportedItem(s) => write!(
                f,
                "{}: '{s}'",
                pick(
                    "Desteklenmeyen veya karmaşık görev öğesi",
                    "Unsupported or complex mission item"
                )
            ),
            Self::InvalidData(s) => {
                write!(
                    f,
                    "{}: {s}",
                    pick("Geçersiz görev verisi", "Invalid mission data")
                )
            }
        }
    }
}

impl std::error::Error for PlanError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for PlanError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

fn default_ground_station() -> String {
    "LunarUAV".to_string()
}

fn default_cruise_speed() -> f64 {
    15.0
}

fn default_hover_speed() -> f64 {
    5.0
}

fn default_vehicle_type() -> u32 {
    2 // MAV_TYPE_QUADROTOR / Copter
}

fn default_version_1() -> u32 {
    1
}

fn default_version_2() -> u32 {
    2
}

/// Root structure of a QGroundControl `.plan` file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanFile {
    pub file_type: String,
    pub version: u32,
    #[serde(default = "default_ground_station")]
    pub ground_station: String,
    pub mission: PlanMission,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geo_fence: Option<PlanGeoFence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rally_points: Option<PlanRallyPoints>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanMission {
    #[serde(default = "default_cruise_speed")]
    pub cruise_speed: f64,
    #[serde(default = "default_hover_speed")]
    pub hover_speed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_home_position: Option<[f64; 3]>,
    #[serde(default = "default_vehicle_type")]
    pub vehicle_type: u32,
    #[serde(default = "default_version_2")]
    pub version: u32,
    pub items: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanSimpleItem {
    pub auto_continue: bool,
    pub command: u16,
    #[serde(default)]
    pub do_jump_id: Option<u16>,
    pub frame: u8,
    pub params: Vec<Option<f64>>,
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(rename = "Altitude", default, skip_serializing_if = "Option::is_none")]
    pub altitude: Option<f64>,
    #[serde(
        rename = "AltitudeMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub altitude_mode: Option<u32>,
    #[serde(
        rename = "AMSLAltAboveTerrain",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub amsl_alt_above_terrain: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlanGeoFence {
    #[serde(default)]
    pub circles: Vec<PlanFenceCircle>,
    #[serde(default)]
    pub polygons: Vec<PlanFencePolygon>,
    #[serde(default = "default_version_2")]
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanFenceCircle {
    pub circle: CircleData,
    pub inclusion: bool,
    #[serde(default = "default_version_1")]
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CircleData {
    pub center: [f64; 2],
    pub radius: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanFencePolygon {
    pub inclusion: bool,
    pub polygon: Vec<[f64; 2]>,
    #[serde(default = "default_version_1")]
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlanRallyPoints {
    pub points: Vec<[f64; 3]>,
    #[serde(default = "default_version_2")]
    pub version: u32,
}

impl PlanFile {
    /// Parse a `.plan` JSON string.
    pub fn from_json(json_str: &str) -> Result<Self, PlanError> {
        let plan: Self = serde_json::from_str(json_str)?;
        if plan.file_type != "Plan" {
            return Err(PlanError::InvalidFileType(plan.file_type));
        }
        if plan.version != 1 {
            return Err(PlanError::UnsupportedVersion(plan.version));
        }
        // Verify all items are SimpleItem
        for (idx, item_val) in plan.mission.items.iter().enumerate() {
            let item_type = item_val
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown");
            if item_type != "SimpleItem" {
                return Err(PlanError::UnsupportedItem(if crate::lang::is_english() {
                    format!("Item #{}: '{}' is not supported", idx + 1, item_type)
                } else {
                    format!("Öğe #{}: '{}' desteklenmiyor", idx + 1, item_type)
                }));
            }
        }
        Ok(plan)
    }

    /// Serialize to formatted JSON string.
    pub fn to_json(&self) -> Result<String, PlanError> {
        serde_json::to_string_pretty(self).map_err(PlanError::Json)
    }

    /// Convert this plan into three lists of MissionItems:
    /// (mission items, fence items, rally items).
    #[allow(clippy::type_complexity)]
    pub fn to_mission_items(
        &self,
    ) -> Result<(Vec<MissionItem>, Vec<MissionItem>, Vec<MissionItem>), PlanError> {
        let mut mission_items = Vec::new();

        // If plannedHomePosition is present, add as seq 0
        if let Some([lat, lon, alt]) = self.mission.planned_home_position {
            mission_items.push(MissionItem {
                seq: 0,
                frame: FRAME_GLOBAL,
                command: crate::mission::MAV_CMD_NAV_WAYPOINT,
                current: 0,
                autocontinue: 1,
                param1: 0.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                x: (lat * 1e7).round() as i32,
                y: (lon * 1e7).round() as i32,
                z: alt as f32,
                mission_type: MissionType::Mission as u8,
            });
        }

        // Parse items
        for (idx, item_val) in self.mission.items.iter().enumerate() {
            let simple: PlanSimpleItem = serde_json::from_value(item_val.clone()).map_err(|e| {
                PlanError::InvalidData(if crate::lang::is_english() {
                    format!("Item #{}: {e}", idx + 1)
                } else {
                    format!("Öğe #{}: {e}", idx + 1)
                })
            })?;

            let p =
                |i: usize| -> f32 { simple.params.get(i).copied().flatten().unwrap_or(0.0) as f32 };

            let lat_deg = simple.params.get(4).copied().flatten().unwrap_or(0.0);
            let lon_deg = simple.params.get(5).copied().flatten().unwrap_or(0.0);
            let alt_m = simple
                .params
                .get(6)
                .copied()
                .flatten()
                .or(simple.altitude)
                .unwrap_or(0.0) as f32;

            let seq = (mission_items.len()) as u16;

            mission_items.push(MissionItem {
                seq,
                frame: simple.frame,
                command: simple.command,
                current: 0,
                autocontinue: if simple.auto_continue { 1 } else { 0 },
                param1: p(0),
                param2: p(1),
                param3: p(2),
                param4: p(3),
                x: (lat_deg * 1e7).round() as i32,
                y: (lon_deg * 1e7).round() as i32,
                z: alt_m,
                mission_type: MissionType::Mission as u8,
            });
        }

        // Convert GeoFence items
        let mut fence_items = Vec::new();
        if let Some(fence) = &self.geo_fence {
            for poly in &fence.polygons {
                let cmd = if poly.inclusion {
                    MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION
                } else {
                    MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION
                };
                let count = poly.polygon.len() as f32;
                for &[lat, lon] in &poly.polygon {
                    let seq = fence_items.len() as u16;
                    fence_items.push(MissionItem {
                        seq,
                        frame: FRAME_GLOBAL,
                        command: cmd,
                        current: 0,
                        autocontinue: 1,
                        param1: count,
                        param2: 0.0,
                        param3: 0.0,
                        param4: 0.0,
                        x: (lat * 1e7).round() as i32,
                        y: (lon * 1e7).round() as i32,
                        z: 0.0,
                        mission_type: MissionType::Fence as u8,
                    });
                }
            }

            for circ in &fence.circles {
                let cmd = if circ.inclusion {
                    MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION
                } else {
                    MAV_CMD_NAV_FENCE_CIRCLE_EXCLUSION
                };
                let seq = fence_items.len() as u16;
                fence_items.push(MissionItem {
                    seq,
                    frame: FRAME_GLOBAL,
                    command: cmd,
                    current: 0,
                    autocontinue: 1,
                    param1: circ.circle.radius as f32,
                    param2: 0.0,
                    param3: 0.0,
                    param4: 0.0,
                    x: (circ.circle.center[0] * 1e7).round() as i32,
                    y: (circ.circle.center[1] * 1e7).round() as i32,
                    z: 0.0,
                    mission_type: MissionType::Fence as u8,
                });
            }
        }

        // Convert Rally items
        let mut rally_items = Vec::new();
        if let Some(rally) = &self.rally_points {
            for &[lat, lon, alt] in &rally.points {
                let seq = rally_items.len() as u16;
                rally_items.push(MissionItem {
                    seq,
                    frame: FRAME_GLOBAL_RELATIVE_ALT,
                    command: MAV_CMD_NAV_RALLY_POINT,
                    current: 0,
                    autocontinue: 1,
                    param1: 0.0,
                    param2: 0.0,
                    param3: 0.0,
                    param4: 0.0,
                    x: (lat * 1e7).round() as i32,
                    y: (lon * 1e7).round() as i32,
                    z: alt as f32,
                    mission_type: MissionType::Rally as u8,
                });
            }
        }

        Ok((mission_items, fence_items, rally_items))
    }

    /// Construct a PlanFile from mission items, fence items, and rally items.
    pub fn from_mission_items(
        home_pos: Option<[f64; 3]>,
        items: &[MissionItem],
        fence_items: &[MissionItem],
        rally_items: &[MissionItem],
    ) -> Result<Self, PlanError> {
        let mut plan_items = Vec::new();

        // Filter out seq 0 if it is home waypoint
        let waypoints = if !items.is_empty() && items[0].seq == 0 {
            &items[1..]
        } else {
            items
        };

        for (idx, it) in waypoints.iter().enumerate() {
            let lat = it.lat();
            let lon = it.lon();
            let alt = it.alt() as f64;
            let simple = PlanSimpleItem {
                auto_continue: it.autocontinue != 0,
                command: it.command,
                do_jump_id: Some((idx + 1) as u16),
                frame: it.frame,
                params: vec![
                    Some(it.param1 as f64),
                    Some(it.param2 as f64),
                    Some(it.param3 as f64),
                    Some(it.param4 as f64),
                    Some(lat),
                    Some(lon),
                    Some(alt),
                ],
                item_type: "SimpleItem".to_string(),
                altitude: Some(alt),
                altitude_mode: Some(1),
                amsl_alt_above_terrain: None,
            };
            plan_items.push(serde_json::to_value(simple)?);
        }

        // Reconstruct Geofence
        let mut polygons = Vec::new();
        let mut circles = Vec::new();

        let mut cur_poly_pts = Vec::new();
        let mut cur_poly_inc = true;
        let mut cur_poly_target_count = 0usize;

        for f_it in fence_items {
            if f_it.command == MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION
                || f_it.command == MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION
            {
                let count = f_it.param1.round() as usize;
                let inc = f_it.command == MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION;

                if cur_poly_target_count == 0 {
                    cur_poly_target_count = count;
                    cur_poly_inc = inc;
                }

                cur_poly_pts.push([f_it.lat(), f_it.lon()]);

                if cur_poly_pts.len() == cur_poly_target_count {
                    polygons.push(PlanFencePolygon {
                        inclusion: cur_poly_inc,
                        polygon: std::mem::take(&mut cur_poly_pts),
                        version: 1,
                    });
                    cur_poly_target_count = 0;
                }
            } else if f_it.command == MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION
                || f_it.command == MAV_CMD_NAV_FENCE_CIRCLE_EXCLUSION
            {
                let inc = f_it.command == MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION;
                circles.push(PlanFenceCircle {
                    circle: CircleData {
                        center: [f_it.lat(), f_it.lon()],
                        radius: f_it.param1 as f64,
                    },
                    inclusion: inc,
                    version: 1,
                });
            }
        }

        if !cur_poly_pts.is_empty() {
            polygons.push(PlanFencePolygon {
                inclusion: cur_poly_inc,
                polygon: cur_poly_pts,
                version: 1,
            });
        }

        let geo_fence = if !polygons.is_empty() || !circles.is_empty() {
            Some(PlanGeoFence {
                circles,
                polygons,
                version: 2,
            })
        } else {
            None
        };

        // Reconstruct Rally Points
        let mut rally_points_vec = Vec::new();
        for r_it in rally_items {
            if r_it.command == MAV_CMD_NAV_RALLY_POINT {
                rally_points_vec.push([r_it.lat(), r_it.lon(), r_it.alt() as f64]);
            }
        }

        let rally_points = if !rally_points_vec.is_empty() {
            Some(PlanRallyPoints {
                points: rally_points_vec,
                version: 2,
            })
        } else {
            None
        };

        Ok(Self {
            file_type: "Plan".to_string(),
            version: 1,
            ground_station: default_ground_station(),
            mission: PlanMission {
                cruise_speed: default_cruise_speed(),
                hover_speed: default_hover_speed(),
                planned_home_position: home_pos,
                vehicle_type: default_vehicle_type(),
                version: 2,
                items: plan_items,
            },
            geo_fence,
            rally_points,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_PLAN: &str = r#"{
    "fileType": "Plan",
    "version": 1,
    "groundStation": "QGroundControl",
    "mission": {
        "cruiseSpeed": 15,
        "hoverSpeed": 5,
        "plannedHomePosition": [41.0082, 28.9784, 50.0],
        "vehicleType": 2,
        "version": 2,
        "items": [
            {
                "autoContinue": true,
                "command": 22,
                "doJumpId": 1,
                "frame": 3,
                "params": [0, 0, 0, 0, 41.0082, 28.9784, 25.0],
                "type": "SimpleItem",
                "Altitude": 25.0,
                "AltitudeMode": 1,
                "AMSLAltAboveTerrain": null
            },
            {
                "autoContinue": true,
                "command": 16,
                "doJumpId": 2,
                "frame": 3,
                "params": [0, 0, 0, 0, 41.0100, 28.9800, 30.0],
                "type": "SimpleItem",
                "Altitude": 30.0,
                "AltitudeMode": 1,
                "AMSLAltAboveTerrain": null
            }
        ]
    },
    "geoFence": {
        "circles": [
            {
                "circle": {
                    "center": [41.0082, 28.9784],
                    "radius": 150.0
                },
                "inclusion": true,
                "version": 1
            }
        ],
        "polygons": [
            {
                "inclusion": true,
                "polygon": [
                    [41.0050, 28.9750],
                    [41.0120, 28.9750],
                    [41.0120, 28.9850],
                    [41.0050, 28.9850]
                ],
                "version": 1
            }
        ],
        "version": 2
    },
    "rallyPoints": {
        "points": [
            [41.0090, 28.9790, 40.0]
        ],
        "version": 2
    }
}"#;

    #[test]
    fn test_sample_plan_parse_and_roundtrip() {
        let plan = PlanFile::from_json(SAMPLE_PLAN).expect("failed to parse SAMPLE_PLAN");
        assert_eq!(plan.file_type, "Plan");
        assert_eq!(plan.version, 1);
        assert_eq!(plan.mission.items.len(), 2);

        let (mission_items, fence_items, rally_items) =
            plan.to_mission_items().expect("failed to convert to items");

        // 1 home (seq 0) + 2 waypoints (seq 1, 2)
        assert_eq!(mission_items.len(), 3);
        assert_eq!(mission_items[0].seq, 0);
        assert_eq!(mission_items[1].command, 22); // TAKEOFF
        assert_eq!(mission_items[2].command, 16); // WAYPOINT

        // 4 polygon vertices + 1 circle = 5 fence items
        assert_eq!(fence_items.len(), 5);

        // 1 rally point
        assert_eq!(rally_items.len(), 1);
        assert_eq!(rally_items[0].command, 5100);

        // Roundtrip back to PlanFile
        let reconstructed = PlanFile::from_mission_items(
            plan.mission.planned_home_position,
            &mission_items,
            &fence_items,
            &rally_items,
        )
        .expect("failed to build PlanFile from items");

        let json = reconstructed.to_json().expect("failed to serialize json");
        let reparsed = PlanFile::from_json(&json).expect("failed to reparsed generated json");

        assert_eq!(reparsed.mission.items.len(), 2);
        assert!(reparsed.geo_fence.is_some());
        assert_eq!(reparsed.geo_fence.as_ref().unwrap().circles.len(), 1);
        assert_eq!(reparsed.geo_fence.as_ref().unwrap().polygons.len(), 1);
        assert_eq!(
            reparsed.geo_fence.as_ref().unwrap().polygons[0]
                .polygon
                .len(),
            4
        );
        assert_eq!(reparsed.rally_points.as_ref().unwrap().points.len(), 1);
    }

    #[test]
    fn test_unsupported_complex_item_rejected() {
        let complex_plan = r#"{
            "fileType": "Plan",
            "version": 1,
            "mission": {
                "items": [
                    {
                        "type": "ComplexItem",
                        "complexType": "survey"
                    }
                ]
            }
        }"#;

        let err = PlanFile::from_json(complex_plan);
        assert!(err.is_err());
        match err.unwrap_err() {
            PlanError::UnsupportedItem(msg) => {
                assert!(msg.contains("ComplexItem"));
            }
            other => panic!("expected UnsupportedItem, got {other:?}"),
        }
    }
}
