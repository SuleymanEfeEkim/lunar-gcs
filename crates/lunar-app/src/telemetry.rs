//! Vehicle telemetry snapshot and MAVLink frame application logic.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use lunar_core::link::{Frame, MavMessage, Signature};
use lunar_core::vehicle::copter_mode_name;

/// MAVLink `ADSB_FLAGS` bitmasks (from `ADSB_VEHICLE` message #246).
const ADSB_FLAG_VALID_COORDS: u16 = 1;
const ADSB_FLAG_VALID_ALTITUDE: u16 = 2;
const ADSB_FLAG_VALID_HEADING: u16 = 4;
const ADSB_FLAG_VALID_VELOCITY: u16 = 8;
const ADSB_FLAG_VALID_CALLSIGN: u16 = 16;
const ADSB_FLAG_VALID_SQUAWK: u16 = 32;
const ADSB_FLAG_VERTICAL_VELOCITY_VALID: u16 = 128;
const ADSB_FLAG_BARO_VALID: u16 = 256;

/// Drop ADS-B traffic targets not seen for this duration.
pub const ADSB_EXPIRY: Duration = Duration::from_secs(20);
/// Maximum number of tracked ADS-B targets (oldest is dropped when full).
pub const ADSB_MAX_TARGETS: usize = 200;

/// Live ADS-B traffic target parsed from `ADSB_VEHICLE` (message #246).
#[derive(Debug, Clone, PartialEq)]
pub struct TrafficTarget {
    pub icao: u32,
    pub callsign: Option<String>,
    pub lat: f64,
    pub lon: f64,
    /// Altitude in meters MSL (geometric if valid, else barometric).
    pub alt_m: Option<f32>,
    pub heading_deg: Option<f32>,
    pub hor_speed_m_s: Option<f32>,
    pub ver_speed_m_s: Option<f32>,
    pub emitter_type: u8,
    pub squawk: Option<u16>,
    pub last_seen: Instant,
}

/// Snapshot of live vehicle telemetry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Telemetry {
    pub system_id: Option<u8>,
    pub armed: Option<bool>,
    pub custom_mode: Option<u32>,
    pub mode_name: Option<&'static str>,
    pub heartbeat_signature: Option<&'static str>,
    pub roll_deg: Option<f32>,
    pub pitch_deg: Option<f32>,
    pub yaw_deg: Option<f32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt_rel_m: Option<f32>,
    /// Mean sea level altitude in meters (`GLOBAL_POSITION_INT.alt`).
    pub alt_msl_m: Option<f32>,
    pub heading_deg: Option<f32>,
    pub groundspeed_ms: Option<f32>,
    pub climb_ms: Option<f32>,
    pub gps_fix: Option<String>,
    pub satellites: Option<u8>,
    pub hdop: Option<f32>,
    pub battery_voltage_v: Option<f32>,
    pub battery_current_a: Option<f32>,
    pub battery_remaining_pct: Option<i8>,
    pub home_lat: Option<f64>,
    pub home_lon: Option<f64>,
    pub home_alt_m: Option<f32>,
    /// Worst of the EKF_STATUS_REPORT variances (velocity, pos horiz/vert, compass, terrain).
    pub ekf_variance_max: Option<f32>,
    /// Raw EKF_STATUS_REPORT flags (ESTIMATOR_STATUS_FLAGS bits).
    pub ekf_flags: Option<u16>,
    /// Gimbal pitch angle in degrees (`GIMBAL_DEVICE_ATTITUDE_STATUS` or `MOUNT_STATUS`).
    pub gimbal_pitch_deg: Option<f32>,
    /// Gimbal yaw angle in degrees (`GIMBAL_DEVICE_ATTITUDE_STATUS` or `MOUNT_STATUS`).
    pub gimbal_yaw_deg: Option<f32>,
    /// Real photo count incremented on each incoming `CAMERA_FEEDBACK` frame.
    pub camera_photo_count: u32,
    /// Live servo output PWM values (1..=16) from `SERVO_OUTPUT_RAW` (`port == 0`).
    pub servo_outputs: [Option<u16>; 16],
    /// Tracked ADS-B traffic targets keyed by ICAO 24-bit address.
    pub traffic: HashMap<u32, TrafficTarget>,
}

/// Real RTK fix state reported by the vehicle's `GPS_RAW_INT` message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtkFixStatus {
    NoData,
    NoRtk,
    Float,
    Fixed,
}

impl Telemetry {
    /// Best available vehicle MSL altitude in meters for vertical traffic separation.
    pub fn msl_alt_m(&self) -> Option<f32> {
        self.alt_msl_m
            .or_else(|| self.home_alt_m.zip(self.alt_rel_m).map(|(h, r)| h + r))
            .or(self.alt_rel_m)
    }

    /// Vehicle's real RTK fix state derived from `GPS_RAW_INT.fix_type` (never inferred from injection).
    pub fn rtk_fix_status(&self) -> RtkFixStatus {
        let Some(fix) = self.gps_fix.as_deref() else {
            return RtkFixStatus::NoData;
        };
        let upper = fix.to_ascii_uppercase();
        if upper.contains("RTK_FIXED") || upper == "RTK" {
            RtkFixStatus::Fixed
        } else if upper.contains("RTK_FLOAT") || upper == "FLOAT" {
            RtkFixStatus::Float
        } else {
            RtkFixStatus::NoRtk
        }
    }

    /// Converts live vehicle position and GPS state into an [`lunar_core::rtk::RtkPosition`] for GGA reporting.
    pub fn to_rtk_position(&self) -> Option<lunar_core::rtk::RtkPosition> {
        let (lat, lon) = (self.lat?, self.lon?);
        if !valid_position(lat, lon) {
            return None;
        }
        let fix = match self.rtk_fix_status() {
            RtkFixStatus::Fixed => 4,
            RtkFixStatus::Float => 5,
            RtkFixStatus::NoRtk => match self.gps_fix.as_deref() {
                Some(s) if s.to_ascii_uppercase().contains("DGPS") => 2,
                Some(s)
                    if s.to_ascii_uppercase().contains("3D")
                        || s.to_ascii_uppercase().contains("2D") =>
                {
                    1
                }
                _ => 0,
            },
            RtkFixStatus::NoData => 0,
        };
        Some(lunar_core::rtk::RtkPosition {
            lat,
            lon,
            alt_msl: self.msl_alt_m().unwrap_or(0.0),
            fix,
            sats: self.satellites.unwrap_or(0),
        })
    }
}

fn signature_name(s: Signature) -> &'static str {
    match s {
        Signature::None => "none",
        Signature::Verified => "verified",
        Signature::Unverified => "unverified",
    }
}

fn strip_prefix(s: &str, prefix: &str) -> String {
    s.strip_prefix(prefix).unwrap_or(s).to_string()
}

/// Returns `true` when `(lat, lon)` represents a finite geographic coordinate
/// and not the `(0.0, 0.0)` sentinel sent by ArduPilot before acquiring a fix.
pub fn valid_position(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && !(lat == 0.0 && lon == 0.0)
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
}

/// Converts a MAVLink quaternion `[w, x, y, z]` to `(pitch_deg, yaw_deg)` using aerospace ZYX Euler angles.
/// Returns `None` if any component is non-finite or the quaternion has near-zero norm.
pub fn quaternion_to_pitch_yaw_deg(q: [f32; 4]) -> Option<(f32, f32)> {
    if !q.iter().all(|v| v.is_finite()) {
        return None;
    }
    let norm_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if norm_sq < 1e-12 {
        return None;
    }
    let inv_norm = 1.0 / norm_sq.sqrt();
    let (w, x, y, z) = (
        q[0] * inv_norm,
        q[1] * inv_norm,
        q[2] * inv_norm,
        q[3] * inv_norm,
    );
    let sinp = 2.0 * (w * y - z * x);
    let pitch_rad = if sinp.abs() >= 1.0 {
        sinp.signum() * std::f32::consts::FRAC_PI_2
    } else {
        sinp.asin()
    };
    let yaw_rad = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z));
    Some((pitch_rad.to_degrees(), yaw_rad.to_degrees()))
}

/// Update the snapshot from one frame. Returns true if anything changed.
#[allow(deprecated)]
pub fn apply(t: &mut Telemetry, frame: &Frame) -> bool {
    let sysid = u8::try_from(frame.header.system_id).ok();
    if t.system_id.is_some() && t.system_id != sysid {
        return false;
    }
    match &frame.message {
        MavMessage::HEARTBEAT(hb) if hb.autopilot as u32 != 8 => {
            t.system_id = sysid;
            t.armed = Some(hb.base_mode.bits() & 0x80 != 0);
            t.custom_mode = Some(hb.custom_mode);
            t.mode_name = copter_mode_name(hb.custom_mode);
            t.heartbeat_signature = Some(signature_name(frame.signature));
        }
        MavMessage::ATTITUDE(a) => {
            t.roll_deg = Some(a.roll.to_degrees());
            t.pitch_deg = Some(a.pitch.to_degrees());
            t.yaw_deg = Some(a.yaw.to_degrees());
        }
        MavMessage::GLOBAL_POSITION_INT(p) => {
            let lat = f64::from(p.lat) / 1e7;
            let lon = f64::from(p.lon) / 1e7;
            if valid_position(lat, lon) {
                t.lat = Some(lat);
                t.lon = Some(lon);
                t.alt_msl_m = Some(p.alt as f32 / 1000.0);
            } else {
                t.lat = None;
                t.lon = None;
                t.alt_msl_m = None;
            }
            t.alt_rel_m = Some(p.relative_alt as f32 / 1000.0);
            if p.hdg != u16::MAX {
                t.heading_deg = Some(f32::from(p.hdg) / 100.0);
            }
        }
        MavMessage::VFR_HUD(v) => {
            t.groundspeed_ms = Some(v.groundspeed);
            t.climb_ms = Some(v.climb);
        }
        MavMessage::GPS_RAW_INT(g) => {
            t.gps_fix = Some(strip_prefix(&format!("{:?}", g.fix_type), "GPS_FIX_TYPE_"));
            t.satellites = (g.satellites_visible != u8::MAX).then_some(g.satellites_visible);
            t.hdop = (g.eph != u16::MAX).then(|| f32::from(g.eph) / 100.0);
        }
        MavMessage::SYS_STATUS(s) => {
            t.battery_voltage_v =
                (s.voltage_battery != u16::MAX).then(|| f32::from(s.voltage_battery) / 1000.0);
            t.battery_current_a =
                (s.current_battery >= 0).then(|| f32::from(s.current_battery) / 100.0);
            t.battery_remaining_pct = (s.battery_remaining >= 0).then_some(s.battery_remaining);
        }
        MavMessage::EKF_STATUS_REPORT(e) => {
            let worst = [
                e.velocity_variance,
                e.pos_horiz_variance,
                e.pos_vert_variance,
                e.compass_variance,
                e.terrain_alt_variance,
            ]
            .into_iter()
            .filter(|v| v.is_finite())
            .fold(0.0_f32, f32::max);
            t.ekf_variance_max = Some(worst);
            t.ekf_flags = Some(e.flags.bits());
        }
        MavMessage::HOME_POSITION(h) => {
            let hlat = f64::from(h.latitude) / 1e7;
            let hlon = f64::from(h.longitude) / 1e7;
            if valid_position(hlat, hlon) {
                t.home_lat = Some(hlat);
                t.home_lon = Some(hlon);
                t.home_alt_m = Some(h.altitude as f32 / 1000.0);
            } else {
                t.home_lat = None;
                t.home_lon = None;
                t.home_alt_m = None;
            }
        }
        MavMessage::GIMBAL_DEVICE_ATTITUDE_STATUS(g) => {
            if let Some((pitch_deg, yaw_deg)) = quaternion_to_pitch_yaw_deg(g.q) {
                t.gimbal_pitch_deg = Some(pitch_deg);
                t.gimbal_yaw_deg = Some(yaw_deg);
            } else {
                return false;
            }
        }
        MavMessage::MOUNT_STATUS(m) => {
            t.gimbal_pitch_deg = Some(m.pointing_a as f32 / 100.0);
            t.gimbal_yaw_deg = Some(m.pointing_c as f32 / 100.0);
        }
        MavMessage::CAMERA_FEEDBACK(_) => {
            t.camera_photo_count = t.camera_photo_count.saturating_add(1);
        }
        MavMessage::SERVO_OUTPUT_RAW(s) => {
            if s.port != 0 {
                return false;
            }
            let raw = [
                s.servo1_raw,
                s.servo2_raw,
                s.servo3_raw,
                s.servo4_raw,
                s.servo5_raw,
                s.servo6_raw,
                s.servo7_raw,
                s.servo8_raw,
                s.servo9_raw,
                s.servo10_raw,
                s.servo11_raw,
                s.servo12_raw,
                s.servo13_raw,
                s.servo14_raw,
                s.servo15_raw,
                s.servo16_raw,
            ];
            for (slot, val) in t.servo_outputs.iter_mut().zip(raw) {
                *slot = (val > 0 && val != u16::MAX).then_some(val);
            }
        }
        MavMessage::ADSB_VEHICLE(adsb) => {
            return apply_adsb_fields(
                t,
                adsb.ICAO_address,
                adsb.lat,
                adsb.lon,
                adsb.altitude,
                adsb.heading,
                adsb.hor_velocity,
                adsb.ver_velocity,
                &adsb.callsign[..],
                adsb.emitter_type as u8,
                adsb.flags.bits(),
                adsb.squawk,
                frame.received_at,
            );
        }
        _ => return false,
    }
    true
}

/// Drops ADS-B targets not seen within [`ADSB_EXPIRY`] relative to `now`.
/// Returns `true` if any targets were removed.
pub fn prune_traffic_at(t: &mut Telemetry, now: Instant) -> bool {
    let before = t.traffic.len();
    t.traffic
        .retain(|_, target| now.saturating_duration_since(target.last_seen) < ADSB_EXPIRY);
    t.traffic.len() != before
}

#[allow(clippy::too_many_arguments)]
fn apply_adsb_fields(
    t: &mut Telemetry,
    icao: u32,
    lat_e7: i32,
    lon_e7: i32,
    altitude_mm: i32,
    heading_cdeg: u16,
    hor_velocity_cms: u16,
    ver_velocity_cms: i16,
    callsign_bytes: &[u8],
    emitter_type: u8,
    flags_bits: u16,
    squawk_raw: u16,
    received_at: Instant,
) -> bool {
    prune_traffic_at(t, received_at);

    if flags_bits & ADSB_FLAG_VALID_COORDS == 0 {
        return false;
    }
    let lat = f64::from(lat_e7) / 1e7;
    let lon = f64::from(lon_e7) / 1e7;
    if !valid_position(lat, lon) {
        return false;
    }

    let callsign = if flags_bits & ADSB_FLAG_VALID_CALLSIGN != 0 {
        let raw: Vec<u8> = callsign_bytes
            .iter()
            .copied()
            .take_while(|&b| b != 0)
            .collect();
        let trimmed = String::from_utf8_lossy(&raw).trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    } else {
        None
    };

    let alt_m = if flags_bits & (ADSB_FLAG_VALID_ALTITUDE | ADSB_FLAG_BARO_VALID) != 0 {
        Some(altitude_mm as f32 / 1000.0)
    } else {
        None
    };

    let heading_deg = if flags_bits & ADSB_FLAG_VALID_HEADING != 0 && heading_cdeg != u16::MAX {
        Some((f32::from(heading_cdeg) / 100.0).rem_euclid(360.0))
    } else {
        None
    };

    let hor_speed_m_s =
        if flags_bits & ADSB_FLAG_VALID_VELOCITY != 0 && hor_velocity_cms != u16::MAX {
            Some(f32::from(hor_velocity_cms) / 100.0)
        } else {
            None
        };

    let ver_speed_m_s = if flags_bits & ADSB_FLAG_VERTICAL_VELOCITY_VALID != 0 {
        Some(f32::from(ver_velocity_cms) / 100.0)
    } else {
        None
    };

    let squawk = if flags_bits & ADSB_FLAG_VALID_SQUAWK != 0 {
        Some(squawk_raw)
    } else {
        None
    };

    if !t.traffic.contains_key(&icao) {
        while t.traffic.len() >= ADSB_MAX_TARGETS {
            let oldest = t
                .traffic
                .iter()
                .min_by(|(icao_a, a), (icao_b, b)| {
                    a.last_seen
                        .cmp(&b.last_seen)
                        .then_with(|| icao_a.cmp(icao_b))
                })
                .map(|(&k, _)| k);
            match oldest {
                Some(k) => {
                    t.traffic.remove(&k);
                }
                None => break,
            }
        }
    }

    t.traffic.insert(
        icao,
        TrafficTarget {
            icao,
            callsign,
            lat,
            lon,
            alt_m,
            heading_deg,
            hor_speed_m_s,
            ver_speed_m_s,
            emitter_type,
            squawk,
            last_seen: received_at,
        },
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::MavHeader;
    use mavlink::dialects::ardupilotmega::*;
    use std::time::Instant;

    fn make_frame(msg: MavMessage, sysid: u8) -> Frame {
        Frame {
            header: MavHeader {
                system_id: u32::from(sysid),
                component_id: 1,
                sequence: 0,
            },
            message: msg,
            version: lunar_core::link::MavlinkVersion::V2,
            signature: Signature::Verified,
            received_at: Instant::now(),
        }
    }

    #[test]
    fn test_apply_heartbeat() {
        let mut t = Telemetry::default();
        let hb = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0, // STABILIZE
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED
                | MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        });
        assert!(apply(&mut t, &make_frame(hb, 1)));
        assert_eq!(t.system_id, Some(1));
        assert_eq!(t.armed, Some(true));
        assert_eq!(t.custom_mode, Some(0));
        assert_eq!(t.mode_name, Some("STABILIZE"));
        assert_eq!(t.heartbeat_signature, Some("verified"));
    }

    #[test]
    fn test_apply_attitude() {
        let mut t = Telemetry::default();
        let att = MavMessage::ATTITUDE(ATTITUDE_DATA {
            time_boot_ms: 1000,
            roll: 0.1,
            pitch: -0.2,
            yaw: 1.5,
            rollspeed: 0.0,
            pitchspeed: 0.0,
            yawspeed: 0.0,
        });
        assert!(apply(&mut t, &make_frame(att, 1)));
        assert!((t.roll_deg.unwrap() - 0.1_f32.to_degrees()).abs() < 1e-4);
        assert!((t.pitch_deg.unwrap() - (-0.2_f32.to_degrees())).abs() < 1e-4);
        assert!((t.yaw_deg.unwrap() - 1.5_f32.to_degrees()).abs() < 1e-4);
    }

    #[test]
    fn test_apply_global_pos() {
        let mut t = Telemetry::default();
        let pos = MavMessage::GLOBAL_POSITION_INT(GLOBAL_POSITION_INT_DATA {
            time_boot_ms: 1000,
            lat: 395000000,
            lon: 352000000,
            alt: 120000,
            relative_alt: 25000,
            vx: 0,
            vy: 0,
            vz: 0,
            hdg: 18050,
        });
        assert!(apply(&mut t, &make_frame(pos, 1)));
        assert!((t.lat.unwrap() - 39.5).abs() < 1e-6);
        assert!((t.lon.unwrap() - 35.2).abs() < 1e-6);
        assert!((t.alt_rel_m.unwrap() - 25.0).abs() < 1e-4);
        assert!((t.heading_deg.unwrap() - 180.5).abs() < 1e-4);
    }

    #[test]
    fn test_apply_vfr_hud() {
        let mut t = Telemetry::default();
        let hud = MavMessage::VFR_HUD(VFR_HUD_DATA {
            airspeed: 10.0,
            groundspeed: 12.5,
            heading: 90,
            throttle: 50,
            alt: 25.0,
            climb: 1.2,
        });
        assert!(apply(&mut t, &make_frame(hud, 1)));
        assert_eq!(t.groundspeed_ms, Some(12.5));
        assert_eq!(t.climb_ms, Some(1.2));
    }

    #[test]
    fn test_apply_gps_raw() {
        let mut t = Telemetry::default();
        let gps = MavMessage::GPS_RAW_INT(GPS_RAW_INT_DATA {
            time_usec: 1000,
            fix_type: GpsFixType::GPS_FIX_TYPE_3D_FIX,
            lat: 0,
            lon: 0,
            alt: 0,
            eph: 120, // 1.2 HDOP
            epv: 0,
            vel: 0,
            cog: 0,
            satellites_visible: 14,
            alt_ellipsoid: 0,
            h_acc: 0,
            v_acc: 0,
            vel_acc: 0,
            hdg_acc: 0,
            yaw: 0,
        });
        assert!(apply(&mut t, &make_frame(gps, 1)));
        assert_eq!(t.gps_fix, Some("3D_FIX".to_string()));
        assert_eq!(t.satellites, Some(14));
        assert_eq!(t.hdop, Some(1.2));
    }

    #[test]
    fn test_apply_sys_status() {
        let mut t = Telemetry::default();
        let sys = MavMessage::SYS_STATUS(SYS_STATUS_DATA {
            voltage_battery: 12400, // 12.4V
            current_battery: 1550,  // 15.5A
            battery_remaining: 85,
            ..Default::default()
        });
        assert!(apply(&mut t, &make_frame(sys, 1)));
        assert_eq!(t.battery_voltage_v, Some(12.4));
        assert_eq!(t.battery_current_a, Some(15.5));
        assert_eq!(t.battery_remaining_pct, Some(85));
    }

    #[test]
    fn test_apply_ekf_status() {
        let mut t = Telemetry::default();
        let ekf = MavMessage::EKF_STATUS_REPORT(EKF_STATUS_REPORT_DATA {
            flags: EkfStatusFlags::all(),
            velocity_variance: 0.1,
            pos_horiz_variance: 0.25,
            pos_vert_variance: 0.15,
            compass_variance: 0.05,
            terrain_alt_variance: 0.0,
            airspeed_variance: 0.0,
        });
        assert!(apply(&mut t, &make_frame(ekf, 1)));
        assert_eq!(t.ekf_variance_max, Some(0.25));
        assert!(t.ekf_flags.is_some());
    }

    #[test]
    fn test_apply_home_position() {
        let mut t = Telemetry::default();
        let home = MavMessage::HOME_POSITION(HOME_POSITION_DATA {
            latitude: 395000000,
            longitude: 352000000,
            altitude: 850000,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            q: [0.0; 4],
            approach_x: 0.0,
            approach_y: 0.0,
            approach_z: 0.0,
            time_usec: 0,
        });
        assert!(apply(&mut t, &make_frame(home, 1)));
        assert_eq!(t.home_lat, Some(39.5));
        assert_eq!(t.home_lon, Some(35.2));
        assert_eq!(t.home_alt_m, Some(850.0));
    }

    #[test]
    fn test_ignore_other_system_id() {
        let mut t = Telemetry {
            system_id: Some(1),
            ..Default::default()
        };
        let att = MavMessage::ATTITUDE(ATTITUDE_DATA {
            time_boot_ms: 1000,
            roll: 0.5,
            pitch: 0.5,
            yaw: 0.5,
            rollspeed: 0.0,
            pitchspeed: 0.0,
            yawspeed: 0.0,
        });
        assert!(!apply(&mut t, &make_frame(att, 2)));
        assert_eq!(t.roll_deg, None);
    }

    #[test]
    fn test_valid_position() {
        assert!(!valid_position(0.0, 0.0));
        assert!(!valid_position(-0.0, 0.0));
        assert!(!valid_position(f64::NAN, 35.0));
        assert!(!valid_position(39.0, f64::INFINITY));
        assert!(!valid_position(39.0, f64::NEG_INFINITY));
        assert!(!valid_position(91.0, 0.0));
        assert!(!valid_position(0.0, 181.0));

        assert!(valid_position(39.5, 35.2));
        assert!(valid_position(0.0, 10.0));
        assert!(valid_position(-33.8688, 151.2093));
    }

    #[test]
    fn test_apply_zero_position_treated_as_none() {
        let mut t = Telemetry::default();
        let valid_pos = MavMessage::GLOBAL_POSITION_INT(GLOBAL_POSITION_INT_DATA {
            time_boot_ms: 1000,
            lat: 395000000,
            lon: 352000000,
            alt: 120000,
            relative_alt: 25000,
            vx: 0,
            vy: 0,
            vz: 0,
            hdg: 9000,
        });
        assert!(apply(&mut t, &make_frame(valid_pos, 1)));
        assert!(t.lat.is_some());
        assert!(t.lon.is_some());

        // Losing GPS fix causes ArduPilot to send 0,0; must clear lat/lon to None.
        let zero_pos = MavMessage::GLOBAL_POSITION_INT(GLOBAL_POSITION_INT_DATA {
            time_boot_ms: 2000,
            lat: 0,
            lon: 0,
            alt: 0,
            relative_alt: 12000,
            vx: 0,
            vy: 0,
            vz: 0,
            hdg: 18000,
        });
        assert!(apply(&mut t, &make_frame(zero_pos, 1)));
        assert_eq!(t.lat, None);
        assert_eq!(t.lon, None);
        assert_eq!(t.alt_rel_m, Some(12.0));
        assert_eq!(t.heading_deg, Some(180.0));

        let zero_home = MavMessage::HOME_POSITION(HOME_POSITION_DATA {
            latitude: 0,
            longitude: 0,
            altitude: 50000,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            q: [0.0; 4],
            approach_x: 0.0,
            approach_y: 0.0,
            approach_z: 0.0,
            time_usec: 0,
        });
        assert!(apply(&mut t, &make_frame(zero_home, 1)));
        assert_eq!(t.home_lat, None);
        assert_eq!(t.home_lon, None);
        assert_eq!(t.home_alt_m, None);
    }

    #[test]
    fn test_quaternion_to_pitch_yaw_deg() {
        let (p, y) = quaternion_to_pitch_yaw_deg([1.0, 0.0, 0.0, 0.0]).unwrap();
        assert!(p.abs() < 1e-4);
        assert!(y.abs() < 1e-4);

        // Pure pitch -45 deg: q = [cos(-22.5), 0, sin(-22.5), 0]
        let half_p = (-45.0_f32).to_radians() * 0.5;
        let (p2, y2) = quaternion_to_pitch_yaw_deg([half_p.cos(), 0.0, half_p.sin(), 0.0]).unwrap();
        assert!((p2 - (-45.0)).abs() < 1e-3, "got {p2}");
        assert!(y2.abs() < 1e-3);

        // Pure yaw +90 deg: q = [cos(45), 0, 0, sin(45)]
        let half_y = 90.0_f32.to_radians() * 0.5;
        let (p3, y3) = quaternion_to_pitch_yaw_deg([half_y.cos(), 0.0, 0.0, half_y.sin()]).unwrap();
        assert!(p3.abs() < 1e-3);
        assert!((y3 - 90.0).abs() < 1e-3, "got {y3}");

        assert_eq!(quaternion_to_pitch_yaw_deg([0.0, 0.0, 0.0, 0.0]), None);
        assert_eq!(quaternion_to_pitch_yaw_deg([f32::NAN, 0.0, 0.0, 0.0]), None);
    }

    #[test]
    #[allow(deprecated)]
    fn test_apply_gimbal_mount_and_camera_feedback() {
        let mut t = Telemetry::default();
        assert_eq!(t.gimbal_pitch_deg, None);
        assert_eq!(t.gimbal_yaw_deg, None);
        assert_eq!(t.camera_photo_count, 0);

        // Legacy MOUNT_STATUS (centidegrees)
        let mount = MavMessage::MOUNT_STATUS(MOUNT_STATUS_DATA {
            target_system: 1,
            target_component: 1,
            pointing_a: -3000, // -30.0 deg pitch
            pointing_b: 0,
            pointing_c: 4550, // +45.5 deg yaw
            ..Default::default()
        });
        assert!(apply(&mut t, &make_frame(mount, 1)));
        assert!((t.gimbal_pitch_deg.unwrap() - (-30.0)).abs() < 1e-4);
        assert!((t.gimbal_yaw_deg.unwrap() - 45.5).abs() < 1e-4);

        // Newer GIMBAL_DEVICE_ATTITUDE_STATUS
        let half_p = (-60.0_f32).to_radians() * 0.5;
        let gdas = MavMessage::GIMBAL_DEVICE_ATTITUDE_STATUS(GIMBAL_DEVICE_ATTITUDE_STATUS_DATA {
            q: [half_p.cos(), 0.0, half_p.sin(), 0.0],
            ..Default::default()
        });
        assert!(apply(&mut t, &make_frame(gdas, 1)));
        assert!((t.gimbal_pitch_deg.unwrap() - (-60.0)).abs() < 1e-3);
        assert!(t.gimbal_yaw_deg.unwrap().abs() < 1e-3);

        // CAMERA_FEEDBACK increments photo counter per message
        let fb = MavMessage::CAMERA_FEEDBACK(CAMERA_FEEDBACK_DATA {
            img_idx: 1,
            ..Default::default()
        });
        assert!(apply(&mut t, &make_frame(fb.clone(), 1)));
        assert_eq!(t.camera_photo_count, 1);
        assert!(apply(&mut t, &make_frame(fb, 1)));
        assert_eq!(t.camera_photo_count, 2);
    }

    fn make_adsb_msg(
        icao: u32,
        lat_e7: i32,
        lon_e7: i32,
        alt_mm: i32,
        flags: AdsbFlags,
    ) -> MavMessage {
        let mut callsign = [0u8; 9];
        callsign[..6].copy_from_slice(b"THY123");
        MavMessage::ADSB_VEHICLE(ADSB_VEHICLE_DATA {
            ICAO_address: icao,
            lat: lat_e7,
            lon: lon_e7,
            altitude_type: AdsbAltitudeType::ADSB_ALTITUDE_TYPE_GEOMETRIC,
            altitude: alt_mm,
            heading: 18550,
            hor_velocity: 4200,
            ver_velocity: -250,
            callsign: callsign.into(),
            emitter_type: AdsbEmitterType::ADSB_EMITTER_TYPE_SMALL,
            tslc: 1,
            flags,
            squawk: 1200,
        })
    }

    #[test]
    fn test_adsb_respects_validity_flags() {
        assert_eq!(
            AdsbFlags::ADSB_FLAGS_VALID_COORDS.bits(),
            ADSB_FLAG_VALID_COORDS
        );
        assert_eq!(
            AdsbFlags::ADSB_FLAGS_VALID_ALTITUDE.bits(),
            ADSB_FLAG_VALID_ALTITUDE
        );
        assert_eq!(
            AdsbFlags::ADSB_FLAGS_VALID_HEADING.bits(),
            ADSB_FLAG_VALID_HEADING
        );
        assert_eq!(
            AdsbFlags::ADSB_FLAGS_VALID_VELOCITY.bits(),
            ADSB_FLAG_VALID_VELOCITY
        );
        assert_eq!(
            AdsbFlags::ADSB_FLAGS_VALID_CALLSIGN.bits(),
            ADSB_FLAG_VALID_CALLSIGN
        );
        assert_eq!(
            AdsbFlags::ADSB_FLAGS_VALID_SQUAWK.bits(),
            ADSB_FLAG_VALID_SQUAWK
        );
        assert_eq!(
            AdsbFlags::ADSB_FLAGS_VERTICAL_VELOCITY_VALID.bits(),
            ADSB_FLAG_VERTICAL_VELOCITY_VALID
        );
        assert_eq!(
            AdsbFlags::ADSB_FLAGS_BARO_VALID.bits(),
            ADSB_FLAG_BARO_VALID
        );

        let mut t = Telemetry::default();
        let now = Instant::now();

        // Missing VALID_COORDS -> skipped
        let no_coords = make_adsb_msg(
            0x4CA123,
            410_000_000,
            290_000_000,
            500_000,
            AdsbFlags::ADSB_FLAGS_VALID_CALLSIGN | AdsbFlags::ADSB_FLAGS_VALID_ALTITUDE,
        );
        let mut f_no_coords = make_frame(no_coords, 1);
        f_no_coords.received_at = now;
        assert!(!apply(&mut t, &f_no_coords));
        assert!(t.traffic.is_empty());

        // Zero coordinates even with VALID_COORDS -> skipped
        let zero_coords =
            make_adsb_msg(0x4CA123, 0, 0, 500_000, AdsbFlags::ADSB_FLAGS_VALID_COORDS);
        let mut f_zero = make_frame(zero_coords, 1);
        f_zero.received_at = now;
        assert!(!apply(&mut t, &f_zero));
        assert!(t.traffic.is_empty());

        // Only coords + baro alt valid -> other optional fields must be None
        let baro_only = make_adsb_msg(
            0x4CA123,
            410_000_000,
            290_000_000,
            320_000,
            AdsbFlags::ADSB_FLAGS_VALID_COORDS | AdsbFlags::ADSB_FLAGS_BARO_VALID,
        );
        let mut f_baro = make_frame(baro_only, 1);
        f_baro.received_at = now;
        assert!(apply(&mut t, &f_baro));
        let tgt = t.traffic.get(&0x4CA123).unwrap();
        assert!((tgt.lat - 41.0).abs() < 1e-6);
        assert!((tgt.lon - 29.0).abs() < 1e-6);
        assert_eq!(tgt.alt_m, Some(320.0));
        assert_eq!(tgt.callsign, None);
        assert_eq!(tgt.heading_deg, None);
        assert_eq!(tgt.hor_speed_m_s, None);
        assert_eq!(tgt.ver_speed_m_s, None);
        assert_eq!(tgt.squawk, None);

        // Full valid flags -> all fields parsed
        let all_valid = make_adsb_msg(
            0x4CA123,
            410_500_000,
            290_500_000,
            650_000,
            AdsbFlags::ADSB_FLAGS_VALID_COORDS
                | AdsbFlags::ADSB_FLAGS_VALID_ALTITUDE
                | AdsbFlags::ADSB_FLAGS_VALID_HEADING
                | AdsbFlags::ADSB_FLAGS_VALID_VELOCITY
                | AdsbFlags::ADSB_FLAGS_VALID_CALLSIGN
                | AdsbFlags::ADSB_FLAGS_VALID_SQUAWK
                | AdsbFlags::ADSB_FLAGS_VERTICAL_VELOCITY_VALID,
        );
        let mut f_all = make_frame(all_valid, 1);
        f_all.received_at = now;
        assert!(apply(&mut t, &f_all));
        let tgt = t.traffic.get(&0x4CA123).unwrap();
        assert_eq!(tgt.callsign.as_deref(), Some("THY123"));
        assert_eq!(tgt.alt_m, Some(650.0));
        assert!((tgt.heading_deg.unwrap() - 185.5).abs() < 1e-3);
        assert!((tgt.hor_speed_m_s.unwrap() - 42.0).abs() < 1e-3);
        assert!((tgt.ver_speed_m_s.unwrap() - (-2.5)).abs() < 1e-3);
        assert_eq!(tgt.squawk, Some(1200));
    }

    #[test]
    fn test_adsb_expiry_20s() {
        let mut t = Telemetry::default();
        let t0 = Instant::now();
        let msg = make_adsb_msg(
            0x111111,
            410_000_000,
            290_000_000,
            500_000,
            AdsbFlags::ADSB_FLAGS_VALID_COORDS,
        );
        let mut f = make_frame(msg, 1);
        f.received_at = t0;
        assert!(apply(&mut t, &f));
        assert_eq!(t.traffic.len(), 1);

        // At 19s still present
        assert!(!prune_traffic_at(&mut t, t0 + Duration::from_secs(19)));
        assert_eq!(t.traffic.len(), 1);

        // At 20s dropped
        assert!(prune_traffic_at(&mut t, t0 + ADSB_EXPIRY));
        assert!(t.traffic.is_empty());
    }

    #[test]
    fn test_adsb_cap_200_drops_oldest() {
        let mut t = Telemetry::default();
        let base = Instant::now();
        for i in 0..205u32 {
            let msg = make_adsb_msg(
                0x100000 + i,
                410_000_000 + (i as i32) * 100,
                290_000_000,
                500_000,
                AdsbFlags::ADSB_FLAGS_VALID_COORDS,
            );
            let mut f = make_frame(msg, 1);
            f.received_at = base + Duration::from_millis(u64::from(i));
            assert!(apply(&mut t, &f));
        }
        assert_eq!(t.traffic.len(), ADSB_MAX_TARGETS);
        // Oldest 5 (0..5) were dropped; 5..205 remain
        for i in 0..5u32 {
            assert!(!t.traffic.contains_key(&(0x100000 + i)));
        }
        for i in 5..205u32 {
            assert!(t.traffic.contains_key(&(0x100000 + i)));
        }
    }

    #[test]
    fn test_rtk_fix_status_and_position() {
        let mut t = Telemetry::default();
        assert_eq!(t.rtk_fix_status(), RtkFixStatus::NoData);
        assert!(t.to_rtk_position().is_none());

        t.gps_fix = Some("3D_FIX".to_string());
        assert_eq!(t.rtk_fix_status(), RtkFixStatus::NoRtk);

        t.gps_fix = Some("RTK_FLOAT".to_string());
        assert_eq!(t.rtk_fix_status(), RtkFixStatus::Float);

        t.gps_fix = Some("RTK_FIXED".to_string());
        t.lat = Some(39.92);
        t.lon = Some(32.85);
        t.alt_msl_m = Some(890.0);
        t.satellites = Some(16);
        assert_eq!(t.rtk_fix_status(), RtkFixStatus::Fixed);

        let pos = t.to_rtk_position().unwrap();
        assert!((pos.lat - 39.92).abs() < 1e-6);
        assert!((pos.lon - 32.85).abs() < 1e-6);
        assert!((pos.alt_msl - 890.0).abs() < 1e-3);
        assert_eq!(pos.fix, 4);
        assert_eq!(pos.sats, 16);
    }

    #[test]
    fn test_apply_servo_output_raw_with_extensions_and_port() {
        let mut t = Telemetry::default();
        assert_eq!(t.servo_outputs, [None; 16]);

        let msg = MavMessage::SERVO_OUTPUT_RAW(SERVO_OUTPUT_RAW_DATA {
            time_usec: 1000,
            port: 0,
            servo1_raw: 1100,
            servo2_raw: 1200,
            servo3_raw: 1300,
            servo4_raw: 1400,
            servo5_raw: 1500,
            servo6_raw: 0,
            servo7_raw: u16::MAX,
            servo8_raw: 1800,
            servo9_raw: 1900,
            servo10_raw: 1950,
            servo11_raw: 0,
            servo12_raw: 1550,
            servo13_raw: 1600,
            servo14_raw: 1650,
            servo15_raw: 1700,
            servo16_raw: 2000,
        });
        assert!(apply(&mut t, &make_frame(msg, 1)));
        assert_eq!(t.servo_outputs[0], Some(1100));
        assert_eq!(t.servo_outputs[4], Some(1500));
        assert_eq!(t.servo_outputs[5], None);
        assert_eq!(t.servo_outputs[6], None);
        assert_eq!(t.servo_outputs[8], Some(1900));
        assert_eq!(t.servo_outputs[10], None);
        assert_eq!(t.servo_outputs[15], Some(2000));

        // Non-zero port (e.g. channels 17..32) must not overwrite outputs 1..16.
        let port1 = MavMessage::SERVO_OUTPUT_RAW(SERVO_OUTPUT_RAW_DATA {
            port: 1,
            servo1_raw: 999,
            ..Default::default()
        });
        assert!(!apply(&mut t, &make_frame(port1, 1)));
        assert_eq!(t.servo_outputs[0], Some(1100));
    }
}
