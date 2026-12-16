# 075 — RTK GPS corrections (NTRIP + serial base station)

Read `AGENTS.md` first. Pure Rust. Allowed new dependency: `base64 = "0.22"` (already in
the lock file). Serial via the existing `tokio-serial` setup in lunar-core.

## Goal
Forward RTCM3 correction data to the vehicle as `GPS_RTCM_DATA` (msg 233) so its GPS gets
RTK Float/Fixed — like QGC/Mission Planner "RTK inject". Two sources:
1. **NTRIP client** (internet caster, e.g. TUSAGA-Aktif or RTK2go): host, port, mountpoint,
   username, password, optional "send my position (GGA)" for VRS casters.
2. **Serial base station** (u-blox F9P/M8P etc. on a COM port, already streaming RTCM3),
   port + baud.

## Core (`crates/lunar-core/src/rtk/`, unit-tested, no UI)
- `rtcm.rs`: streaming RTCM3 frame parser: preamble `0xD3`, 6 reserved bits + 10-bit
  length, payload, CRC-24Q check; resync on bad CRC; yields whole frames and the message
  type (first 12 bits of payload). Tests with a real captured frame (hand-build one with a
  correct CRC in the test), split across chunk boundaries, garbage in between, bad CRC.
- `inject.rs`: `fn rtcm_to_mavlink(frame: &[u8], seq: &mut u8) -> Vec<GPS_RTCM_DATA_DATA>`
  per the MAVLink spec: ≤180 bytes → one message, flags = seq<<3; >180 → fragments of 180
  (max 4, i.e. ≤720 bytes, else drop + count), flags bit0 = 1, bits1-2 = fragment index,
  bits3-7 = sequence id (5 bits, wraps), `len` = bytes in this fragment. Tests for 1, 2,
  4 fragments, >720 dropped, sequence wrap.
- `ntrip.rs`: NTRIP v1/v2 client over `tokio::net::TcpStream`: request
  `GET /<mount> HTTP/1.1` (v2 header `Ntrip-Version: Ntrip/2.0`, `User-Agent:
  NTRIP LunarGCS/<ver>`, Basic auth with base64), accept `ICY 200 OK` or `HTTP/1.x 200`;
  handle `401` (wrong credentials) and `SOURCETABLE 200` (wrong mountpoint) as clear
  errors; chunked transfer encoding for v2. Optional GGA: every 10 s send a `$GPGGA`
  sentence built from the vehicle position (helper `fn gga_sentence(lat, lon, alt_msl,
  fix, sats, utc)` with correct NMEA checksum, unit-tested). Auto-reconnect with backoff
  (2 s → 30 s). A `fetch_sourcetable(host, port)` helper that lists mountpoints.
- `source.rs`: `RtkSource` enum (Ntrip{..} | Serial{port, baud}), and
  `RtkInjector::start(source, sender: LinkSender, target, position_rx) -> RtkHandle`
  running on tokio; `RtkHandle::status()` → `RtkStatus { state: Connecting | Streaming |
  Error(String) | Stopped, bytes_per_s, total_bytes, frames_by_type: BTreeMap<u16,u64>,
  dropped, last_frame_at }`; `stop()`. No `unwrap()`.

## App (`lunar-app`)
- Session: `start_rtk(source)`, `stop_rtk()`, `rtk_status()`. Requires a connected vehicle
  and the `FlightControl` permission (it writes to the vehicle link). Stops on disconnect.
- Settings persisted in `AppSettings.rtk`: last source type, NTRIP host/port/mountpoint/
  username, GGA toggle, serial port/baud. **Password is saved only if "Remember password"
  is ticked** (default off); otherwise session only.

## UI
- Settings → new tab **"RTK"**: source picker (NTRIP / Serial base), fields, "Mountpoint
  listesi" button (sourcetable → pick list), Start/Stop, live status card: state, data
  rate (B/s), RTCM message types seen (e.g. 1005, 1077, 1087, 1097, 1127, 1230 with
  counts), dropped, and the vehicle's GPS fix type from telemetry (No RTK / RTK Float /
  RTK Fixed) — the real value from GPS_RAW_INT, never assumed from injection.
- Top bar: small "RTK" badge only while injecting: green = streaming and vehicle reports
  RTK Fixed, amber = streaming (Float or not yet), red = error. Tooltip with rate.
- `--settings-tab rtk` must work for screenshots. Fits 1024x600; TR + EN.

## Tests
Unit tests above + a session test that injection is refused without a vehicle / without
permission. An `#[ignore]` test that runs the NTRIP client against an in-process fake
caster on `127.0.0.1:0` (serves `ICY 200 OK` then two RTCM frames) and checks two
`GPS_RTCM_DATA` messages reach a fake vehicle socket.

## Files you may change
`crates/lunar-core/Cargo.toml` (base64), `crates/lunar-core/src/{lib.rs,rtk/**}`,
`crates/lunar-app/src/{session.rs,settings.rs,telemetry.rs}`,
`crates/lunar-gcs/src/{app.rs,pages/settings.rs,widgets/shared.rs}`, the top bar file,
`crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`.

## Acceptance
fmt / clippy `-D warnings` / `cargo test --workspace` pass; no `unwrap()`/`expect()`
outside tests.
