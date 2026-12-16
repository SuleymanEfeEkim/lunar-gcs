//! Joystick / gamepad input via `gilrs` and safety-gated `MANUAL_CONTROL` mapping.
//!
//! If `Gilrs::new()` fails on the current host, the feature degrades gracefully to
//! "Joystick desteklenmiyor" without panicking.

use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};
use lunar_app::settings::{
    AppSettings, DEFAULT_JOYSTICK_DEADBAND, JoystickAxisConfig, JoystickDeviceMapping,
};

use crate::i18n::{self, Key};

/// Canonical axis options supported by the mapping UI and `gilrs`.
pub const ALL_AXES: &[(Axis, &str)] = &[
    (Axis::LeftStickX, "LeftStickX"),
    (Axis::LeftStickY, "LeftStickY"),
    (Axis::LeftZ, "LeftZ"),
    (Axis::RightStickX, "RightStickX"),
    (Axis::RightStickY, "RightStickY"),
    (Axis::RightZ, "RightZ"),
    (Axis::DPadX, "DPadX"),
    (Axis::DPadY, "DPadY"),
];

/// Standard gamepad buttons displayed in the Settings live monitor (read-only).
pub const ALL_BUTTONS: &[(Button, &str)] = &[
    (Button::South, "A / Cross"),
    (Button::East, "B / Circle"),
    (Button::North, "Y / Triangle"),
    (Button::West, "X / Square"),
    (Button::LeftTrigger, "LB / L1"),
    (Button::LeftTrigger2, "LT / L2"),
    (Button::RightTrigger, "RB / R1"),
    (Button::RightTrigger2, "RT / R2"),
    (Button::Select, "Select"),
    (Button::Start, "Start"),
    (Button::Mode, "Mode"),
    (Button::LeftThumb, "L3"),
    (Button::RightThumb, "R3"),
    (Button::DPadUp, "DPad Up"),
    (Button::DPadDown, "DPad Down"),
    (Button::DPadLeft, "DPad Left"),
    (Button::DPadRight, "DPad Right"),
    (Button::C, "C"),
    (Button::Z, "Z"),
];

/// Converts a canonical axis key stored in `AppSettings` back into a `gilrs::Axis`.
pub fn axis_from_key(key: &str) -> Option<Axis> {
    ALL_AXES
        .iter()
        .find(|(_, k)| *k == key)
        .map(|(axis, _)| *axis)
}

/// Applies inversion and deadband to a raw normalized axis reading (`-1.0..=1.0`).
/// Non-finite inputs return `0.0`.
pub fn apply_axis_mapping(raw: f32, invert: bool, deadband: f32) -> f32 {
    if !raw.is_finite() {
        return 0.0;
    }
    let clamped = raw.clamp(-1.0, 1.0);
    let oriented = if invert { -clamped } else { clamped };
    let db = if deadband.is_finite() {
        deadband.clamp(0.0, 0.95)
    } else {
        DEFAULT_JOYSTICK_DEADBAND
    };
    if oriented.abs() <= db {
        return 0.0;
    }
    let sign = oriented.signum();
    let scaled = (oriented.abs() - db) / (1.0 - db);
    (sign * scaled).clamp(-1.0, 1.0)
}

/// Returns a standard Mode 2 RC layout preset for quick mapping in Settings.
pub fn default_mode2_mapping() -> JoystickDeviceMapping {
    JoystickDeviceMapping {
        roll: JoystickAxisConfig {
            axis: Some("RightStickX".to_string()),
            invert: false,
            deadband: DEFAULT_JOYSTICK_DEADBAND,
        },
        pitch: JoystickAxisConfig {
            axis: Some("RightStickY".to_string()),
            invert: false,
            deadband: DEFAULT_JOYSTICK_DEADBAND,
        },
        throttle: JoystickAxisConfig {
            axis: Some("LeftStickY".to_string()),
            invert: false,
            deadband: DEFAULT_JOYSTICK_DEADBAND,
        },
        yaw: JoystickAxisConfig {
            axis: Some("LeftStickX".to_string()),
            invert: false,
            deadband: DEFAULT_JOYSTICK_DEADBAND,
        },
    }
}

/// Normalized mapped stick outputs in `-1.0..=1.0` (stick centre = `0.0`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MappedAxes {
    pub roll: f32,
    pub pitch: f32,
    pub thr: f32,
    pub yaw: f32,
}

/// Reason the "Joystick kontrolü" enable gate refuses to turn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoystickGateBlocker {
    NotSupported,
    NoVehicle,
    NoPermission,
    NoDeviceConnected,
    NotMapped,
    ThrottleNotCentered,
}

impl JoystickGateBlocker {
    /// Localized user-facing explanation shown on disabled controls and Settings.
    pub fn message(self) -> &'static str {
        match self {
            Self::NotSupported => i18n::t(Key::JoystickNotSupported),
            Self::NoVehicle => i18n::t(Key::FlyConnectFirst),
            Self::NoPermission => i18n::t(Key::FlyPermissionDenied),
            Self::NoDeviceConnected => i18n::t(Key::JoystickGateNoDevice),
            Self::NotMapped => i18n::t(Key::JoystickGateNotMapped),
            Self::ThrottleNotCentered => i18n::t(Key::JoystickGateThrottleNotCentered),
        }
    }
}

/// Evaluates all enable-gate preconditions in priority order.
/// Returns `None` when enabling joystick control is allowed.
pub fn evaluate_enable_gate(
    supported: bool,
    vehicle_connected: bool,
    can_flight_control: bool,
    device_connected: bool,
    device_mapped: bool,
    throttle: Option<f32>,
) -> Option<JoystickGateBlocker> {
    if !supported {
        return Some(JoystickGateBlocker::NotSupported);
    }
    if !vehicle_connected {
        return Some(JoystickGateBlocker::NoVehicle);
    }
    if !can_flight_control {
        return Some(JoystickGateBlocker::NoPermission);
    }
    if !device_connected {
        return Some(JoystickGateBlocker::NoDeviceConnected);
    }
    if !device_mapped {
        return Some(JoystickGateBlocker::NotMapped);
    }
    match throttle {
        Some(thr) if thr.is_finite() && thr.abs() < 0.1 => None,
        _ => Some(JoystickGateBlocker::ThrottleNotCentered),
    }
}

/// Snapshot of a single gamepad reported by `gilrs`.
#[derive(Debug, Clone)]
pub struct JoystickDeviceSnapshot {
    pub id: GamepadId,
    pub name: String,
    pub is_connected: bool,
    pub axes: Vec<(Axis, &'static str, Option<f32>)>,
    pub buttons: Vec<(&'static str, bool)>,
}

impl JoystickDeviceSnapshot {
    /// Returns the raw axis reading for `axis_key`, if present in `gilrs`.
    pub fn raw_axis(&self, axis_key: &str) -> Option<f32> {
        let target = axis_from_key(axis_key)?;
        self.axes
            .iter()
            .find(|(ax, _, _)| *ax == target)
            .and_then(|(_, _, val)| *val)
    }

    /// Computes mapped `(roll, pitch, thr, yaw)` from real `gilrs` axis readings.
    pub fn map_axes(&self, mapping: &JoystickDeviceMapping) -> MappedAxes {
        let eval = |cfg: &JoystickAxisConfig| -> f32 {
            let Some(ref key) = cfg.axis else {
                return 0.0;
            };
            let raw = self.raw_axis(key).unwrap_or(0.0);
            apply_axis_mapping(raw, cfg.invert, cfg.deadband)
        };
        MappedAxes {
            roll: eval(&mapping.roll),
            pitch: eval(&mapping.pitch),
            thr: eval(&mapping.throttle),
            yaw: eval(&mapping.yaw),
        }
    }
}

/// Per-frame poll result consumed by `app.rs` and UI panels.
#[derive(Debug, Clone, Default)]
pub struct JoystickPollOutcome {
    pub active_device_name: Option<String>,
    pub active_device_connected: bool,
    pub active_device_disconnected: bool,
    pub mapped_axes: Option<MappedAxes>,
    pub gate_blocker: Option<JoystickGateBlocker>,
}

/// Owns the `gilrs` context and per-frame gamepad snapshots.
pub struct JoystickManager {
    gilrs: Option<Gilrs>,
    init_error: Option<String>,
    devices: Vec<JoystickDeviceSnapshot>,
    was_active_connected: bool,
    last_active_id: Option<GamepadId>,
}

impl JoystickManager {
    /// Initializes `gilrs` without panicking if the backend is unavailable.
    pub fn new() -> Self {
        match Gilrs::new() {
            Ok(gilrs) => Self {
                gilrs: Some(gilrs),
                init_error: None,
                devices: Vec::new(),
                was_active_connected: false,
                last_active_id: None,
            },
            Err(err) => {
                tracing::warn!(%err, "gilrs initialization failed; joystick support disabled");
                Self {
                    gilrs: None,
                    init_error: Some(err.to_string()),
                    devices: Vec::new(),
                    was_active_connected: false,
                    last_active_id: None,
                }
            }
        }
    }

    /// Returns `true` when `gilrs` initialized successfully.
    pub fn is_supported(&self) -> bool {
        self.gilrs.is_some()
    }

    /// Optional backend initialization error string.
    pub fn init_error(&self) -> Option<&str> {
        self.init_error.as_deref()
    }

    /// Returns the latest snapshot of all known gamepads.
    pub fn devices(&self) -> &[JoystickDeviceSnapshot] {
        &self.devices
    }

    /// Resolves which device is currently targeted based on `AppSettings::joystick_selected_device`
    /// or the first connected mapped (or connected) device.
    pub fn resolve_active_device<'a>(
        &'a self,
        settings: &AppSettings,
    ) -> Option<&'a JoystickDeviceSnapshot> {
        if let Some(selected) = settings.joystick_selected_device.as_deref() {
            if let Some(dev) = self
                .devices
                .iter()
                .find(|d| d.name == selected && d.is_connected)
            {
                return Some(dev);
            }
            return self.devices.iter().find(|d| d.name == selected);
        }

        // Otherwise prefer the first connected device with a saved mapping, then any connected device.
        self.devices
            .iter()
            .find(|d| {
                d.is_connected
                    && settings
                        .joystick_mappings
                        .get(&d.name)
                        .is_some_and(JoystickDeviceMapping::is_mapped)
            })
            .or_else(|| self.devices.iter().find(|d| d.is_connected))
            .or_else(|| self.devices.first())
    }

    /// Drains `gilrs` events, refreshes device snapshots, and evaluates the enable gate.
    pub fn poll(
        &mut self,
        settings: &AppSettings,
        vehicle_connected: bool,
        can_flight_control: bool,
    ) -> JoystickPollOutcome {
        let Some(gilrs) = self.gilrs.as_mut() else {
            return JoystickPollOutcome {
                gate_blocker: Some(JoystickGateBlocker::NotSupported),
                ..Default::default()
            };
        };

        let mut active_event_disconnected = false;
        while let Some(ev) = gilrs.next_event() {
            if ev.event == EventType::Disconnected && self.last_active_id == Some(ev.id) {
                active_event_disconnected = true;
            }
        }

        self.devices.clear();
        for (id, gamepad) in gilrs.gamepads() {
            let axes = ALL_AXES
                .iter()
                .map(|&(axis, key)| {
                    let val = gamepad.axis_data(axis).map(|d| d.value());
                    (axis, key, val)
                })
                .collect();
            let buttons = ALL_BUTTONS
                .iter()
                .map(|&(btn, label)| (label, gamepad.is_pressed(btn)))
                .collect();
            self.devices.push(JoystickDeviceSnapshot {
                id,
                name: gamepad.name().to_string(),
                is_connected: gamepad.is_connected(),
                axes,
                buttons,
            });
        }
        self.devices.sort_by(|a, b| {
            b.is_connected
                .cmp(&a.is_connected)
                .then(a.name.cmp(&b.name))
        });

        let active_dev = self.resolve_active_device(settings);
        let active_name = active_dev.map(|d| d.name.clone());
        let active_connected = active_dev.is_some_and(|d| d.is_connected);
        let active_id = active_dev.filter(|d| d.is_connected).map(|d| d.id);

        let mapping = active_name
            .as_deref()
            .and_then(|name| settings.joystick_mappings.get(name));
        let device_mapped = mapping.is_some_and(JoystickDeviceMapping::is_mapped);

        let mapped_axes = match (active_dev, mapping) {
            (Some(dev), Some(m)) if dev.is_connected => Some(dev.map_axes(m)),
            _ => None,
        };

        let disconnected_now =
            active_event_disconnected || (self.was_active_connected && !active_connected);
        self.was_active_connected = active_connected;
        self.last_active_id = active_id;

        let throttle = mapped_axes.map(|a| a.thr);
        let gate_blocker = evaluate_enable_gate(
            true,
            vehicle_connected,
            can_flight_control,
            active_connected,
            device_mapped,
            throttle,
        );

        JoystickPollOutcome {
            active_device_name: active_name,
            active_device_connected: active_connected,
            active_device_disconnected: disconnected_now,
            mapped_axes,
            gate_blocker,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_apply_axis_mapping_deadband_invert_and_nan() {
        assert_eq!(apply_axis_mapping(0.0, false, 0.05), 0.0);
        assert_eq!(apply_axis_mapping(0.04, false, 0.05), 0.0);
        assert_eq!(apply_axis_mapping(-0.05, false, 0.05), 0.0);
        assert_eq!(apply_axis_mapping(f32::NAN, false, 0.05), 0.0);
        assert_eq!(apply_axis_mapping(f32::INFINITY, true, 0.05), 0.0);

        assert!((apply_axis_mapping(1.0, false, 0.05) - 1.0).abs() < 1e-6);
        assert!((apply_axis_mapping(-1.0, false, 0.05) + 1.0).abs() < 1e-6);
        assert!((apply_axis_mapping(1.0, true, 0.05) + 1.0).abs() < 1e-6);
        assert!((apply_axis_mapping(-1.0, true, 0.05) - 1.0).abs() < 1e-6);
        assert!((apply_axis_mapping(0.525, false, 0.05) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn test_enable_gate_checks_all_conditions() {
        assert_eq!(
            evaluate_enable_gate(false, true, true, true, true, Some(0.0)),
            Some(JoystickGateBlocker::NotSupported)
        );
        assert_eq!(
            evaluate_enable_gate(true, false, true, true, true, Some(0.0)),
            Some(JoystickGateBlocker::NoVehicle)
        );
        assert_eq!(
            evaluate_enable_gate(true, true, false, true, true, Some(0.0)),
            Some(JoystickGateBlocker::NoPermission)
        );
        assert_eq!(
            evaluate_enable_gate(true, true, true, false, true, Some(0.0)),
            Some(JoystickGateBlocker::NoDeviceConnected)
        );
        assert_eq!(
            evaluate_enable_gate(true, true, true, true, false, Some(0.0)),
            Some(JoystickGateBlocker::NotMapped)
        );
        assert_eq!(
            evaluate_enable_gate(true, true, true, true, true, Some(0.15)),
            Some(JoystickGateBlocker::ThrottleNotCentered)
        );
        assert_eq!(
            evaluate_enable_gate(true, true, true, true, true, Some(-0.15)),
            Some(JoystickGateBlocker::ThrottleNotCentered)
        );
        assert_eq!(
            evaluate_enable_gate(true, true, true, true, true, Some(f32::NAN)),
            Some(JoystickGateBlocker::ThrottleNotCentered)
        );
        assert_eq!(
            evaluate_enable_gate(true, true, true, true, true, Some(0.05)),
            None
        );
    }
}
