//! End-to-end check with a real H.264 RTP stream from ffmpeg's test source.
//!
//! ```text
//! cargo test -p lunar-video --test ffmpeg_udp -- --ignored --nocapture
//! ```
//! Needs `ffmpeg` on PATH.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::Stdio;
use std::time::Duration;

use lunar_video::VideoManager;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs ffmpeg on PATH"]
async fn ffmpeg_rtp_h264_frames_arrive() {
    let manager = VideoManager::new();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(16);
    let id = manager
        .start_stream("udp://127.0.0.1:5602", tx)
        .await
        .expect("start udp stream");

    let mut ffmpeg = tokio::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-re",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=640x360:rate=30",
            "-t",
            "6",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            "-g",
            "30",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "rtp",
            "rtp://127.0.0.1:5602?pkt_size=1200",
        ])
        .stdout(Stdio::null())
        .spawn()
        .expect("spawn ffmpeg");

    let mut frames = 0usize;
    let mut keyframes = 0usize;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while let Ok(Some(frame)) = tokio::time::timeout_at(deadline, rx.recv()).await {
        frames += 1;
        if frame.first().is_some_and(|b| b & 1 == 1) {
            keyframes += 1;
        }
        if frames >= 90 {
            break;
        }
    }
    let _ = ffmpeg.kill().await;
    manager.stop_stream(&id).ok();

    println!("frames={frames} keyframes={keyframes}");
    assert!(
        frames >= 60,
        "expected ~30 fps of access units, got {frames}"
    );
    assert!(keyframes >= 1, "no keyframe seen");
}
