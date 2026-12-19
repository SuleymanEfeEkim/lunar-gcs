//! Vehicle health levels from live telemetry.

use crate::session::SessionStatus;

/// Severity level for health indicators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum HealthLevel {
    #[default]
    Unknown = 0,
    Ok = 1,
    Warn = 2,
    Crit = 3,
}

/// Telemetry older than this is treated as unknown.
pub const STALE_MS: u64 = 3000;

/// Battery fallbacks when the vehicle has no BATT_LOW_* / BATT_CRT_* configured (0 = disabled).
pub const BATT_PCT_WARN: i8 = 30;
pub const BATT_PCT_CRIT: i8 = 15;

pub const LINK_LOSS_WARN_PCT: f32 = 5.0;
pub const LINK_LOSS_CRIT_PCT: f32 = 20.0;

pub const GPS_MIN_SATS: u8 = 8;
/// ArduPilot GPS_HDOP_GOOD default (140 cm → 1.4).
pub const GPS_HDOP_GOOD: f32 = 1.4;
pub const GPS_HDOP_CRIT: f32 = 2.0;

pub const EKF_VAR_WARN: f32 = 0.5;
pub const EKF_VAR_CRIT: f32 = 0.8;

/// Worst of several levels; `Unknown` only if every input is unknown.
pub fn worst<I: IntoIterator<Item = HealthLevel>>(levels: I) -> HealthLevel {
    levels
        .into_iter()
        .fold(HealthLevel::Unknown, |a, b| if b > a { b } else { a })
}

/// Battery threshold parameters from vehicle config.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BatteryParams {
    /// BATT_LOW_VOLT (V), 0 = disabled
    pub low_volt: Option<f32>,
    /// BATT_CRT_VOLT (V), 0 = disabled
    pub crt_volt: Option<f32>,
    /// BATT_LOW_MAH, 0 = disabled
    pub low_mah: Option<f32>,
    /// BATT_CRT_MAH, 0 = disabled
    pub crt_mah: Option<f32>,
    /// BATT_CAPACITY (mAh)
    pub capacity_mah: Option<f32>,
}

fn enabled(v: Option<f32>) -> Option<f32> {
    match v {
        Some(val) if val.is_finite() && val > 0.0 => Some(val),
        _ => None,
    }
}

pub fn battery_level(
    voltage: Option<f32>,
    remaining_pct: Option<i8>,
    p: &BatteryParams,
) -> HealthLevel {
    let mut levels = Vec::new();

    if let Some(v) = voltage
        && v.is_finite()
        && v > 0.0
    {
        if let Some(crt) = enabled(p.crt_volt) {
            if v <= crt {
                levels.push(HealthLevel::Crit);
            } else if let Some(low) = enabled(p.low_volt) {
                if v <= low {
                    levels.push(HealthLevel::Warn);
                } else {
                    levels.push(HealthLevel::Ok);
                }
            } else {
                levels.push(HealthLevel::Ok);
            }
        } else if let Some(low) = enabled(p.low_volt) {
            if v <= low {
                levels.push(HealthLevel::Warn);
            } else {
                levels.push(HealthLevel::Ok);
            }
        }
    }

    if let Some(pct) = remaining_pct
        && pct >= 0
    {
        // Percentage fallback is always applied as an extra check.
        if pct <= BATT_PCT_CRIT {
            levels.push(HealthLevel::Crit);
        } else if pct <= BATT_PCT_WARN {
            levels.push(HealthLevel::Warn);
        } else {
            levels.push(HealthLevel::Ok);
        }

        if let Some(cap) = enabled(p.capacity_mah) {
            let remaining_mah = (cap * f32::from(pct)) / 100.0;
            if let Some(crt_m) = enabled(p.crt_mah) {
                if remaining_mah <= crt_m {
                    levels.push(HealthLevel::Crit);
                } else if let Some(low_m) = enabled(p.low_mah)
                    && remaining_mah <= low_m
                {
                    levels.push(HealthLevel::Warn);
                }
            } else if let Some(low_m) = enabled(p.low_mah)
                && remaining_mah <= low_m
            {
                levels.push(HealthLevel::Warn);
            }
        }
    }

    worst(levels)
}

pub fn link_level(
    status: SessionStatus,
    loss_percent: Option<f32>,
    telemetry_age_ms: Option<u64>,
) -> HealthLevel {
    if status == SessionStatus::Lost {
        return HealthLevel::Crit;
    }
    if status != SessionStatus::Connected {
        return HealthLevel::Unknown;
    }
    let mut levels = Vec::new();
    if let Some(lp) = loss_percent
        && lp.is_finite()
    {
        if lp > LINK_LOSS_CRIT_PCT {
            levels.push(HealthLevel::Crit);
        } else if lp >= LINK_LOSS_WARN_PCT {
            levels.push(HealthLevel::Warn);
        } else {
            levels.push(HealthLevel::Ok);
        }
    }
    if let Some(age) = telemetry_age_ms
        && age > 1500
    {
        levels.push(HealthLevel::Warn);
    }
    worst(levels)
}

/// Fix names as sent by the bridge ("NO_FIX", "2D_FIX", "3D_FIX", "DGPS", "RTK_FLOAT", "RTK_FIXED"…).
pub fn gps_fix_3d(fix: Option<&str>) -> Option<bool> {
    let fix = fix?;
    let upper = fix.to_ascii_uppercase();
    Some(
        upper.contains("3D")
            || upper.contains("DGPS")
            || upper.contains("RTK")
            || upper.contains("PPP")
            || upper.contains("STATIC"),
    )
}

pub fn gps_level(fix: Option<&str>, satellites: Option<u8>, hdop: Option<f32>) -> HealthLevel {
    let has_3d = match gps_fix_3d(fix) {
        Some(val) => val,
        None => return HealthLevel::Unknown,
    };
    if !has_3d {
        return HealthLevel::Crit;
    }
    if let Some(h) = hdop
        && h.is_finite()
        && h > GPS_HDOP_CRIT
    {
        return HealthLevel::Crit;
    }
    let warn_sats = satellites.is_some_and(|s| s < GPS_MIN_SATS);
    let warn_hdop = hdop.is_some_and(|h| h.is_finite() && h > GPS_HDOP_GOOD);
    if warn_sats || warn_hdop {
        return HealthLevel::Warn;
    }
    HealthLevel::Ok
}

/// Maps GNSS integrity suspicion level to a health indicator level.
pub fn gnss_level(s: lunar_core::security::GnssSuspicion) -> HealthLevel {
    use lunar_core::security::GnssSuspicion;
    match s {
        GnssSuspicion::Normal => HealthLevel::Ok,
        GnssSuspicion::Suspicious => HealthLevel::Warn,
        GnssSuspicion::High => HealthLevel::Crit,
    }
}

const EKF_ATTITUDE: u16 = 1;
const EKF_VELOCITY_HORIZ: u16 = 2;
const EKF_POS_HORIZ_ABS: u16 = 16;
const EKF_UNINITIALIZED: u16 = 1024;

pub fn ekf_level(variance_max: Option<f32>, flags: Option<u16>) -> HealthLevel {
    let Some(var) = variance_max else {
        return HealthLevel::Unknown;
    };
    if !var.is_finite() {
        return HealthLevel::Unknown;
    }
    let mut levels = Vec::new();
    if var >= EKF_VAR_CRIT {
        levels.push(HealthLevel::Crit);
    } else if var >= EKF_VAR_WARN {
        levels.push(HealthLevel::Warn);
    } else {
        levels.push(HealthLevel::Ok);
    }
    if let Some(f) = flags {
        let required = EKF_ATTITUDE | EKF_VELOCITY_HORIZ | EKF_POS_HORIZ_ABS;
        if (f & EKF_UNINITIALIZED) != 0 || (f & required) != required {
            levels.push(HealthLevel::Crit);
        }
    }
    worst(levels)
}

/// Apply staleness: a level computed from data older than STALE_MS becomes unknown.
pub fn fresh(level: HealthLevel, telemetry_age_ms: Option<u64>) -> HealthLevel {
    match telemetry_age_ms {
        Some(age) if age <= STALE_MS => level,
        _ => HealthLevel::Unknown,
    }
}

use crate::alerts::HealthAlertKind;
use std::time::{Duration, Instant};

/// Action triggered for audio and speech alerts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealthAudioAction {
    SpeakAndChime(&'static str),
    CautionBeep,
    ChimeRepeat,
    None,
}

/// Tracks health level transitions to raise alarms and speech according to DESIGN.md §5.
#[derive(Debug, Default, Clone)]
pub struct HealthMonitorState {
    pub prev_battery: HealthLevel,
    pub prev_link: HealthLevel,
    pub prev_gps: HealthLevel,
    pub prev_ekf: HealthLevel,
    pub last_critical_chime: Option<Instant>,
}

impl HealthMonitorState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Evaluates current health levels against previous levels and returns any new health alerts
    /// to raise along with the corresponding audio action.
    pub fn update(
        &mut self,
        battery: HealthLevel,
        link: HealthLevel,
        gps: HealthLevel,
        ekf: HealthLevel,
        now: Instant,
    ) -> (Vec<HealthAlertKind>, HealthAudioAction) {
        let mut new_criticals = Vec::new();
        let mut spoken = None;
        let mut caution = false;

        // Battery
        if battery == HealthLevel::Crit && self.prev_battery != HealthLevel::Crit {
            new_criticals.push(HealthAlertKind::BatteryCritical);
            spoken = Some(lunar_core::lang::pick("Batarya kritik", "Battery critical"));
        } else if battery == HealthLevel::Warn
            && self.prev_battery != HealthLevel::Warn
            && self.prev_battery != HealthLevel::Crit
        {
            caution = true;
        }

        // Link
        if link == HealthLevel::Crit && self.prev_link != HealthLevel::Crit {
            new_criticals.push(HealthAlertKind::LinkCritical);
            if spoken.is_none() {
                spoken = Some(lunar_core::lang::pick("Bağlantı kritik", "Link critical"));
            }
        } else if link == HealthLevel::Warn
            && self.prev_link != HealthLevel::Warn
            && self.prev_link != HealthLevel::Crit
        {
            caution = true;
        }

        // GPS
        if gps == HealthLevel::Crit && self.prev_gps != HealthLevel::Crit {
            new_criticals.push(HealthAlertKind::GpsCritical);
            if spoken.is_none() {
                spoken = Some(lunar_core::lang::pick("GPS güvenilmez", "GPS unreliable"));
            }
        } else if gps == HealthLevel::Warn
            && self.prev_gps != HealthLevel::Warn
            && self.prev_gps != HealthLevel::Crit
        {
            caution = true;
        }

        // EKF
        if ekf == HealthLevel::Crit && self.prev_ekf != HealthLevel::Crit {
            new_criticals.push(HealthAlertKind::EkfCritical);
            if spoken.is_none() {
                spoken = Some(lunar_core::lang::pick("EKF güvenilmez", "EKF unreliable"));
            }
        } else if ekf == HealthLevel::Warn
            && self.prev_ekf != HealthLevel::Warn
            && self.prev_ekf != HealthLevel::Crit
        {
            caution = true;
        }

        self.prev_battery = battery;
        self.prev_link = link;
        self.prev_gps = gps;
        self.prev_ekf = ekf;

        let any_crit = battery == HealthLevel::Crit
            || link == HealthLevel::Crit
            || gps == HealthLevel::Crit
            || ekf == HealthLevel::Crit;

        let audio_action = if let Some(phrase) = spoken {
            self.last_critical_chime = Some(now);
            HealthAudioAction::SpeakAndChime(phrase)
        } else if any_crit {
            let repeat = match self.last_critical_chime {
                Some(t) => now.duration_since(t) >= Duration::from_secs(10),
                None => true,
            };
            if repeat {
                self.last_critical_chime = Some(now);
                HealthAudioAction::ChimeRepeat
            } else {
                HealthAudioAction::None
            }
        } else if caution {
            HealthAudioAction::CautionBeep
        } else {
            HealthAudioAction::None
        };

        (new_criticals, audio_action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_worst() {
        assert_eq!(worst(std::iter::empty()), HealthLevel::Unknown);
        assert_eq!(
            worst([HealthLevel::Unknown, HealthLevel::Ok]),
            HealthLevel::Ok
        );
        assert_eq!(
            worst([HealthLevel::Ok, HealthLevel::Warn, HealthLevel::Ok]),
            HealthLevel::Warn
        );
        assert_eq!(
            worst([HealthLevel::Warn, HealthLevel::Crit]),
            HealthLevel::Crit
        );
    }

    #[test]
    fn test_battery_level() {
        let params = BatteryParams {
            low_volt: Some(10.5),
            crt_volt: Some(10.0),
            ..Default::default()
        };

        // 6 % is critical even with healthy voltage (user report: 6 % shown white)
        assert_eq!(
            battery_level(Some(12.0), Some(6), &params),
            HealthLevel::Crit
        );
        assert_eq!(
            battery_level(None, Some(6), &BatteryParams::default()),
            HealthLevel::Crit
        );

        // voltage thresholds from BATT_LOW_VOLT / BATT_CRT_VOLT
        assert_eq!(
            battery_level(Some(11.8), Some(80), &params),
            HealthLevel::Ok
        );
        assert_eq!(
            battery_level(Some(10.5), Some(80), &params),
            HealthLevel::Warn
        );
        assert_eq!(
            battery_level(Some(10.0), Some(80), &params),
            HealthLevel::Crit
        );

        // percentage fallback when params are disabled (0)
        let disabled = BatteryParams {
            low_volt: Some(0.0),
            crt_volt: Some(0.0),
            ..Default::default()
        };
        assert_eq!(
            battery_level(Some(11.0), Some(31), &disabled),
            HealthLevel::Ok
        );
        assert_eq!(
            battery_level(Some(11.0), Some(30), &disabled),
            HealthLevel::Warn
        );
        assert_eq!(
            battery_level(Some(11.0), Some(15), &disabled),
            HealthLevel::Crit
        );

        // mAh thresholds use capacity × remaining %
        let p = BatteryParams {
            capacity_mah: Some(5000.0),
            low_mah: Some(1500.0),
            crt_mah: Some(1000.0),
            ..Default::default()
        };
        assert_eq!(battery_level(None, Some(50), &p), HealthLevel::Ok); // 2500 mAh
        assert_eq!(battery_level(None, Some(31), &p), HealthLevel::Ok); // 1550 mAh > 1500
        assert_eq!(battery_level(None, Some(29), &p), HealthLevel::Warn);
        assert_eq!(battery_level(None, Some(19), &p), HealthLevel::Crit); // 950 mAh

        // no data → unknown
        assert_eq!(battery_level(None, None, &params), HealthLevel::Unknown);
        assert_eq!(battery_level(None, Some(-1), &params), HealthLevel::Unknown);
    }

    #[test]
    fn test_link_level() {
        assert_eq!(
            link_level(SessionStatus::Lost, Some(0.0), Some(100)),
            HealthLevel::Crit
        );
        assert_eq!(
            link_level(SessionStatus::Idle, None, None),
            HealthLevel::Unknown
        );

        assert_eq!(
            link_level(SessionStatus::Connected, Some(0.0), Some(100)),
            HealthLevel::Ok
        );
        assert_eq!(
            link_level(SessionStatus::Connected, Some(5.0), Some(100)),
            HealthLevel::Warn
        );
        assert_eq!(
            link_level(SessionStatus::Connected, Some(21.0), Some(100)),
            HealthLevel::Crit
        );
        assert_eq!(
            link_level(SessionStatus::Connected, Some(0.0), Some(2000)),
            HealthLevel::Warn
        );
    }

    #[test]
    fn test_gps_level() {
        assert_eq!(gps_level(None, None, None), HealthLevel::Unknown);
        assert_eq!(
            gps_level(Some("NO_FIX"), Some(3), Some(9.9)),
            HealthLevel::Crit
        );
        assert_eq!(
            gps_level(Some("2D_FIX"), Some(6), Some(2.0)),
            HealthLevel::Crit
        );
        assert_eq!(
            gps_level(Some("3D_FIX"), Some(10), Some(0.8)),
            HealthLevel::Ok
        );
        assert_eq!(
            gps_level(Some("RTK_FIXED"), Some(10), Some(0.6)),
            HealthLevel::Ok
        );
        assert_eq!(
            gps_level(Some("3D_FIX"), Some(7), Some(0.9)),
            HealthLevel::Warn
        );
        assert_eq!(
            gps_level(Some("3D_FIX"), Some(10), Some(1.6)),
            HealthLevel::Warn
        );
        assert_eq!(
            gps_level(Some("3D_FIX"), Some(10), Some(2.5)),
            HealthLevel::Crit
        );
    }

    #[test]
    fn test_ekf_level() {
        const GOOD: u16 = 1 | 2 | 16;
        assert_eq!(ekf_level(None, None), HealthLevel::Unknown);
        assert_eq!(ekf_level(Some(0.1), Some(GOOD)), HealthLevel::Ok);
        assert_eq!(ekf_level(Some(0.5), Some(GOOD)), HealthLevel::Warn);
        assert_eq!(ekf_level(Some(0.8), Some(GOOD)), HealthLevel::Crit);
        assert_eq!(ekf_level(Some(0.1), Some(1 | 2)), HealthLevel::Crit);
        assert_eq!(ekf_level(Some(0.1), Some(GOOD | 1024)), HealthLevel::Crit);
    }

    #[test]
    fn test_gnss_level() {
        use lunar_core::security::GnssSuspicion;
        assert_eq!(gnss_level(GnssSuspicion::Normal), HealthLevel::Ok);
        assert_eq!(gnss_level(GnssSuspicion::Suspicious), HealthLevel::Warn);
        assert_eq!(gnss_level(GnssSuspicion::High), HealthLevel::Crit);
    }

    #[test]
    fn test_fresh() {
        assert_eq!(fresh(HealthLevel::Ok, Some(500)), HealthLevel::Ok);
        assert_eq!(fresh(HealthLevel::Ok, Some(3500)), HealthLevel::Unknown);
        assert_eq!(fresh(HealthLevel::Crit, None), HealthLevel::Unknown);
    }

    #[test]
    fn test_health_monitor_state_transitions() {
        let mut mon = HealthMonitorState::new();
        let t0 = Instant::now();

        // 1. Initial Ok levels -> no action
        let (alerts, act) = mon.update(
            HealthLevel::Ok,
            HealthLevel::Ok,
            HealthLevel::Ok,
            HealthLevel::Ok,
            t0,
        );
        assert!(alerts.is_empty());
        assert_eq!(act, HealthAudioAction::None);

        // 2. Entering Warn -> caution beep
        let (alerts, act) = mon.update(
            HealthLevel::Warn,
            HealthLevel::Ok,
            HealthLevel::Ok,
            HealthLevel::Ok,
            t0,
        );
        assert!(alerts.is_empty());
        assert_eq!(act, HealthAudioAction::CautionBeep);

        // 3. Staying Warn -> no repeated action
        let (alerts, act) = mon.update(
            HealthLevel::Warn,
            HealthLevel::Ok,
            HealthLevel::Ok,
            HealthLevel::Ok,
            t0,
        );
        assert!(alerts.is_empty());
        assert_eq!(act, HealthAudioAction::None);

        // 4. Entering Crit -> speech once and critical chime
        let (alerts, act) = mon.update(
            HealthLevel::Crit,
            HealthLevel::Ok,
            HealthLevel::Ok,
            HealthLevel::Ok,
            t0,
        );
        assert_eq!(alerts, vec![HealthAlertKind::BatteryCritical]);
        assert_eq!(act, HealthAudioAction::SpeakAndChime("Batarya kritik"));

        // 5. 5s later still Crit -> no chime yet (repeats every 10s)
        let t5 = t0 + Duration::from_secs(5);
        let (alerts, act) = mon.update(
            HealthLevel::Crit,
            HealthLevel::Ok,
            HealthLevel::Ok,
            HealthLevel::Ok,
            t5,
        );
        assert!(alerts.is_empty());
        assert_eq!(act, HealthAudioAction::None);

        // 6. 10s later still Crit -> chime repeats!
        let t10 = t0 + Duration::from_secs(10);
        let (alerts, act) = mon.update(
            HealthLevel::Crit,
            HealthLevel::Ok,
            HealthLevel::Ok,
            HealthLevel::Ok,
            t10,
        );
        assert!(alerts.is_empty());
        assert_eq!(act, HealthAudioAction::ChimeRepeat);
    }
}
