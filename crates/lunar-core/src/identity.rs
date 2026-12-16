//! MAVLink source identity (system ID, component ID, HEARTBEAT type).

use mavlink::dialects::ardupilotmega::MavType;

/// Default GCS system ID (SPEC 2.1).
pub const GCS_SYSTEM_ID: u8 = 255;
/// `MAV_COMP_ID_MISSIONPLANNER` — what ArduPilot expects from a GCS.
pub const GCS_COMPONENT_ID: u8 = 190;
/// `MAV_COMP_ID_ONBOARD_COMPUTER` — what ArduPilot expects from a companion computer.
pub const COMPANION_COMPONENT_ID: u8 = 191;

/// Identity used by a [`crate::link::Link`] for outgoing packet headers and periodic HEARTBEATs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceIdentity {
    pub system_id: u8,
    pub component_id: u8,
    pub mav_type: MavType,
}

impl SourceIdentity {
    /// Default GCS identity (`sysid = 255`, `compid = 190`, `MAV_TYPE_GCS`).
    pub const fn gcs() -> Self {
        Self {
            system_id: GCS_SYSTEM_ID,
            component_id: GCS_COMPONENT_ID,
            mav_type: MavType::MAV_TYPE_GCS,
        }
    }

    /// Onboard companion computer identity (`sysid = system_id`, `compid = 191`,
    /// `MAV_TYPE_ONBOARD_CONTROLLER`).
    pub const fn companion(system_id: u8) -> Self {
        Self {
            system_id,
            component_id: COMPANION_COMPONENT_ID,
            mav_type: MavType::MAV_TYPE_ONBOARD_CONTROLLER,
        }
    }
}

impl Default for SourceIdentity {
    fn default() -> Self {
        Self::gcs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_identity_is_gcs() {
        let id = SourceIdentity::default();
        assert_eq!(id, SourceIdentity::gcs());
        assert_eq!(id.system_id, 255);
        assert_eq!(id.component_id, 190);
        assert_eq!(id.mav_type, MavType::MAV_TYPE_GCS);
    }

    #[test]
    fn companion_identity_uses_onboard_controller() {
        let id = SourceIdentity::companion(1);
        assert_eq!(id.system_id, 1);
        assert_eq!(id.component_id, 191);
        assert_eq!(id.mav_type, MavType::MAV_TYPE_ONBOARD_CONTROLLER);
    }
}
