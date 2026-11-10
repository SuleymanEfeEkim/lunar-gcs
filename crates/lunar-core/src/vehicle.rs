//! Vehicle-level helpers. Stage 3 grows this into the aggregated `VehicleState`.

pub const MODE_STABILIZE: u32 = 0;
pub const MODE_ACRO: u32 = 1;
pub const MODE_ALT_HOLD: u32 = 2;
pub const MODE_AUTO: u32 = 3;
pub const MODE_GUIDED: u32 = 4;
pub const MODE_LOITER: u32 = 5;
pub const MODE_RTL: u32 = 6;
pub const MODE_CIRCLE: u32 = 7;
pub const MODE_LAND: u32 = 9;
pub const MODE_DRIFT: u32 = 11;
pub const MODE_SPORT: u32 = 13;
pub const MODE_FLIP: u32 = 14;
pub const MODE_AUTOTUNE: u32 = 15;
pub const MODE_POSHOLD: u32 = 16;
pub const MODE_BRAKE: u32 = 17;
pub const MODE_THROW: u32 = 18;
pub const MODE_GUIDED_NOGPS: u32 = 20;
pub const MODE_SMART_RTL: u32 = 21;
pub const MODE_FLOWHOLD: u32 = 22;
pub const MODE_FOLLOW: u32 = 23;
pub const MODE_ZIGZAG: u32 = 24;
pub const MODE_SYSTEMID: u32 = 25;
pub const MODE_AUTO_RTL: u32 = 27;

/// All defined ArduCopter flight modes from SPEC 2.4.
pub const COPTER_MODES: &[(u32, &str)] = &[
    (MODE_STABILIZE, "STABILIZE"),
    (MODE_ACRO, "ACRO"),
    (MODE_ALT_HOLD, "ALT_HOLD"),
    (MODE_AUTO, "AUTO"),
    (MODE_GUIDED, "GUIDED"),
    (MODE_LOITER, "LOITER"),
    (MODE_RTL, "RTL"),
    (MODE_CIRCLE, "CIRCLE"),
    (MODE_LAND, "LAND"),
    (MODE_DRIFT, "DRIFT"),
    (MODE_SPORT, "SPORT"),
    (MODE_FLIP, "FLIP"),
    (MODE_AUTOTUNE, "AUTOTUNE"),
    (MODE_POSHOLD, "POSHOLD"),
    (MODE_BRAKE, "BRAKE"),
    (MODE_THROW, "THROW"),
    (MODE_GUIDED_NOGPS, "GUIDED_NOGPS"),
    (MODE_SMART_RTL, "SMART_RTL"),
    (MODE_FLOWHOLD, "FLOWHOLD"),
    (MODE_FOLLOW, "FOLLOW"),
    (MODE_ZIGZAG, "ZIGZAG"),
    (MODE_SYSTEMID, "SYSTEMID"),
    (MODE_AUTO_RTL, "AUTO_RTL"),
];

/// ArduCopter flight mode name for a HEARTBEAT `custom_mode` (SPEC 2.4).
/// `None` for numbers ArduCopter does not define — the UI then shows the raw number.
pub fn copter_mode_name(custom_mode: u32) -> Option<&'static str> {
    COPTER_MODES
        .iter()
        .find(|&&(id, _)| id == custom_mode)
        .map(|&(_, name)| name)
}

/// Parse an ArduCopter flight mode name (case-insensitive) or raw number string to its mode ID.
/// Numeric strings are accepted only if they correspond to a defined ArduCopter mode.
pub fn copter_mode_from_name(name: &str) -> Option<u32> {
    let clean = name.trim();
    if let Ok(num) = clean.parse::<u32>() {
        return if COPTER_MODES.iter().any(|&(id, _)| id == num) {
            Some(num)
        } else {
            None
        };
    }
    let upper = clean.to_ascii_uppercase();
    COPTER_MODES
        .iter()
        .find(|&&(_, mode_name)| {
            mode_name == upper || mode_name.replace('_', "") == upper.replace('_', "")
        })
        .map(|&(id, _)| id)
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

    #[test]
    fn mode_from_name_bidirectional_roundtrip() {
        for &(id, name) in COPTER_MODES {
            assert_eq!(copter_mode_name(id), Some(name));
            assert_eq!(copter_mode_from_name(name), Some(id));
            assert_eq!(copter_mode_from_name(&name.to_lowercase()), Some(id));
            assert_eq!(copter_mode_from_name(&id.to_string()), Some(id));
        }
        assert_eq!(copter_mode_from_name("alt_hold"), Some(2));
        assert_eq!(copter_mode_from_name("althold"), Some(2));
        assert_eq!(copter_mode_from_name("guided_nogps"), Some(20));
        assert_eq!(copter_mode_from_name("guidednogps"), Some(20));
        assert_eq!(copter_mode_from_name("NON_EXISTENT_MODE"), None);
        assert_eq!(copter_mode_from_name("99"), None);
        assert_eq!(copter_mode_from_name("8"), None);
        assert_eq!(copter_mode_from_name("26"), None);
        assert_eq!(copter_mode_from_name("4"), Some(4));
    }
}
