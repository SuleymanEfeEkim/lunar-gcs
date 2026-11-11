//! RTSP H.264 video receiver based on the `retina` crate.

use futures_util::StreamExt;
use retina::client::{PlayOptions, Session, SessionOptions, SetupOptions};
use retina::codec::{CodecItem, ParametersRef};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use url::Url;

use crate::error::VideoError;
use crate::rfc6184::{ANNEX_B_START_CODE, pack_frame};

/// Runs the RTSP video client until the receiver is dropped or the stream ends.
pub async fn run_rtsp_receiver(
    url_str: &str,
    frame_tx: mpsc::Sender<Vec<u8>>,
) -> Result<(), VideoError> {
    let url = Url::parse(url_str).map_err(|e| VideoError::InvalidUrl(e.to_string()))?;

    let mut session_options = SessionOptions::default();
    if !url.username().is_empty() {
        let password = url.password().unwrap_or("");
        session_options = session_options.creds(Some(retina::client::Credentials {
            username: url.username().to_string(),
            password: password.to_string(),
        }));
    }

    info!(%url, "connecting to RTSP video stream");

    let mut session = Session::describe(url, session_options)
        .await
        .map_err(|e| VideoError::Rtsp(format!("DESCRIBE failed: {e}")))?;

    // Locate video stream (H.264)
    let video_idx = session
        .streams()
        .iter()
        .position(|s| matches!(s.parameters(), Some(ParametersRef::Video(_))))
        .ok_or(VideoError::NoVideoStream)?;

    session
        .setup(video_idx, SetupOptions::default())
        .await
        .map_err(|e| VideoError::Rtsp(format!("SETUP failed: {e}")))?;

    let playing = session
        .play(PlayOptions::default())
        .await
        .map_err(|e| VideoError::Rtsp(format!("PLAY failed: {e}")))?;

    info!("RTSP stream playing, listening for video frames");

    let mut demuxed = playing
        .demuxed()
        .map_err(|e| VideoError::Rtsp(format!("demux failed: {e}")))?;

    while let Some(item_res) = demuxed.next().await {
        if frame_tx.is_closed() {
            debug!("frame receiver closed, stopping RTSP stream");
            break;
        }

        let item = match item_res {
            Ok(it) => it,
            Err(err) => {
                warn!(%err, "error reading RTSP frame");
                continue;
            }
        };

        if let CodecItem::VideoFrame(frame) = item {
            let is_keyframe = frame.is_random_access_point();
            let raw_data = frame.data();

            // Retina formats H.264 frames with 4-byte length prefix per NAL unit by default.
            // Convert length prefix [l0, l1, l2, l3] into Annex-B start code [00 00 00 01].
            let mut annex_b = Vec::with_capacity(raw_data.len() + 16);
            let mut offset = 0;
            while offset + 4 <= raw_data.len() {
                let len = u32::from_be_bytes([
                    raw_data[offset],
                    raw_data[offset + 1],
                    raw_data[offset + 2],
                    raw_data[offset + 3],
                ]) as usize;
                offset += 4;
                if offset + len > raw_data.len() {
                    // Truncated NAL or already Annex-B
                    break;
                }
                annex_b.extend_from_slice(&ANNEX_B_START_CODE);
                annex_b.extend_from_slice(&raw_data[offset..offset + len]);
                offset += len;
            }

            // Fallback if parsing length prefixes yielded nothing (e.g. data was already Annex-B)
            let final_annex_b = if annex_b.is_empty() {
                if raw_data.starts_with(&ANNEX_B_START_CODE) {
                    raw_data.to_vec()
                } else {
                    let mut b = Vec::with_capacity(ANNEX_B_START_CODE.len() + raw_data.len());
                    b.extend_from_slice(&ANNEX_B_START_CODE);
                    b.extend_from_slice(raw_data);
                    b
                }
            } else {
                annex_b
            };

            let now_us = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_micros() as u64)
                .unwrap_or(0);

            let packed = pack_frame(is_keyframe, now_us, &final_annex_b);

            match frame_tx.try_send(packed) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(_)) => {
                    debug!("dropping RTSP video frame: IPC consumer lagging");
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    break;
                }
            }
        }
    }

    Ok(())
}
