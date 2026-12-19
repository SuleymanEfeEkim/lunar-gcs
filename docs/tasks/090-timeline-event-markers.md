# 090 — Automatic event markers on the replay bar and log charts

## Goal
Crash / incident analysis in seconds: the `.tlog` replay timeline and the `.bin` log charts show
small coloured markers at the moments something notable happened, plus a clickable event list.
Every marker comes from real data in the log (rule: no fake data). Detection lives in one pure,
unit-tested core module; the UI only draws what it returns.

## Event kinds (one enum, shared by both log types)
```rust
// crates/lunar-core/src/logs/events.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlightEventKind {
    ModeChange,     // detail: new mode name
    Armed,
    Disarmed,
    Vibration,      // detail: e.g. "Z 42 m/s²" or "clip +3"
    VoltageDrop,    // detail: e.g. "15.8 V → 14.2 V"
    EkfLaneSwitch,  // detail: e.g. "lane 0 → 1" or the STATUSTEXT/MSG text
    EkfVariance,    // detail: e.g. "pos 0.92"
    LinkLoss,       // tlog only; detail: e.g. "3.4 s"
    Failsafe,       // detail: STATUSTEXT / ERR text, e.g. "ERR Subsys 10 Code 1"
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlightEvent {
    pub t_s: f64,              // same time base as the existing timeline (see below)
    pub kind: FlightEventKind,
    pub detail: String,        // short, language-neutral (numbers/units/mode names/raw text)
}

pub fn events_from_tlog(entries: &[TlogEntry], vehicle_sysid: Option<u8>, t0_us: u64) -> Vec<FlightEvent>;
pub fn events_from_dataflash(log: &DfLog) -> Vec<FlightEvent>;
```
Both return events sorted by `t_s`. Add `pub mod events;` to `crates/lunar-core/src/logs/mod.rs`.

### Time base
- tlog: `t_s = (entry.t_us - t0_us) / 1e6`, exactly what `ReplayData::from_entries` uses
  (`t0_us` = first entry). Only packets from `vehicle_sysid` count (if `None`, accept all).
- bin: use the same seconds as `DfLog::series` / `DfLog::mode_changes` already return.

### Detection rules (constants at the top of the file, documented)
| Kind | `.tlog` source | `.bin` source |
|---|---|---|
| ModeChange | HEARTBEAT custom_mode change (autopilot heartbeats only) | `DfLog::mode_changes()` |
| Armed / Disarmed | HEARTBEAT `MAV_MODE_FLAG_SAFETY_ARMED` transitions | `EV` Id 10 = armed, 11 = disarmed (if `EV` exists) |
| Vibration | `VIBRATION`: any axis ≥ 30 m/s², or any clipping counter increases | `VIBE` VibeX/Y/Z ≥ 30, or Clip0/1/2 increases (Clip fields may be named `Clip` in newer logs — handle both if present) |
| VoltageDrop | battery voltage (SYS_STATUS `voltage_battery`, ignore `u16::MAX`/0) falls by ≥ 8 % below the highest value seen in the previous 3 s | `BAT` `Volt` (instance 0), same rule |
| EkfLaneSwitch | STATUSTEXT containing "lane switch" (case-insensitive) | `XKF4` field `PI` (primary index) changes; else `MSG` text containing "lane switch" |
| EkfVariance | `EKF_STATUS_REPORT` velocity/pos_horiz/pos_vert/compass variance ≥ 0.8 | `XKF4` `SV`/`SP`/`SH`/`SM` ≥ 0.8 (only fields that exist) |
| LinkLoss | gap ≥ 2.0 s between consecutive packets from the vehicle; event at the start of the gap, detail = gap length | — |
| Failsafe | STATUSTEXT severity ≤ 3 (EMERGENCY/ALERT/CRITICAL/ERROR) or text containing "failsafe" | `ERR` messages (detail `Subsys N Code M`) and `MSG` containing "failsafe" |

**Debounce:** the same kind is not reported again within 5 s of its last event (ModeChange, Armed,
Disarmed exempt — always reported). Threshold "≥" events fire when the value *crosses* the
threshold (was below, now at/above), not on every sample above it.

Robustness: never panic, no `unwrap`/`expect`/indexing that can go out of bounds, NaN/inf values
ignored, empty input → empty vec.

## UI
### Replay (`crates/lunar-gcs/src/widgets/replay_view.rs`)
- `ReplayData` gets `pub events: Vec<FlightEvent>` filled in `from_entries` via
  `events_from_tlog(&entries, vehicle_sysid, t0_us)`.
- `render_timeline_slider`: replace the mode-only ticks with one tick per event, coloured by kind
  (mode = `colors.moon` as today; armed/disarmed = `colors.fg_muted`; vibration/variance/lane =
  `colors.warn`; voltage drop/link loss/failsafe = `colors.danger`). Keep the 3 px de-clutter rule
  (if ticks overlap, prefer the more severe colour). Hover tooltip: time · mode (as today) and,
  if an event is within ±4 px of the pointer, its localized name + detail.
- New collapsible "Olaylar / Events" list below the values panel (or as a section of it — keep it
  fitting at 1024x600; scrollable, max ~8 rows visible): `mm:ss  ● Name  detail`. Clicking a row
  sets `state.current_time_s = event.t_s - 3.0` (clamped ≥ 0) so the pilot sees what led up to it.
  Count chips per kind on the header (e.g. "Titreşim 2 · Voltaj 1"). Empty → "Olay bulunamadı".

### Log charts (`crates/lunar-gcs/src/pages/analysis.rs`)
- Compute `events_from_dataflash(&log)` once in `apply_parsed_df_log` into a new
  `bin_cached_events: Vec<FlightEvent>` field.
- In the chart, draw a thin dashed `VLine` per event (same colour mapping; mode changes keep their
  existing labelled lines — don't draw them twice). A toggle chip "Olaylar / Events" (default on)
  in the chart toolbar shows/hides the non-mode event lines.
- Same clickable event list in the bin sidebar (click = centre the plot on `t_s`, i.e. set the
  x-bounds to `t_s ± 15 s`; reuse whatever mechanism the chart already has for x-bounds, or add a
  `pending_x_center: Option<f64>` consumed on the next frame).

### i18n
Add keys for the event names, "Olaylar/Events", "Olay bulunamadı/No events found" in
`crates/lunar-gcs/src/i18n/{mod.rs,tr.rs,en.rs}`. Turkish: Mod değişimi, Arm, Disarm, Titreşim,
Voltaj düşüşü, EKF şerit değişimi, EKF sapması, Bağlantı kopması, Failsafe / hata.

## Files you may change (nothing else)
- `crates/lunar-core/src/logs/events.rs` (new), `crates/lunar-core/src/logs/mod.rs` (one `pub mod` line)
- `crates/lunar-gcs/src/widgets/replay_view.rs`
- `crates/lunar-gcs/src/pages/analysis.rs`
- `crates/lunar-gcs/src/i18n/mod.rs`, `crates/lunar-gcs/src/i18n/tr.rs`, `crates/lunar-gcs/src/i18n/en.rs`

## Acceptance
1. Unit tests in `events.rs` (synthetic data, no files): each tlog rule fires once at the right time
   (mode change, arm/disarm, vibration crossing + clip increase, 8 % voltage drop, "EKF3 lane switch 1"
   text, variance crossing, 2.5 s gap → LinkLoss with detail "2.5 s", severity-2 STATUSTEXT →
   Failsafe); debounce suppresses a second vibration 3 s later but not one 6 s later; NaN ignored;
   empty input → empty. For dataflash: build a tiny valid `.bin` byte buffer in the test (FMT + VIBE +
   BAT + MODE records) the same way the existing `dataflash.rs` tests do, and check events.
2. `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass.
3. No `unwrap`/`expect` in non-test code. All user-facing strings through i18n (TR + EN).
4. Layout fits 1024x600 (event list scrolls, nothing overlaps).

Follow AGENTS.md. Only relative paths inside the repo. The only commands you may run are exactly:
`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
