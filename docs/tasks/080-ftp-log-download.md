# 080 — DataFlash log download over MAVFTP

Read `AGENTS.md` first. Pure Rust, no new crates. Read-only on the vehicle (no FTP
writes in this task). Real replies only: never show a log as downloaded unless the
whole file arrived and its size matches.

## Why
The Analysis "Loglar" tab downloads `.BIN` logs with LOG_REQUEST_DATA (90-byte chunks),
which is very slow (minutes for a few MB). Task 077 added a working MAVFTP client
with BurstReadFile. Use it for logs when the vehicle supports FTP, keep the old path
as fallback.

## Core / app
- New module `crates/lunar-app/src/log_ftp.rs` (add to `lib.rs`):
  - `pub fn log_number_from_name(name: &str) -> Option<u16>`: accepts `00000012.BIN`,
    `12.BIN`, case-insensitive extension; anything else (`LASTLOG.TXT`, `.`, dirs) -> None.
  - `pub const LOG_DIR_CANDIDATES: &[&str] = &["/APM/LOGS", "logs", "/logs"];`
    (Cube SD card, SITL working dir).
  - `pub async fn find_log_path(list: impl Fn(&str) -> Fut, id: u16) -> Option<(String, u64)>`
    (or an equivalent shape that is easy to unit-test with a fake lister): list each
    candidate dir in order, the first dir that lists without error and contains a file
    whose number == id wins; returns full remote path and the listed size.
    Unit tests with a fake lister (Cube layout, SITL layout, missing log, error dirs).
- `Session`:
  - `pub fn ftp_available(&self) -> bool` — true only when the FTP client exists AND the
    vehicle advertised the FTP capability (reuse whatever 077 stores for
    `ftp_capable`; do not guess). If 077 has no readable flag, add a getter to the
    existing state, do not invent a new protocol probe.
  - `pub fn spawn_log_download_ftp(&self, id: u16, expected_size: u32, dest: PathBuf,
    cancel: FtpCancelToken) -> UnboundedReceiver<Result<LogFtpOutcome, String>>`:
    `ViewTelemetry` permission; find path with `find_log_path` (via the existing FTP
    list), download with the existing `run_ftp_download` into `dest.with_extension("part")`,
    then check size: FTP size must equal the listed size, and if `expected_size > 0`
    it must equal that too (ArduPilot reports the same size in LOG_ENTRY). On match,
    rename `.part` to `dest`; on mismatch delete `.part` and return an error. Progress
    goes through the existing `ftp_progress` slot.
  - `LogFtpOutcome { remote_path: String, bytes: u64, elapsed: Duration }`.
  - If the path is not found or any FTP step fails, return `Err` with a clear message
    tagged so the UI can fall back (e.g. an enum `LogFtpError::{NotSupported, NotFound,
    Transfer(String), SizeMismatch{got, want}}` mapped to text in the UI).

## UI: `crates/lunar-gcs/src/pages/analysis.rs` (logs tab only)
- Download button per log: if `session.ftp_available()`, use FTP first; on
  `NotSupported`/`NotFound`/`Transfer` fall back automatically to the existing
  `log_client().start_download` and show a small note "FTP olmadı, klasik yöntemle
  indiriliyor". On `SizeMismatch` do not fall back silently: show the error.
- Progress bar uses `session.ftp_progress()` during FTP download, existing progress
  otherwise. Show the method next to the bar: "FTP" / "Klasik (yavaş)".
- When done, show "İndirildi: <file> (<size>, <seconds> s, FTP)".
- Cancel button cancels the FTP token (and the classic download as today).
- i18n: new keys in `i18n/mod.rs`, `tr.rs`, `en.rs` only. Must fit 1024x600.

## Files allowed
- `crates/lunar-app/src/log_ftp.rs` (new), `crates/lunar-app/src/lib.rs`,
  `crates/lunar-app/src/session.rs`, `crates/lunar-app/src/ftp.rs` (small getters only)
- `crates/lunar-gcs/src/pages/analysis.rs`, `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
- Nothing else. No changes to `lunar-core/src/ftp/*`, connection.rs or the log engine.

## Acceptance
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` pass.
- Unit tests: name parsing, dir discovery, size mismatch deletes `.part`.
- No `unwrap()`/`expect()` outside tests. No new dependencies.
- SITL (Claude checks): arm/disarm once to create a log, then download it via FTP;
  size equals LOG_ENTRY size and the file starts with the DataFlash header
  (bytes `A3 95`).
