//! Vehicle-level helpers. Stage 3 grows this into the aggregated `VehicleState`.

/// ArduCopter flight mode name for a HEARTBEAT `custom_mode` (SPEC 2.4).
/// `None` for numbers ArduCopter does not define — the UI then shows the raw number.
pub fn copter_mode_name(custom_mode: u32) -> Option<&'static str> {
    Some(match custom_mode {
        0 => "STABILIZE",
        1 => "ACRO",
        2 => "ALT_HOLD",
        3 => "AUTO",
        4 => "GUIDED",
        5 => "LOITER",
        6 => "RTL",
        7 => "CIRCLE",
        9 => "LAND",
        11 => "DRIFT",
        13 => "SPORT",
        14 => "FLIP",
        15 => "AUTOTUNE",
        16 => "POSHOLD",
        17 => "BRAKE",
        18 => "THROW",
        20 => "GUIDED_NOGPS",
        21 => "SMART_RTL",
        22 => "FLOWHOLD",
        23 => "FOLLOW",
        24 => "ZIGZAG",
        25 => "SYSTEMID",
        27 => "AUTO_RTL",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_and_unknown_modes() {
        assert_eq!(copter_mode_name(0), Some("STABILIZE"));
        assert_eq!(copter_mode_name(4), Some("GUIDED"));
        assert_eq!(copter_mode_name(27), Some("AUTO_RTL"));
        assert_eq!(copter_mode_name(8), None); // unused number
        assert_eq!(copter_mode_name(26), None);
    }
}
