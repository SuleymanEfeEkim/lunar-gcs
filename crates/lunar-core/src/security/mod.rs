//! Security layer (ROADMAP 8.3). Step 1: MAVLink 2 message signing.
//!
//! Policy when a key is configured on a link ("enforce"):
//! - every outgoing packet is signed;
//! - incoming packets must carry a valid signature with a fresh timestamp (replay protection);
//! - unsigned packets are rejected, except `RADIO_STATUS` from telemetry radios (as ArduPilot does);
//! - MAVLink 1 packets are rejected (they cannot be signed).
//!
//! Rejected packets are not silently dropped: they are counted and reported, because unsigned
//! traffic on a signed link means a foreign GCS or a vehicle without our key.

pub mod arm_gate;
pub mod gnss;
pub mod keys;
pub mod monitor;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use mavlink::dialects::ardupilotmega::{MavMessage, SETUP_SIGNING_DATA};
use mavlink::{MAVLinkMessageRaw, SigningConfig, SigningData};

pub use arm_gate::{ArmBlocker, ArmContext, arm_blockers};
pub use gnss::{GnssChange, GnssIntegrityConfig, GnssIntegrityMonitor, GnssReason, GnssSuspicion};
pub use keys::{KeyError, KeyStore, SigningKey};
pub use monitor::{
    COMMAND_MESSAGE_IDS, MonitorConfig, RadioReason, SecurityEvent, SecurityMonitor,
};

/// `RADIO_STATUS` — sent unsigned by SiK/RFD radios; accepted unsigned like ArduPilot does.
pub const RADIO_STATUS_ID: u32 = 109;

/// MAVLink 2 incompatibility flag for signed packets.
const IFLAG_SIGNED: u8 = 0x01;

/// Signing state for one link (shared by its reader and writer).
#[derive(Clone)]
pub struct Signer {
    data: Arc<SigningData>,
    fingerprint: String,
}

impl std::fmt::Debug for Signer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Signer(key {})", self.fingerprint)
    }
}

impl Signer {
    /// `link_id` distinguishes our links in the vehicle's replay tables; any stable value works.
    pub fn new(key: &SigningKey, link_id: u8) -> Self {
        let config = SigningConfig::new(*key.as_bytes(), link_id, true, false);
        Self {
            data: Arc::new(SigningData::from_config(config)),
            fingerprint: key.fingerprint(),
        }
    }

    /// Recovery only: a vehicle that received an all-zero key with a non-zero timestamp
    /// (e.g. a buggy "disable signing" from some GCS) signs with zeros. This signer lets us talk
    /// to it once to send a proper disable. Never use it for normal operation.
    pub fn zero_key_recovery(link_id: u8) -> Self {
        let config = SigningConfig::new([0u8; 32], link_id, true, false);
        Self {
            data: Arc::new(SigningData::from_config(config)),
            fingerprint: "00000000(zero-key)".to_owned(),
        }
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub(crate) fn data(&self) -> &SigningData {
        &self.data
    }
}

/// Signature state of an accepted packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signature {
    /// No signature (signing not enforced on this link, or an allowed exception).
    None,
    /// Signature checked against our key and fresh.
    Verified,
    /// Signed, but this link has no key to check it with.
    Unverified,
}

/// Why a packet was refused on a signed link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RejectReason {
    Unsigned,
    /// Wrong key, tampered packet, or replayed/old timestamp.
    BadSignature,
    MavlinkV1,
}

/// Apply the signing policy to one CRC-valid packet.
pub fn check(raw: &MAVLinkMessageRaw, signer: Option<&Signer>) -> Result<Signature, RejectReason> {
    match (raw, signer) {
        (MAVLinkMessageRaw::V1(_), None) => Ok(Signature::None),
        (MAVLinkMessageRaw::V1(_), Some(_)) => Err(RejectReason::MavlinkV1),
        (MAVLinkMessageRaw::V2(v2), signer) => {
            let signed = v2.incompatibility_flags() & IFLAG_SIGNED != 0;
            match (signed, signer) {
                (false, None) => Ok(Signature::None),
                (true, None) => Ok(Signature::Unverified),
                (false, Some(_)) if v2.message_id() == RADIO_STATUS_ID => Ok(Signature::None),
                (false, Some(_)) => Err(RejectReason::Unsigned),
                (true, Some(s)) => {
                    if s.data().verify_signature(v2) {
                        Ok(Signature::Verified)
                    } else {
                        Err(RejectReason::BadSignature)
                    }
                }
            }
        }
    }
}

/// MAVLink signing timestamp: units of 10 µs since 2015-01-01 00:00:00 UTC.
pub fn signing_timestamp_now() -> u64 {
    const EPOCH_2015_SECS: u64 = 1_420_070_400;
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_micros());
    let since_2015 = micros.saturating_sub(u128::from(EPOCH_2015_SECS) * 1_000_000);
    u64::try_from(since_2015 / 10).unwrap_or(u64::MAX)
}

/// `SETUP_SIGNING` installing `key` on the vehicle, or disabling signing when `key` is `None`
/// (all-zero key **and** zero timestamp: ArduPilot only treats that pair as "signing off").
/// ArduPilot stores the key persistently, refuses it while armed, and enforces it on all ports except USB.
pub fn setup_signing_message(
    target_system: u8,
    target_component: u8,
    key: Option<&SigningKey>,
) -> MavMessage {
    MavMessage::SETUP_SIGNING(SETUP_SIGNING_DATA {
        initial_timestamp: if key.is_some() {
            signing_timestamp_now()
        } else {
            0
        },
        target_system,
        target_component,
        secret_key: key.map_or([0u8; 32], |k| *k.as_bytes()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{MavHeader, encode_v2, encode_v2_signed};
    use mavlink::MavlinkReader;
    use mavlink::dialects::ardupilotmega::{
        HEARTBEAT_DATA, MavAutopilot, MavModeFlag, MavState, MavType, RADIO_STATUS_DATA,
    };

    fn hb() -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::empty(),
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        })
    }

    fn header(seq: u8) -> MavHeader {
        MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: seq,
        }
    }

    fn raw(bytes: &[u8]) -> MAVLinkMessageRaw {
        MavlinkReader::new(bytes)
            .read_any_raw_message::<MavMessage>()
            .unwrap()
    }

    fn key(p: &str) -> SigningKey {
        SigningKey::from_passphrase(p).unwrap()
    }

    #[test]
    fn valid_signature_is_verified() {
        let tx = Signer::new(&key("team"), 0);
        let rx = Signer::new(&key("team"), 0);
        let bytes = encode_v2_signed(header(1), &hb(), &tx).unwrap();
        assert_eq!(check(&raw(&bytes), Some(&rx)), Ok(Signature::Verified));
    }

    #[test]
    fn wrong_key_is_rejected() {
        let tx = Signer::new(&key("attacker"), 0);
        let rx = Signer::new(&key("team"), 0);
        let bytes = encode_v2_signed(header(1), &hb(), &tx).unwrap();
        assert_eq!(
            check(&raw(&bytes), Some(&rx)),
            Err(RejectReason::BadSignature)
        );
    }

    #[test]
    fn tampered_payload_is_rejected() {
        let tx = Signer::new(&key("team"), 0);
        let rx = Signer::new(&key("team"), 0);
        let mut bytes = encode_v2_signed(header(1), &hb(), &tx).unwrap();
        // Flip a payload byte and fix the CRC so only the signature can catch it.
        bytes[10] ^= 0x01;
        let crc_extra = 50; // HEARTBEAT
        let payload_end = 10 + usize::from(bytes[1]);
        let crc = mavlink::calculate_crc(&bytes[1..payload_end], crc_extra);
        bytes[payload_end..payload_end + 2].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(
            check(&raw(&bytes), Some(&rx)),
            Err(RejectReason::BadSignature)
        );
    }

    #[test]
    fn replayed_packet_is_rejected() {
        let tx = Signer::new(&key("team"), 0);
        let rx = Signer::new(&key("team"), 0);
        let bytes = encode_v2_signed(header(1), &hb(), &tx).unwrap();
        assert_eq!(check(&raw(&bytes), Some(&rx)), Ok(Signature::Verified));
        assert_eq!(
            check(&raw(&bytes), Some(&rx)),
            Err(RejectReason::BadSignature)
        );
    }

    #[test]
    fn unsigned_rejected_when_enforced_except_radio_status() {
        let rx = Signer::new(&key("team"), 0);
        let bytes = encode_v2(header(1), &hb()).unwrap();
        assert_eq!(check(&raw(&bytes), Some(&rx)), Err(RejectReason::Unsigned));
        assert_eq!(check(&raw(&bytes), None), Ok(Signature::None));

        let radio = MavMessage::RADIO_STATUS(RADIO_STATUS_DATA {
            rxerrors: 0,
            fixed: 0,
            rssi: 200,
            remrssi: 190,
            txbuf: 100,
            noise: 40,
            remnoise: 42,
        });
        let bytes = encode_v2(header(2), &radio).unwrap();
        assert_eq!(check(&raw(&bytes), Some(&rx)), Ok(Signature::None));
    }

    #[test]
    fn signed_without_key_is_unverified() {
        let tx = Signer::new(&key("team"), 0);
        let bytes = encode_v2_signed(header(1), &hb(), &tx).unwrap();
        assert_eq!(check(&raw(&bytes), None), Ok(Signature::Unverified));
    }

    #[test]
    fn mavlink1_rejected_when_enforced() {
        let mut bytes = Vec::new();
        mavlink::write_v1_msg(&mut bytes, header(1), &hb()).unwrap();
        let rx = Signer::new(&key("team"), 0);
        assert_eq!(check(&raw(&bytes), Some(&rx)), Err(RejectReason::MavlinkV1));
        assert_eq!(check(&raw(&bytes), None), Ok(Signature::None));
    }

    #[test]
    fn setup_signing_carries_key_or_zeros() {
        let k = key("team");
        match setup_signing_message(1, 1, Some(&k)) {
            MavMessage::SETUP_SIGNING(d) => {
                assert_eq!(&d.secret_key, k.as_bytes());
                assert!(d.initial_timestamp > 0);
            }
            _ => panic!("wrong message"),
        }
        match setup_signing_message(1, 1, None) {
            MavMessage::SETUP_SIGNING(d) => {
                assert_eq!(d.secret_key, [0; 32]);
                assert_eq!(
                    d.initial_timestamp, 0,
                    "ArduPilot needs ts 0 to disable signing"
                );
            }
            _ => panic!("wrong message"),
        }
    }
}
