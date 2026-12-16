# 063 — Analysis v2, part 2: telemetry recording (.tlog) and flight replay

Every connection should leave a standard `.tlog` (the format QGroundControl and Mission Planner read),
and the app should replay it: track on a map, values, attitude, mode, with play/pause/seek.

## A. `.tlog` format (new `crates/lunar-core/src/logs/tlog.rs`, + `pub mod tlog;` in `logs/mod.rs`)
A tlog is a plain concatenation of records: **8-byte big-endian u64 = Unix time in microseconds**, followed
by one complete MAVLink packet (v1 or v2, as on the wire). Nothing else (no header).

```rust
/// Background writer. Cheap to clone; `record` never blocks (bounded channel, drop + count on overflow).
#[derive(Clone)] pub struct TlogSink { /* mpsc::SyncSender or tokio mpsc + std thread with BufWriter */ }
impl TlogSink {
    pub fn create(path: &Path) -> Result<TlogSink, TlogError>;   // creates parent dir, starts writer thread
    pub fn record(&self, header: MavHeader, msg: &MavMessage);    // timestamps now (SystemTime), encodes v2
    pub fn path(&self) -> &Path;
    pub fn dropped(&self) -> u64;
}
// writer thread: BufWriter, flush at least every 1 s, exits and flushes when all senders are dropped.

pub struct TlogEntry { pub t_us: u64, pub header: MavHeader, pub msg: MavMessage }
pub fn read_tlog(bytes: &[u8]) -> Result<Vec<TlogEntry>, TlogError>;
// Robust like the DataFlash parser: skip undecodable packets, resync on junk, stop cleanly on a truncated
// tail, never panic. Use the existing codec (`link::codec::encode_v2`, the `mavlink` crate's raw reader).
```
`TlogError`: manual bilingual `Display` via `lunar_core::lang::pick` (same pattern as 059).
Unit tests: write 3 records to a temp file with `TlogSink`, drop it, `read_tlog` returns them in order with
the same messages; junk bytes between records are skipped; a truncated last record is ignored; random bytes
don't panic.

## B. Recording hook
- `crates/lunar-core/src/connection.rs`: add `pub tlog: Option<crate::logs::tlog::TlogSink>` to
  `ConnectionOptions` (Default `None`). In the run loop, right where an accepted frame is unpacked
  (`Some(Incoming::Frame(frame)) => *frame`), call `sink.record(frame.header, &frame.message)` if set.
  Rejected (unsigned/foreign) packets are **not** recorded. That is the only change in `connection.rs`:
  do not touch command, arming, signing or mission logic.
- `crates/lunar-app/src/settings.rs`: `#[serde(default = "default_true")] pub tlog_enabled: bool` (default true).
- `crates/lunar-app/src/session.rs`, where the default `ConnectionOptions` is built for a GUI connection
  (around `let opts = options.unwrap_or_else(|| ConnectionOptions { ... })`): if `tlog_enabled`, create
  `~/.lunaruav/tlogs/YYYY-MM-DD_HH-MM-SS.tlog` (local time if available, else UTC; no new crate — format
  from `SystemTime` yourself) and pass the sink. If creating the file fails, log a warning, show one
  event in the session log, and connect anyway without recording. Expose the current recording path in
  the session snapshot (`recording_tlog: Option<PathBuf>`) so the UI can show it.
  Only pass the settings value in through whatever the session already receives; if settings are not
  reachable there, add a field to the session config used by `connect`.

## C. UI
- Settings → General: toggle "Telemetri kaydı (.tlog) / Record telemetry (.tlog)" with description
  "Her bağlantıda ~/.lunaruav/tlogs klasörüne kaydedilir / Saved to ~/.lunaruav/tlogs on every connection".
- Top bar: while recording, a small red dot + "REC" chip next to the connection status, tooltip = file path.
  Must still fit 1024x600 (hide the text, keep the dot, when the bar is compact).
- Analysis page: new tab "Uçuş tekrarı / Replay" (after Log charts):
  - "Tlog aç" button (rfd, filter `tlog`, start in `~/.lunaruav/tlogs`) + dropdown of files in that folder,
    newest first, showing date and size. Parse in a background thread with a spinner.
  - Left: map (walkers, reuse the satellite/street tiles from `widgets/map_view.rs::MapState` — pass
    `&mut MapState` in, don't create a second tile cache) with the whole flight track as a polyline from
    GLOBAL_POSITION_INT (fallback GPS_RAW_INT), home if HOME_POSITION exists, and a vehicle arrow at the
    current replay time with its heading. "Fit track" button.
  - Right: values at the replay time — mode (from HEARTBEAT custom_mode, use existing ArduCopter mode name
    helper), armed, relative altitude, ground speed, climb, heading, battery V/%, GPS fix/sats, and the last
    STATUSTEXT lines up to that time. A small attitude indicator (reuse the drawing in
    `widgets/instrument_panel.rs` if it can be called with plain roll/pitch values; else draw a simple one).
  - Bottom: play/pause, speed 1×/2×/4×/10×, time slider (mm:ss / total), mode-change ticks on the slider.
  - A clear "TEKRAR — canlı değil / REPLAY — not live" badge on the replay view. Replay never touches the
    live session, never sends anything, and never feeds the Fly page.
- All new strings in `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`; correct Turkish UTF-8.

## Files you may touch
- `crates/lunar-core/src/logs/tlog.rs` (new), `crates/lunar-core/src/logs/mod.rs` (one line)
- `crates/lunar-core/src/connection.rs` (only the option field + one `record` call)
- `crates/lunar-app/src/settings.rs`, `crates/lunar-app/src/session.rs` (recording setup + snapshot field)
- `crates/lunar-gcs/src/pages/{analysis,settings}.rs`, `crates/lunar-gcs/src/widgets/{top_bar,connection_bar,instrument_panel,map_view}.rs`
  (`map_view.rs` / `instrument_panel.rs` only to expose small reusable helpers, no behavior change)
- `crates/lunar-gcs/src/widgets/replay_view.rs` (new) + `widgets/mod.rs` (one line), `crates/lunar-gcs/src/app.rs` (pass `&mut MapState` to the analysis page)
- `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
Nothing else. No new dependencies.

## Rules
- AGENTS.md. No unwrap/expect/panic in library code. Recording must never block or slow the link task.
- No fake data: the replay view shows only what is in the file; missing values show "—".
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.

## Done when
- Connecting to SITL creates a growing `.tlog` in `~/.lunaruav/tlogs/` (reviewer checks with SITL), REC chip shows.
- That file opens in Replay: track drawn, arrow moves on play, values change, seek works.
- Unit tests above; fmt, clippy (-D warnings), workspace tests pass.
