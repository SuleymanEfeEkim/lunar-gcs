# 081 — Share the vehicle link on the network (MAVLink forwarding)

Read `AGENTS.md` first. Pure Rust, no new crates. This sends vehicle traffic to other
devices and can pass their packets to the vehicle: **safety-critical**, Claude reviews
line by line.

## Why
One PC holds the telemetry radio / USB. Team members want to connect from a phone
(QGroundControl, Mission Planner, later Lunar GCS Android) or another PC running Lunar
GCS over Wi-Fi/LAN: one person flies, another inspects parameters, logs, map. Same idea
as Mission Planner "MAVLink Mirror" and QGC "MAVLink forwarding".

## Core: `crates/lunar-core/src/link/` (small, tested)
- `LinkOptions.raw_tap: Option<tokio::sync::broadcast::Sender<Arc<[u8]>>>`
  (default `None`). In `RxContext::deliver`, when set, send the packet's exact wire
  bytes (`raw.raw_bytes()`) **only for packets that passed the security check** (not
  rejected ones). Never block: `broadcast::send` errors are ignored.
- `LinkSender::send_raw(&self, bytes: Vec<u8>) -> Result<(), LinkError>`: pushes the
  bytes unchanged to the outgoing queue. **Never re-signs and never rewrites sequence
  or sysid** (forwarded packets keep the client's identity; re-signing would hand our
  signing key to anyone on the network). Doc comment must say this.
- Expose the tap through `Connection` the simplest way (e.g. `ConnectionOptions` or the
  `open_with` link options carry it) and `Connection::sender()` already exists.
- Unit tests: tap receives accepted packet bytes, not rejected ones; `send_raw` bytes
  arrive unchanged on a UDP peer.

## App: `crates/lunar-app/src/share.rs` (new) + session wiring
- `ShareConfig { enabled: bool, port: u16 (default 14551), targets: Vec<String>
  ("ip:port" pushed to even before they speak, e.g. a phone's QGC on 14550),
  mode: ShareMode }`, stored in `AppSettings` (`settings.rs`), default disabled.
- `ShareMode::ReadOnly` (default) | `ShareMode::FullControl`.
- `ShareServer`: binds `0.0.0.0:<port>` UDP when the session is connected and sharing
  is enabled; stops on disconnect or when disabled. Bind error -> clear error in UI
  (port in use), never panic. Refuse a port equal to the session's own UDP listen port.
- Vehicle -> clients: every tapped packet goes to all live peers (heard within 30 s,
  max 16; reuse the idea of `sim.rs` peer tracking, but put the reusable part in
  `share.rs`) plus the fixed `targets`.
- Clients -> vehicle: parse each datagram into raw MAVLink packets (use the existing
  codec helper), then per packet:
  - **ReadOnly**: forward only this allowlist, drop the rest and count it per client:
    HEARTBEAT, TIMESYNC, SYSTEM_TIME, PARAM_REQUEST_READ, PARAM_REQUEST_LIST,
    MISSION_REQUEST_LIST, MISSION_REQUEST_INT, MISSION_REQUEST, MISSION_ACK (download
    side only), LOG_REQUEST_LIST, LOG_REQUEST_DATA, LOG_REQUEST_END,
    REQUEST_DATA_STREAM, COMMAND_LONG/COMMAND_INT only with MAV_CMD_REQUEST_MESSAGE
    (512) or MAV_CMD_SET_MESSAGE_INTERVAL (511), and FILE_TRANSFER_PROTOCOL only with
    read opcodes (TerminateSession 1, ResetSessions 2, ListDirectory 3, OpenFileRO 4,
    ReadFile 5, CalcFileCRC32 14, BurstReadFile 15).
    Packets whose source system id equals our own GCS system id are dropped in ReadOnly
    (FTP/param replies would collide with our own sessions); the UI tells the user to
    give the other station a different GCS sysid (e.g. 254).
  - **FullControl**: forward everything except packets whose sysid equals the vehicle's
    sysid (spoofing). Can only be switched on while the vehicle is disarmed; switching
    it on needs a confirm dialog that says other devices can arm, change mode and fly.
    Switching back to ReadOnly is always allowed instantly.
  - Forwarded packets are sent with `send_raw` (never re-signed). If our link signs,
    the UI notes that clients need their own signing key for commands to be accepted.
- Client list: address, sysid seen, packets in/out, dropped count, last seen. "Kick"
  removes a peer and ignores it for 60 s.
- Plugins get no access to sharing. Permission: `Permission::VehicleConfig` to change
  share settings; FullControl needs `Permission::FlightControl`.
- Unit tests: allowlist (each allowed id passes, ARM command / SET_MODE / MISSION_ITEM /
  PARAM_SET / FTP write opcodes are dropped), own-sysid drop, vehicle-sysid spoof drop in
  FullControl, peer expiry, kick.

## UI (`crates/lunar-gcs`)
- Settings: new tab **"Paylaşım / Sharing"**: enable switch, port, mode (ReadOnly /
  FullControl with confirm), extra targets list, this PC's LAN IPv4 addresses (so the
  user knows what to type on the phone, e.g. `udp 192.168.1.20:14551`), client table with
  Kick, and a short help text: "Telefonda QGroundControl: Bağlantı ekle → UDP → sunucu
  <ip>:<port>. Başka Lunar GCS: udpout:<ip>:<port>".
- Top bar: small badge "Paylaşım N" (N = live clients) when sharing is on; red-ish when
  FullControl.
- i18n keys in `i18n/mod.rs`, `tr.rs`, `en.rs`. Must fit 1024x600.
- Add `--settings-tab share` to the screenshot flags handling if tabs are selected there.

## Files allowed
- `crates/lunar-core/src/link/{mod,transport,codec}.rs`, `crates/lunar-core/src/connection.rs`
  (only to pass the tap through)
- `crates/lunar-app/src/share.rs` (new), `lib.rs`, `session.rs`, `settings.rs`
- `crates/lunar-gcs/src/pages/settings.rs`, `widgets/top_bar.rs`, `app.rs`,
  `i18n/{mod,tr,en}.rs`
- Nothing else.

## Acceptance
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` pass. No `unwrap()`/`expect()` outside tests.
- SITL (Claude checks): main session on SITL, sharing on; a second Lunar session
  (sysid 254) connects via `udpout:127.0.0.1:14551`, sees heartbeat/position, pulls
  params; its ARM is dropped in ReadOnly (vehicle stays disarmed, drop counter rises);
  in FullControl its ARM is ACCEPTED.
