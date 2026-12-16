//! Mission planning domain logic, QGC .plan compatibility, truth comparison,
//! pre-upload validation, and start mission guards (SPEC 2.7, Task 019/026).

use std::sync::{Arc, LazyLock, RwLock, Weak};

use lunar_core::mission::{
    MAV_CMD_DO_CHANGE_SPEED, MAV_CMD_DO_SET_ROI, MAV_CMD_NAV_FENCE_CIRCLE_EXCLUSION,
    MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION, MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION,
    MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION, MAV_CMD_NAV_RALLY_POINT, MissionClient,
    MissionError, MissionItem, MissionType, PlanError, PlanFile, ValidationIssue,
    ValidationSeverity, estimated_time, route_distance, validate_mission,
};
use serde::{Deserialize, Serialize};

/// MAVLink command ID for single photo capture (`MAV_CMD_DO_DIGICAM_CONTROL`).
pub const MAV_CMD_DO_DIGICAM_CONTROL: u16 = 203;

/// MAVLink command ID for gimbal mount angle control (`MAV_CMD_DO_MOUNT_CONTROL`).
pub const MAV_CMD_DO_MOUNT_CONTROL: u16 = 205;

/// MAVLink command ID for distance-based camera triggering (`MAV_CMD_DO_SET_CAM_TRIGG_DIST`).
pub const MAV_CMD_DO_SET_CAM_TRIGG_DIST: u16 = 206;

/// MAVLink frame for non-location mission DO commands (`MAV_FRAME_MISSION`).
const FRAME_MISSION: u8 = 2;

static ACTIVE_MISSION_LOCK: RwLock<Option<Weak<tokio::sync::Mutex<()>>>> = RwLock::new(None);
static FALLBACK_MISSION_LOCK: LazyLock<Arc<tokio::sync::Mutex<()>>> =
    LazyLock::new(|| Arc::new(tokio::sync::Mutex::new(())));

/// Registers the current session's mission lock as active.
pub fn register_active_mission_lock(lock: &Arc<tokio::sync::Mutex<()>>) {
    if let Ok(mut w) = ACTIVE_MISSION_LOCK.write() {
        *w = Some(Arc::downgrade(lock));
    }
}

/// Returns the active session's mission lock, or a shared fallback if none is registered.
pub fn get_active_mission_lock() -> Arc<tokio::sync::Mutex<()>> {
    if let Ok(r) = ACTIVE_MISSION_LOCK.read()
        && let Some(weak) = r.as_ref()
        && let Some(arc) = weak.upgrade()
    {
        return arc;
    }
    Arc::clone(&FALLBACK_MISSION_LOCK)
}

/// A geofence polygon (inclusion or exclusion).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FencePolygon {
    pub id: String,
    pub inclusion: bool,
    pub points: Vec<(f64, f64)>, // (lat, lon)
}

/// A circular geofence boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FenceCircle {
    pub id: String,
    pub inclusion: bool,
    pub center: (f64, f64), // (lat, lon)
    pub radius: f64,        // meters
}

/// An emergency landing / rally point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RallyPoint {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    pub alt: f32,
}

/// In-memory mission draft edited on the Plan page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionDraft {
    pub items: Vec<MissionItem>,
    pub fence_polygons: Vec<FencePolygon>,
    pub fence_circles: Vec<FenceCircle>,
    pub rally_points: Vec<RallyPoint>,
    pub default_altitude: f32,
    pub home_position: Option<[f64; 3]>, // [lat, lon, alt]
}

impl Default for MissionDraft {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            fence_polygons: Vec::new(),
            fence_circles: Vec::new(),
            rally_points: Vec::new(),
            default_altitude: 30.0,
            home_position: None,
        }
    }
}

impl MissionDraft {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a waypoint or takeoff point at the given coordinate.
    /// If empty, the first item is TAKEOFF (22); subsequent items are WAYPOINT (16).
    pub fn add_item(&mut self, lat: f64, lon: f64, alt: Option<f32>) -> u16 {
        let seq = (self.items.len() + 1) as u16;
        let command = if self.items.is_empty() { 22 } else { 16 };
        let altitude = alt.unwrap_or(self.default_altitude);

        let item = MissionItem {
            seq,
            frame: 3, // MAV_FRAME_GLOBAL_RELATIVE_ALT
            command,
            current: 0,
            autocontinue: 1,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat * 1e7).round() as i32,
            y: (lon * 1e7).round() as i32,
            z: altitude,
            mission_type: MissionType::Mission as u8,
        };

        self.items.push(item);
        seq
    }

    /// Update coordinates of an existing item.
    pub fn update_item_coords(&mut self, seq: u16, lat: f64, lon: f64) {
        if let Some(item) = self.items.iter_mut().find(|it| it.seq == seq) {
            item.x = (lat * 1e7).round() as i32;
            item.y = (lon * 1e7).round() as i32;
        }
    }

    /// Update altitude of an existing item.
    pub fn update_item_altitude(&mut self, seq: u16, alt: f32) {
        if let Some(item) = self.items.iter_mut().find(|it| it.seq == seq) {
            item.z = alt;
        }
    }

    /// Update command of an existing item, adjusting frame/location defaults for DO_ vs NAV/ROI commands.
    pub fn update_item_command(&mut self, seq: u16, cmd: u16) {
        let default_alt = self.default_altitude;
        let fallback_coords = self
            .items
            .iter()
            .rev()
            .find(|it| it.seq != seq && (it.x != 0 || it.y != 0))
            .map(|it| (it.x, it.y))
            .or_else(|| {
                self.home_position
                    .map(|[lat, lon, _]| ((lat * 1e7).round() as i32, (lon * 1e7).round() as i32))
            });

        if let Some(item) = self.items.iter_mut().find(|it| it.seq == seq) {
            item.command = cmd;
            match cmd {
                MAV_CMD_DO_DIGICAM_CONTROL
                | MAV_CMD_DO_SET_CAM_TRIGG_DIST
                | MAV_CMD_DO_CHANGE_SPEED
                | lunar_core::mission::MAV_CMD_DO_JUMP => {
                    item.frame = FRAME_MISSION;
                    item.x = 0;
                    item.y = 0;
                    item.z = 0.0;
                }
                MAV_CMD_DO_MOUNT_CONTROL => {
                    item.frame = FRAME_MISSION;
                    item.x = 0;
                    item.y = 0;
                    item.z = 2.0; // MAV_MOUNT_MODE_MAVLINK_TARGETING
                }
                MAV_CMD_DO_SET_ROI => {
                    item.frame = 3; // MAV_FRAME_GLOBAL_RELATIVE_ALT
                    if item.x == 0
                        && item.y == 0
                        && let Some((fx, fy)) = fallback_coords
                    {
                        item.x = fx;
                        item.y = fy;
                    }
                }
                _ => {
                    item.frame = 3; // MAV_FRAME_GLOBAL_RELATIVE_ALT
                    if item.x == 0
                        && item.y == 0
                        && let Some((fx, fy)) = fallback_coords
                    {
                        item.x = fx;
                        item.y = fy;
                    }
                    if item.z <= 0.0 && cmd != lunar_core::mission::MAV_CMD_NAV_LAND {
                        item.z = default_alt;
                    }
                }
            }
        }
    }

    /// Update params 1..=4 of an existing item.
    pub fn update_item_params(&mut self, seq: u16, p1: f32, p2: f32, p3: f32, p4: f32) {
        if let Some(item) = self.items.iter_mut().find(|it| it.seq == seq) {
            item.param1 = p1;
            item.param2 = p2;
            item.param3 = p3;
            item.param4 = p4;
        }
    }

    fn push_do_item(
        &mut self,
        command: u16,
        param1: f32,
        param2: f32,
        param3: f32,
        param4: f32,
        z: f32,
    ) -> u16 {
        let seq = (self.items.len() + 1) as u16;
        self.items.push(MissionItem {
            seq,
            frame: FRAME_MISSION,
            command,
            current: 0,
            autocontinue: 1,
            param1,
            param2,
            param3,
            param4,
            x: 0,
            y: 0,
            z,
            mission_type: MissionType::Mission as u8,
        });
        seq
    }

    /// Append a `DO_DIGICAM_CONTROL` ("Fotoğraf çek") mission item (no map position).
    pub fn add_do_take_photo(&mut self) -> u16 {
        self.push_do_item(MAV_CMD_DO_DIGICAM_CONTROL, 0.0, 0.0, 0.0, 0.0, 0.0)
    }

    /// Append a `DO_SET_CAM_TRIGG_DIST` ("Mesafeyle tetikle") mission item (no map position).
    pub fn add_do_trigger_distance(&mut self, distance_m: f32) -> u16 {
        let d = if distance_m.is_finite() {
            distance_m.max(0.0)
        } else {
            0.0
        };
        self.push_do_item(MAV_CMD_DO_SET_CAM_TRIGG_DIST, d, 0.0, 0.0, 0.0, 0.0)
    }

    /// Append a `DO_MOUNT_CONTROL` ("Gimbal açısı") mission item in MAVLink targeting mode (no map position).
    pub fn add_do_gimbal_angles(&mut self, pitch_deg: f32, yaw_deg: f32) -> u16 {
        let (p, y) = lunar_core::command::clamp_gimbal_angles(pitch_deg, yaw_deg);
        self.push_do_item(MAV_CMD_DO_MOUNT_CONTROL, p, 0.0, y, 0.0, 2.0)
    }

    /// Append a `DO_SET_ROI` ("ROI") mission item with a map coordinate and altitude.
    pub fn add_do_roi(&mut self, lat: f64, lon: f64, alt_m: f32) -> u16 {
        let seq = (self.items.len() + 1) as u16;
        let alt = if alt_m.is_finite() { alt_m } else { 0.0 };
        self.items.push(MissionItem {
            seq,
            frame: 3, // MAV_FRAME_GLOBAL_RELATIVE_ALT
            command: MAV_CMD_DO_SET_ROI,
            current: 0,
            autocontinue: 1,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat * 1e7).round() as i32,
            y: (lon * 1e7).round() as i32,
            z: alt,
            mission_type: MissionType::Mission as u8,
        });
        seq
    }

    /// Remove an item and re-index sequence numbers.
    pub fn remove_item(&mut self, seq: u16) {
        self.items.retain(|it| it.seq != seq);
        for (idx, it) in self.items.iter_mut().enumerate() {
            it.seq = (idx + 1) as u16;
        }
    }

    /// Reorder an item from `from_idx` to `to_idx` and re-index sequences.
    pub fn move_item(&mut self, from_idx: usize, to_idx: usize) {
        if from_idx < self.items.len() && to_idx < self.items.len() && from_idx != to_idx {
            let item = self.items.remove(from_idx);
            self.items.insert(to_idx, item);
            for (idx, it) in self.items.iter_mut().enumerate() {
                it.seq = (idx + 1) as u16;
            }
        }
    }

    /// Appends a generated survey grid to the draft:
    /// `DO_CHANGE_SPEED` (if speed) -> `DO_SET_CAM_TRIGG_DIST(trigger)` (if trigger) ->
    /// `NAV_WAYPOINT` for each point (relative altitude frame) ->
    /// `DO_SET_CAM_TRIGG_DIST(0)` (if trigger).
    pub fn append_survey(
        &mut self,
        result: &crate::survey::SurveyResult,
        altitude_m: f32,
        speed_m_s: Option<f32>,
        trigger_distance_m: Option<f32>,
    ) {
        if result.waypoints.is_empty() {
            return;
        }

        let make_do_cmd = |command: u16, param1: f32, param2: f32, param3: f32| MissionItem {
            seq: 0,
            frame: FRAME_MISSION,
            command,
            current: 0,
            autocontinue: 1,
            param1,
            param2,
            param3,
            param4: 0.0,
            x: 0,
            y: 0,
            z: 0.0,
            mission_type: MissionType::Mission as u8,
        };

        if let Some(speed) = speed_m_s.filter(|s| s.is_finite() && *s > 0.0) {
            // param1=1 (groundspeed), param2=speed m/s, param3=-1 (throttle unchanged)
            self.items
                .push(make_do_cmd(MAV_CMD_DO_CHANGE_SPEED, 1.0, speed, -1.0));
        }

        let valid_trigger = trigger_distance_m.filter(|t| t.is_finite() && *t > 0.0);
        if let Some(trigger) = valid_trigger {
            self.items.push(make_do_cmd(
                MAV_CMD_DO_SET_CAM_TRIGG_DIST,
                trigger,
                0.0,
                0.0,
            ));
        }

        for &(lat, lon) in &result.waypoints {
            self.items
                .push(MissionItem::waypoint(0, lat, lon, altitude_m));
        }

        if valid_trigger.is_some() {
            self.items
                .push(make_do_cmd(MAV_CMD_DO_SET_CAM_TRIGG_DIST, 0.0, 0.0, 0.0));
        }

        for (idx, it) in self.items.iter_mut().enumerate() {
            it.seq = (idx + 1) as u16;
        }
    }

    /// Total route distance in meters.
    pub fn total_distance(&self) -> f64 {
        route_distance(&self.items)
    }

    /// Estimated flight duration in seconds (default cruising speed 5 m/s).
    pub fn estimated_time(&self, speed_ms: f64) -> f64 {
        estimated_time(self.total_distance(), speed_ms, &self.items)
    }

    /// Convert in-memory fences and rally points to MAVLink mission item lists.
    pub fn to_mission_item_lists(&self) -> (Vec<MissionItem>, Vec<MissionItem>, Vec<MissionItem>) {
        let mut fence_items = Vec::new();

        for poly in &self.fence_polygons {
            let cmd = if poly.inclusion {
                MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION
            } else {
                MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION
            };
            let count = poly.points.len() as f32;
            for &(lat, lon) in &poly.points {
                let seq = fence_items.len() as u16;
                fence_items.push(MissionItem {
                    seq,
                    frame: 0, // FRAME_GLOBAL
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

        for circle in &self.fence_circles {
            let cmd = if circle.inclusion {
                MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION
            } else {
                MAV_CMD_NAV_FENCE_CIRCLE_EXCLUSION
            };
            let seq = fence_items.len() as u16;
            fence_items.push(MissionItem {
                seq,
                frame: 0,
                command: cmd,
                current: 0,
                autocontinue: 1,
                param1: circle.radius as f32,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                x: (circle.center.0 * 1e7).round() as i32,
                y: (circle.center.1 * 1e7).round() as i32,
                z: 0.0,
                mission_type: MissionType::Fence as u8,
            });
        }

        let mut rally_items = Vec::new();
        for rp in &self.rally_points {
            let seq = rally_items.len() as u16;
            rally_items.push(MissionItem {
                seq,
                frame: 3, // FRAME_GLOBAL_RELATIVE_ALT
                command: MAV_CMD_NAV_RALLY_POINT,
                current: 0,
                autocontinue: 1,
                param1: 0.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                x: (rp.lat * 1e7).round() as i32,
                y: (rp.lon * 1e7).round() as i32,
                z: rp.alt,
                mission_type: MissionType::Rally as u8,
            });
        }

        (self.items.clone(), fence_items, rally_items)
    }

    /// Construct a `PlanFile` representation for QGC compatibility.
    pub fn to_plan_file(&self) -> Result<PlanFile, PlanError> {
        let (m_items, f_items, r_items) = self.to_mission_item_lists();
        PlanFile::from_mission_items(self.home_position, &m_items, &f_items, &r_items)
    }

    /// Export as formatted QGC `.plan` JSON string.
    pub fn export_plan_json(&self) -> Result<String, PlanError> {
        let plan = self.to_plan_file()?;
        plan.to_json()
    }

    /// Populate draft from a QGC `.plan` JSON string.
    pub fn from_plan_json(json_str: &str) -> Result<Self, PlanError> {
        let plan = PlanFile::from_json(json_str)?;
        let (mission_items, _, _) = plan.to_mission_items()?;

        // Filter out seq 0 if it was planned home, and re-index user items 1..=N
        let user_items: Vec<MissionItem> = mission_items
            .into_iter()
            .filter(|it| it.seq != 0)
            .enumerate()
            .map(|(idx, mut it)| {
                it.seq = (idx + 1) as u16;
                it
            })
            .collect();

        let mut fence_polygons = Vec::new();
        let mut fence_circles = Vec::new();
        if let Some(fence) = &plan.geo_fence {
            for (idx, p) in fence.polygons.iter().enumerate() {
                fence_polygons.push(FencePolygon {
                    id: format!("poly_{idx}"),
                    inclusion: p.inclusion,
                    points: p.polygon.iter().map(|&[lat, lon]| (lat, lon)).collect(),
                });
            }
            for (idx, c) in fence.circles.iter().enumerate() {
                fence_circles.push(FenceCircle {
                    id: format!("circle_{idx}"),
                    inclusion: c.inclusion,
                    center: (c.circle.center[0], c.circle.center[1]),
                    radius: c.circle.radius,
                });
            }
        }

        let mut rally_points = Vec::new();
        if let Some(rally) = &plan.rally_points {
            for (idx, pt) in rally.points.iter().enumerate() {
                rally_points.push(RallyPoint {
                    id: format!("rally_{idx}"),
                    lat: pt[0],
                    lon: pt[1],
                    alt: pt[2] as f32,
                });
            }
        }

        Ok(Self {
            items: user_items,
            fence_polygons,
            fence_circles,
            rally_points,
            default_altitude: 30.0,
            home_position: plan.mission.planned_home_position,
        })
    }
}

/// Helper to serialize draft into JSON string.
pub fn build_plan_json(draft: &MissionDraft) -> Result<String, PlanError> {
    draft.export_plan_json()
}

/// Helper to parse JSON string into `MissionDraft`.
pub fn parse_plan_json(json_str: &str) -> Result<MissionDraft, PlanError> {
    MissionDraft::from_plan_json(json_str)
}

/// Compare two mission item slices for strict truth/equality.
/// Seq 0 (home item) is excluded from both lists.
/// Compares command, frame, lat/lon (1e-7 int), alt (±0.1 m), and params 1-4 (±0.001).
pub fn missions_equal(a: Option<&[MissionItem]>, b: Option<&[MissionItem]>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
        (Some(items_a), Some(items_b)) => {
            let list_a: Vec<&MissionItem> = items_a.iter().filter(|it| it.seq != 0).collect();
            let list_b: Vec<&MissionItem> = items_b.iter().filter(|it| it.seq != 0).collect();

            if list_a.len() != list_b.len() {
                return false;
            }

            for (item_a, item_b) in list_a.iter().zip(list_b.iter()) {
                if item_a.command != item_b.command {
                    return false;
                }
                if item_a.frame != item_b.frame {
                    return false;
                }
                if item_a.x != item_b.x || item_a.y != item_b.y {
                    return false;
                }
                if (item_a.z - item_b.z).abs() > 0.1 {
                    return false;
                }
                if (item_a.param1 - item_b.param1).abs() > 0.001
                    || (item_a.param2 - item_b.param2).abs() > 0.001
                    || (item_a.param3 - item_b.param3).abs() > 0.001
                    || (item_a.param4 - item_b.param4).abs() > 0.001
                {
                    return false;
                }
            }
            true
        }
    }
}

/// User-facing error mapper for `MissionError`.
pub fn map_mission_error(err: &MissionError) -> String {
    match err {
        MissionError::AckError(reason) => {
            if lunar_core::lang::is_english() {
                format!("Vehicle rejected operation: {reason}")
            } else {
                format!("Araç işlemi reddetti: {reason}")
            }
        }
        MissionError::Timeout => lunar_core::lang::pick(
            "Araç yanıt vermedi (zaman aşımı)",
            "Vehicle did not respond (timeout)",
        )
        .to_string(),
        MissionError::NoVehicle => {
            lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string()
        }
        MissionError::LinkClosed => {
            lunar_core::lang::pick("Bağlantı koptu veya kapandı", "Connection lost or closed")
                .to_string()
        }
        MissionError::AlreadyInProgress(t) => {
            if lunar_core::lang::is_english() {
                format!("Mission transfer already in progress ({t:?})")
            } else {
                format!("Görev aktarımı zaten devam ediyor ({t:?})")
            }
        }
        MissionError::InvalidItem(msg) => {
            if lunar_core::lang::is_english() {
                format!("Invalid mission item: {msg}")
            } else {
                format!("Geçersiz görev öğesi: {msg}")
            }
        }
        MissionError::Validation(msg) => msg.clone(),
        MissionError::Link(e) => crate::session::map_link_error(e),
    }
}

/// Validate a `MissionDraft` using core validation rules.
pub fn validate_draft(draft: &MissionDraft, on_ground: bool) -> Vec<ValidationIssue> {
    let home = draft.home_position.map(|[lat, lon, _]| (lat, lon));
    let mut fence_polys: Vec<Vec<(f64, f64)>> = Vec::new();
    for p in &draft.fence_polygons {
        if p.inclusion {
            fence_polys.push(p.points.clone());
        }
    }
    let mut fence_circles: Vec<((f64, f64), f64)> = Vec::new();
    for c in &draft.fence_circles {
        if c.inclusion {
            fence_circles.push((c.center, c.radius));
        }
    }

    validate_mission(&draft.items, home, &fence_polys, &fence_circles, on_ground)
}

/// Outcome of attempting to upload a mission.
#[derive(Debug, Clone, PartialEq)]
pub enum UploadError {
    Danger(Vec<String>),
    NeedConfirmation(Vec<String>),
    Failed(String),
}

/// Perform full validated upload of mission, fence, and rally items to vehicle.
pub async fn upload_draft(
    client: &MissionClient,
    draft: &MissionDraft,
    confirm_far: bool,
    on_ground: bool,
) -> Result<Vec<MissionItem>, UploadError> {
    let issues = validate_draft(draft, on_ground);
    let dangers: Vec<String> = issues
        .iter()
        .filter(|i| i.severity == ValidationSeverity::Danger)
        .map(|i| i.message_tr.clone())
        .collect();
    if !dangers.is_empty() {
        return Err(UploadError::Danger(dangers));
    }

    let warns: Vec<String> = issues
        .iter()
        .filter(|i| i.severity == ValidationSeverity::Warn)
        .map(|i| i.message_tr.clone())
        .collect();
    if !warns.is_empty() && !confirm_far {
        return Err(UploadError::NeedConfirmation(warns));
    }

    let (m_items, f_items, r_items) = draft.to_mission_item_lists();
    let home = draft
        .home_position
        .map(|[lat, lon, alt]| (lat, lon, alt as f32));

    client
        .upload(MissionType::Mission, m_items.clone(), home, confirm_far)
        .await
        .map_err(|e| UploadError::Failed(map_mission_error(&e)))?;

    if !f_items.is_empty() {
        client
            .upload(MissionType::Fence, f_items, home, confirm_far)
            .await
            .map_err(|e| UploadError::Failed(map_mission_error(&e)))?;
    }

    if !r_items.is_empty() {
        client
            .upload(MissionType::Rally, r_items, home, confirm_far)
            .await
            .map_err(|e| UploadError::Failed(map_mission_error(&e)))?;
    }

    Ok(m_items)
}

/// Download raw mission items directly from the connected vehicle.
pub async fn download_vehicle_mission(client: &MissionClient) -> Result<Vec<MissionItem>, String> {
    let lock = get_active_mission_lock();
    let _guard = tokio::time::timeout(std::time::Duration::from_secs(20), lock.lock())
        .await
        .map_err(|_| {
            lunar_core::lang::pick(
                "Görev aktarımı meşgul, tekrar deneyin",
                "Mission transfer busy, try again",
            )
            .to_string()
        })?;
    client
        .download(MissionType::Mission)
        .await
        .map_err(|e| map_mission_error(&e))
}

/// Clear mission items from the connected vehicle.
pub async fn clear_vehicle_mission(client: &MissionClient) -> Result<(), String> {
    let lock = get_active_mission_lock();
    let _guard = tokio::time::timeout(std::time::Duration::from_secs(20), lock.lock())
        .await
        .map_err(|_| {
            lunar_core::lang::pick(
                "Görev aktarımı meşgul, tekrar deneyin",
                "Mission transfer busy, try again",
            )
            .to_string()
        })?;
    client
        .clear(MissionType::Mission)
        .await
        .map_err(|e| map_mission_error(&e))
}

/// Decision state when user presses "Görevi başlat".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartMissionGuard {
    /// Safe to start immediately (draft is empty or matches vehicle mission).
    Ready { vehicle_count: usize },
    /// Draft exists and differs from vehicle mission — caller must choose action.
    Different {
        draft_count: usize,
        vehicle_count: usize,
    },
}

/// Re-downloads the vehicle mission to obtain fresh ground truth.
/// Returns decision or an error refusing to start.
pub async fn start_mission_guard(
    client: &MissionClient,
    draft_items: &[MissionItem],
) -> Result<(StartMissionGuard, Vec<MissionItem>), String> {
    let lock = get_active_mission_lock();
    let _guard = tokio::time::timeout(std::time::Duration::from_secs(20), lock.lock())
        .await
        .map_err(|_| {
            lunar_core::lang::pick(
                "Görev aktarımı meşgul, tekrar deneyin",
                "Mission transfer busy, try again",
            )
            .to_string()
        })?;
    let downloaded = client.download(MissionType::Mission).await.map_err(|_| {
        lunar_core::lang::pick(
            "Araçtaki görev okunamadı, başlatılmadı",
            "Could not read vehicle mission, not started",
        )
        .to_string()
    })?;
    drop(_guard);

    let valid_vehicle_items: Vec<MissionItem> =
        downloaded.into_iter().filter(|it| it.seq != 0).collect();

    if valid_vehicle_items.is_empty() {
        return Err(lunar_core::lang::pick(
            "Araçta görev yok. Önce Plan sayfasından yükleyin.",
            "No mission on vehicle. Upload one from the Plan page first.",
        )
        .to_string());
    }

    let valid_draft_count = draft_items.iter().filter(|it| it.seq != 0).count();

    if valid_draft_count > 0 && !missions_equal(Some(draft_items), Some(&valid_vehicle_items)) {
        Ok((
            StartMissionGuard::Different {
                draft_count: valid_draft_count,
                vehicle_count: valid_vehicle_items.len(),
            },
            valid_vehicle_items,
        ))
    } else {
        Ok((
            StartMissionGuard::Ready {
                vehicle_count: valid_vehicle_items.len(),
            },
            valid_vehicle_items,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
    use lunar_core::link::{LinkConfig, LinkOptions, decode_datagram, encode_v2};
    use mavlink::MavHeader;
    use mavlink::dialects::ardupilotmega::{
        HEARTBEAT_DATA, MISSION_ACK_DATA, MISSION_COUNT_DATA, MISSION_ITEM_INT_DATA, MavAutopilot,
        MavCmd, MavFrame, MavMessage, MavMissionResult, MavMissionType, MavModeFlag, MavState,
        MavType,
    };
    use std::time::Duration;
    use tokio::net::UdpSocket;

    struct TestFakeVehicle {
        socket: UdpSocket,
        gcs_addr: std::net::SocketAddr,
        seq: u8,
    }

    impl TestFakeVehicle {
        async fn new(gcs_addr: std::net::SocketAddr) -> Self {
            let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            Self {
                socket,
                gcs_addr,
                seq: 0,
            }
        }

        async fn send(&mut self, msg: &MavMessage) {
            let header = MavHeader {
                system_id: 1,
                component_id: 1,
                sequence: self.seq,
            };
            self.seq = self.seq.wrapping_add(1);
            let bytes = encode_v2(header, msg).unwrap();
            self.socket.send_to(&bytes, self.gcs_addr).await.unwrap();
        }

        async fn wait_mission_msg(&self, dur: Duration) -> Option<MavMessage> {
            let deadline = tokio::time::Instant::now() + dur;
            let mut buf = vec![0u8; 2048];
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f {
                        match &f.message {
                            MavMessage::MISSION_REQUEST_LIST(_)
                            | MavMessage::MISSION_REQUEST_INT(_)
                            | MavMessage::MISSION_ACK(_)
                            | MavMessage::MISSION_COUNT(_) => return Some(f.message),
                            _ => {}
                        }
                    }
                }
            }
            None
        }
    }

    fn vehicle_heartbeat() -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    async fn setup_test_rig() -> (Connection, TestFakeVehicle, MissionClient) {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = TestFakeVehicle::new(gcs_addr).await;

        let config: LinkConfig = format!("udp:127.0.0.1:{gcs_port}").parse().unwrap();
        let link_opts = LinkOptions::default();
        let conn_opts = ConnectionOptions {
            request_streams: false,
            auto_param_pull: false,
            ..Default::default()
        };

        let mut conn = Connection::open_with(config, link_opts, conn_opts)
            .await
            .unwrap();
        let client = conn.missions();

        vehicle.send(&vehicle_heartbeat()).await;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        loop {
            let ev = tokio::time::timeout_at(deadline, conn.next_event())
                .await
                .expect("timeout waiting for vehicle")
                .expect("link closed");
            if matches!(ev, ConnectionEvent::VehicleConnected(_)) {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;

        (conn, vehicle, client)
    }

    fn make_item(seq: u16, command: u16, x: i32, y: i32, z: f32) -> MissionItem {
        MissionItem {
            seq,
            frame: 3,
            command,
            current: 0,
            autocontinue: 1,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x,
            y,
            z,
            mission_type: MissionType::Mission as u8,
        }
    }

    #[test]
    fn test_missions_equal_identical() {
        let draft = vec![
            make_item(1, 22, 410_000_000, 290_000_000, 20.0),
            make_item(2, 16, 410_100_000, 290_100_000, 30.0),
        ];
        let vehicle = vec![
            make_item(1, 22, 410_000_000, 290_000_000, 20.0),
            make_item(2, 16, 410_100_000, 290_100_000, 30.0),
        ];
        assert!(missions_equal(Some(&draft), Some(&vehicle)));
    }

    #[test]
    fn test_missions_equal_altitude_tolerance() {
        let draft = vec![make_item(1, 16, 410_000_000, 290_000_000, 30.0)];
        let vehicle_close = vec![make_item(1, 16, 410_000_000, 290_000_000, 30.08)];
        let vehicle_diff = vec![make_item(1, 16, 410_000_000, 290_000_000, 30.2)];

        assert!(missions_equal(Some(&draft), Some(&vehicle_close)));
        assert!(!missions_equal(Some(&draft), Some(&vehicle_diff)));
    }

    #[test]
    fn test_missions_equal_order() {
        let p1 = make_item(1, 16, 410_000_000, 290_000_000, 30.0);
        let p2 = make_item(2, 16, 410_500_000, 290_500_000, 40.0);

        let draft = vec![p1.clone(), p2.clone()];
        let reversed = vec![
            make_item(1, 16, p2.x, p2.y, p2.z),
            make_item(2, 16, p1.x, p1.y, p1.z),
        ];

        assert!(!missions_equal(Some(&draft), Some(&reversed)));
    }

    #[test]
    fn test_missions_equal_home_excluded() {
        let home_item = make_item(0, 16, 409_990_000, 289_990_000, 0.0);
        let p1 = make_item(1, 16, 410_000_000, 290_000_000, 30.0);
        let p2 = make_item(2, 16, 410_100_000, 290_100_000, 40.0);

        let draft = vec![p1.clone(), p2.clone()];
        let on_vehicle = vec![home_item, p1, p2];

        assert!(missions_equal(Some(&draft), Some(&on_vehicle)));
        assert!(missions_equal(Some(&on_vehicle), Some(&draft)));
    }

    #[test]
    fn test_plan_json_roundtrip() {
        let sample_plan = r#"{
            "fileType": "Plan",
            "version": 1,
            "groundStation": "QGroundControl",
            "mission": {
                "cruiseSpeed": 15,
                "hoverSpeed": 5,
                "plannedHomePosition": [41.0, 29.0, 100.0],
                "vehicleType": 2,
                "version": 2,
                "items": [
                    {
                        "autoContinue": true,
                        "command": 16,
                        "frame": 3,
                        "params": [0, 0, 0, null, 41.001, 29.001, 30.0],
                        "type": "SimpleItem",
                        "Altitude": 30.0
                    }
                ]
            },
            "geoFence": {
                "circles": [],
                "polygons": [],
                "version": 1
            },
            "rallyPoints": {
                "points": [[41.002, 29.002, 100.0]],
                "version": 1
            }
        }"#;

        let draft = parse_plan_json(sample_plan).expect("parse_plan_json failed");
        assert_eq!(draft.items.len(), 1);
        assert_eq!(draft.items[0].command, 16);
        assert_eq!(draft.items[0].z, 30.0);
        assert_eq!(draft.rally_points.len(), 1);
        assert_eq!(draft.home_position, Some([41.0, 29.0, 100.0]));

        let exported = build_plan_json(&draft).expect("build_plan_json failed");
        let reparsed = parse_plan_json(&exported).expect("reparse failed");
        assert_eq!(reparsed.items.len(), 1);
        assert_eq!(reparsed.items[0].command, 16);
        assert_eq!(reparsed.rally_points.len(), 1);
    }

    #[test]
    fn test_plan_json_unsupported_complex_item() {
        let complex_plan = r#"{
            "fileType": "Plan",
            "version": 1,
            "groundStation": "QGroundControl",
            "mission": {
                "items": [
                    {
                        "type": "ComplexItem",
                        "complexType": "survey"
                    }
                ]
            }
        }"#;

        let res = parse_plan_json(complex_plan);
        assert!(res.is_err());
        let err_str = res.unwrap_err().to_string();
        assert!(
            err_str.contains("desteklenmiyor") || err_str.contains("ComplexItem"),
            "got {err_str}"
        );
    }

    #[test]
    fn test_validate_draft_danger_and_warn() {
        let mut draft = MissionDraft::new();
        // Empty mission -> danger
        let issues = validate_draft(&draft, false);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity, ValidationSeverity::Danger);

        // Add invalid altitude items
        draft.add_item(41.0, 29.0, Some(0.0)); // altitude 0 -> danger
        draft.add_item(41.0, 29.0, Some(150.0)); // altitude 150 -> danger
        let issues = validate_draft(&draft, false);
        let danger_count = issues
            .iter()
            .filter(|i| i.severity == ValidationSeverity::Danger)
            .count();
        assert_eq!(danger_count, 2);

        // Far distance warning
        let mut valid_draft = MissionDraft::new();
        valid_draft.home_position = Some([41.0, 29.0, 10.0]);
        valid_draft.add_item(41.05, 29.0, Some(30.0)); // ~5.5 km north -> warn
        let issues = validate_draft(&valid_draft, false);
        let warn_issues: Vec<_> = issues
            .iter()
            .filter(|i| i.severity == ValidationSeverity::Warn)
            .collect();
        assert!(!warn_issues.is_empty());
        assert!(warn_issues[0].message_tr.contains("2 km'den daha uzak"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_start_mission_guard_refuses_when_empty() {
        let (mut conn, mut vehicle, client) = setup_test_rig().await;
        let pump = tokio::spawn(async move { while let Some(_ev) = conn.next_event().await {} });

        let guard_task = tokio::spawn(async move { start_mission_guard(&client, &[]).await });

        let req = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(req, Some(MavMessage::MISSION_REQUEST_LIST(_))));

        vehicle
            .send(&MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
                target_system: 255,
                target_component: 190,
                count: 0,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
                opaque_id: 0,
            }))
            .await;

        let res = guard_task.await.unwrap();
        assert_eq!(
            res,
            Err("Araçta görev yok. Önce Plan sayfasından yükleyin.".to_string())
        );
        pump.abort();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_start_mission_guard_refuses_on_download_error() {
        let (mut conn, mut vehicle, client) = setup_test_rig().await;
        let pump = tokio::spawn(async move { while let Some(_ev) = conn.next_event().await {} });

        let guard_task = tokio::spawn(async move { start_mission_guard(&client, &[]).await });

        let req = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(req, Some(MavMessage::MISSION_REQUEST_LIST(_))));

        vehicle
            .send(&MavMessage::MISSION_ACK(MISSION_ACK_DATA {
                target_system: 255,
                target_component: 190,
                mavtype: MavMissionResult::MAV_MISSION_ERROR,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
                opaque_id: 0,
            }))
            .await;

        let res = guard_task.await.unwrap();
        assert_eq!(
            res,
            Err("Araçtaki görev okunamadı, başlatılmadı".to_string())
        );
        pump.abort();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_start_mission_guard_detects_difference() {
        let (mut conn, mut vehicle, client) = setup_test_rig().await;
        let pump = tokio::spawn(async move { while let Some(_ev) = conn.next_event().await {} });

        let draft = vec![make_item(1, 16, 410_100_000, 290_100_000, 40.0)];
        let guard_task = tokio::spawn(async move { start_mission_guard(&client, &draft).await });

        let req = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(req, Some(MavMessage::MISSION_REQUEST_LIST(_))));

        vehicle
            .send(&MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
                target_system: 255,
                target_component: 190,
                count: 2,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
                opaque_id: 0,
            }))
            .await;

        let req0 = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(req0, Some(MavMessage::MISSION_REQUEST_INT(r)) if r.seq == 0));

        vehicle
            .send(&MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
                target_system: 255,
                target_component: 190,
                seq: 0,
                frame: MavFrame::MAV_FRAME_GLOBAL,
                command: MavCmd::MAV_CMD_NAV_WAYPOINT,
                current: 0,
                autocontinue: 1,
                param1: 0.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                x: 410_000_000,
                y: 290_000_000,
                z: 0.0,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
            }))
            .await;

        let req1 = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(req1, Some(MavMessage::MISSION_REQUEST_INT(r)) if r.seq == 1));

        vehicle
            .send(&MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
                target_system: 255,
                target_component: 190,
                seq: 1,
                frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
                command: MavCmd::MAV_CMD_NAV_WAYPOINT,
                current: 0,
                autocontinue: 1,
                param1: 0.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                x: 410_000_000,
                y: 290_000_000,
                z: 20.0,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
            }))
            .await;

        let ack = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(ack, Some(MavMessage::MISSION_ACK(_))));

        let res = guard_task.await.unwrap();
        assert!(res.is_ok());
        let (guard, _items) = res.unwrap();
        assert_eq!(
            guard,
            StartMissionGuard::Different {
                draft_count: 1,
                vehicle_count: 1
            }
        );
        pump.abort();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_start_mission_guard_ready_when_identical() {
        let (mut conn, mut vehicle, client) = setup_test_rig().await;
        let pump = tokio::spawn(async move { while let Some(_ev) = conn.next_event().await {} });

        let item = make_item(1, 16, 410_000_000, 290_000_000, 20.0);
        let draft = vec![item];
        let guard_task = tokio::spawn(async move { start_mission_guard(&client, &draft).await });

        let req = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(req, Some(MavMessage::MISSION_REQUEST_LIST(_))));

        vehicle
            .send(&MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
                target_system: 255,
                target_component: 190,
                count: 2,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
                opaque_id: 0,
            }))
            .await;

        let req0 = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(req0, Some(MavMessage::MISSION_REQUEST_INT(r)) if r.seq == 0));

        vehicle
            .send(&MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
                target_system: 255,
                target_component: 190,
                seq: 0,
                frame: MavFrame::MAV_FRAME_GLOBAL,
                command: MavCmd::MAV_CMD_NAV_WAYPOINT,
                current: 0,
                autocontinue: 1,
                param1: 0.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                x: 410_000_000,
                y: 290_000_000,
                z: 0.0,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
            }))
            .await;

        let req1 = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(req1, Some(MavMessage::MISSION_REQUEST_INT(r)) if r.seq == 1));

        vehicle
            .send(&MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
                target_system: 255,
                target_component: 190,
                seq: 1,
                frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
                command: MavCmd::MAV_CMD_NAV_WAYPOINT,
                current: 0,
                autocontinue: 1,
                param1: 0.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                x: 410_000_000,
                y: 290_000_000,
                z: 20.0,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
            }))
            .await;

        let ack = vehicle.wait_mission_msg(Duration::from_millis(500)).await;
        assert!(matches!(ack, Some(MavMessage::MISSION_ACK(_))));

        let res = guard_task.await.unwrap();
        assert!(res.is_ok());
        let (guard, _items) = res.unwrap();
        assert_eq!(guard, StartMissionGuard::Ready { vehicle_count: 1 });
        pump.abort();
    }

    #[test]
    fn test_append_survey_items_and_plan_roundtrip() {
        let mut draft = MissionDraft::new();
        draft.home_position = Some([41.0, 29.0, 10.0]);
        draft.add_item(41.0, 29.0, Some(25.0)); // seq 1: TAKEOFF

        let survey = crate::survey::SurveyResult {
            waypoints: vec![
                (41.0001, 29.0001),
                (41.0002, 29.0001),
                (41.0002, 29.0002),
                (41.0001, 29.0002),
            ],
            line_count: 2,
            total_length_m: 30.0,
            est_time_s: Some(5.0),
            photo_count: Some(3),
            gsd_cm_px: None,
            spacing_m: 10.0,
            trigger_distance_m: Some(15.0),
        };

        draft.append_survey(&survey, 40.0, Some(6.0), survey.trigger_distance_m);

        // Expected: TAKEOFF(1), DO_CHANGE_SPEED(2), DO_SET_CAM_TRIGG_DIST(3),
        // 4x NAV_WAYPOINT(4..=7), DO_SET_CAM_TRIGG_DIST 0(8)
        assert_eq!(draft.items.len(), 8);
        for (i, item) in draft.items.iter().enumerate() {
            assert_eq!(item.seq, (i + 1) as u16);
        }
        assert_eq!(draft.items[0].command, 22);
        assert_eq!(draft.items[1].command, 178);
        assert!((draft.items[1].param2 - 6.0).abs() < 1e-4);
        assert_eq!(draft.items[2].command, MAV_CMD_DO_SET_CAM_TRIGG_DIST);
        assert!((draft.items[2].param1 - 15.0).abs() < 1e-4);
        for item in &draft.items[3..7] {
            assert_eq!(item.command, 16);
            assert_eq!(item.frame, lunar_core::mission::FRAME_GLOBAL_RELATIVE_ALT);
            assert!((item.z - 40.0).abs() < 1e-4);
        }
        assert_eq!(draft.items[7].command, MAV_CMD_DO_SET_CAM_TRIGG_DIST);
        assert!((draft.items[7].param1 - 0.0).abs() < 1e-4);

        // .plan JSON roundtrip preserves all survey items
        let json = build_plan_json(&draft).expect("build_plan_json");
        let reparsed = parse_plan_json(&json).expect("parse_plan_json");
        assert_eq!(reparsed.items.len(), 8);
        assert_eq!(reparsed.items[2].command, MAV_CMD_DO_SET_CAM_TRIGG_DIST);
        assert_eq!(reparsed.items[7].command, MAV_CMD_DO_SET_CAM_TRIGG_DIST);
    }

    #[test]
    fn test_append_survey_without_speed_or_trigger() {
        let mut draft = MissionDraft::new();
        let survey = crate::survey::SurveyResult {
            waypoints: vec![(41.0001, 29.0001), (41.0002, 29.0001)],
            line_count: 1,
            total_length_m: 11.1,
            est_time_s: None,
            photo_count: None,
            gsd_cm_px: None,
            spacing_m: 20.0,
            trigger_distance_m: None,
        };
        draft.append_survey(&survey, 35.0, None, None);
        assert_eq!(draft.items.len(), 2);
        assert_eq!(draft.items[0].command, 16);
        assert_eq!(draft.items[1].command, 16);
        assert_eq!(draft.items[0].seq, 1);
        assert_eq!(draft.items[1].seq, 2);
    }

    #[test]
    fn test_camera_gimbal_roi_draft_helpers_and_plan_roundtrip() {
        let mut draft = MissionDraft::new();
        draft.home_position = Some([41.0, 29.0, 10.0]);
        let photo_seq = draft.add_do_take_photo();
        let trigg_seq = draft.add_do_trigger_distance(20.0);
        let gimbal_seq = draft.add_do_gimbal_angles(-45.0, 30.0);
        let roi_seq = draft.add_do_roi(41.001, 29.002, 25.0);

        assert_eq!(photo_seq, 1);
        assert_eq!(trigg_seq, 2);
        assert_eq!(gimbal_seq, 3);
        assert_eq!(roi_seq, 4);

        let photo = &draft.items[0];
        assert_eq!(photo.command, MAV_CMD_DO_DIGICAM_CONTROL);
        assert_eq!(photo.frame, FRAME_MISSION);
        assert_eq!((photo.x, photo.y), (0, 0));

        let trigg = &draft.items[1];
        assert_eq!(trigg.command, MAV_CMD_DO_SET_CAM_TRIGG_DIST);
        assert_eq!(trigg.frame, FRAME_MISSION);
        assert!((trigg.param1 - 20.0).abs() < 1e-6);

        let gimbal = &draft.items[2];
        assert_eq!(gimbal.command, MAV_CMD_DO_MOUNT_CONTROL);
        assert_eq!(gimbal.frame, FRAME_MISSION);
        assert!((gimbal.param1 - (-45.0)).abs() < 1e-6);
        assert!((gimbal.param3 - 30.0).abs() < 1e-6);
        assert!((gimbal.z - 2.0).abs() < 1e-6);

        let roi = &draft.items[3];
        assert_eq!(roi.command, MAV_CMD_DO_SET_ROI);
        assert_eq!(roi.frame, lunar_core::mission::FRAME_GLOBAL_RELATIVE_ALT);
        assert_eq!(roi.x, 410_010_000);
        assert_eq!(roi.y, 290_020_000);
        assert!((roi.z - 25.0).abs() < 1e-4);

        // Switching a NAV waypoint to DO_MOUNT_CONTROL resets frame and coordinates.
        let wp_seq = draft.add_item(41.002, 29.003, Some(30.0));
        draft.update_item_command(wp_seq, MAV_CMD_DO_MOUNT_CONTROL);
        let converted = draft.items.iter().find(|i| i.seq == wp_seq).unwrap();
        assert_eq!(converted.frame, FRAME_MISSION);
        assert_eq!((converted.x, converted.y), (0, 0));
        assert!((converted.z - 2.0).abs() < 1e-6);

        let json = build_plan_json(&draft).expect("build_plan_json");
        let reparsed = parse_plan_json(&json).expect("parse_plan_json");
        assert_eq!(reparsed.items.len(), 5);
        assert_eq!(reparsed.items[0].command, MAV_CMD_DO_DIGICAM_CONTROL);
        assert_eq!(reparsed.items[2].command, MAV_CMD_DO_MOUNT_CONTROL);
        assert_eq!(reparsed.items[3].command, MAV_CMD_DO_SET_ROI);
    }
}
