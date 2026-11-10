# 003 — Security monitor: foreign GCS, foreign commands, unexpected mode change, link degradation, arm gate

Read `AGENTS.md`, `docs/SECURITY.md` and `docs/ROADMAP.md` §8.3 first. This is **safety-critical core code**: no `unwrap()`/`expect()` outside tests, `thiserror` + `tracing`, every rule below needs a unit test. Claude will review it line by line.

## Context (read, do not change unless listed)
- `crates/lunar-core/src/connection.rs` — `Connection` run loop (`run()`), `ConnectionEvent`, `AlertThrottle` (signing rejects), fake-vehicle UDP tests.
- `crates/lunar-core/src/link/` — `Frame { header, message, version, signature, received_at }`, `LinkStats` (cumulative counters).
- `crates/lunar-core/src/security/mod.rs` — signing policy. Our GCS identity: sysid 255 / compid 190 (`link::GCS_SYSTEM_ID`, `GCS_COMPONENT_ID`).
- MAVLink types: `mavlink::dialects::ardupilotmega::*` (e.g. `MavMessage::HEARTBEAT(HEARTBEAT_DATA)`, `MavType::MAV_TYPE_GCS`, `RADIO_STATUS_DATA { rssi, remrssi, noise, remnoise, rxerrors, fixed, txbuf }`).

Key fact: **our own packets never come back to us** (ArduPilot does not route a packet back to the channel it came from). Therefore any GCS heartbeat or command-type message we *receive* was sent by **another** GCS — even if it uses the same sysid 255 as we do. Do not rely on sysid to detect foreign GCSs.

## Files you MAY create / edit
- `crates/lunar-core/src/security/monitor.rs` (new) — all detection logic, pure (no I/O, no clock reads: every method takes `now: tokio::time::Instant`).
- `crates/lunar-core/src/security/arm_gate.rs` (new) — pure arm-permission rules.
- `crates/lunar-core/src/security/mod.rs` — only add `pub mod monitor; pub mod arm_gate;` and re-exports.
- `crates/lunar-core/src/connection.rs` — integrate the monitor (see below) + tests.
- `src-tauri/src/bridge.rs` — forward the new events to the UI.
- `ui/src/lib/telemetry.ts`, `ui/src/store/connection.ts` — new event type + store.
- `ui/src/components/fly/SecurityAlerts.tsx`, `ui/src/components/fly/fly.test.tsx`, `ui/src/i18n/locales/tr.json`, `ui/src/i18n/locales/en.json` — show the new events.
- `docs/SECURITY.md` — tick the implemented items, describe them in 2–3 lines each (Turkish).
No new dependencies.

## 1. `security::monitor`

```rust
pub struct MonitorConfig {
    /// Extra GCS systems we trust (e.g. a team laptop), as (sysid, compid). Default: empty.
    pub trusted_gcs: Vec<(u32, u8)>,
    /// Rolling window for link-loss evaluation.  Default 5 s.
    pub loss_window: Duration,
    /// Loss % within the window that raises LinkDegraded. Default 20.0.
    pub loss_threshold_pct: f32,
    /// Minimum packets (received + lost) in the window before judging loss. Default 20.
    pub loss_min_packets: u64,
    /// RADIO_STATUS: alert when rssi - noise (local or remote) falls below this margin. Default 10.
    pub radio_margin: u8,
    /// RADIO_STATUS: alert when rssi (local or remote) drops by at least this much vs. the
    /// max seen in the last `loss_window`. Default 30.
    pub radio_drop: u8,
    /// A mode change within this long after our own mode request is "expected". Default 3 s.
    pub mode_request_grace: Duration,
    /// Minimum spacing between repeated events of the same kind+source. Default 5 s (`ALERT_REPEAT`).
    pub repeat: Duration,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SecurityEvent {
    /// HEARTBEAT with mavtype GCS from a non-trusted source.
    ForeignGcs { system_id: u32, component_id: u8 },
    /// Command-type message from a non-trusted source addressed to our vehicle
    /// (target_system == vehicle sysid or 0 = broadcast). `command` = MAV_CMD number for
    /// COMMAND_LONG / COMMAND_INT, else None. `count` = occurrences since the last event of this kind+source.
    ForeignCommand { system_id: u32, component_id: u8, message_id: u32, command: Option<u32>, count: u64 },
    /// Vehicle custom_mode changed. `expected` = we requested exactly `to` within `mode_request_grace`.
    ModeChanged { from: u32, to: u32, expected: bool },
    /// Loss % over `loss_window` above threshold. Raised again (throttled) while it stays high;
    /// `LinkRecovered` once when it falls back below threshold/2.
    LinkDegraded { loss_percent: f32 },
    LinkRecovered,
    /// From RADIO_STATUS (SiK/RFD telemetry radios): signal-to-noise margin too low or sudden RSSI drop.
    RadioInterference { rssi: u8, remrssi: u8, noise: u8, remnoise: u8, reason: RadioReason },
}
pub enum RadioReason { LowMargin, RssiDrop }

impl SecurityMonitor {
    pub fn new(config: MonitorConfig) -> Self;
    /// Set once the vehicle is identified (needed to decide "addressed to our vehicle").
    pub fn set_vehicle(&mut self, system_id: u8);
    /// Feed every accepted frame. Returns events to emit (already throttled).
    pub fn on_frame(&mut self, frame: &Frame, now: Instant) -> Vec<SecurityEvent>;
    /// Feed a cumulative LinkStats snapshot (called ~1 Hz).
    pub fn on_stats(&mut self, stats: &LinkStats, now: Instant) -> Vec<SecurityEvent>;
    /// Record that WE asked for `mode` (used by stage 4 commands; tests call it directly).
    pub fn note_own_mode_request(&mut self, mode: u32, now: Instant);
}
```

Rules:
- **Command-type message ids** (constant list in code with names): SET_MODE 11, PARAM_SET 23, MISSION_COUNT 44, MISSION_CLEAR_ALL 45, MISSION_ITEM_INT 73, COMMAND_INT 75, COMMAND_LONG 76, MANUAL_CONTROL 69, RC_CHANNELS_OVERRIDE 70, SET_POSITION_TARGET_LOCAL_NED 84, SET_POSITION_TARGET_GLOBAL_INT 86, SETUP_SIGNING 256. Extract `target_system` from each message's data; ignore messages addressed to another system.
- Before `set_vehicle`, ForeignCommand only fires for broadcast (target 0).
- HEARTBEAT from a non-GCS vehicle (autopilot) with the vehicle sysid: track `custom_mode`; the first one only initialises (no event).
- ModeChanged is not throttled (each real change is reported once).
- Loss: keep (time, rx_packets, lost_packets) samples; compare the newest with the oldest sample still inside `loss_window`; loss% = Δlost / (Δrx + Δlost) × 100. Only judge when Δrx+Δlost ≥ `loss_min_packets`.
- Throttling: first event of a kind+source immediately, then at most every `repeat`; ForeignCommand carries the count since the previous emission.

## 2. `security::arm_gate`

```rust
pub struct ArmContext {
    pub link_signing: bool,              // our link enforces signing
    pub vehicle_heartbeat_verified: bool, // last vehicle HEARTBEAT signature == Verified
    pub mavlink1_seen: bool,             // any MAVLink1 packet from the vehicle sysid
    pub foreign_gcs_recent: bool,        // ForeignGcs/ForeignCommand in the last 30 s
    pub link_degraded: bool,             // currently degraded
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmBlocker { UnsignedLink, VehicleNotSigning, Mavlink1Link, ForeignGcsActive, LinkDegraded }
pub fn arm_blockers(ctx: &ArmContext) -> Vec<ArmBlocker>; // in this order; empty = allowed
```
Not wired to any button yet (stage 4). Unit-test every blocker and the all-clear case.

## 3. Integrate into `Connection`
- New variant `ConnectionEvent::Security(SecurityEvent)`.
- In `run()`: one `SecurityMonitor` (default config; add `monitor: MonitorConfig` to `ConnectionOptions` with `Default`). Call `set_vehicle` when the vehicle is identified; `on_frame` for every accepted frame (before forwarding the Message event); `on_stats` on each heartbeat tick. Emit each returned event.
- Keep all existing behaviour and tests passing.
- New loopback tests (reuse `FakeVehicle`; a second `FakeVehicle`-like socket can act as "another GCS" sending HEARTBEAT type GCS / COMMAND_LONG with target_system 1):
  1. foreign GCS heartbeat → `Security(ForeignGcs)`;
  2. foreign COMMAND_LONG to sysid 1 → `Security(ForeignCommand { command: Some(176), .. })` (176 = DO_SET_MODE);
  3. vehicle heartbeat custom_mode 0 → 4 → `Security(ModeChanged { from: 0, to: 4, expected: false })`.

## 4. Bridge + UI
- `bridge.rs`: `UiEvent::Security { kind, … }` with camelCase fields: kind ∈ `foreignGcs | foreignCommand | modeChanged | linkDegraded | linkRecovered | radioInterference`; include `systemId`, `componentId`, `messageId`, `command`, `count`, `from`, `to`, `expected`, `lossPercent`, `rssi`, `remrssi`, `noise`, `remnoise`, `radioReason` as optional fields; mode names via `vehicle::copter_mode_name` (`fromName`, `toName`).
- TS: mirror the type; store keeps them in the same `alerts` list (extend `SecurityAlertEntry` into a union or add a `kind` discriminator — your choice, keep existing tests passing).
- SecurityAlerts.tsx texts (tr/en):
  - foreignGcs: "Yabancı GCS tespit edildi" — "sysid {s}/compid {c} bu bağlantıda HEARTBEAT gönderiyor"
  - foreignCommand: "Yabancı komut tespit edildi" — "sysid {s}/compid {c} araca {name|msg} gönderdi ×{count}"
  - modeChanged expected=false: warn style "Mod değişti: {fromName} → {toName}" — "GCS isteği yok: failsafe, RC anahtarı veya yabancı GCS"; expected=true: info style "Mod değişti: …"
  - linkDegraded: danger "Bağlantı bozuluyor: %{loss} kayıp" — "Jamming, menzil veya parazit olabilir"; linkRecovered: ok "Bağlantı düzeldi"
  - radioInterference: danger "Telsiz paraziti şüphesi" — "RSSI {rssi}/{remrssi}, gürültü {noise}/{remnoise}"
- Top bar warnings count must count only warn/danger entries (not info/ok).
- Add tests for one foreignGcs and one modeChanged rendering.

## Acceptance (Claude runs)
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `npm --workspace ui run typecheck|lint|test|build` all pass. Only listed files changed.

## MAVLink type reference (rust-mavlink 0.21, `mavlink::dialects::ardupilotmega`)
You do not need to search for these; they are extracted from the generated code.
- `HEARTBEAT_DATA { custom_mode: u32, mavtype: MavType, autopilot: MavAutopilot, base_mode: MavModeFlag, system_status: MavState, mavlink_version: u8 }`
- `RADIO_STATUS_DATA { rxerrors: u16, fixed: u16, rssi: u8, remrssi: u8, txbuf: u8, noise: u8, remnoise: u8 }`
- `SET_MODE_DATA { custom_mode: u32, target_system: u8, base_mode: MavMode }` (no target_component)
- `MANUAL_CONTROL_DATA { target: u8, .. }` (field is `target`, not `target_system`)
- `PARAM_SET_DATA`, `MISSION_COUNT_DATA`, `MISSION_CLEAR_ALL_DATA`, `RC_CHANNELS_OVERRIDE_DATA`, `SET_POSITION_TARGET_LOCAL_NED_DATA`, `SET_POSITION_TARGET_GLOBAL_INT_DATA`, `SETUP_SIGNING_DATA`: all have `target_system: u8, target_component: u8`.
- `MISSION_ITEM_INT_DATA`, `COMMAND_INT_DATA`, `COMMAND_LONG_DATA`: `target_system: u8, target_component: u8, command: MavCmd`.
- `MavCmd` is `#[repr(u32)]` with `ToPrimitive`: get the number with `cmd as u32` (e.g. `MavCmd::MAV_CMD_DO_SET_MODE as u32 == 176`).
- Message id: `mavlink::Message::message_id(&frame.message)` → `u32`.
- Enum variants of `MavMessage` use the message name: `MavMessage::COMMAND_LONG(d)`, `MavMessage::SET_MODE(d)`, …
- `MavType::MAV_TYPE_GCS`, `MavAutopilot::MAV_AUTOPILOT_INVALID` exist (see `is_autopilot_heartbeat` in connection.rs).
- `LinkStats` fields: `rx_packets: u64, lost_packets: u64, rejected_mavlink1: u64, …` (see link/stats.rs).

## Notes
Do NOT run any terminal commands (you cannot in headless mode). If something cannot compile without a change outside the allow-list, stop and write the needed change in your summary instead.
