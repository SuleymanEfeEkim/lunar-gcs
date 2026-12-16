# 061 — Analysis v2, part 1: open ArduPilot DataFlash `.bin` logs and chart them

Logs already download to `~/.lunaruav/logs/` (Analysis → Logs tab), but the app cannot open them.
Mission Planner's most used feature is the log graph. Add it.

## A. Parser — new `crates/lunar-core/src/logs/dataflash.rs` (+ `pub mod dataflash;` in `logs/mod.rs`)
ArduPilot DataFlash binary format:
- Every message starts with header bytes `0xA3 0x95` then a 1-byte message type id.
- Type 128 is `FMT`: payload = `Type:u8, Length:u8 (whole message incl. 3-byte header), Name:char[4],
  Format:char[16], Columns:char[64]` (strings NUL-padded, columns comma-separated).
- Other messages: payload decoded by their FMT format string. Format chars (little-endian):
  `a`=i16[32], `b`=i8, `B`=u8, `h`=i16, `H`=u16, `i`=i32, `I`=u32, `f`=f32, `d`=f64,
  `n`=char[4], `N`=char[16], `Z`=char[64], `c`=i16*0.01, `C`=u16*0.01, `e`=i32*0.01, `E`=u32*0.01,
  `L`=i32 lat/lon *1e-7, `M`=u8 flight mode, `q`=i64, `Q`=u64.
- `FMTU` / `UNIT` / `MULT` messages exist; parse them if simple, otherwise ignore (optional).
- Robustness: logs can be truncated or have junk. On a bad header or unknown type, skip forward
  byte-by-byte to the next `0xA3 0x95` (resync). Never panic, never index out of bounds, no unwrap.
  A message whose length runs past the end of the file is dropped.

API (keep it this small):
```rust
pub struct DfLog { /* private */ }
pub struct DfSeries { pub t_s: Vec<f64>, pub v: Vec<f64> }   // time in seconds from first TimeUS
impl DfLog {
    pub fn parse(bytes: &[u8]) -> Result<DfLog, DfError>;      // DfError: thiserror, bilingual Display via lunar_core::lang::pick
    pub fn message_names(&self) -> Vec<String>;                // sorted, only types that have >=1 message
    pub fn fields(&self, msg: &str) -> Vec<String>;            // numeric columns only (no TimeUS, no strings)
    pub fn series(&self, msg: &str, field: &str, instance: Option<u8>) -> Option<DfSeries>;
    pub fn instances(&self, msg: &str) -> Vec<u8>;             // values of an `I`/`Instance`/`C`(IMU id) column if the message has one, else empty
    pub fn messages_text(&self) -> Vec<(f64, String)>;         // MSG / STATUSTEXT text with time
    pub fn mode_changes(&self) -> Vec<(f64, u8, String)>;      // MODE messages: time, mode number, name if present
    pub fn duration_s(&self) -> f64;
}
```
- Time base: the `TimeUS` column (u64/`Q`) of each message; messages without TimeUS are skipped for
  series. t = (TimeUS − first TimeUS in the log) / 1e6.
- Store decoded values compactly (e.g. per message type: columns as `Vec<f64>`), so a 50 MB log fits in
  memory. Parsing a 20 MB log must take < 2 s in release.
- Unit tests (required): build a synthetic log in the test (FMT for FMT + a `TST` message with
  `QfhB` columns `TimeUS,Val,H,B`), include a corrupted byte run and a truncated last message; assert
  names, fields, series values, resync, and that `parse` of random bytes returns Ok/Err without panic.
  Do **not** commit real `.bin` files.

## B. UI — new tab "Log grafikleri / Log charts" in `crates/lunar-gcs/src/pages/analysis.rs`
(`AnalysisTab::LogCharts`, after Plot, before Logs).
- Top row: "Log aç (.bin)" button (rfd file dialog, filter `bin`/`BIN`, start in `~/.lunaruav/logs`)
  and a dropdown of `.bin` files already in `~/.lunaruav/logs/` (newest first). In the existing Logs tab,
  each downloaded log row gets an "Grafikte aç / Open in charts" button that switches to this tab.
- Parse in a background `std::thread` (never block the UI); show a spinner + file name while parsing;
  show the parser error text if it fails.
- Left column (~260 px): search box + list of message types; expanding one lists numeric fields with a
  checkbox each. Up to 6 series at once, each a distinct theme plot color. Instance selector when the
  message has instances (e.g. VIBE 0/1, BAT 0/1).
- Presets (chips above the list), each just selects fields:
  - "Titreşim / Vibration": VIBE.VibeX, VibeY, VibeZ (+ dashed guide lines at 30 and 60 m/s²)
  - "Batarya / Battery": BAT.Volt, BAT.Curr
  - "GPS": GPS.NSats, GPS.HDop
  - "EKF": XKF4.SV, SP, SH, SM (or NKF4 if XKF4 is absent)
  - "Yükseklik / Altitude": CTUN.Alt, CTUN.DAlt, BARO.Alt
  - "Tutum / Attitude": ATT.Roll, DesRoll, Pitch, DesPitch
  Missing messages/fields are skipped silently (just show what exists).
- Plot: `egui_plot` (already a dependency), x = seconds, shared x-axis, legend, zoom/pan with mouse,
  double-click resets. Vertical markers for mode changes with the mode name; hover shows time + values.
- Summary strip above the plot: duration (mm:ss), message count, max vibration if VIBE exists,
  min battery voltage if BAT exists, number of ERR messages. Values come only from the log — no guesses.
- A "Mesajlar / Messages" toggle shows `messages_text()` in a list under the plot (time + text).
- Must fit 1024x600 and 1280x720, dark and light themes.

## i18n
All new strings in `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`. Correct Turkish UTF-8.

## Files you may touch
- `crates/lunar-core/src/logs/dataflash.rs` (new), `crates/lunar-core/src/logs/mod.rs` (one `pub mod` line)
- `crates/lunar-gcs/src/pages/analysis.rs`, `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
- `crates/lunar-gcs/Cargo.toml` only if `rfd`/`egui_plot` is not yet a dependency there
Nothing else.

## Rules
- AGENTS.md. No unwrap/expect/panic/indexing that can panic in `dataflash.rs` (use `get()`, `checked_*`).
- No new crates except ones already in `[workspace.dependencies]`.
- Read-only: this feature never sends anything to the vehicle.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.

## Done when
- Unit tests above pass; fmt, clippy (-D warnings), workspace tests pass.
- A real ArduCopter SITL `.BIN` (reviewer tests with one) opens, presets draw lines, mode markers show.
