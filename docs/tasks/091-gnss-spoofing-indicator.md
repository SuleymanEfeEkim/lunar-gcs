# 091 — GNSS integrity indicator (possible GPS jamming / spoofing)

## Goal
The security layer already detects foreign GCSs, foreign commands, link loss and radio
interference. Add a **GNSS integrity** check that watches the vehicle's own telemetry for the
typical signs of GPS spoofing or jamming and shows a cautious, information-only indicator:
**Normal / Şüpheli (suspicious) / Yüksek şüphe (high suspicion)**, with the concrete reasons.

Never claim certainty ("spoofing detected" is forbidden wording). Text says "GNSS anomalisi —
olası karıştırma veya sahtecilik" / "GNSS anomaly — possible jamming or spoofing". No vehicle
commands, no automatic mode changes: information only.

## Core — new `crates/lunar-core/src/security/gnss.rs` (+ `pub mod gnss;` and re-exports in `security/mod.rs`)
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GnssSuspicion { Normal, Suspicious, High }

#[derive(Debug, Clone, PartialEq)]
pub enum GnssReason {
    PositionJump { distance_m: f32, implied_speed_ms: f32 }, // weight 3
    EkfGpsGlitch,                                          // weight 3
    TimeJump { seconds: f32 },                             // weight 3
    EkfVariance { value: f32 },                            // weight 2
    BaroGpsAltMismatch { diff_m: f32 },                    // weight 2
    SatelliteDrop { from: u8, to: u8 },                    // weight 1
    HdopJump { from: f32, to: f32 },                       // weight 1
}

#[derive(Debug, Clone)]
pub struct GnssIntegrityConfig { /* all thresholds below; implement Default by hand with these values */ }

pub struct GnssIntegrityMonitor { /* … */ }
impl GnssIntegrityMonitor {
    pub fn new(config: GnssIntegrityConfig) -> Self;
    /// Feed every MAVLink message from the locked vehicle (autopilot sysid/compid only).
    /// Returns Some(change) only when the level changes.
    pub fn on_message(&mut self, msg: &MavMessage, now: Instant) -> Option<GnssChange>;
    /// Call ~1 Hz even without messages so old reasons expire.
    pub fn tick(&mut self, now: Instant) -> Option<GnssChange>;
    pub fn level(&self) -> GnssSuspicion;
    pub fn reasons(&self) -> Vec<GnssReason>; // currently active, newest first
}
pub struct GnssChange { pub level: GnssSuspicion, pub reasons: Vec<GnssReason> }
```

### Signals (thresholds = config defaults)
1. **PositionJump** — from consecutive `GPS_RAW_INT` fixes (fix_type ≥ 3, lat/lon valid): distance
   between them (haversine) > `vel·dt + 15 m` **and** implied speed > 30 m/s. `vel` = `GPS_RAW_INT.vel`
   (cm/s, ignore `u16::MAX`) of the previous fix, `dt` = time between the two messages (ignore dt > 5 s).
2. **EkfGpsGlitch** — `EKF_STATUS_REPORT.flags` has bit `0x8000` (ESTIMATOR_GPS_GLITCH) set.
3. **TimeJump** — `SYSTEM_TIME`: `time_unix_usec` (GPS-derived, ignore 0) advances differently from
   `time_boot_ms` by more than 2 s between two consecutive messages (either direction).
4. **EkfVariance** — `EKF_STATUS_REPORT` `pos_horiz_variance` or `velocity_variance` ≥ 0.8.
5. **BaroGpsAltMismatch** — only while armed (`HEARTBEAT` from the vehicle, safety-armed flag):
   baseline taken at arming from `GPS_RAW_INT.alt` (mm MSL) and the pressure altitude from
   `SCALED_PRESSURE.press_abs` (hPa → m with the standard-atmosphere formula). Afterwards, if
   `|Δgps − Δbaro| > 20 m` continuously for ≥ 3 s → reason. Reset baseline on each arming.
6. **SatelliteDrop** — `satellites_visible` (ignore 255) falls by ≥ 6 within 2 s.
7. **HdopJump** — `eph`/100 (ignore `u16::MAX`) rises by ≥ 1.5 within 2 s.

Each reason stays **active for 15 s** after it was last seen. Score = sum of weights of active
reasons (each kind counted once). Level: score ≥ 4 → High, ≥ 2 → Suspicious, else Normal.
Hysteresis: the level only goes **down** after it has been below the threshold for 10 s.

Robustness: no unwrap/expect, NaN/inf ignored, no panics on any input.

### Wiring
- `SecurityMonitor` (`security/monitor.rs`) owns a `GnssIntegrityMonitor`; in `on_frame`, messages
  from the locked vehicle sysid (the one `set_vehicle` set; if none set yet, skip) go to it. Add a
  `tick`-style call at the start of `on_frame` too (so expiry works while traffic flows).
- New `SecurityEvent` variants: `GnssAnomaly { level: GnssSuspicion, reasons: Vec<GnssReason> }`
  (level rose or reasons changed while not Normal — throttle reason-only changes to one per 5 s)
  and `GnssRecovered` (level returned to Normal).
- Fix every exhaustive `match` on `SecurityEvent` in the workspace (connection.rs, lunar-cli main.rs,
  lunar-app) by adding arms — do not change existing arms' behaviour.

## App — `crates/lunar-app`
- `alerts.rs`: `GnssAnomaly` → alert key `sec:gnss`, severity **Warning** for Suspicious, **Danger**
  for High; title "GNSS anomalisi — olası karıştırma veya sahtecilik" / "GNSS anomaly — possible
  jamming or spoofing"; hint = reasons joined with " · " in the UI language, e.g.
  "Konum sıçraması 85 m (170 m/s) · EKF GPS glitch". `GnssRecovered` → resolve/clear `sec:gnss`
  the same way `LinkRecovered` clears the link alert.
- `session.rs`: keep the current `GnssSuspicion` + reasons in the snapshot
  (`gnss_suspicion: GnssSuspicion`, `gnss_reasons: Vec<GnssReason>`), reset to Normal on disconnect.
- `health.rs`: `pub fn gnss_level(s: GnssSuspicion) -> HealthLevel` (Normal→Ok, Suspicious→Warn, High→Critical
  — use the existing level names).

## UI — `crates/lunar-gcs`
- `widgets/instrument_panel.rs` "Sistem Sağlığı" card: new row **"GNSS bütünlüğü" / "GNSS integrity"**
  under GPS with the chip "Normal" / "Şüpheli" / "Yüksek şüphe"; hover tooltip lists the active reasons
  and the disclaimer "Bilgi amaçlıdır; kesin tespit değildir." / "Informational; not a definitive detection."
- i18n keys in `i18n/{mod.rs,tr.rs,en.rs}` for all new strings, including each reason's text.

## Files you may change (nothing else)
- `crates/lunar-core/src/security/gnss.rs` (new), `security/mod.rs`, `security/monitor.rs`
- `crates/lunar-core/src/connection.rs` and `crates/lunar-cli/src/main.rs` — only new match arms
- `crates/lunar-app/src/alerts.rs`, `session.rs`, `health.rs`
- `crates/lunar-gcs/src/widgets/instrument_panel.rs`, `crates/lunar-gcs/src/i18n/{mod.rs,tr.rs,en.rs}`

## Acceptance
1. Unit tests in `gnss.rs` with synthetic messages for every signal (fires, does not fire below the
   threshold), scoring/levels, 15 s expiry, 10 s hysteresis, re-arm baseline reset, NaN inputs, and a
   "steady normal flight for 120 s" test that never leaves Normal. A monitor.rs test that a GPS jump
   from the vehicle produces `GnssAnomaly` and a jump from another sysid does not.
2. `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass.
3. No unwrap/expect in non-test code; all strings via i18n; fits 1024x600.
4. (Claude) SITL: normal flight stays Normal; a GPS glitch injected with SITL's GPS glitch
   parameters raises Suspicious/High; removing it returns to Normal.

Follow AGENTS.md. Only relative paths inside the repo. Allowed commands exactly as in docs/tasks/_run.md.
