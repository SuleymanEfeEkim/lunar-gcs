# 016 — UAV camera video widget (RTSP / UDP-RTP H.264 / MJPEG-HTTP)

Read `AGENTS.md` and the widget system (`ui/src/components/widgets/*`, `ui/src/store/layout.ts`). User request: a camera view on the main page from whatever source the UAV provides over TCP/UDP.

## Approach (decided)
- **MJPEG over HTTP** (`http://…/stream.mjpg`): plain `<img>` in the widget, no backend.
- **RTSP (H.264)** and **UDP RTP H.264** (`udp://0.0.0.0:5600`, the common companion/GStreamer default): Rust receives and depacketises to H.264 access units (Annex-B), the UI decodes with **WebCodecs `VideoDecoder`** (hardware accelerated in WebView2) and draws to a `<canvas>`.
  - RTSP client: crate `retina` (MIT/Apache) — you may add it to a NEW crate `crates/lunar-video` (do not add it to lunar-core).
  - UDP RTP: implement RFC 6184 depacketisation yourself (single NAL, FU-A, STAP-A) in `lunar-video`, with unit tests on synthetic packets.
  - Transport to the UI: Tauri `ipc::Channel<Vec<u8>>` per stream with a small header (key-frame flag, timestamp); drop frames when the UI lags (never queue unbounded).
- Video never goes through the MAVLink link or the event bus (SPEC §4.1).

## Files you MAY create / edit
`crates/lunar-video/*` (new crate; add to workspace members), root `Cargo.toml` (members only), `src-tauri/Cargo.toml` (depend on lunar-video), `src-tauri/src/*` (commands `video_start(url) -> stream id`, `video_stop(id)`), `ui/src/components/widgets/*` (new `camera` widget type in the registry, default 480×270, min 240×135, multiple instances allowed), `ui/src/lib/video.ts`, i18n, tests.

## Widget UX
- Empty state: URL input with examples and quick-picks (`udp://0.0.0.0:5600`, `rtsp://192.168.144.25:8554/main.264` (SIYI default), `http://…/mjpg`), "Bağlan".
- Playing: video fills the widget (object-fit contain), small overlay with source, fps, latency estimate, a stop button; full-screen toggle; "Bağlantı yok" overlay after 3 s without frames; auto-reconnect every 3 s.
- Never shows fake video: no placeholder imagery.

## Verify (only these commands, typed exactly)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test'.
Note for Claude: real-stream test with `ffmpeg`/GStreamer test source is done by Claude afterwards if available.
