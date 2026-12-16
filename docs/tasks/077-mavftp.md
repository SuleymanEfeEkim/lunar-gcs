# 077 — MAVFTP: fast parameter download, file browser, Lua scripts

Read `AGENTS.md` first. Pure Rust, no new crates. Talks to the vehicle and can write
files on its SD card: real replies only (FTP ACK/NAK), safety rules below.

## Core: `crates/lunar-core/src/ftp/` (unit-tested with a fake FTP server)
MAVLink FTP over `FILE_TRANSFER_PROTOCOL` (msg 110), spec:
https://mavlink.io/en/services/ftp.html — payload header: seq u16, session u8, opcode u8,
size u8, req_opcode u8, burst_complete u8, padding u8, offset u32, data[239].
- Opcodes: TerminateSession 1, ResetSessions 2, ListDirectory 3, OpenFileRO 4,
  ReadFile 5, CreateFile 6, WriteFile 7, RemoveFile 8, CreateDirectory 9,
  RemoveDirectory 10, OpenFileWO 11, TruncateFile 12, Rename 13, CalcFileCRC32 14,
  BurstReadFile 15; replies ACK 128 / NAK 129 with error codes (Fail, FailErrno,
  InvalidDataSize, InvalidSession, NoSessionsAvailable, EOF, UnknownCommand,
  FileExists, FileProtected, FileNotFound).
- `FtpClient` (on the existing `LinkSender` + incoming frame stream, target sysid/compid,
  `target_network = 0`): `list(path) -> Vec<Entry{name, kind: File|Dir|Skip, size}>`
  (paged by offset until EOF), `read(path, progress) -> Vec<u8>` using **BurstReadFile**
  with gap detection and re-request of missing offsets (fallback to ReadFile if burst
  is NAKed), `write(path, data, progress)` (CreateFile + WriteFile chunks + Terminate),
  `remove`, `mkdir`, `rmdir`, `rename`, `crc32(path)` (verify after write using the
  same CRC32 as ArduPilot: crc_crc32, poly 0xEDB88320). One session at a time, per-request
  timeout 1 s with 5 retries (same seq on retry), whole-op cancel token.
  Always TerminateSession at the end, also on error/cancel.
- Parameters: ArduPilot `@PARAM/param.pck` (4.1+). Parser for the packed format
  (header magic 0x671B / 0x671C with defaults, num_params, total; entries with type/flags,
  common-prefix compression of names, value per type; defaults when flags say so). Tests
  with a hand-built buffer. `ParamClient::pull_all` tries FTP first (if the vehicle
  advertises `MAV_PROTOCOL_CAPABILITY_FTP` in AUTOPILOT_VERSION) and falls back to the
  existing PARAM_REQUEST_LIST path on any FTP error; the result fills the same cache so
  everything else works unchanged. Status shows which method was used.

## App + UI
- Session: `ftp_list`, `ftp_download(path, dest)`, `ftp_upload(src, path)`,
  `ftp_delete`, `ftp_mkdir` — `Permission::VehicleConfig` for writes, `ViewTelemetry`
  for list/download. **Writes, deletes and uploads are refused while armed.** Plugins
  get no FTP access.
- New Analysis tab **"Dosyalar / Files"** (file browser): path bar, list with size,
  folders first, double-click to open folder, Download (save dialog via the existing
  file-dialog helper), Upload, New folder, Delete (confirm dialog naming the file),
  progress bar with cancel, real NAK messages shown in plain words.
- **Lua scripts** shortcut in the same tab: opens `/APM/scripts` (creates it if missing,
  after asking), "Script yükle" uploads a `.lua` file with a confirm dialog that says the
  script runs on the flight controller after reboot and can change vehicle behaviour, and
  reminds that `SCR_ENABLE=1` is needed (shows the current value; does not change it).
  After upload: verify with `crc32`, show ✓ only if it matches.
- Parameters page: small label "FTP ile indirildi (x.x s)" / "MAVLink ile indirildi".

## Tests
Fake FTP server in tests (in-memory file tree, answers ACK/NAK, can drop packets to test
burst gap recovery and retries): list paging, burst read with a missing chunk, write +
crc verify, NAK FileNotFound mapped to a clear error, terminate on cancel, param.pck
parse. `#[ignore]` SITL test: pull params via FTP and compare count with the classic
method; list `/` and `@PARAM`.

## Files you may change
`crates/lunar-core/src/{lib.rs,ftp/**,params/**,connection.rs}` (connection only to
expose the FTP frames / capability bit), `crates/lunar-app/src/{session.rs,lib.rs,ftp.rs}`,
`crates/lunar-gcs/src/pages/{analysis.rs,parameters.rs}`, new
`crates/lunar-gcs/src/pages/files.rs` (+ `pages/mod.rs`), `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`,
`crates/lunar-gcs/src/app.rs` (`--analysis-tab files` flag only, if there's such a flag
pattern; otherwise skip).

## Acceptance
fmt / clippy `-D warnings` / `cargo test --workspace` pass; no `unwrap()`/`expect()`
outside tests; fits 1024x600; TR + EN.
