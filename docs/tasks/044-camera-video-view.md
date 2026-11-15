# 044 — Camera video on the Fly screen (H.264 over RTP/UDP or RTSP)

## Goal
Show the drone's camera on the Fly screen as a picture-in-picture window, using the
existing `lunar-video` receiver (it already depacketizes RTP H.264 and RTSP into
Annex-B access units). Add H.264 decoding with the `openh264` crate.

## Files you may touch
- `crates/lunar-gcs/Cargo.toml` — add `lunar-video = { workspace = true }` and `openh264 = "0.9.10"` (BSD-2-Clause, checked by Claude).
- `crates/lunar-gcs/src/video.rs` (new), `crates/lunar-gcs/src/main.rs` or `lib.rs` (module line only)
- `crates/lunar-gcs/src/app.rs` (create/own the video view, CLI flag, pass to fly page)
- `crates/lunar-gcs/src/pages/fly.rs` (draw the PiP window)
- `crates/lunar-gcs/src/pages/settings.rs` (new "Video" tab)
- `crates/lunar-app/src/settings.rs` — add `video_enabled: bool` (default false) and `video_url: String` (default `"udp://0.0.0.0:5600"`), both `#[serde(default)]` so old settings files still load; add a unit test for loading an old file without these fields.
- `Cargo.lock`

## Design
1. `video.rs`: `pub struct VideoView` with:
   - `start(&mut self, url: &str, rt: &tokio::runtime::Handle, ctx: &egui::Context)`: creates `lunar_video::VideoManager`, a bounded `tokio::sync::mpsc::channel::<Vec<u8>>(8)`, calls `start_stream` on the runtime, and spawns ONE std thread that receives frames (`blocking_recv`), strips the 9-byte header made by `lunar_video::rfc6184::pack_frame` (byte0 keyframe flag, bytes1..9 timestamp), decodes the Annex-B data with `openh264::decoder::Decoder`, converts YUV to RGBA (`write_rgba8` or the crate's helper), stores the newest `egui::ColorImage` in `Arc<Mutex<Option<..>>>` with a frame counter + `Instant` of last frame, and calls `ctx.request_repaint()`.
   - `stop(&mut self)`: stops the stream and lets the thread exit when the channel closes.
   - `latest(&mut self, ctx) -> Option<&egui::TextureHandle>`: uploads a new image only when the counter changed (reuse one `TextureHandle`, `set` it; do not create a texture per frame).
   - `status() -> VideoStatus { Off, Waiting, Live { fps: f32, width: u32, height: u32 }, Stalled, Error(String) }` — `Waiting` until the first decoded frame; `Stalled` if no frame for 2 s. fps measured from real decoded frames (moving 1 s window). No fake values.
   - Decoder errors on single frames are logged with `tracing::debug!` and skipped (keep going until the next keyframe); no panic, no unwrap/expect.
2. `app.rs`: own `VideoView`; start it at launch when `settings.video_enabled`, restart when the URL/enable setting changes, stop on exit. New CLI flag `--video <url>` that enables video with that URL for this run only (used for screenshots/tests; do not save it).
3. `fly.rs`: PiP window bottom-left of the map (above the attribution text, not covering the left action strip or the instrument panel), 16:9, width 300 px (fits 1024x600). Shows the texture with correct aspect (letterbox). When not live show a dark box with one muted line: "Video bekleniyor…" / "Video durdu" / "Video hatası: …". Small corner label with real fps + resolution when live, e.g. "30 fps · 640x360". A small button toggles "büyüt": video fills the map area and the map becomes the PiP (QGC style swap). Hidden entirely when `video_enabled` is false.
4. `settings.rs`: "Video" tab: checkbox "Kamera görüntüsünü göster", text field for the URL with hint `udp://0.0.0.0:5600 veya rtsp://192.168.144.25:8554/main.264`, a short muted line explaining both formats, and the live status line from `VideoView::status()`. Save settings on change.

## Rules
- AGENTS.md rules. No unwrap/expect outside tests. Turkish UI text. Must fit 1024x600.
- No fake frames, no placeholder images pretending to be video.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Done when
clippy clean, tests green, and Claude sees a live ffmpeg test stream (`ffmpeg -re -f lavfi -i testsrc=size=640x360:rate=30 -c:v libx264 -profile:v baseline -tune zerolatency -f rtp rtp://127.0.0.1:5600`) in the Fly screen PiP with a real fps label.
