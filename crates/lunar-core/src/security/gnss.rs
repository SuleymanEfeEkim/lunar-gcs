//! GNSS integrity monitor: watches vehicle telemetry for typical signs of GPS jamming or spoofing.
//!
//! Pure detection logic: no I/O, no clock reads, no vehicle commands. Every method takes
//! `now: tokio::time::Instant`. Results are informational only and never claim certainty.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;
use tokio::time::Instant;

use mavlink::dialects::ardupilotmega::MavMessage;

use crate::mission::haversine_distance;

/// Caution level for GNSS integrity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum GnssSuspicion {
    #[default]
    Normal,
    Suspicious,
    High,
}

/// Concrete indicator observed in vehicle telemetry.
#[derive(Debug, Clone, PartialEq)]
pub enum GnssReason {
    /// Consecutive `GPS_RAW_INT` fixes jumped further than velocity*dt + margin at high speed.
    PositionJump {
        distance_m: f32,
        implied_speed_ms: f32,
    },
    /// `EKF_STATUS_REPORT` reports `ESTIMATOR_GPS_GLITCH` (bit `0x8000`).
    EkfGpsGlitch,
    /// `SYSTEM_TIME` GPS-derived Unix time diverged from boot time between consecutive messages.
    TimeJump { seconds: f32 },
    /// `EKF_STATUS_REPORT` horizontal position or velocity variance reached threshold.
    EkfVariance { value: f32 },
    /// While armed, GPS altitude change diverged from barometric altitude change continuously.
    BaroGpsAltMismatch { diff_m: f32 },
    /// `GPS_RAW_INT.satellites_visible` dropped sharply within the window.
    SatelliteDrop { from: u8, to: u8 },
    /// `GPS_RAW_INT.eph` (HDOP) jumped sharply within the window.
    HdopJump { from: f32, to: f32 },
}

impl GnssReason {
    /// Weight used for suspicion scoring.
    pub fn weight(&self) -> u32 {
        match self {
            Self::PositionJump { .. } => 3,
            Self::EkfGpsGlitch => 3,
            Self::TimeJump { .. } => 3,
            Self::EkfVariance { .. } => 2,
            Self::BaroGpsAltMismatch { .. } => 2,
            Self::SatelliteDrop { .. } => 1,
            Self::HdopJump { .. } => 1,
        }
    }

    fn kind(&self) -> GnssReasonKind {
        match self {
            Self::PositionJump { .. } => GnssReasonKind::PositionJump,
            Self::EkfGpsGlitch => GnssReasonKind::EkfGpsGlitch,
            Self::TimeJump { .. } => GnssReasonKind::TimeJump,
            Self::EkfVariance { .. } => GnssReasonKind::EkfVariance,
            Self::BaroGpsAltMismatch { .. } => GnssReasonKind::BaroGpsAltMismatch,
            Self::SatelliteDrop { .. } => GnssReasonKind::SatelliteDrop,
            Self::HdopJump { .. } => GnssReasonKind::HdopJump,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum GnssReasonKind {
    PositionJump,
    EkfGpsGlitch,
    TimeJump,
    EkfVariance,
    BaroGpsAltMismatch,
    SatelliteDrop,
    HdopJump,
}

/// Thresholds and timing knobs for [`GnssIntegrityMonitor`].
#[derive(Debug, Clone)]
pub struct GnssIntegrityConfig {
    /// Distance margin added to `vel * dt` before flagging a position jump (meters).
    pub position_jump_margin_m: f32,
    /// Minimum implied speed to flag a position jump (m/s).
    pub position_jump_min_speed_ms: f32,
    /// Ignore position-jump checks when time between fixes exceeds this.
    pub position_jump_max_dt: Duration,
    /// `EKF_STATUS_REPORT.flags` bit for `ESTIMATOR_GPS_GLITCH`.
    pub ekf_gps_glitch_flag: u16,
    /// Divergence threshold between `time_unix_usec` and `time_boot_ms` (seconds).
    pub time_jump_threshold_s: f64,
    /// `EKF_STATUS_REPORT` variance threshold (`pos_horiz_variance` or `velocity_variance`).
    pub ekf_variance_threshold: f32,
    /// `|Δgps - Δbaro|` threshold while armed (meters).
    pub baro_gps_mismatch_m: f32,
    /// Continuous duration required before flagging baro/GPS altitude mismatch.
    pub baro_gps_hold: Duration,
    /// Minimum satellite count drop within `sat_drop_window`.
    pub sat_drop_min: u8,
    /// Rolling window for satellite drops.
    pub sat_drop_window: Duration,
    /// Minimum HDOP rise within `hdop_jump_window`.
    pub hdop_jump_min: f32,
    /// Rolling window for HDOP jumps.
    pub hdop_jump_window: Duration,
    /// Duration each reason remains active after it was last seen.
    pub reason_ttl: Duration,
    /// Score threshold for [`GnssSuspicion::Suspicious`].
    pub score_suspicious: u32,
    /// Score threshold for [`GnssSuspicion::High`].
    pub score_high: u32,
    /// Duration score must stay below the current level before stepping down.
    pub hysteresis_down: Duration,
}

impl Default for GnssIntegrityConfig {
    fn default() -> Self {
        Self {
            position_jump_margin_m: 15.0,
            position_jump_min_speed_ms: 30.0,
            position_jump_max_dt: Duration::from_secs(5),
            ekf_gps_glitch_flag: 0x8000,
            time_jump_threshold_s: 2.0,
            ekf_variance_threshold: 0.8,
            baro_gps_mismatch_m: 20.0,
            baro_gps_hold: Duration::from_secs(3),
            sat_drop_min: 6,
            sat_drop_window: Duration::from_secs(2),
            hdop_jump_min: 1.5,
            hdop_jump_window: Duration::from_secs(2),
            reason_ttl: Duration::from_secs(15),
            score_suspicious: 2,
            score_high: 4,
            hysteresis_down: Duration::from_secs(10),
        }
    }
}

/// Returned when the overall suspicion level changes.
#[derive(Debug, Clone, PartialEq)]
pub struct GnssChange {
    pub level: GnssSuspicion,
    pub reasons: Vec<GnssReason>,
}

#[derive(Debug, Clone, Copy)]
struct LastFix {
    at: Instant,
    lat: f64,
    lon: f64,
    vel_ms: Option<f32>,
}

/// Monitors vehicle MAVLink telemetry for possible GPS jamming or spoofing indicators.
#[derive(Debug)]
pub struct GnssIntegrityMonitor {
    config: GnssIntegrityConfig,
    level: GnssSuspicion,
    active: HashMap<GnssReasonKind, (GnssReason, Instant)>,
    below_since: Option<Instant>,
    last_fix: Option<LastFix>,
    last_system_time: Option<(u64, u32)>,
    armed: bool,
    baseline_gps_alt_m: Option<f64>,
    baseline_baro_alt_m: Option<f64>,
    last_gps_alt_m: Option<f64>,
    last_baro_alt_m: Option<f64>,
    mismatch_since: Option<Instant>,
    sat_history: VecDeque<(Instant, u8)>,
    hdop_history: VecDeque<(Instant, f32)>,
}

impl Default for GnssIntegrityMonitor {
    fn default() -> Self {
        Self::new(GnssIntegrityConfig::default())
    }
}

impl GnssIntegrityMonitor {
    pub fn new(config: GnssIntegrityConfig) -> Self {
        Self {
            config,
            level: GnssSuspicion::Normal,
            active: HashMap::new(),
            below_since: None,
            last_fix: None,
            last_system_time: None,
            armed: false,
            baseline_gps_alt_m: None,
            baseline_baro_alt_m: None,
            last_gps_alt_m: None,
            last_baro_alt_m: None,
            mismatch_since: None,
            sat_history: VecDeque::new(),
            hdop_history: VecDeque::new(),
        }
    }

    /// Clears all state (e.g. when switching the active vehicle).
    pub fn reset(&mut self) {
        self.level = GnssSuspicion::Normal;
        self.active.clear();
        self.below_since = None;
        self.last_fix = None;
        self.last_system_time = None;
        self.armed = false;
        self.baseline_gps_alt_m = None;
        self.baseline_baro_alt_m = None;
        self.last_gps_alt_m = None;
        self.last_baro_alt_m = None;
        self.mismatch_since = None;
        self.sat_history.clear();
        self.hdop_history.clear();
    }

    /// Feed every MAVLink message from the locked vehicle (autopilot sysid/compid only).
    /// Returns `Some(change)` only when the level changes.
    pub fn on_message(&mut self, msg: &MavMessage, now: Instant) -> Option<GnssChange> {
        self.expire_reasons(now);

        match msg {
            MavMessage::HEARTBEAT(hb) => {
                let is_armed = (hb.base_mode.bits() & 0x80) != 0;
                if is_armed && !self.armed {
                    self.armed = true;
                    self.baseline_gps_alt_m = None;
                    self.baseline_baro_alt_m = None;
                    self.last_gps_alt_m = None;
                    self.last_baro_alt_m = None;
                    self.mismatch_since = None;
                } else if !is_armed && self.armed {
                    self.armed = false;
                    self.baseline_gps_alt_m = None;
                    self.baseline_baro_alt_m = None;
                    self.last_gps_alt_m = None;
                    self.last_baro_alt_m = None;
                    self.mismatch_since = None;
                }
            }
            MavMessage::GPS_RAW_INT(g) => {
                let fix_type = g.fix_type as u8;
                let lat = f64::from(g.lat) / 1e7;
                let lon = f64::from(g.lon) / 1e7;
                let coords_valid = fix_type >= 3
                    && (g.lat != 0 || g.lon != 0)
                    && lat.is_finite()
                    && lon.is_finite()
                    && (-90.0..=90.0).contains(&lat)
                    && (-180.0..=180.0).contains(&lon);

                if coords_valid {
                    let vel_ms = if g.vel != u16::MAX {
                        let v = f32::from(g.vel) / 100.0;
                        v.is_finite().then_some(v)
                    } else {
                        None
                    };

                    if let Some(prev) = self.last_fix {
                        let dt = now.saturating_duration_since(prev.at);
                        if !dt.is_zero() && dt <= self.config.position_jump_max_dt {
                            let dist = haversine_distance(prev.lat, prev.lon, lat, lon);
                            let dt_s = dt.as_secs_f64();
                            if dist.is_finite() && dt_s.is_finite() && dt_s > 0.0 {
                                let implied_speed = dist / dt_s;
                                if let Some(prev_vel) = prev.vel_ms {
                                    let expected_max = f64::from(prev_vel) * dt_s
                                        + f64::from(self.config.position_jump_margin_m);
                                    if dist > expected_max
                                        && implied_speed
                                            > f64::from(self.config.position_jump_min_speed_ms)
                                        && implied_speed.is_finite()
                                    {
                                        self.record_reason(
                                            GnssReason::PositionJump {
                                                distance_m: dist as f32,
                                                implied_speed_ms: implied_speed as f32,
                                            },
                                            now,
                                        );
                                    }
                                }
                            }
                        }
                    }

                    self.last_fix = Some(LastFix {
                        at: now,
                        lat,
                        lon,
                        vel_ms,
                    });
                }

                // Satellite drop check (ignore 255 = unknown).
                if g.satellites_visible != 255 {
                    let sats = g.satellites_visible;
                    while let Some(&(t, _)) = self.sat_history.front() {
                        if now.saturating_duration_since(t) > self.config.sat_drop_window {
                            self.sat_history.pop_front();
                        } else {
                            break;
                        }
                    }
                    if let Some(max_sats) = self.sat_history.iter().map(|(_, s)| *s).max()
                        && max_sats.saturating_sub(sats) >= self.config.sat_drop_min
                    {
                        self.record_reason(
                            GnssReason::SatelliteDrop {
                                from: max_sats,
                                to: sats,
                            },
                            now,
                        );
                    }
                    self.sat_history.push_back((now, sats));
                }

                // HDOP jump check (ignore u16::MAX = unknown).
                if g.eph != u16::MAX {
                    let hdop = f32::from(g.eph) / 100.0;
                    if hdop.is_finite() {
                        while let Some(&(t, _)) = self.hdop_history.front() {
                            if now.saturating_duration_since(t) > self.config.hdop_jump_window {
                                self.hdop_history.pop_front();
                            } else {
                                break;
                            }
                        }
                        if let Some(min_hdop) =
                            self.hdop_history.iter().map(|(_, h)| *h).reduce(f32::min)
                            && hdop - min_hdop >= self.config.hdop_jump_min
                        {
                            self.record_reason(
                                GnssReason::HdopJump {
                                    from: min_hdop,
                                    to: hdop,
                                },
                                now,
                            );
                        }
                        self.hdop_history.push_back((now, hdop));
                    }
                }

                // GPS altitude for baro/GPS mismatch check (mm MSL -> m).
                if self.armed && fix_type >= 3 {
                    let alt_m = f64::from(g.alt) / 1000.0;
                    if alt_m.is_finite() {
                        if self.baseline_gps_alt_m.is_none() {
                            self.baseline_gps_alt_m = Some(alt_m);
                        }
                        self.last_gps_alt_m = Some(alt_m);
                        self.check_baro_gps_mismatch(now);
                    }
                }
            }
            MavMessage::SCALED_PRESSURE(p) => {
                if self.armed {
                    let press = f64::from(p.press_abs);
                    if press.is_finite() && press > 0.0 {
                        let baro_alt_m = 44330.0 * (1.0 - (press / 1013.25).powf(1.0 / 5.255));
                        if baro_alt_m.is_finite() {
                            if self.baseline_baro_alt_m.is_none() {
                                self.baseline_baro_alt_m = Some(baro_alt_m);
                            }
                            self.last_baro_alt_m = Some(baro_alt_m);
                            self.check_baro_gps_mismatch(now);
                        }
                    }
                }
            }
            MavMessage::EKF_STATUS_REPORT(ekf) => {
                if (ekf.flags.bits() & self.config.ekf_gps_glitch_flag) != 0 {
                    self.record_reason(GnssReason::EkfGpsGlitch, now);
                }

                let mut worst_var: Option<f32> = None;
                for v in [ekf.pos_horiz_variance, ekf.velocity_variance] {
                    if v.is_finite() {
                        worst_var = Some(match worst_var {
                            Some(cur) => cur.max(v),
                            None => v,
                        });
                    }
                }
                if let Some(val) = worst_var
                    && val >= self.config.ekf_variance_threshold
                {
                    self.record_reason(GnssReason::EkfVariance { value: val }, now);
                }
            }
            MavMessage::SYSTEM_TIME(st) if st.time_unix_usec != 0 => {
                if let Some((prev_unix, prev_boot)) = self.last_system_time {
                    let d_unix_s = (st.time_unix_usec as f64 - prev_unix as f64) / 1_000_000.0;
                    let d_boot_s = (f64::from(st.time_boot_ms) - f64::from(prev_boot)) / 1_000.0;
                    let diff = (d_unix_s - d_boot_s).abs();
                    if diff.is_finite() && diff > self.config.time_jump_threshold_s {
                        self.record_reason(
                            GnssReason::TimeJump {
                                seconds: diff as f32,
                            },
                            now,
                        );
                    }
                }
                self.last_system_time = Some((st.time_unix_usec, st.time_boot_ms));
            }
            _ => {}
        }

        self.evaluate_level(now)
    }

    /// Call ~1 Hz even without messages so old reasons expire and hysteresis advances.
    pub fn tick(&mut self, now: Instant) -> Option<GnssChange> {
        self.expire_reasons(now);
        self.check_baro_gps_mismatch(now);
        self.evaluate_level(now)
    }

    pub fn level(&self) -> GnssSuspicion {
        self.level
    }

    /// Currently active reasons, newest first.
    pub fn reasons(&self) -> Vec<GnssReason> {
        let mut items: Vec<_> = self.active.values().collect();
        items.sort_by_key(|a| std::cmp::Reverse(a.1));
        items.into_iter().map(|(r, _)| r.clone()).collect()
    }

    fn record_reason(&mut self, reason: GnssReason, now: Instant) {
        self.active.insert(reason.kind(), (reason, now));
    }

    fn expire_reasons(&mut self, now: Instant) {
        let ttl = self.config.reason_ttl;
        self.active
            .retain(|_, (_, seen_at)| now.saturating_duration_since(*seen_at) < ttl);
    }

    fn check_baro_gps_mismatch(&mut self, now: Instant) {
        if !self.armed {
            self.mismatch_since = None;
            return;
        }
        let (Some(base_gps), Some(base_baro), Some(curr_gps), Some(curr_baro)) = (
            self.baseline_gps_alt_m,
            self.baseline_baro_alt_m,
            self.last_gps_alt_m,
            self.last_baro_alt_m,
        ) else {
            return;
        };

        let d_gps = curr_gps - base_gps;
        let d_baro = curr_baro - base_baro;
        let diff = (d_gps - d_baro).abs();
        if diff.is_finite() && diff > f64::from(self.config.baro_gps_mismatch_m) {
            let since = *self.mismatch_since.get_or_insert(now);
            if now.saturating_duration_since(since) >= self.config.baro_gps_hold {
                self.record_reason(
                    GnssReason::BaroGpsAltMismatch {
                        diff_m: diff as f32,
                    },
                    now,
                );
            }
        } else {
            self.mismatch_since = None;
        }
    }

    fn current_score(&self) -> u32 {
        self.active.values().map(|(r, _)| r.weight()).sum()
    }

    fn raw_level(&self) -> GnssSuspicion {
        let score = self.current_score();
        if score >= self.config.score_high {
            GnssSuspicion::High
        } else if score >= self.config.score_suspicious {
            GnssSuspicion::Suspicious
        } else {
            GnssSuspicion::Normal
        }
    }

    fn evaluate_level(&mut self, now: Instant) -> Option<GnssChange> {
        let target = self.raw_level();
        if target > self.level {
            self.level = target;
            self.below_since = None;
            Some(GnssChange {
                level: self.level,
                reasons: self.reasons(),
            })
        } else if target == self.level {
            self.below_since = None;
            None
        } else {
            let since = *self.below_since.get_or_insert(now);
            if now.saturating_duration_since(since) >= self.config.hysteresis_down {
                self.level = target;
                self.below_since = None;
                Some(GnssChange {
                    level: self.level,
                    reasons: self.reasons(),
                })
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::dialects::ardupilotmega::{
        EKF_STATUS_REPORT_DATA, EkfStatusFlags, GPS_RAW_INT_DATA, GpsFixType, HEARTBEAT_DATA,
        MavAutopilot, MavModeFlag, MavState, MavType, SCALED_PRESSURE_DATA, SYSTEM_TIME_DATA,
    };

    fn gps_msg(
        lat_deg: f64,
        lon_deg: f64,
        alt_m: f64,
        vel_ms: f32,
        sats: u8,
        hdop: f32,
        fix_type: GpsFixType,
    ) -> MavMessage {
        MavMessage::GPS_RAW_INT(GPS_RAW_INT_DATA {
            time_usec: 0,
            lat: (lat_deg * 1e7) as i32,
            lon: (lon_deg * 1e7) as i32,
            alt: (alt_m * 1000.0) as i32,
            eph: (hdop * 100.0) as u16,
            epv: 100,
            vel: (vel_ms * 100.0) as u16,
            cog: 0,
            fix_type,
            satellites_visible: sats,
            alt_ellipsoid: (alt_m * 1000.0) as i32,
            h_acc: 0,
            v_acc: 0,
            vel_acc: 0,
            hdg_acc: 0,
            yaw: 0,
        })
    }

    fn hb_msg(armed: bool) -> MavMessage {
        let mut flags = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
        if armed {
            flags |= MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED;
        }
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: flags,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    fn ekf_msg(flags_raw: u16, pos_horiz_var: f32, vel_var: f32) -> MavMessage {
        MavMessage::EKF_STATUS_REPORT(EKF_STATUS_REPORT_DATA {
            velocity_variance: vel_var,
            pos_horiz_variance: pos_horiz_var,
            pos_vert_variance: 0.1,
            compass_variance: 0.1,
            terrain_alt_variance: 0.0,
            flags: EkfStatusFlags::from_bits_truncate(flags_raw),
            airspeed_variance: 0.0,
        })
    }

    fn sys_time_msg(time_unix_usec: u64, time_boot_ms: u32) -> MavMessage {
        MavMessage::SYSTEM_TIME(SYSTEM_TIME_DATA {
            time_unix_usec,
            time_boot_ms,
        })
    }

    fn baro_msg(press_abs_hpa: f32) -> MavMessage {
        MavMessage::SCALED_PRESSURE(SCALED_PRESSURE_DATA {
            time_boot_ms: 0,
            press_abs: press_abs_hpa,
            press_diff: 0.0,
            temperature: 2000,
            temperature_press_diff: 0,
        })
    }

    fn pressure_for_alt(alt_m: f64) -> f32 {
        (1013.25 * (1.0 - alt_m / 44330.0).powf(5.255)) as f32
    }

    #[test]
    fn position_jump_fires_and_respects_threshold() {
        let mut mon = GnssIntegrityMonitor::default();
        let t0 = Instant::now();

        // Baseline fix
        assert!(
            mon.on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    100.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0
            )
            .is_none()
        );

        // Small step (~11 m in 1 s): below threshold
        assert!(
            mon.on_message(
                &gps_msg(
                    41.0001,
                    29.0,
                    100.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0 + Duration::from_secs(1)
            )
            .is_none()
        );
        assert_eq!(mon.level(), GnssSuspicion::Normal);

        // Big jump (~111 m in 1 s with vel 0): fires PositionJump (weight 3 -> Suspicious)
        let ch = mon.on_message(
            &gps_msg(
                41.0011,
                29.0,
                100.0,
                0.0,
                12,
                0.9,
                GpsFixType::GPS_FIX_TYPE_3D_FIX,
            ),
            t0 + Duration::from_secs(2),
        );
        let ch = ch.expect("expected suspicion change");
        assert_eq!(ch.level, GnssSuspicion::Suspicious);
        assert!(matches!(ch.reasons[0], GnssReason::PositionJump { .. }));
    }

    #[test]
    fn position_jump_ignored_when_dt_too_large_or_vel_unknown() {
        let mut mon = GnssIntegrityMonitor::default();
        let t0 = Instant::now();

        let mut g1 = match gps_msg(
            41.0,
            29.0,
            100.0,
            0.0,
            12,
            0.9,
            GpsFixType::GPS_FIX_TYPE_3D_FIX,
        ) {
            MavMessage::GPS_RAW_INT(d) => d,
            _ => unreachable!(),
        };
        g1.vel = u16::MAX;
        assert!(mon.on_message(&MavMessage::GPS_RAW_INT(g1), t0).is_none());
        // Unknown previous vel: skip jump check
        assert!(
            mon.on_message(
                &gps_msg(
                    41.005,
                    29.0,
                    100.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0 + Duration::from_secs(1)
            )
            .is_none()
        );
        // dt > 5 s: skip jump check
        assert!(
            mon.on_message(
                &gps_msg(
                    41.010,
                    29.0,
                    100.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0 + Duration::from_secs(8)
            )
            .is_none()
        );
        assert_eq!(mon.level(), GnssSuspicion::Normal);
    }

    #[test]
    fn ekf_gps_glitch_and_variance_scoring() {
        let mut mon = GnssIntegrityMonitor::default();
        let t0 = Instant::now();

        // Variance below threshold
        assert!(mon.on_message(&ekf_msg(0, 0.79, 0.1), t0).is_none());
        assert_eq!(mon.level(), GnssSuspicion::Normal);

        // Variance at threshold (weight 2 -> Suspicious)
        let ch = mon
            .on_message(&ekf_msg(0, 0.8, 0.1), t0 + Duration::from_secs(1))
            .expect("variance should trigger Suspicious");
        assert_eq!(ch.level, GnssSuspicion::Suspicious);

        // Adding GPS glitch (weight 3) -> total 5 >= 4 -> High
        let ch = mon
            .on_message(&ekf_msg(0x8000, 0.8, 0.1), t0 + Duration::from_secs(2))
            .expect("glitch + variance should trigger High");
        assert_eq!(ch.level, GnssSuspicion::High);
        assert_eq!(ch.reasons.len(), 2);
    }

    #[test]
    fn time_jump_fires_and_ignores_zero() {
        let mut mon = GnssIntegrityMonitor::default();
        let t0 = Instant::now();

        // unix 0 ignored
        assert!(mon.on_message(&sys_time_msg(0, 1000), t0).is_none());
        // baseline
        assert!(
            mon.on_message(&sys_time_msg(1_700_000_000_000_000, 1000), t0)
                .is_none()
        );
        // Normal advance (+1 s unix, +1 s boot)
        assert!(
            mon.on_message(
                &sys_time_msg(1_700_000_001_000_000, 2000),
                t0 + Duration::from_secs(1)
            )
            .is_none()
        );
        // Divergence of 1.5 s: below 2 s threshold
        assert!(
            mon.on_message(
                &sys_time_msg(1_700_000_003_500_000, 3000),
                t0 + Duration::from_secs(2)
            )
            .is_none()
        );
        // Divergence of 3.0 s backward: fires TimeJump (weight 3 -> Suspicious)
        let ch = mon
            .on_message(
                &sys_time_msg(1_700_000_001_500_000, 4000),
                t0 + Duration::from_secs(3),
            )
            .expect("time jump should trigger");
        assert_eq!(ch.level, GnssSuspicion::Suspicious);
        assert!(matches!(ch.reasons[0], GnssReason::TimeJump { .. }));
    }

    #[test]
    fn baro_gps_mismatch_hold_and_rearm_reset() {
        let mut mon = GnssIntegrityMonitor::default();
        let t0 = Instant::now();

        // Disarmed mismatch must be ignored
        assert!(
            mon.on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    100.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0
            )
            .is_none()
        );
        assert!(
            mon.on_message(&baro_msg(pressure_for_alt(100.0)), t0)
                .is_none()
        );

        // Arm -> baseline taken from first GPS & baro while armed
        assert!(mon.on_message(&hb_msg(true), t0).is_none());
        assert!(
            mon.on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    100.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0
            )
            .is_none()
        );
        assert!(
            mon.on_message(&baro_msg(pressure_for_alt(100.0)), t0)
                .is_none()
        );

        // Mismatch of 25 m for < 3 s does not fire
        assert!(
            mon.on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    125.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0 + Duration::from_secs(1)
            )
            .is_none()
        );
        assert!(
            mon.on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    125.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0 + Duration::from_secs(3)
            )
            .is_none()
        );

        // Held >= 3 s -> fires BaroGpsAltMismatch (weight 2 -> Suspicious)
        let ch = mon
            .on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    125.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX,
                ),
                t0 + Duration::from_secs(4),
            )
            .expect("mismatch held 3s should trigger");
        assert_eq!(ch.level, GnssSuspicion::Suspicious);
        assert!(matches!(
            ch.reasons[0],
            GnssReason::BaroGpsAltMismatch { .. }
        ));

        // Disarm and re-arm at new altitude offset -> baseline resets cleanly
        assert!(
            mon.on_message(&hb_msg(false), t0 + Duration::from_secs(5))
                .is_none()
        );
        assert!(
            mon.on_message(&hb_msg(true), t0 + Duration::from_secs(6))
                .is_none()
        );
        assert!(
            mon.on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    200.0,
                    0.0,
                    12,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0 + Duration::from_secs(6)
            )
            .is_none()
        );
        assert!(
            mon.on_message(
                &baro_msg(pressure_for_alt(100.0)),
                t0 + Duration::from_secs(6)
            )
            .is_none()
        );
        // After TTL + hysteresis, returns to Normal because baseline reset at re-arm
        assert!(mon.tick(t0 + Duration::from_secs(20)).is_none());
        let back = mon.tick(t0 + Duration::from_secs(31));
        assert_eq!(back.map(|c| c.level), Some(GnssSuspicion::Normal));
    }

    #[test]
    fn satellite_drop_and_hdop_jump_combine_to_suspicious() {
        let mut mon = GnssIntegrityMonitor::default();
        let t0 = Instant::now();

        assert!(
            mon.on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    100.0,
                    0.0,
                    14,
                    0.9,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0
            )
            .is_none()
        );

        // Sat drop of 5 (< 6) and HDOP jump of 1.4 (< 1.5): no fire
        assert!(
            mon.on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    100.0,
                    0.0,
                    9,
                    2.3,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX
                ),
                t0 + Duration::from_secs(1)
            )
            .is_none()
        );
        assert_eq!(mon.level(), GnssSuspicion::Normal);

        // Sat drop 14 -> 8 (drop 6) and HDOP 0.9 -> 2.4 (jump 1.5) within 2 s -> weight 1 + 1 = 2 -> Suspicious
        let ch = mon
            .on_message(
                &gps_msg(
                    41.0,
                    29.0,
                    100.0,
                    0.0,
                    8,
                    2.4,
                    GpsFixType::GPS_FIX_TYPE_3D_FIX,
                ),
                t0 + Duration::from_secs(2),
            )
            .expect("sat drop + hdop jump should trigger Suspicious");
        assert_eq!(ch.level, GnssSuspicion::Suspicious);
        assert_eq!(ch.reasons.len(), 2);
    }

    #[test]
    fn expiry_15s_and_hysteresis_10s() {
        let mut mon = GnssIntegrityMonitor::default();
        let t0 = Instant::now();

        assert!(mon.on_message(&ekf_msg(0x8000, 0.1, 0.1), t0).is_some());
        assert_eq!(mon.level(), GnssSuspicion::Suspicious);

        // Still active at 14 s
        assert!(mon.tick(t0 + Duration::from_secs(14)).is_none());
        assert_eq!(mon.reasons().len(), 1);
        assert_eq!(mon.level(), GnssSuspicion::Suspicious);

        // Expires at 15 s, but hysteresis keeps Suspicious for 10 s
        assert!(mon.tick(t0 + Duration::from_secs(15)).is_none());
        assert!(mon.reasons().is_empty());
        assert_eq!(mon.level(), GnssSuspicion::Suspicious);

        // Still Suspicious at 24 s
        assert!(mon.tick(t0 + Duration::from_secs(24)).is_none());
        assert_eq!(mon.level(), GnssSuspicion::Suspicious);

        // Steps down to Normal at 25 s
        let ch = mon
            .tick(t0 + Duration::from_secs(25))
            .expect("should step down after 10 s hysteresis");
        assert_eq!(ch.level, GnssSuspicion::Normal);
        assert!(ch.reasons.is_empty());
    }

    #[test]
    fn nan_and_inf_inputs_are_ignored() {
        let mut mon = GnssIntegrityMonitor::default();
        let t0 = Instant::now();

        assert!(
            mon.on_message(&ekf_msg(0, f32::NAN, f32::INFINITY), t0)
                .is_none()
        );
        assert!(mon.on_message(&baro_msg(f32::NAN), t0).is_none());
        assert!(mon.on_message(&baro_msg(-10.0), t0).is_none());
        assert_eq!(mon.level(), GnssSuspicion::Normal);
        assert!(mon.reasons().is_empty());
    }

    #[test]
    fn steady_normal_flight_for_120s_stays_normal() {
        let mut mon = GnssIntegrityMonitor::default();
        let t0 = Instant::now();
        let mut lat = 41.0;
        let lon = 29.0;
        let speed_ms = 10.0_f64;

        assert!(mon.on_message(&hb_msg(true), t0).is_none());

        for sec in 0..=120u64 {
            let now = t0 + Duration::from_secs(sec);
            let alt = 50.0 + (sec as f64) * 0.2;
            // ~10 m north per second
            lat += speed_ms / 111_132.0;

            assert!(
                mon.on_message(
                    &gps_msg(
                        lat,
                        lon,
                        alt,
                        speed_ms as f32,
                        12,
                        0.9,
                        GpsFixType::GPS_FIX_TYPE_3D_FIX
                    ),
                    now
                )
                .is_none()
            );
            assert!(
                mon.on_message(&baro_msg(pressure_for_alt(alt)), now)
                    .is_none()
            );
            assert!(mon.on_message(&ekf_msg(0, 0.12, 0.08), now).is_none());
            assert!(
                mon.on_message(
                    &sys_time_msg(1_700_000_000_000_000 + sec * 1_000_000, (sec * 1000) as u32),
                    now
                )
                .is_none()
            );
            assert!(mon.tick(now).is_none());
            assert_eq!(mon.level(), GnssSuspicion::Normal);
        }
    }
}
