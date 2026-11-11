//! Stream session manager for active video feeds.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tracing::{info, warn};

use crate::error::VideoError;
use crate::rtsp::run_rtsp_receiver;
use crate::udp::{parse_udp_addr, run_udp_receiver};

/// State of a single running video stream.
struct ActiveStream {
    task: JoinHandle<()>,
}

/// Thread-safe manager for concurrent video streams.
pub struct VideoManager {
    counter: AtomicU64,
    streams: Mutex<HashMap<String, ActiveStream>>,
}

impl Default for VideoManager {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoManager {
    /// Creates a new empty [`VideoManager`].
    pub fn new() -> Self {
        Self {
            counter: AtomicU64::new(1),
            streams: Mutex::new(HashMap::new()),
        }
    }

    /// Starts a video stream from the given URL.
    ///
    /// Frames are delivered to `frame_tx` with bounded backpressure.
    /// Returns the unique `stream_id`.
    pub async fn start_stream(
        &self,
        url: &str,
        frame_tx: mpsc::Sender<Vec<u8>>,
    ) -> Result<String, VideoError> {
        let trimmed = url.trim();
        let stream_id = format!("stream-{}", self.counter.fetch_add(1, Ordering::Relaxed));

        let task = if trimmed.starts_with("rtsp://") || trimmed.starts_with("rtsps://") {
            let u = trimmed.to_string();
            let sid = stream_id.clone();
            tokio::spawn(async move {
                if let Err(err) = run_rtsp_receiver(&u, frame_tx).await {
                    warn!(stream_id = %sid, %err, "RTSP stream exited with error");
                }
            })
        } else if trimmed.starts_with("udp://") || trimmed.contains(':') {
            let addr = parse_udp_addr(trimmed)?;
            let sid = stream_id.clone();
            tokio::spawn(async move {
                if let Err(err) = run_udp_receiver(addr, frame_tx).await {
                    warn!(stream_id = %sid, %err, "UDP stream exited with error");
                }
            })
        } else {
            return Err(VideoError::InvalidUrl(format!(
                "unsupported video URL scheme in '{url}' (expected udp:// or rtsp://)"
            )));
        };

        let mut lock = self
            .streams
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.insert(stream_id.clone(), ActiveStream { task });

        info!(stream_id = %stream_id, url = %url, "video stream started");
        Ok(stream_id)
    }

    /// Stops an active video stream by its ID.
    pub fn stop_stream(&self, stream_id: &str) -> Result<(), VideoError> {
        let mut lock = self
            .streams
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if let Some(stream) = lock.remove(stream_id) {
            stream.task.abort();
            info!(stream_id = %stream_id, "video stream stopped");
            Ok(())
        } else {
            warn!(stream_id = %stream_id, "attempted to stop non-existent video stream");
            Err(VideoError::Stopped)
        }
    }

    /// Stops all running streams (e.g. during application exit or disconnect).
    pub fn stop_all(&self) {
        let mut lock = self
            .streams
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        for (id, stream) in lock.drain() {
            stream.task.abort();
            info!(stream_id = %id, "video stream stopped on shutdown");
        }
    }
}
