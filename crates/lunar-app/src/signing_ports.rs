//! Vehicle-side MAVLink signing policy per telemetry port (`MAVn_OPTIONS`) and GCS sysid filter.

/// Maximum number of `SERIALx` ports scanned when mapping `MAVn` channels.
const MAX_SERIAL_PORTS: u8 = 16;

/// Maximum number of `MAVn_OPTIONS` channels scanned.
const MAX_MAV_CHANNELS: u8 = 8;

/// `SERIALx_PROTOCOL` value for MAVLink1.
const SERIAL_PROTOCOL_MAVLINK1: u32 = 1;
/// `SERIALx_PROTOCOL` value for MAVLink2.
const SERIAL_PROTOCOL_MAVLINK2: u32 = 2;

/// `MAVn_OPTIONS` bit 0: accept unsigned MAVLink2 packets.
pub const MAV_OPT_ACCEPT_UNSIGNED: u32 = 1 << 0;
/// `MAVn_OPTIONS` bit 1: don't forward packets.
pub const MAV_OPT_NO_FORWARD: u32 = 1 << 1;
/// `MAVn_OPTIONS` bit 4: unicast.
pub const MAV_OPT_UNICAST: u32 = 1 << 4;

/// `MAV_OPTIONS` bit 0: accept MAVLink only from the configured GCS sysid range.
pub const MAV_GLOBAL_OPT_ONLY_GCS_IDS: u32 = 1 << 0;

/// Signing and forwarding options for a single `MAVn` telemetry channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortSigningInfo {
    /// Channel number `n` of `MAVn`.
    pub channel: u8,
    /// Corresponding `x` of `SERIALx`, or `None` if mapping is unknown.
    pub serial: Option<u8>,
    /// Raw `MAVn_OPTIONS` bitmask, or `None` if not loaded.
    pub options: Option<u32>,
    /// Whether bit 0 (`Accept unsigned MAVLink2`) is set, or `None` if `options` is missing.
    pub accepts_unsigned: Option<bool>,
    /// Whether bit 1 (`Don't forward`) is set.
    pub no_forward: bool,
    /// Whether bit 4 (`Unicast`) is set.
    pub unicast: bool,
}

/// Vehicle-side GCS system ID policy (`MAV_GCS_SYSID`, `MAV_GCS_SYSID_HI`, `MAV_OPTIONS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcsIdPolicy {
    pub sysid: Option<u32>,
    pub sysid_hi: Option<u32>,
    pub only_gcs_ids: Option<bool>,
}

fn get_u32(get: &dyn Fn(&str) -> Option<f64>, name: &str) -> Option<u32> {
    let val = get(name)?;
    if !val.is_finite() || val < 0.0 || val > u32::MAX as f64 {
        return None;
    }
    Some(val.round() as u32)
}

/// Returns `options` with bit 0 (`Accept unsigned MAVLink2`) cleared, keeping all other bits intact.
pub fn clear_accept_unsigned(options: u32) -> u32 {
    options & !MAV_OPT_ACCEPT_UNSIGNED
}

/// Maps `SERIALx_PROTOCOL` (1 or 2) to `MAV1..MAVn` and decodes each channel's `MAVn_OPTIONS` bitmask.
pub fn port_signing_report(get: &dyn Fn(&str) -> Option<f64>) -> Vec<PortSigningInfo> {
    let mut mav_serials: Vec<u8> = Vec::new();
    for x in 0..MAX_SERIAL_PORTS {
        let key = format!("SERIAL{x}_PROTOCOL");
        if let Some(proto) = get_u32(get, &key)
            && (proto == SERIAL_PROTOCOL_MAVLINK1 || proto == SERIAL_PROTOCOL_MAVLINK2)
        {
            mav_serials.push(x);
        }
    }

    let mut result = Vec::new();
    for ch in 1..=MAX_MAV_CHANNELS {
        let opt_key = format!("MAV{ch}_OPTIONS");
        let options = get_u32(get, &opt_key);
        let serial = mav_serials.get((ch - 1) as usize).copied();

        if serial.is_none() && options.is_none() {
            continue;
        }

        let (accepts_unsigned, no_forward, unicast) = match options {
            Some(bits) => (
                Some((bits & MAV_OPT_ACCEPT_UNSIGNED) != 0),
                (bits & MAV_OPT_NO_FORWARD) != 0,
                (bits & MAV_OPT_UNICAST) != 0,
            ),
            None => (None, false, false),
        };

        result.push(PortSigningInfo {
            channel: ch,
            serial,
            options,
            accepts_unsigned,
            no_forward,
            unicast,
        });
    }

    result
}

/// Reads the vehicle's GCS system ID policy (`MAV_GCS_SYSID`, `MAV_GCS_SYSID_HI`, `MAV_OPTIONS`).
pub fn gcs_id_policy(get: &dyn Fn(&str) -> Option<f64>) -> GcsIdPolicy {
    let sysid = get_u32(get, "MAV_GCS_SYSID");
    let sysid_hi = get_u32(get, "MAV_GCS_SYSID_HI");
    let only_gcs_ids = get_u32(get, "MAV_OPTIONS").map(|b| (b & MAV_GLOBAL_OPT_ONLY_GCS_IDS) != 0);
    GcsIdPolicy {
        sysid,
        sysid_hi,
        only_gcs_ids,
    }
}

/// Computes the inclusive `(lo, hi)` GCS system ID range.
///
/// When `sysid_hi >= sysid`, the range is `(sysid, sysid_hi)`; otherwise it is `(sysid, sysid)`.
pub fn gcs_id_range(p: &GcsIdPolicy) -> Option<(u32, u32)> {
    let lo = p.sysid?;
    let hi = match p.sysid_hi {
        Some(h) if h >= lo => h,
        _ => lo,
    };
    Some((lo, hi))
}

/// Returns `true` when `MAV_OPTIONS` bit 0 is set and `our_sysid` is outside the configured GCS
/// sysid range, meaning the vehicle would stop accepting packets from this GCS.
pub fn would_lock_out(p: &GcsIdPolicy, our_sysid: u8) -> bool {
    if p.only_gcs_ids != Some(true) {
        return false;
    }
    let Some((lo, hi)) = gcs_id_range(p) else {
        return false;
    };
    let id = u32::from(our_sysid);
    id < lo || id > hi
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn map_lookup<'a>(m: &'a HashMap<&'a str, f64>) -> impl Fn(&str) -> Option<f64> + 'a {
        move |name: &str| m.get(name).copied()
    }

    #[test]
    fn test_sitl_mapping_and_bit_decoding() {
        let mut params = HashMap::new();
        params.insert("SERIAL0_PROTOCOL", 2.0);
        params.insert("SERIAL1_PROTOCOL", 2.0);
        params.insert("SERIAL2_PROTOCOL", 2.0);
        params.insert("SERIAL3_PROTOCOL", 5.0);
        params.insert("SERIAL4_PROTOCOL", 5.0);
        params.insert("MAV1_OPTIONS", 0.0);
        params.insert(
            "MAV2_OPTIONS",
            (MAV_OPT_NO_FORWARD | MAV_OPT_UNICAST) as f64,
        );
        params.insert(
            "MAV3_OPTIONS",
            (MAV_OPT_ACCEPT_UNSIGNED | MAV_OPT_UNICAST) as f64,
        );

        let report = port_signing_report(&map_lookup(&params));
        assert_eq!(report.len(), 3);

        assert_eq!(report[0].channel, 1);
        assert_eq!(report[0].serial, Some(0));
        assert_eq!(report[0].options, Some(0));
        assert_eq!(report[0].accepts_unsigned, Some(false));
        assert!(!report[0].no_forward);
        assert!(!report[0].unicast);

        assert_eq!(report[1].channel, 2);
        assert_eq!(report[1].serial, Some(1));
        assert_eq!(report[1].accepts_unsigned, Some(false));
        assert!(report[1].no_forward);
        assert!(report[1].unicast);

        assert_eq!(report[2].channel, 3);
        assert_eq!(report[2].serial, Some(2));
        assert_eq!(report[2].accepts_unsigned, Some(true));
        assert!(!report[2].no_forward);
        assert!(report[2].unicast);
    }

    #[test]
    fn test_serial_gaps_skip_non_mavlink_ports() {
        let mut params = HashMap::new();
        params.insert("SERIAL0_PROTOCOL", 1.0); // MAVLink1 -> MAV1
        params.insert("SERIAL1_PROTOCOL", 0.0); // Disabled -> skipped
        params.insert("SERIAL2_PROTOCOL", 2.0); // MAVLink2 -> MAV2
        params.insert("MAV1_OPTIONS", 0.0);
        params.insert("MAV2_OPTIONS", 1.0);

        let report = port_signing_report(&map_lookup(&params));
        assert_eq!(report.len(), 2);
        assert_eq!(report[0].channel, 1);
        assert_eq!(report[0].serial, Some(0));
        assert_eq!(report[1].channel, 2);
        assert_eq!(report[1].serial, Some(2));
        assert_eq!(report[1].accepts_unsigned, Some(true));
    }

    #[test]
    fn test_missing_params_return_none_fields() {
        let params: HashMap<&str, f64> = HashMap::new();
        assert!(port_signing_report(&map_lookup(&params)).is_empty());

        let mut only_serial = HashMap::new();
        only_serial.insert("SERIAL0_PROTOCOL", 2.0);
        let report = port_signing_report(&map_lookup(&only_serial));
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].channel, 1);
        assert_eq!(report[0].serial, Some(0));
        assert_eq!(report[0].options, None);
        assert_eq!(report[0].accepts_unsigned, None);
        assert!(!report[0].no_forward);
        assert!(!report[0].unicast);

        let mut only_opts = HashMap::new();
        only_opts.insert("MAV1_OPTIONS", 1.0);
        let report2 = port_signing_report(&map_lookup(&only_opts));
        assert_eq!(report2.len(), 1);
        assert_eq!(report2[0].channel, 1);
        assert_eq!(report2[0].serial, None);
        assert_eq!(report2[0].options, Some(1));
        assert_eq!(report2[0].accepts_unsigned, Some(true));

        let policy = gcs_id_policy(&map_lookup(&params));
        assert_eq!(policy.sysid, None);
        assert_eq!(policy.sysid_hi, None);
        assert_eq!(policy.only_gcs_ids, None);
        assert_eq!(gcs_id_range(&policy), None);
        assert!(!would_lock_out(&policy, 255));
    }

    #[test]
    fn test_gcs_id_range_and_lockout_rules() {
        let single = GcsIdPolicy {
            sysid: Some(255),
            sysid_hi: Some(0),
            only_gcs_ids: Some(true),
        };
        assert_eq!(gcs_id_range(&single), Some((255, 255)));
        assert!(!would_lock_out(&single, 255));
        assert!(would_lock_out(&single, 250));

        let single_hi_below = GcsIdPolicy {
            sysid: Some(255),
            sysid_hi: Some(240),
            only_gcs_ids: Some(true),
        };
        assert_eq!(gcs_id_range(&single_hi_below), Some((255, 255)));
        assert!(!would_lock_out(&single_hi_below, 255));
        assert!(would_lock_out(&single_hi_below, 240));

        let range = GcsIdPolicy {
            sysid: Some(250),
            sysid_hi: Some(255),
            only_gcs_ids: Some(true),
        };
        assert_eq!(gcs_id_range(&range), Some((250, 255)));
        assert!(!would_lock_out(&range, 250));
        assert!(!would_lock_out(&range, 253));
        assert!(!would_lock_out(&range, 255));
        assert!(would_lock_out(&range, 249));

        let range_excluding_us = GcsIdPolicy {
            sysid: Some(200),
            sysid_hi: Some(210),
            only_gcs_ids: Some(true),
        };
        assert!(would_lock_out(&range_excluding_us, 255));

        let filter_off = GcsIdPolicy {
            sysid: Some(200),
            sysid_hi: Some(210),
            only_gcs_ids: Some(false),
        };
        assert!(!would_lock_out(&filter_off, 255));

        let filter_unknown = GcsIdPolicy {
            sysid: Some(200),
            sysid_hi: Some(210),
            only_gcs_ids: None,
        };
        assert!(!would_lock_out(&filter_unknown, 255));
    }

    #[test]
    fn test_clear_accept_unsigned_preserves_other_bits() {
        assert_eq!(clear_accept_unsigned(0b1_0011), 0b1_0010);
        assert_eq!(clear_accept_unsigned(0b0_0001), 0b0_0000);
        assert_eq!(clear_accept_unsigned(0b1_0010), 0b1_0010);
        assert_eq!(clear_accept_unsigned(0), 0);
    }
}
