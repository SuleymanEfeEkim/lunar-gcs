//! Drone camera video decoding and view management.
//!
//! Depacketizes RTP H.264 / RTSP streams via `lunar_video` and decodes Annex-B
//! frames using `openh264`. Frames are rendered to an `egui::ColorImage` and
//! uploaded to a reusable `egui::TextureHandle`.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use openh264::decoder::Decoder;
use openh264::formats::YUVSource;

/// Live video stream status.
#[derive(Debug, Clone, PartialEq)]
pub enum VideoStatus {
    Off,
    Waiting,
    Live { fps: f32, width: u32, height: u32 },
    Stalled,
    Error(String),
}

struct DecodedFrame {
    image: egui::ColorImage,
    width: u32,
    height: u32,
}

struct SharedVideoState {
    latest_frame: Option<DecodedFrame>,
    frame_counter: u64,
    last_frame_instant: Option<Instant>,
    recent_timestamps: VecDeque<Instant>,
    error: Option<String>,
}

/// Video view manager that decodes H.264 streams and manages egui textures.
pub struct VideoView {
    manager: Option<Arc<lunar_video::VideoManager>>,
    stream_id: Option<String>,
    shared: Arc<Mutex<SharedVideoState>>,
    texture: Option<egui::TextureHandle>,
    last_uploaded_counter: u64,
    running: bool,
    last_start_error: Option<String>,
}

impl Default for VideoView {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoView {
    /// Creates a new inactive [`VideoView`].
    pub fn new() -> Self {
        Self {
            manager: None,
            stream_id: None,
            shared: Arc::new(Mutex::new(SharedVideoState {
                latest_frame: None,
                frame_counter: 0,
                last_frame_instant: None,
                recent_timestamps: VecDeque::new(),
                error: None,
            })),
            texture: None,
            last_uploaded_counter: 0,
            running: false,
            last_start_error: None,
        }
    }

    /// Starts streaming video from `url` using the provided tokio runtime handle.
    pub fn start(&mut self, url: &str, rt: &tokio::runtime::Handle, ctx: &egui::Context) {
        self.stop();

        let manager = Arc::new(lunar_video::VideoManager::new());
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(8);

        let mgr_clone = Arc::clone(&manager);
        let url_owned = url.to_string();
        let start_res = rt.block_on(async move { mgr_clone.start_stream(&url_owned, tx).await });

        let stream_id = match start_res {
            Ok(sid) => sid,
            Err(err) => {
                let err_str = err.to_string();
                tracing::error!(%err, url = %url, "Failed to start video stream");
                self.last_start_error = Some(err_str);
                return;
            }
        };

        self.manager = Some(manager);
        self.stream_id = Some(stream_id);
        self.running = true;
        self.last_start_error = None;

        let shared = Arc::clone(&self.shared);
        let ctx = ctx.clone();

        std::thread::Builder::new()
            .name("lunar-video-decoder".to_string())
            .spawn(move || {
                let mut decoder = match Decoder::new() {
                    Ok(d) => d,
                    Err(err) => {
                        let err_msg = format!("H.264 çözücü başlatılamadı: {err}");
                        tracing::error!(%err, "Failed to create openh264 decoder");
                        let mut lock = shared
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        lock.error = Some(err_msg);
                        drop(lock);
                        ctx.request_repaint();
                        return;
                    }
                };

                while let Some(packet) = rx.blocking_recv() {
                    // Strip the 9-byte header from pack_frame (byte 0 keyframe flag, bytes 1..9 timestamp)
                    if packet.len() <= 9 {
                        continue;
                    }
                    let annex_b = &packet[9..];

                    match decoder.decode(annex_b) {
                        Ok(Some(yuv)) => {
                            let (width, height) = yuv.dimensions();
                            if width > 0 && height > 0 {
                                let mut rgba = vec![0u8; width * height * 4];
                                yuv.write_rgba8(&mut rgba);

                                let image = egui::ColorImage::from_rgba_unmultiplied(
                                    [width, height],
                                    &rgba,
                                );

                                let now = Instant::now();
                                let mut lock = shared
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                lock.frame_counter += 1;
                                lock.last_frame_instant = Some(now);
                                lock.recent_timestamps.push_back(now);

                                let cutoff = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
                                while let Some(front) = lock.recent_timestamps.front() {
                                    if *front < cutoff {
                                        lock.recent_timestamps.pop_front();
                                    } else {
                                        break;
                                    }
                                }

                                lock.latest_frame = Some(DecodedFrame {
                                    image,
                                    width: width as u32,
                                    height: height as u32,
                                });
                                drop(lock);

                                ctx.request_repaint();
                            }
                        }
                        Ok(None) => {}
                        Err(err) => {
                            tracing::debug!(%err, "H.264 decode error on frame, skipping");
                        }
                    }
                }

                tracing::debug!("video decoder thread exiting");
            })
            .ok();
    }

    /// Stops the stream and resets decoder state.
    pub fn stop(&mut self) {
        self.running = false;
        self.last_start_error = None;
        if let (Some(mgr), Some(sid)) = (self.manager.take(), self.stream_id.take()) {
            let _ = mgr.stop_stream(&sid);
        }
        self.texture = None;
        self.last_uploaded_counter = 0;

        let mut lock = self
            .shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.latest_frame = None;
        lock.frame_counter = 0;
        lock.last_frame_instant = None;
        lock.recent_timestamps.clear();
        lock.error = None;
    }

    /// Returns the latest texture handle, uploading to GPU only when a new frame is available.
    pub fn latest(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        let (counter, new_image) = {
            let lock = self
                .shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if lock.frame_counter != self.last_uploaded_counter {
                (
                    lock.frame_counter,
                    lock.latest_frame.as_ref().map(|f| f.image.clone()),
                )
            } else {
                (self.last_uploaded_counter, None)
            }
        };

        if let Some(img) = new_image {
            self.last_uploaded_counter = counter;
            if let Some(tex) = &mut self.texture {
                tex.set(img, egui::TextureOptions::LINEAR);
            } else {
                self.texture =
                    Some(ctx.load_texture("camera_video", img, egui::TextureOptions::LINEAR));
            }
        }

        self.texture.as_ref()
    }

    /// Returns the current [`VideoStatus`].
    pub fn status(&self) -> VideoStatus {
        if !self.running {
            if let Some(err) = &self.last_start_error {
                return VideoStatus::Error(err.clone());
            }
            return VideoStatus::Off;
        }

        let lock = self
            .shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(err) = &lock.error {
            return VideoStatus::Error(err.clone());
        }

        let Some(last_instant) = lock.last_frame_instant else {
            return VideoStatus::Waiting;
        };

        let now = Instant::now();
        if now.duration_since(last_instant) >= Duration::from_secs(2) {
            return VideoStatus::Stalled;
        }

        let (width, height) = match &lock.latest_frame {
            Some(f) => (f.width, f.height),
            None => (0, 0),
        };

        let cutoff = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
        let recent: Vec<Instant> = lock
            .recent_timestamps
            .iter()
            .copied()
            .filter(|&t| t >= cutoff)
            .collect();
        let count = recent.len();
        let fps = if count >= 2 {
            let first = recent.first().copied().unwrap_or(last_instant);
            let dt = last_instant.duration_since(first).as_secs_f32();
            if dt > 0.05 {
                (count - 1) as f32 / dt
            } else {
                count as f32
            }
        } else {
            count as f32
        };

        VideoStatus::Live { fps, width, height }
    }
}

impl Drop for VideoView {
    fn drop(&mut self) {
        self.stop();
    }
}
