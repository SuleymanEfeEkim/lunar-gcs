//! Serial port discovery and autopilot detection by USB vendor/product id (SPEC 2.1).

use serde::Serialize;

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

/// Known USB-to-serial chips used in telemetry radios (SiK, RFD900, ESP adapters).
pub const RADIO_VENDOR_IDS: &[(u16, &str)] = &[
    (0x0403, "FTDI"),
    (0x10C4, "Silicon Labs CP210x"),
    (0x1A86, "WCH CH340"),
    (0x067B, "Prolific"),
];

/// Default baud for a USB-connected autopilot (USB CDC ignores it, but radios do not).
pub const USB_DEFAULT_BAUD: u32 = 115_200;
/// Typical SiK/RFD telemetry radio baud.
pub const TELEMETRY_RADIO_BAUD: u32 = 57_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PortClassification {
    Autopilot,
    Radio,
    Bluetooth,
    Other,
}

impl PortClassification {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Autopilot => "autopilot",
            Self::Radio => "radio",
            Self::Bluetooth => "bluetooth",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SerialPortDescriptor {
    pub name: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    /// Vendor label when the USB ids match a known flight controller.
    pub autopilot: Option<&'static str>,
    pub kind: PortClassification,
    pub label: String,
}

/// Classify a USB id pair for an autopilot.
pub fn identify_autopilot(vid: u16, pid: u16) -> Option<&'static str> {
    AUTOPILOT_USB_IDS
        .iter()
        .find(|(v, p, _)| *v == vid && p.is_none_or(|p| p == pid))
        .map(|(_, _, name)| *name)
}

/// Identify if a USB vendor id matches a telemetry radio or USB-serial converter.
pub fn identify_radio(vid: u16) -> Option<&'static str> {
    RADIO_VENDOR_IDS
        .iter()
        .find(|(v, _)| *v == vid)
        .map(|(_, name)| *name)
}

/// Check if a port is a Bluetooth serial port by name or description.
pub fn is_bluetooth_port(name: &str, description: Option<&str>) -> bool {
    let name_lower = name.to_ascii_lowercase();
    name_lower.starts_with("/dev/rfcomm")
        || name_lower.contains("bluetooth")
        || description.is_some_and(|d| d.to_ascii_lowercase().contains("bluetooth"))
}

/// Classify a port into Autopilot, Radio, Bluetooth, or Other.
pub fn classify_port(
    name: &str,
    vid: Option<u16>,
    pid: Option<u16>,
    description: Option<&str>,
) -> PortClassification {
    if vid
        .zip(pid)
        .and_then(|(v, p)| identify_autopilot(v, p))
        .is_some()
    {
        return PortClassification::Autopilot;
    }
    if vid.and_then(identify_radio).is_some() {
        return PortClassification::Radio;
    }
    if is_bluetooth_port(name, description) {
        return PortClassification::Bluetooth;
    }
    PortClassification::Other
}

/// Generate a friendly label for the port dropdown.
pub fn format_port_label(
    name: &str,
    kind: PortClassification,
    autopilot: Option<&str>,
    product: Option<&str>,
) -> String {
    match kind {
        PortClassification::Autopilot => {
            let label = autopilot.unwrap_or(crate::lang::pick("Otopilot", "Autopilot"));
            format!("{name} — {label} (USB)")
        }
        PortClassification::Radio => {
            format!(
                "{name} — {}",
                crate::lang::pick(
                    "Telemetri radyosu (USB-seri)",
                    "Telemetry radio (USB-serial)"
                )
            )
        }
        PortClassification::Bluetooth => {
            format!("{name} — Bluetooth")
        }
        PortClassification::Other => {
            let prod = product
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(crate::lang::pick("Seri port", "Serial port"));
            format!("{name} — {prod}")
        }
    }
}

fn build_descriptor(
    name: String,
    vid: Option<u16>,
    pid: Option<u16>,
    manufacturer: Option<String>,
    product: Option<String>,
    is_bt_type: bool,
) -> SerialPortDescriptor {
    let desc = product.as_deref().or(manufacturer.as_deref());
    let mut kind = classify_port(&name, vid, pid, desc);
    if is_bt_type && kind == PortClassification::Other {
        kind = PortClassification::Bluetooth;
    }
    let autopilot = if kind == PortClassification::Autopilot {
        vid.zip(pid).and_then(|(v, p)| identify_autopilot(v, p))
    } else {
        None
    };
    let label = format_port_label(&name, kind, autopilot, product.as_deref());
    SerialPortDescriptor {
        name,
        vid,
        pid,
        manufacturer,
        product,
        autopilot,
        kind,
        label,
    }
}

/// All serial ports the OS (and any registered external provider) reports, autopilots first.
pub fn list_serial_ports() -> Vec<SerialPortDescriptor> {
    let mut out: Vec<SerialPortDescriptor> = match tokio_serial::available_ports() {
        Ok(ports) => ports
            .into_iter()
            // macOS lists every device twice: /dev/tty.* (dial-in, blocks on open until
            // carrier detect) and /dev/cu.* (call-out). A GCS must use cu.*.
            .filter(|p| !(cfg!(target_os = "macos") && p.port_name.starts_with("/dev/tty.")))
            .map(|p| {
                let (vid, pid, manufacturer, product, is_bt_type) = match p.port_type {
                    tokio_serial::SerialPortType::UsbPort(usb) => (
                        Some(usb.vid),
                        Some(usb.pid),
                        usb.manufacturer,
                        usb.product,
                        false,
                    ),
                    tokio_serial::SerialPortType::BluetoothPort => (None, None, None, None, true),
                    _ => (None, None, None, None, false),
                };
                build_descriptor(p.port_name, vid, pid, manufacturer, product, is_bt_type)
            })
            .collect(),
        Err(err) => {
            tracing::warn!(%err, "cannot enumerate serial ports");
            Vec::new()
        }
    };

    if let Some(provider) = super::external_serial::external_serial_provider() {
        for ext in provider.list_ports() {
            if !out.iter().any(|existing| existing.name == ext.name) {
                out.push(build_descriptor(
                    ext.name,
                    ext.vid,
                    ext.pid,
                    ext.manufacturer,
                    ext.product,
                    false,
                ));
            }
        }
    }

    out.sort_by_key(|p| {
        (
            match p.kind {
                PortClassification::Autopilot => 0,
                PortClassification::Radio => 1,
                PortClassification::Bluetooth => 2,
                PortClassification::Other => 3,
            },
            // Composite autopilots (e.g. Cube Orange+) expose a second "SLCAN" (CAN bridge)
            // port on the same VID:PID; the MAVLink port must win auto-detection.
            is_slcan_interface(p.product.as_deref()),
            port_sort_name(&p.name),
        )
    });
    out
}

/// Whether a USB interface description names an SLCAN (CAN bridge) port, not MAVLink.
pub fn is_slcan_interface(product: Option<&str>) -> bool {
    product.is_some_and(|d| d.to_ascii_uppercase().contains("SLCAN"))
}

/// Natural sort key so COM9 sorts before COM10.
fn port_sort_name(name: &str) -> (String, u32) {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (prefix, num) = name.split_at(name.len() - digits);
    (prefix.to_string(), num.parse().unwrap_or(0))
}

#[cfg(test)]
mod port_order_tests {
    use super::*;

    #[test]
    fn slcan_interface_detected() {
        assert!(is_slcan_interface(Some("Cube Orange+ SLCAN (COM10)")));
        assert!(!is_slcan_interface(Some("Cube Orange+ Mavlink (COM9)")));
        assert!(!is_slcan_interface(None));
    }

    #[test]
    fn com_ports_sort_naturally() {
        assert!(port_sort_name("COM9") < port_sort_name("COM10"));
        assert_eq!(
            port_sort_name("/dev/ttyACM0"),
            ("/dev/ttyACM".to_string(), 0)
        );
    }
}

/// ArduPilot bootloader USB VID (pid.codes open source vendor ID).
pub const ARDUPILOT_BOOTLOADER_VID: u16 = 0x1209;
/// ArduPilot bootloader USB PID.
pub const ARDUPILOT_BOOTLOADER_PID: u16 = 0x5741;

/// Check whether a serial port descriptor matches the known ArduPilot bootloader USB ID.
pub fn is_bootloader_port(port: &SerialPortDescriptor) -> bool {
    port.vid == Some(ARDUPILOT_BOOTLOADER_VID) && port.pid == Some(ARDUPILOT_BOOTLOADER_PID)
}

/// First port that matches the ArduPilot bootloader USB ID.
pub fn find_bootloader_port() -> Option<SerialPortDescriptor> {
    list_serial_ports().into_iter().find(is_bootloader_port)
}

/// First port that looks like a flight controller (excluding bootloaders).
pub fn find_autopilot_port() -> Option<SerialPortDescriptor> {
    list_serial_ports().into_iter().find(|p| {
        p.kind == PortClassification::Autopilot
            && p.autopilot.is_some_and(|a| !a.contains("bootloader"))
    })
}

/// First port that looks like a telemetry radio.
pub fn find_radio_port() -> Option<SerialPortDescriptor> {
    list_serial_ports()
        .into_iter()
        .find(|p| p.kind == PortClassification::Radio)
}

/// First port for "OTOMATİK" connection: autopilot first, then radio.
pub fn find_auto_port() -> Option<SerialPortDescriptor> {
    find_autopilot_port().or_else(find_radio_port)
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
    fn classification_autopilot() {
        let kind = classify_port("COM5", Some(0x2DAE), Some(0x1016), Some("CubePilot"));
        assert_eq!(kind, PortClassification::Autopilot);
        let label = format_port_label("COM5", kind, Some("CubePilot"), Some("CubePilot"));
        assert_eq!(label, "COM5 — CubePilot (USB)");
    }

    #[test]
    fn classification_radios() {
        for (vid, _name) in RADIO_VENDOR_IDS {
            let kind = classify_port("COM7", Some(*vid), Some(0x6001), None);
            assert_eq!(kind, PortClassification::Radio);
            let label = format_port_label("COM7", kind, None, None);
            assert_eq!(label, "COM7 — Telemetri radyosu (USB-seri)");
        }
    }

    #[test]
    fn classification_bluetooth() {
        // Linux rfcomm
        let kind_linux = classify_port("/dev/rfcomm0", None, None, None);
        assert_eq!(kind_linux, PortClassification::Bluetooth);
        let label_linux = format_port_label("/dev/rfcomm0", kind_linux, None, None);
        assert_eq!(label_linux, "/dev/rfcomm0 — Bluetooth");

        // Windows Bluetooth link
        let kind_win = classify_port(
            "COM9",
            None,
            None,
            Some("Standard Serial over Bluetooth link"),
        );
        assert_eq!(kind_win, PortClassification::Bluetooth);
        let label_win = format_port_label("COM9", kind_win, None, None);
        assert_eq!(label_win, "COM9 — Bluetooth");
    }

    #[test]
    fn classification_other() {
        let kind = classify_port("COM3", Some(0x0483), Some(0x3748), Some("ST-Link V2"));
        assert_eq!(kind, PortClassification::Other);
        let label = format_port_label("COM3", kind, None, Some("ST-Link V2"));
        assert_eq!(label, "COM3 — ST-Link V2");

        let kind_generic = classify_port("COM1", None, None, None);
        assert_eq!(kind_generic, PortClassification::Other);
        let label_generic = format_port_label("COM1", kind_generic, None, None);
        assert_eq!(label_generic, "COM1 — Seri port");
    }

    #[test]
    fn unrelated_devices_are_not() {
        assert_eq!(identify_autopilot(0x1209, 0x0001), None); // other pid.codes product
        assert_eq!(identify_autopilot(0x0403, 0x6001), None); // FTDI adapter
        assert_eq!(identify_autopilot(0x0483, 0x3748), None); // ST-Link
    }
}
