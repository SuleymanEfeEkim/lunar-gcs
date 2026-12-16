//! MAVLink mission transfer protocol engine (SPEC 2.7 §1).
//!
//! Handles uploading, downloading, and clearing missions, geofences, and rally points.
//! Retries per request with 1.5 s timeout up to 5 times. Tracks active item and progress.

use std::collections::HashMap;
use std::time::Duration;

use mavlink::dialects::ardupilotmega::{
    MISSION_ACK_DATA, MISSION_CLEAR_ALL_DATA, MISSION_COUNT_DATA, MISSION_REQUEST_INT_DATA,
    MISSION_REQUEST_LIST_DATA, MavMessage, MavMissionResult,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;

use crate::connection::{ConnectionEvent, VehicleIdentity};
use crate::link::{Frame, LinkError, LinkSender};
use crate::mission::{FRAME_GLOBAL, MAV_CMD_NAV_WAYPOINT, MissionItem, MissionType};

pub const TIMEOUT: Duration = Duration::from_millis(1500);
pub const MAX_RETRIES: u8 = 5;

/// Mission protocol errors.
#[derive(Debug)]
pub enum MissionError {
    AckError(String),
    Timeout,
    NoVehicle,
    LinkClosed,
    AlreadyInProgress(MissionType),
    InvalidItem(String),
    Validation(String),
    Link(LinkError),
}

impl std::fmt::Display for MissionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::lang::{is_english, pick};
        match self {
            Self::AckError(s) => write!(
                f,
                "{}: {s}",
                pick("Araç işlemi reddetti", "Vehicle rejected the operation")
            ),
            Self::Timeout => f.write_str(pick(
                "Görev işlemi zaman aşımına uğradı (araç yanıt vermedi)",
                "Mission operation timed out (vehicle did not respond)",
            )),
            Self::NoVehicle => f.write_str(pick("Araç bağlı değil", "No vehicle connected")),
            Self::LinkClosed => f.write_str(pick("Bağlantı kapandı", "Connection closed")),
            Self::AlreadyInProgress(t) => {
                if is_english() {
                    write!(f, "Transfer already in progress ({t:?})")
                } else {
                    write!(f, "Aktarım zaten devam ediyor ({t:?})")
                }
            }
            Self::InvalidItem(s) => write!(
                f,
                "{}: {s}",
                pick("Geçersiz görev öğesi", "Invalid mission item")
            ),
            Self::Validation(s) => write!(
                f,
                "{}: {s}",
                pick("Görev doğrulama hatası", "Mission validation error")
            ),
            Self::Link(e) => write!(f, "{}: {e}", pick("Link hatası", "Link error")),
        }
    }
}

impl std::error::Error for MissionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Link(e) => Some(e),
            _ => None,
        }
    }
}

impl From<LinkError> for MissionError {
    fn from(err: LinkError) -> Self {
        Self::Link(err)
    }
}

/// Localized mapping for MAVLink MISSION_ACK result codes.
pub fn mission_result_turkish(res: MavMissionResult) -> &'static str {
    use crate::lang::pick;
    match res {
        MavMissionResult::MAV_MISSION_ACCEPTED => pick("Görev kabul edildi", "Mission accepted"),
        MavMissionResult::MAV_MISSION_ERROR => pick("Genel görev hatası", "General mission error"),
        MavMissionResult::MAV_MISSION_UNSUPPORTED_FRAME => pick(
            "Desteklenmeyen koordinat sistemi (frame)",
            "Unsupported coordinate frame",
        ),
        MavMissionResult::MAV_MISSION_UNSUPPORTED => {
            pick("Desteklenmeyen görev komutu", "Unsupported mission command")
        }
        MavMissionResult::MAV_MISSION_NO_SPACE => pick(
            "Araç hafızasında yer yok (görev çok uzun)",
            "Not enough space on vehicle (mission too long)",
        ),
        MavMissionResult::MAV_MISSION_INVALID => {
            pick("Geçersiz görev öğesi", "Invalid mission item")
        }
        MavMissionResult::MAV_MISSION_INVALID_PARAM1 => {
            pick("Geçersiz parametre 1", "Invalid parameter 1")
        }
        MavMissionResult::MAV_MISSION_INVALID_PARAM2 => {
            pick("Geçersiz parametre 2", "Invalid parameter 2")
        }
        MavMissionResult::MAV_MISSION_INVALID_PARAM3 => {
            pick("Geçersiz parametre 3", "Invalid parameter 3")
        }
        MavMissionResult::MAV_MISSION_INVALID_PARAM4 => {
            pick("Geçersiz parametre 4", "Invalid parameter 4")
        }
        MavMissionResult::MAV_MISSION_INVALID_PARAM5_X => pick(
            "Geçersiz enlem (param5 / X)",
            "Invalid latitude (param5 / X)",
        ),
        MavMissionResult::MAV_MISSION_INVALID_PARAM6_Y => pick(
            "Geçersiz boylam (param6 / Y)",
            "Invalid longitude (param6 / Y)",
        ),
        MavMissionResult::MAV_MISSION_INVALID_PARAM7 => pick(
            "Geçersiz irtifa (param7 / Z)",
            "Invalid altitude (param7 / Z)",
        ),
        MavMissionResult::MAV_MISSION_INVALID_SEQUENCE => pick(
            "Geçersiz görev sırası (sequence)",
            "Invalid mission sequence",
        ),
        MavMissionResult::MAV_MISSION_DENIED => pick(
            "Görev işlemi araç tarafından reddedildi",
            "Mission operation denied by vehicle",
        ),
        MavMissionResult::MAV_MISSION_OPERATION_CANCELLED => {
            pick("Görev işlemi iptal edildi", "Mission operation cancelled")
        }
    }
}

/// Progress event emitted during upload or download transfers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionProgress {
    pub mission_type: u8,
    pub is_upload: bool,
    pub done: u16,
    pub total: u16,
}

/// High-level events emitted by the mission subsystem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MissionEvent {
    Progress(MissionProgress),
    Current { seq: u16 },
    ItemReached { seq: u16 },
}

pub(crate) enum MissionTaskMsg {
    Upload {
        mission_type: MissionType,
        items: Vec<MissionItem>,
        home: Option<(f64, f64, f32)>,
        reply: oneshot::Sender<Result<(), MissionError>>,
    },
    Download {
        mission_type: MissionType,
        reply: oneshot::Sender<Result<Vec<MissionItem>, MissionError>>,
    },
    Clear {
        mission_type: MissionType,
        reply: oneshot::Sender<Result<(), MissionError>>,
    },
}

/// Client handle for mission operations.
#[derive(Clone, Debug)]
pub struct MissionClient {
    task_tx: mpsc::Sender<MissionTaskMsg>,
    current_seq: watch::Receiver<Option<u16>>,
    reached_seq: watch::Receiver<Option<u16>>,
    progress: watch::Receiver<Option<MissionProgress>>,
    max_distance_m: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl MissionClient {
    pub(crate) fn new(
        task_tx: mpsc::Sender<MissionTaskMsg>,
        current_seq: watch::Receiver<Option<u16>>,
        reached_seq: watch::Receiver<Option<u16>>,
        progress: watch::Receiver<Option<MissionProgress>>,
    ) -> Self {
        Self {
            task_tx,
            current_seq,
            reached_seq,
            progress,
            max_distance_m: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(
                2000.0_f64.to_bits(),
            )),
        }
    }

    /// Configurable maximum distance in meters for waypoint validation (default: 2000 m).
    pub fn max_distance_m(&self) -> f64 {
        f64::from_bits(
            self.max_distance_m
                .load(std::sync::atomic::Ordering::Relaxed),
        )
    }

    pub fn set_max_distance_m(&self, dist: f64) {
        self.max_distance_m
            .store(dist.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }

    fn validate_upload(
        &self,
        mission_type: MissionType,
        items: &[MissionItem],
        home: Option<(f64, f64, f32)>,
        confirm_far: bool,
    ) -> Result<(), MissionError> {
        match mission_type {
            MissionType::Mission => {
                if items.is_empty() {
                    return Err(MissionError::Validation(
                        crate::lang::pick(
                            "Görev boş, en az bir nokta ekleyin.",
                            "Mission is empty; add at least one waypoint.",
                        )
                        .to_string(),
                    ));
                }
                // Altitude limits stay UI warnings (frames differ); the core only hard-blocks
                // far legs and fences that exclude home.
                let max_dist = self.max_distance_m();
                let ref_point = home.map(|(lat, lon, _)| (lat, lon)).or_else(|| {
                    items
                        .iter()
                        .find(|it| it.seq == 0 && (it.x != 0 || it.y != 0))
                        .map(|it| (it.lat(), it.lon()))
                });

                if let Some((r_lat, r_lon)) = ref_point {
                    for item in items {
                        if item.has_location() {
                            let dist = crate::mission::geo::haversine_distance(
                                r_lat,
                                r_lon,
                                item.lat(),
                                item.lon(),
                            );
                            if dist > max_dist && !confirm_far {
                                return Err(MissionError::Validation(
                                    if crate::lang::is_english() {
                                        format!(
                                            "Waypoint #{} is farther from Home ({:.0} m) than the allowed maximum ({:.0} m).",
                                            item.seq, dist, max_dist
                                        )
                                    } else {
                                        format!(
                                            "Nokta #{} kalkış noktasından ({:.0} m) izin verilen azami mesafeden ({:.0} m) daha uzak.",
                                            item.seq, dist, max_dist
                                        )
                                    },
                                ));
                            }
                        }
                    }
                }
            }
            MissionType::Fence => {
                if let Some((h_lat, h_lon, _)) = home {
                    let mut has_inclusion = false;
                    let mut inside_any = false;
                    let mut current_poly = Vec::new();
                    let mut current_poly_count = 0;

                    for item in items {
                        if item.command == crate::mission::MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION {
                            has_inclusion = true;
                            let radius = item.param1 as f64;
                            if crate::mission::geo::circle_contains(
                                (item.lat(), item.lon()),
                                radius,
                                (h_lat, h_lon),
                            ) {
                                inside_any = true;
                            }
                        } else if item.command
                            == crate::mission::MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION
                        {
                            has_inclusion = true;
                            if current_poly_count == 0 {
                                current_poly_count = item.param1.round() as usize;
                            }
                            current_poly.push((item.lat(), item.lon()));
                            if current_poly.len() == current_poly_count {
                                if crate::mission::geo::polygon_contains(
                                    &current_poly,
                                    (h_lat, h_lon),
                                ) {
                                    inside_any = true;
                                }
                                current_poly.clear();
                                current_poly_count = 0;
                            }
                        }
                    }

                    if has_inclusion && !inside_any {
                        return Err(MissionError::Validation(
                            crate::lang::pick(
                                "Geofence güvenli alanı kalkış noktasını (Home) kapsamıyor.",
                                "Geofence inclusion area does not contain the Home location.",
                            )
                            .to_string(),
                        ));
                    }
                }
            }
            MissionType::Rally => {}
        }
        Ok(())
    }

    /// Upload a mission, fence, or rally list to the vehicle.
    pub async fn upload(
        &self,
        mission_type: MissionType,
        items: Vec<MissionItem>,
        home: Option<(f64, f64, f32)>,
        confirm_far: bool,
    ) -> Result<(), MissionError> {
        self.validate_upload(mission_type, &items, home, confirm_far)?;

        let (reply_tx, reply_rx) = oneshot::channel();
        self.task_tx
            .send(MissionTaskMsg::Upload {
                mission_type,
                items,
                home,
                reply: reply_tx,
            })
            .await
            .map_err(|_| MissionError::LinkClosed)?;
        reply_rx.await.map_err(|_| MissionError::LinkClosed)?
    }

    /// Download all mission, fence, or rally items from the vehicle.
    pub async fn download(
        &self,
        mission_type: MissionType,
    ) -> Result<Vec<MissionItem>, MissionError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.task_tx
            .send(MissionTaskMsg::Download {
                mission_type,
                reply: reply_tx,
            })
            .await
            .map_err(|_| MissionError::LinkClosed)?;
        reply_rx.await.map_err(|_| MissionError::LinkClosed)?
    }

    /// Clear all items of a given mission type on the vehicle.
    pub async fn clear(&self, mission_type: MissionType) -> Result<(), MissionError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.task_tx
            .send(MissionTaskMsg::Clear {
                mission_type,
                reply: reply_tx,
            })
            .await
            .map_err(|_| MissionError::LinkClosed)?;
        reply_rx.await.map_err(|_| MissionError::LinkClosed)?
    }

    /// Latest MISSION_CURRENT sequence number reported by the vehicle.
    pub fn current_seq(&self) -> Option<u16> {
        *self.current_seq.borrow()
    }

    /// Latest MISSION_ITEM_REACHED sequence number reported by the vehicle.
    pub fn reached_seq(&self) -> Option<u16> {
        *self.reached_seq.borrow()
    }

    /// Active transfer progress if any.
    pub fn progress(&self) -> Option<MissionProgress> {
        *self.progress.borrow()
    }
}

#[allow(dead_code)]
enum ActiveTransfer {
    Upload {
        target: VehicleIdentity,
        mission_type: MissionType,
        items: Vec<MissionItem>,
        last_sent: MavMessage,
        retries: u8,
        deadline: Instant,
        reply: oneshot::Sender<Result<(), MissionError>>,
    },
    Download {
        target: VehicleIdentity,
        mission_type: MissionType,
        expected_count: Option<u16>,
        received_items: Vec<MissionItem>,
        last_requested_seq: Option<u16>,
        last_sent: MavMessage,
        retries: u8,
        deadline: Instant,
        reply: oneshot::Sender<Result<Vec<MissionItem>, MissionError>>,
    },
    Clear {
        target: VehicleIdentity,
        mission_type: MissionType,
        last_sent: MavMessage,
        retries: u8,
        deadline: Instant,
        reply: oneshot::Sender<Result<(), MissionError>>,
    },
}

impl ActiveTransfer {
    fn deadline(&self) -> Instant {
        match self {
            Self::Upload { deadline, .. } => *deadline,
            Self::Download { deadline, .. } => *deadline,
            Self::Clear { deadline, .. } => *deadline,
        }
    }
}

/// Internal engine executing the MAVLink mission state machine.
pub struct MissionEngine {
    transfers: HashMap<MissionType, ActiveTransfer>,
    current_seq_tx: watch::Sender<Option<u16>>,
    reached_seq_tx: watch::Sender<Option<u16>>,
    progress_tx: watch::Sender<Option<MissionProgress>>,
}

impl MissionEngine {
    pub fn new(
        current_seq_tx: watch::Sender<Option<u16>>,
        reached_seq_tx: watch::Sender<Option<u16>>,
        progress_tx: watch::Sender<Option<MissionProgress>>,
    ) -> Self {
        Self {
            transfers: HashMap::new(),
            current_seq_tx,
            reached_seq_tx,
            progress_tx,
        }
    }

    /// Resets per-vehicle mission protocol state when switching vehicles.
    pub fn reset(&mut self) {
        for (_, transfer) in self.transfers.drain() {
            match transfer {
                ActiveTransfer::Upload { reply, .. } => {
                    let _ = reply.send(Err(MissionError::NoVehicle));
                }
                ActiveTransfer::Download { reply, .. } => {
                    let _ = reply.send(Err(MissionError::NoVehicle));
                }
                ActiveTransfer::Clear { reply, .. } => {
                    let _ = reply.send(Err(MissionError::NoVehicle));
                }
            }
        }
        self.current_seq_tx.send_replace(None);
        self.reached_seq_tx.send_replace(None);
        self.progress_tx.send_replace(None);
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.transfers.values().map(|t| t.deadline()).min()
    }

    pub async fn check_deadlines(&mut self, now: Instant, sender: &LinkSender) {
        let mut expired_types = Vec::new();
        for (&m_type, transfer) in self.transfers.iter_mut() {
            match transfer {
                ActiveTransfer::Upload {
                    last_sent,
                    retries,
                    deadline,
                    ..
                }
                | ActiveTransfer::Download {
                    last_sent,
                    retries,
                    deadline,
                    ..
                }
                | ActiveTransfer::Clear {
                    last_sent,
                    retries,
                    deadline,
                    ..
                } => {
                    if *deadline <= now {
                        if *retries < MAX_RETRIES {
                            *retries += 1;
                            *deadline = now + TIMEOUT;
                            tracing::info!(
                                ?m_type,
                                retry = *retries,
                                "mission request timeout, resending"
                            );
                            let _ = sender.send(last_sent).await;
                        } else {
                            expired_types.push(m_type);
                        }
                    }
                }
            }
        }

        for m_type in expired_types {
            if let Some(t) = self.transfers.remove(&m_type) {
                match t {
                    ActiveTransfer::Upload { reply, .. } => {
                        let _ = reply.send(Err(MissionError::Timeout));
                    }
                    ActiveTransfer::Download { reply, .. } => {
                        let _ = reply.send(Err(MissionError::Timeout));
                    }
                    ActiveTransfer::Clear { reply, .. } => {
                        let _ = reply.send(Err(MissionError::Timeout));
                    }
                }
                self.progress_tx.send_replace(None);
            }
        }
    }

    pub async fn start_upload(
        &mut self,
        target: VehicleIdentity,
        mission_type: MissionType,
        user_items: Vec<MissionItem>,
        home: Option<(f64, f64, f32)>,
        sender: &LinkSender,
        reply: oneshot::Sender<Result<(), MissionError>>,
    ) {
        if self.transfers.contains_key(&mission_type) {
            let _ = reply.send(Err(MissionError::AlreadyInProgress(mission_type)));
            return;
        }

        let mut items = Vec::new();

        if mission_type == MissionType::Mission {
            // ArduPilot requires seq 0 as home waypoint
            let home_item = if !user_items.is_empty() && user_items[0].seq == 0 {
                user_items[0].clone()
            } else if let Some((h_lat, h_lon, h_alt)) = home {
                MissionItem {
                    seq: 0,
                    frame: FRAME_GLOBAL,
                    command: MAV_CMD_NAV_WAYPOINT,
                    current: 0,
                    autocontinue: 1,
                    param1: 0.0,
                    param2: 0.0,
                    param3: 0.0,
                    param4: 0.0,
                    x: (h_lat * 1e7).round() as i32,
                    y: (h_lon * 1e7).round() as i32,
                    z: h_alt,
                    mission_type: MissionType::Mission as u8,
                }
            } else if !user_items.is_empty() {
                // Fallback: first waypoint location
                MissionItem {
                    seq: 0,
                    frame: FRAME_GLOBAL,
                    command: MAV_CMD_NAV_WAYPOINT,
                    current: 0,
                    autocontinue: 1,
                    param1: 0.0,
                    param2: 0.0,
                    param3: 0.0,
                    param4: 0.0,
                    x: user_items[0].x,
                    y: user_items[0].y,
                    z: user_items[0].z,
                    mission_type: MissionType::Mission as u8,
                }
            } else {
                MissionItem::waypoint(0, 0.0, 0.0, 0.0)
            };

            items.push(home_item);

            let start_idx = if !user_items.is_empty() && user_items[0].seq == 0 {
                1
            } else {
                0
            };

            for (idx, it) in user_items[start_idx..].iter().enumerate() {
                let mut reindexed = it.clone();
                reindexed.seq = (idx + 1) as u16;
                reindexed.mission_type = MissionType::Mission as u8;
                items.push(reindexed);
            }
        } else {
            for (idx, it) in user_items.iter().enumerate() {
                let mut reindexed = it.clone();
                reindexed.seq = idx as u16;
                reindexed.mission_type = mission_type as u8;
                items.push(reindexed);
            }
        }

        let count = items.len() as u16;
        let count_msg = MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
            target_system: target.system_id,
            target_component: target.component_id,
            count,
            mission_type: mission_type.to_mavlink(),
            opaque_id: 0,
        });

        if let Err(err) = sender.send(&count_msg).await {
            let _ = reply.send(Err(MissionError::Link(err)));
            return;
        }

        let now = Instant::now();
        self.progress_tx.send_replace(Some(MissionProgress {
            mission_type: mission_type as u8,
            is_upload: true,
            done: 0,
            total: count,
        }));

        self.transfers.insert(
            mission_type,
            ActiveTransfer::Upload {
                target,
                mission_type,
                items,
                last_sent: count_msg,
                retries: 0,
                deadline: now + TIMEOUT,
                reply,
            },
        );
    }

    pub async fn start_download(
        &mut self,
        target: VehicleIdentity,
        mission_type: MissionType,
        sender: &LinkSender,
        reply: oneshot::Sender<Result<Vec<MissionItem>, MissionError>>,
    ) {
        if self.transfers.contains_key(&mission_type) {
            let _ = reply.send(Err(MissionError::AlreadyInProgress(mission_type)));
            return;
        }

        let req_list_msg = MavMessage::MISSION_REQUEST_LIST(MISSION_REQUEST_LIST_DATA {
            target_system: target.system_id,
            target_component: target.component_id,
            mission_type: mission_type.to_mavlink(),
        });

        if let Err(err) = sender.send(&req_list_msg).await {
            let _ = reply.send(Err(MissionError::Link(err)));
            return;
        }

        let now = Instant::now();
        self.transfers.insert(
            mission_type,
            ActiveTransfer::Download {
                target,
                mission_type,
                expected_count: None,
                received_items: Vec::new(),
                last_requested_seq: None,
                last_sent: req_list_msg,
                retries: 0,
                deadline: now + TIMEOUT,
                reply,
            },
        );
    }

    pub async fn start_clear(
        &mut self,
        target: VehicleIdentity,
        mission_type: MissionType,
        sender: &LinkSender,
        reply: oneshot::Sender<Result<(), MissionError>>,
    ) {
        if self.transfers.contains_key(&mission_type) {
            let _ = reply.send(Err(MissionError::AlreadyInProgress(mission_type)));
            return;
        }

        let clear_msg = MavMessage::MISSION_CLEAR_ALL(MISSION_CLEAR_ALL_DATA {
            target_system: target.system_id,
            target_component: target.component_id,
            mission_type: mission_type.to_mavlink(),
        });

        if let Err(err) = sender.send(&clear_msg).await {
            let _ = reply.send(Err(MissionError::Link(err)));
            return;
        }

        let now = Instant::now();
        self.transfers.insert(
            mission_type,
            ActiveTransfer::Clear {
                target,
                mission_type,
                last_sent: clear_msg,
                retries: 0,
                deadline: now + TIMEOUT,
                reply,
            },
        );
    }

    #[allow(deprecated)]
    pub async fn on_frame(
        &mut self,
        frame: &Frame,
        sender: &LinkSender,
        events: &mpsc::Sender<ConnectionEvent>,
    ) {
        match &frame.message {
            MavMessage::MISSION_CURRENT(curr) => {
                self.current_seq_tx.send_replace(Some(curr.seq));
                let _ = events
                    .send(ConnectionEvent::Mission(MissionEvent::Current {
                        seq: curr.seq,
                    }))
                    .await;
            }
            MavMessage::MISSION_ITEM_REACHED(reached) => {
                self.reached_seq_tx.send_replace(Some(reached.seq));
                let _ = events
                    .send(ConnectionEvent::Mission(MissionEvent::ItemReached {
                        seq: reached.seq,
                    }))
                    .await;
            }
            MavMessage::MISSION_REQUEST_INT(req) => {
                let m_type =
                    MissionType::from_mavlink(req.mission_type).unwrap_or(MissionType::Mission);
                self.handle_upload_request(m_type, req.seq, sender, events)
                    .await;
            }
            MavMessage::MISSION_REQUEST(req) => {
                let m_type =
                    MissionType::from_mavlink(req.mission_type).unwrap_or(MissionType::Mission);
                self.handle_upload_request(m_type, req.seq, sender, events)
                    .await;
            }
            MavMessage::MISSION_COUNT(count_data) => {
                let m_type = MissionType::from_mavlink(count_data.mission_type)
                    .unwrap_or(MissionType::Mission);
                self.handle_download_count(m_type, count_data.count, sender, events)
                    .await;
            }
            MavMessage::MISSION_ITEM_INT(item_data) => {
                let m_type = MissionType::from_mavlink(item_data.mission_type)
                    .unwrap_or(MissionType::Mission);
                let item = MissionItem::from_mavlink_item_int(item_data);
                self.handle_download_item(m_type, item, sender, events)
                    .await;
            }
            MavMessage::MISSION_ITEM(item_data) => {
                let m_type = MissionType::from_mavlink(item_data.mission_type)
                    .unwrap_or(MissionType::Mission);
                let item = MissionItem::from_mavlink_item(item_data);
                self.handle_download_item(m_type, item, sender, events)
                    .await;
            }
            MavMessage::MISSION_ACK(ack) => {
                let m_type =
                    MissionType::from_mavlink(ack.mission_type).unwrap_or(MissionType::Mission);
                self.handle_ack(m_type, ack.mavtype).await;
            }
            _ => {}
        }
    }

    async fn handle_upload_request(
        &mut self,
        mission_type: MissionType,
        seq: u16,
        sender: &LinkSender,
        events: &mpsc::Sender<ConnectionEvent>,
    ) {
        if let Some(ActiveTransfer::Upload {
            target,
            items,
            last_sent,
            retries,
            deadline,
            ..
        }) = self.transfers.get_mut(&mission_type)
            && (seq as usize) < items.len()
        {
            let item = &items[seq as usize];
            if let Ok(item_int_data) =
                item.to_mavlink_item_int(target.system_id, target.component_id)
            {
                let msg = MavMessage::MISSION_ITEM_INT(item_int_data);
                let _ = sender.send(&msg).await;
                *last_sent = msg;
                *retries = 0;
                *deadline = Instant::now() + TIMEOUT;

                let prog = MissionProgress {
                    mission_type: mission_type as u8,
                    is_upload: true,
                    done: seq + 1,
                    total: items.len() as u16,
                };
                self.progress_tx.send_replace(Some(prog));
                let _ = events
                    .send(ConnectionEvent::Mission(MissionEvent::Progress(prog)))
                    .await;
            }
        }
    }

    async fn handle_download_count(
        &mut self,
        mission_type: MissionType,
        count: u16,
        sender: &LinkSender,
        events: &mpsc::Sender<ConnectionEvent>,
    ) {
        if let Some(ActiveTransfer::Download {
            target,
            expected_count,
            received_items,
            last_requested_seq,
            last_sent,
            retries,
            deadline,
            ..
        }) = self.transfers.get_mut(&mission_type)
        {
            *expected_count = Some(count);
            received_items.clear();

            if count == 0 {
                // No items on vehicle: send ACK and complete immediately
                let ack_msg = MavMessage::MISSION_ACK(MISSION_ACK_DATA {
                    target_system: target.system_id,
                    target_component: target.component_id,
                    mavtype: MavMissionResult::MAV_MISSION_ACCEPTED,
                    mission_type: mission_type.to_mavlink(),
                    opaque_id: 0,
                });
                let _ = sender.send(&ack_msg).await;

                if let Some(ActiveTransfer::Download { reply, .. }) =
                    self.transfers.remove(&mission_type)
                {
                    let _ = reply.send(Ok(Vec::new()));
                }
                self.progress_tx.send_replace(None);
                return;
            }

            // Request item 0
            let req_msg = MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
                target_system: target.system_id,
                target_component: target.component_id,
                seq: 0,
                mission_type: mission_type.to_mavlink(),
            });
            let _ = sender.send(&req_msg).await;
            *last_requested_seq = Some(0);
            *last_sent = req_msg;
            *retries = 0;
            *deadline = Instant::now() + TIMEOUT;

            let prog = MissionProgress {
                mission_type: mission_type as u8,
                is_upload: false,
                done: 0,
                total: count,
            };
            self.progress_tx.send_replace(Some(prog));
            let _ = events
                .send(ConnectionEvent::Mission(MissionEvent::Progress(prog)))
                .await;
        }
    }

    async fn handle_download_item(
        &mut self,
        mission_type: MissionType,
        item: MissionItem,
        sender: &LinkSender,
        events: &mpsc::Sender<ConnectionEvent>,
    ) {
        if let Some(ActiveTransfer::Download {
            target,
            expected_count,
            received_items,
            last_requested_seq,
            last_sent,
            retries,
            deadline,
            ..
        }) = self.transfers.get_mut(&mission_type)
        {
            let count = expected_count.unwrap_or(0);
            if last_requested_seq.is_some_and(|s| s == item.seq) {
                received_items.push(item);
                let next_seq = received_items.len() as u16;

                let prog = MissionProgress {
                    mission_type: mission_type as u8,
                    is_upload: false,
                    done: next_seq,
                    total: count,
                };
                self.progress_tx.send_replace(Some(prog));
                let _ = events
                    .send(ConnectionEvent::Mission(MissionEvent::Progress(prog)))
                    .await;

                if next_seq < count {
                    let req_msg = MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
                        target_system: target.system_id,
                        target_component: target.component_id,
                        seq: next_seq,
                        mission_type: mission_type.to_mavlink(),
                    });
                    let _ = sender.send(&req_msg).await;
                    *last_requested_seq = Some(next_seq);
                    *last_sent = req_msg;
                    *retries = 0;
                    *deadline = Instant::now() + TIMEOUT;
                } else {
                    // All items received: send final MISSION_ACK
                    let ack_msg = MavMessage::MISSION_ACK(MISSION_ACK_DATA {
                        target_system: target.system_id,
                        target_component: target.component_id,
                        mavtype: MavMissionResult::MAV_MISSION_ACCEPTED,
                        mission_type: mission_type.to_mavlink(),
                        opaque_id: 0,
                    });
                    let _ = sender.send(&ack_msg).await;

                    if let Some(ActiveTransfer::Download {
                        reply,
                        received_items,
                        ..
                    }) = self.transfers.remove(&mission_type)
                    {
                        let _ = reply.send(Ok(received_items));
                    }
                    self.progress_tx.send_replace(None);
                }
            }
        }
    }

    async fn handle_ack(&mut self, mission_type: MissionType, result: MavMissionResult) {
        if let Some(transfer) = self.transfers.remove(&mission_type) {
            self.progress_tx.send_replace(None);

            if result == MavMissionResult::MAV_MISSION_ACCEPTED {
                match transfer {
                    ActiveTransfer::Upload { reply, .. } => {
                        let _ = reply.send(Ok(()));
                    }
                    ActiveTransfer::Download {
                        reply,
                        received_items,
                        ..
                    } => {
                        let _ = reply.send(Ok(received_items));
                    }
                    ActiveTransfer::Clear { reply, .. } => {
                        let _ = reply.send(Ok(()));
                    }
                }
            } else {
                let reason = mission_result_turkish(result).to_string();
                let err = MissionError::AckError(reason);
                match transfer {
                    ActiveTransfer::Upload { reply, .. } => {
                        let _ = reply.send(Err(err));
                    }
                    ActiveTransfer::Download { reply, .. } => {
                        let _ = reply.send(Err(err));
                    }
                    ActiveTransfer::Clear { reply, .. } => {
                        let _ = reply.send(Err(err));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_upload_far_item_refused_without_confirm() {
        let (task_tx, mut task_rx) = mpsc::channel(1);
        let (_cur_tx, cur_rx) = watch::channel(None);
        let (_reach_tx, reach_rx) = watch::channel(None);
        let (_prog_tx, prog_rx) = watch::channel(None);
        let client = MissionClient::new(task_tx, cur_rx, reach_rx, prog_rx);

        let items = vec![
            MissionItem::takeoff(1, 41.0, 29.0, 10.0),
            MissionItem::waypoint(2, 42.0, 29.0, 20.0), // ~111 km away
        ];
        let home = Some((41.0, 29.0, 0.0));

        let res = client
            .upload(MissionType::Mission, items, home, false)
            .await;
        assert!(matches!(res, Err(MissionError::Validation(_))));
        assert!(task_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn test_upload_far_item_accepted_with_confirm() {
        let (task_tx, mut task_rx) = mpsc::channel(1);
        let (_cur_tx, cur_rx) = watch::channel(None);
        let (_reach_tx, reach_rx) = watch::channel(None);
        let (_prog_tx, prog_rx) = watch::channel(None);
        let client = MissionClient::new(task_tx, cur_rx, reach_rx, prog_rx);

        let items = vec![
            MissionItem::takeoff(1, 41.0, 29.0, 10.0),
            MissionItem::waypoint(2, 42.0, 29.0, 20.0),
        ];
        let home = Some((41.0, 29.0, 0.0));

        tokio::spawn(async move {
            if let Some(MissionTaskMsg::Upload { reply, .. }) = task_rx.recv().await {
                let _ = reply.send(Ok(()));
            }
        });

        let res = client.upload(MissionType::Mission, items, home, true).await;
        assert!(res.is_ok());
    }

    #[tokio::test]
    async fn test_upload_fence_excluding_home_blocked() {
        let (task_tx, _task_rx) = mpsc::channel(1);
        let (_cur_tx, cur_rx) = watch::channel(None);
        let (_reach_tx, reach_rx) = watch::channel(None);
        let (_prog_tx, prog_rx) = watch::channel(None);
        let client = MissionClient::new(task_tx, cur_rx, reach_rx, prog_rx);

        let items = vec![MissionItem {
            seq: 0,
            frame: crate::mission::FRAME_GLOBAL,
            command: crate::mission::MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION,
            current: 0,
            autocontinue: 1,
            param1: 100.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (42.0 * 1e7) as i32,
            y: (29.0 * 1e7) as i32,
            z: 0.0,
            mission_type: MissionType::Fence as u8,
        }];
        let home = Some((41.0, 29.0, 0.0));

        let res = client.upload(MissionType::Fence, items, home, true).await;
        assert!(matches!(res, Err(MissionError::Validation(_))));
    }
}
