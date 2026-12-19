//! DataFlash log downloading over MAVLink (SPEC 2.8 / Stage 12).

pub mod assembler;
pub mod dataflash;
pub mod events;
pub mod tlog;

pub use assembler::ChunkAssembler;

use std::path::PathBuf;
use std::time::Duration;

use mavlink::dialects::ardupilotmega::{
    LOG_DATA_DATA, LOG_ENTRY_DATA, LOG_REQUEST_DATA_DATA, LOG_REQUEST_END_DATA,
    LOG_REQUEST_LIST_DATA, MavMessage,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot, watch};

use crate::connection::VehicleIdentity;
use crate::link::LinkSender;

/// Log file entry descriptor reported by the vehicle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub id: u16,
    pub num_logs: u16,
    pub last_log_num: u16,
    pub time_utc: u32,
    pub size: u32,
}

impl From<&LOG_ENTRY_DATA> for LogEntry {
    fn from(data: &LOG_ENTRY_DATA) -> Self {
        Self {
            id: data.id,
            num_logs: data.num_logs,
            last_log_num: data.last_log_num,
            time_utc: data.time_utc,
            size: data.size,
        }
    }
}

/// Download progress snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogDownloadProgress {
    pub id: u16,
    pub total_bytes: u32,
    pub received_bytes: u32,
    pub pct: f32,
    pub status: String,
}

/// Errors occurring during DataFlash log download or listing.
#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("no vehicle connected")]
    NoVehicle,
    #[error("timeout waiting for vehicle response")]
    Timeout,
    #[error("cancelled by user")]
    Cancelled,
    #[error("download failed: {0}")]
    Failed(String),
    #[error("I/O error saving log: {0}")]
    Io(#[from] std::io::Error),
}

/// Commands delivered from [`LogClient`] to [`LogEngine`] in the connection loop.
pub enum LogTaskMsg {
    RequestList {
        reply: oneshot::Sender<Result<Vec<LogEntry>, LogError>>,
    },
    StartDownload {
        id: u16,
        size: u32,
        destination_path: PathBuf,
        reply: oneshot::Sender<Result<(), LogError>>,
    },
    CancelDownload {
        reply: oneshot::Sender<()>,
    },
}

/// Handle exposed to the GCS bridge to manage DataFlash logs.
#[derive(Debug, Clone)]
pub struct LogClient {
    tx: mpsc::Sender<LogTaskMsg>,
    progress: watch::Receiver<Option<LogDownloadProgress>>,
}

impl LogClient {
    pub fn new(
        tx: mpsc::Sender<LogTaskMsg>,
        progress: watch::Receiver<Option<LogDownloadProgress>>,
    ) -> Self {
        Self { tx, progress }
    }

    /// Request the list of logs available on the vehicle.
    pub async fn list_logs(&self) -> Result<Vec<LogEntry>, LogError> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(LogTaskMsg::RequestList { reply })
            .await
            .map_err(|_| LogError::NoVehicle)?;
        rx.await.map_err(|_| LogError::Timeout)?
    }

    /// Start downloading a log file into `destination_path`.
    pub async fn start_download(
        &self,
        id: u16,
        size: u32,
        destination_path: PathBuf,
    ) -> Result<(), LogError> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(LogTaskMsg::StartDownload {
                id,
                size,
                destination_path,
                reply,
            })
            .await
            .map_err(|_| LogError::NoVehicle)?;
        rx.await.map_err(|_| LogError::Timeout)?
    }

    /// Cancel any in-progress log download.
    pub async fn cancel_download(&self) {
        let (reply, rx) = oneshot::channel();
        if self
            .tx
            .send(LogTaskMsg::CancelDownload { reply })
            .await
            .is_ok()
        {
            let _ = rx.await;
        }
    }

    /// Subscribe to download progress updates.
    pub fn progress(&self) -> watch::Receiver<Option<LogDownloadProgress>> {
        self.progress.clone()
    }
}

/// State of an active download in `LogEngine`.
struct ActiveDownload {
    id: u16,
    assembler: ChunkAssembler,
    destination_path: PathBuf,
    reply: Option<oneshot::Sender<Result<(), LogError>>>,
    last_chunk_at: tokio::time::Instant,
    retries_left: u8,
}

/// Engine managing log listing and chunk requests.
pub struct LogEngine {
    progress_tx: watch::Sender<Option<LogDownloadProgress>>,
    list_reply: Option<oneshot::Sender<Result<Vec<LogEntry>, LogError>>>,
    collected_entries: Vec<LogEntry>,
    expected_entries: Option<u16>,
    list_deadline: Option<tokio::time::Instant>,
    active_download: Option<ActiveDownload>,
}

impl LogEngine {
    pub fn new(progress_tx: watch::Sender<Option<LogDownloadProgress>>) -> Self {
        Self {
            progress_tx,
            list_reply: None,
            collected_entries: Vec::new(),
            expected_entries: None,
            list_deadline: None,
            active_download: None,
        }
    }

    /// Resets per-vehicle log listing and download state when switching vehicles.
    pub fn reset(&mut self) {
        if let Some(reply) = self.list_reply.take() {
            let _ = reply.send(Err(LogError::NoVehicle));
        }
        if let Some(mut dl) = self.active_download.take()
            && let Some(reply) = dl.reply.take()
        {
            let _ = reply.send(Err(LogError::NoVehicle));
        }
        self.collected_entries.clear();
        self.expected_entries = None;
        self.list_deadline = None;
        self.progress_tx.send_replace(None);
    }

    pub fn handle_task_msg(
        &mut self,
        msg: LogTaskMsg,
        target: Option<&VehicleIdentity>,
        sender: &LinkSender,
    ) {
        match msg {
            LogTaskMsg::RequestList { reply } => {
                let Some(target) = target else {
                    let _ = reply.send(Err(LogError::NoVehicle));
                    return;
                };
                self.list_reply = Some(reply);
                self.collected_entries.clear();
                self.expected_entries = None;
                self.list_deadline = Some(tokio::time::Instant::now() + Duration::from_secs(5));

                let req = MavMessage::LOG_REQUEST_LIST(LOG_REQUEST_LIST_DATA {
                    start: 0,
                    end: 0xffff,
                    target_system: target.system_id,
                    target_component: target.component_id,
                });
                let sender = sender.clone();
                tokio::spawn(async move {
                    let _ = sender.send(&req).await;
                });
            }
            LogTaskMsg::StartDownload {
                id,
                size,
                destination_path,
                reply,
            } => {
                let Some(target) = target else {
                    let _ = reply.send(Err(LogError::NoVehicle));
                    return;
                };

                let assembler = ChunkAssembler::new(size as usize);
                self.active_download = Some(ActiveDownload {
                    id,
                    assembler,
                    destination_path,
                    reply: Some(reply),
                    last_chunk_at: tokio::time::Instant::now(),
                    retries_left: 5,
                });

                self.progress_tx.send_replace(Some(LogDownloadProgress {
                    id,
                    total_bytes: size,
                    received_bytes: 0,
                    pct: 0.0,
                    status: "downloading".to_string(),
                }));

                // Request the log starting at offset 0, count 0xFFFFFFFF (stream entire log)
                let req = MavMessage::LOG_REQUEST_DATA(LOG_REQUEST_DATA_DATA {
                    id,
                    ofs: 0,
                    count: 0xffffffff,
                    target_system: target.system_id,
                    target_component: target.component_id,
                });
                let sender = sender.clone();
                tokio::spawn(async move {
                    let _ = sender.send(&req).await;
                });
            }
            LogTaskMsg::CancelDownload { reply } => {
                if let Some(target) = target {
                    let end_msg = MavMessage::LOG_REQUEST_END(LOG_REQUEST_END_DATA {
                        target_system: target.system_id,
                        target_component: target.component_id,
                    });
                    let sender = sender.clone();
                    tokio::spawn(async move {
                        let _ = sender.send(&end_msg).await;
                    });
                }
                if let Some(mut dl) = self.active_download.take()
                    && let Some(r) = dl.reply.take()
                {
                    let _ = r.send(Err(LogError::Cancelled));
                }
                self.progress_tx.send_replace(None);
                let _ = reply.send(());
            }
        }
    }

    pub fn on_log_entry(&mut self, data: &LOG_ENTRY_DATA) {
        if self.list_reply.is_some() {
            if data.last_log_num == 0 || data.num_logs == 0 {
                // No logs on vehicle
                if let Some(reply) = self.list_reply.take() {
                    let _ = reply.send(Ok(Vec::new()));
                }
                return;
            }
            self.expected_entries = Some(data.num_logs);
            self.collected_entries.push(LogEntry::from(data));

            // Extend deadline as long as entries keep arriving
            self.list_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(1500));

            if self.collected_entries.len() >= data.num_logs as usize
                && let Some(reply) = self.list_reply.take()
            {
                let mut list = std::mem::take(&mut self.collected_entries);
                list.sort_by_key(|e| e.id);
                list.dedup_by_key(|e| e.id);
                let _ = reply.send(Ok(list));
            }
        }
    }

    pub async fn on_log_data(
        &mut self,
        data: &LOG_DATA_DATA,
        target: Option<&VehicleIdentity>,
        sender: &LinkSender,
    ) {
        let Some(dl) = self.active_download.as_mut() else {
            return;
        };
        if dl.id != data.id {
            return;
        }

        let count = data.count as usize;
        let valid_len = count.min(data.data.len());
        dl.assembler
            .add_chunk(data.ofs as usize, &data.data[..valid_len]);
        dl.last_chunk_at = tokio::time::Instant::now();

        let pct = dl.assembler.pct();
        let received = dl.assembler.received_bytes() as u32;
        let total = dl.assembler.total_size() as u32;

        self.progress_tx.send_replace(Some(LogDownloadProgress {
            id: dl.id,
            total_bytes: total,
            received_bytes: received,
            pct,
            status: if dl.assembler.is_complete() {
                "complete".to_string()
            } else {
                "downloading".to_string()
            },
        }));

        if dl.assembler.is_complete() {
            let mut completed = self
                .active_download
                .take()
                .unwrap_or_else(|| unreachable!());
            // Send LOG_REQUEST_END to vehicle
            if let Some(target) = target {
                let end_msg = MavMessage::LOG_REQUEST_END(LOG_REQUEST_END_DATA {
                    target_system: target.system_id,
                    target_component: target.component_id,
                });
                let _ = sender.send(&end_msg).await;
            }

            // Write to file
            let res = (|| -> Result<(), LogError> {
                if let Some(parent) = completed.destination_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&completed.destination_path, completed.assembler.data())?;
                Ok(())
            })();

            if let Some(r) = completed.reply.take() {
                let _ = r.send(res);
            }
        }
    }

    /// Periodic tick to handle timeouts and gap re-requests.
    pub async fn tick(&mut self, target: Option<&VehicleIdentity>, sender: &LinkSender) {
        let now = tokio::time::Instant::now();

        // Check listing timeout
        if let Some(deadline) = self.list_deadline
            && now >= deadline
        {
            self.list_deadline = None;
            if let Some(reply) = self.list_reply.take() {
                let mut list = std::mem::take(&mut self.collected_entries);
                list.sort_by_key(|e| e.id);
                list.dedup_by_key(|e| e.id);
                let _ = reply.send(Ok(list));
            }
        }

        // Check active download gap re-requests
        if let Some(dl) = self.active_download.as_mut()
            && now.saturating_duration_since(dl.last_chunk_at) > Duration::from_millis(1500)
        {
            let gaps = dl.assembler.missing_gaps();
            if !gaps.is_empty() && dl.retries_left > 0 && target.is_some() {
                dl.retries_left -= 1;
                dl.last_chunk_at = now;
                let target = target.unwrap_or_else(|| unreachable!());

                // Re-request each gap (take first 5 gaps to not flood)
                for &(gap_ofs, gap_count) in gaps.iter().take(5) {
                    let req = MavMessage::LOG_REQUEST_DATA(LOG_REQUEST_DATA_DATA {
                        id: dl.id,
                        ofs: gap_ofs,
                        count: gap_count,
                        target_system: target.system_id,
                        target_component: target.component_id,
                    });
                    let _ = sender.send(&req).await;
                }
            } else if dl.retries_left == 0 && !dl.assembler.is_complete() {
                let mut failed = self
                    .active_download
                    .take()
                    .unwrap_or_else(|| unreachable!());
                if let Some(r) = failed.reply.take() {
                    let _ = r.send(Err(LogError::Timeout));
                }
                self.progress_tx.send_replace(None);
            }
        }
    }
}
