//! Vehicle telemetry snapshot and MAVLink frame application logic.

use lunar_core::link::{Frame, MavMessage, Signature};
use lunar_core::vehicle::copter_mode_name;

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

/// Update the snapshot from one frame. Returns true if anything changed.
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
            } else {
                t.lat = None;
                t.lon = None;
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
        _ => return false,
    }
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
}
