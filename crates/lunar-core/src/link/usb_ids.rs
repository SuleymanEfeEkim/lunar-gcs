//! Serial port discovery and autopilot detection by USB vendor/product id (SPEC 2.1).

/// Known flight-controller USB ids. `None` product id = any product of that vendor.
/// Sources: public vendor ids (pid.codes, CubePilot, Holybro, 3DR/PX4). Extend as boards are verified.
const AUTOPILOT_USB_IDS: &[(u16, Option<u16>, &str)] = &[
    (0x2DAE, None, "CubePilot"),
    (0x26AC, None, "Pixhawk (3DR/PX4)"),
    (0x3162, None, "Holybro"),
    (0x1209, Some(0x5740), "ArduPilot (ChibiOS)"),
    (0x1209, Some(0x5741), "ArduPilot bootloader"),
    // Generic STM32 virtual COM port used by many ArduPilot boards without their own VID.
    (0x0483, Some(0x5740), "STM32 VCP (possible autopilot)"),
];

/// Default baud for a USB-connected autopilot (USB CDC ignores it, but radios do not).
pub const USB_DEFAULT_BAUD: u32 = 115_200;
/// Typical SiK/RFD telemetry radio baud.
pub const TELEMETRY_RADIO_BAUD: u32 = 57_600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialPortDescriptor {
    pub name: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    /// Vendor label when the USB ids match a known flight controller.
    pub autopilot: Option<&'static str>,
}

/// Classify a USB id pair.
pub fn identify_autopilot(vid: u16, pid: u16) -> Option<&'static str> {
    AUTOPILOT_USB_IDS
        .iter()
        .find(|(v, p, _)| *v == vid && p.is_none_or(|p| p == pid))
        .map(|(_, _, name)| *name)
}

/// All serial ports the OS reports, autopilots first.
pub fn list_serial_ports() -> Vec<SerialPortDescriptor> {
    let ports = match tokio_serial::available_ports() {
        Ok(p) => p,
        Err(err) => {
            tracing::warn!(%err, "cannot enumerate serial ports");
            return Vec::new();
        }
    };
    let mut out: Vec<SerialPortDescriptor> = ports
        .into_iter()
        .map(|p| match p.port_type {
            tokio_serial::SerialPortType::UsbPort(usb) => SerialPortDescriptor {
                autopilot: identify_autopilot(usb.vid, usb.pid),
                name: p.port_name,
                vid: Some(usb.vid),
                pid: Some(usb.pid),
                manufacturer: usb.manufacturer,
                product: usb.product,
            },
            _ => SerialPortDescriptor {
                name: p.port_name,
                vid: None,
                pid: None,
                manufacturer: None,
                product: None,
                autopilot: None,
            },
        })
        .collect();
    out.sort_by_key(|p| (p.autopilot.is_none(), p.name.clone()));
    out
}

/// First port that looks like a flight controller (excluding bootloaders).
pub fn find_autopilot_port() -> Option<SerialPortDescriptor> {
    list_serial_ports()
        .into_iter()
        .find(|p| p.autopilot.is_some_and(|a| !a.contains("bootloader")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_boards_are_identified() {
        assert_eq!(identify_autopilot(0x2DAE, 0x1016), Some("CubePilot")); // Cube Orange
        assert_eq!(
            identify_autopilot(0x1209, 0x5740),
            Some("ArduPilot (ChibiOS)")
        );
        assert_eq!(
            identify_autopilot(0x1209, 0x5741),
            Some("ArduPilot bootloader")
        );
    }

    #[test]
    fn unrelated_devices_are_not() {
        assert_eq!(identify_autopilot(0x1209, 0x0001), None); // other pid.codes product
        assert_eq!(identify_autopilot(0x0403, 0x6001), None); // FTDI adapter
        assert_eq!(identify_autopilot(0x0483, 0x3748), None); // ST-Link
    }
}
