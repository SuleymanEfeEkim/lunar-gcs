//! ArduPilot `SERVOx_FUNCTION` lookup table and motor-function classification.

use std::borrow::Cow;

/// Standard ArduPilot `SERVOx_FUNCTION` enum entries `(value, name)` for ArduCopter 4.5+.
pub const SERVO_FUNCTIONS: &[(i32, &str)] = &[
    (-1, "GPIO"),
    (0, "Disabled"),
    (1, "RCPassThru"),
    (2, "Flap"),
    (3, "FlapAuto"),
    (4, "Aileron"),
    (6, "Mount1Yaw"),
    (7, "Mount1Pitch"),
    (8, "Mount1Roll"),
    (9, "Mount1Retract"),
    (10, "CameraTrigger"),
    (12, "Mount2Yaw"),
    (13, "Mount2Pitch"),
    (14, "Mount2Roll"),
    (15, "Mount2Retract"),
    (16, "DifferentialSpoilerLeft1"),
    (17, "DifferentialSpoilerRight1"),
    (18, "AileronWithInput"),
    (19, "Elevator"),
    (20, "ElevatorWithInput"),
    (21, "Rudder"),
    (22, "SprayerPump"),
    (23, "SprayerSpinner"),
    (24, "FlaperonLeft"),
    (25, "FlaperonRight"),
    (26, "GroundSteering"),
    (27, "Parachute"),
    (28, "Gripper"),
    (29, "LandingGear"),
    (30, "EngineRunEnable"),
    (31, "HeliRSC"),
    (32, "HeliTailRSC"),
    (33, "Motor1"),
    (34, "Motor2"),
    (35, "Motor3"),
    (36, "Motor4"),
    (37, "Motor5"),
    (38, "Motor6"),
    (39, "Motor7"),
    (40, "Motor8"),
    (41, "MotorTilt"),
    (45, "TiltMotorsFront"),
    (46, "TiltMotorsRear"),
    (47, "TiltMotorsRearLeft"),
    (48, "TiltMotorsRearRight"),
    (51, "RCIN1"),
    (52, "RCIN2"),
    (53, "RCIN3"),
    (54, "RCIN4"),
    (55, "RCIN5"),
    (56, "RCIN6"),
    (57, "RCIN7"),
    (58, "RCIN8"),
    (59, "RCIN9"),
    (60, "RCIN10"),
    (61, "RCIN11"),
    (62, "RCIN12"),
    (63, "RCIN13"),
    (64, "RCIN14"),
    (65, "RCIN15"),
    (66, "RCIN16"),
    (67, "Ignition"),
    (69, "Starter"),
    (70, "Throttle"),
    (71, "TrackerYaw"),
    (72, "TrackerPitch"),
    (73, "ThrottleLeft"),
    (74, "ThrottleRight"),
    (75, "TiltMotorFrontLeft"),
    (76, "TiltMotorFrontRight"),
    (77, "ElevonLeft"),
    (78, "ElevonRight"),
    (79, "VTailLeft"),
    (80, "VTailRight"),
    (81, "BoostThrottle"),
    (82, "Motor9"),
    (83, "Motor10"),
    (84, "Motor11"),
    (85, "Motor12"),
    (86, "DifferentialSpoilerLeft2"),
    (87, "DifferentialSpoilerRight2"),
    (88, "Winch"),
    (89, "MainSail"),
    (90, "CameraISO"),
    (91, "CameraAperture"),
    (92, "CameraFocus"),
    (93, "CameraShutterSpeed"),
    (94, "Script1"),
    (95, "Script2"),
    (96, "Script3"),
    (97, "Script4"),
    (98, "Script5"),
    (99, "Script6"),
    (100, "Script7"),
    (101, "Script8"),
    (102, "Script9"),
    (103, "Script10"),
    (104, "Script11"),
    (105, "Script12"),
    (106, "Script13"),
    (107, "Script14"),
    (108, "Script15"),
    (109, "Script16"),
    (120, "NeoPixel1"),
    (121, "NeoPixel2"),
    (122, "NeoPixel3"),
    (123, "NeoPixel4"),
    (124, "RateRoll"),
    (125, "RatePitch"),
    (126, "RateThrust"),
    (127, "RateYaw"),
    (133, "ProfiLED1"),
    (134, "ProfiLED2"),
    (135, "ProfiLED3"),
    (136, "ProfiLED4"),
    (137, "ProfiLEDClock"),
    (138, "WinchClutch"),
];

/// Returns the ArduPilot function name for `func`, or `None` for unknown codes.
pub fn servo_function_name(func: i32) -> Option<&'static str> {
    SERVO_FUNCTIONS
        .binary_search_by_key(&func, |&(code, _)| code)
        .ok()
        .map(|idx| SERVO_FUNCTIONS[idx].1)
}

/// Returns the display label for `func`, falling back to its numeric code if unknown.
pub fn servo_function_label(func: i32) -> Cow<'static, str> {
    match servo_function_name(func) {
        Some(name) => Cow::Borrowed(name),
        None => Cow::Owned(func.to_string()),
    }
}

/// Formats `func` for dropdown/combo display (e.g. `"33: Motor1"` or `"999"` if unknown).
pub fn format_servo_function(func: i32) -> String {
    match servo_function_name(func) {
        Some(name) => format!("{func}: {name}"),
        None => func.to_string(),
    }
}

/// Returns `true` when `func` assigns an output to a propulsion motor (`Motor1..8` = 33..=40,
/// `Motor9..12` = 82..=85).
pub const fn is_motor_function(func: i32) -> bool {
    matches!(func, 33..=40 | 82..=85)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_servo_function_table_entries_and_unknown() {
        assert_eq!(servo_function_name(0), Some("Disabled"));
        assert_eq!(servo_function_name(1), Some("RCPassThru"));
        assert_eq!(servo_function_name(6), Some("Mount1Yaw"));
        assert_eq!(servo_function_name(7), Some("Mount1Pitch"));
        assert_eq!(servo_function_name(8), Some("Mount1Roll"));
        assert_eq!(servo_function_name(10), Some("CameraTrigger"));
        assert_eq!(servo_function_name(27), Some("Parachute"));
        assert_eq!(servo_function_name(28), Some("Gripper"));
        assert_eq!(servo_function_name(33), Some("Motor1"));
        assert_eq!(servo_function_name(40), Some("Motor8"));
        assert_eq!(servo_function_name(51), Some("RCIN1"));
        assert_eq!(servo_function_name(66), Some("RCIN16"));
        assert_eq!(servo_function_name(82), Some("Motor9"));
        assert_eq!(servo_function_name(85), Some("Motor12"));
        assert_eq!(servo_function_name(94), Some("Script1"));
        assert_eq!(servo_function_name(109), Some("Script16"));
        assert_eq!(servo_function_name(120), Some("NeoPixel1"));
        assert_eq!(servo_function_name(133), Some("ProfiLED1"));
        assert_eq!(servo_function_name(136), Some("ProfiLED4"));

        // Unknown values fall back to the number.
        assert_eq!(servo_function_name(999), None);
        assert_eq!(servo_function_label(999), "999");
        assert_eq!(format_servo_function(999), "999");
        assert_eq!(format_servo_function(28), "28: Gripper");

        // Table must remain sorted for binary_search.
        for pair in SERVO_FUNCTIONS.windows(2) {
            assert!(
                pair[0].0 < pair[1].0,
                "SERVO_FUNCTIONS not strictly sorted: {} >= {}",
                pair[0].0,
                pair[1].0
            );
        }
    }

    #[test]
    fn test_is_motor_function() {
        for f in 33..=40 {
            assert!(is_motor_function(f), "{f} should be motor function");
        }
        for f in 82..=85 {
            assert!(is_motor_function(f), "{f} should be motor function");
        }
        for non_motor in [-1, 0, 1, 10, 27, 28, 32, 41, 51, 81, 86, 94, 120, 133] {
            assert!(
                !is_motor_function(non_motor),
                "{non_motor} should not be motor function"
            );
        }
    }
}
