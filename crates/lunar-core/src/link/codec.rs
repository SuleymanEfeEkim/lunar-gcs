use std::time::Instant;

use mavlink::{MAVLinkMessageRaw, MavHeader, MavlinkReader, MavlinkVersion, Message};

use super::{Frame, LinkError, MavMessage};
pub use crate::identity::{GCS_COMPONENT_ID, GCS_SYSTEM_ID};
use crate::security::{self, Signature, Signer};

/// Serialise one message as an unsigned MAVLink 2 frame.
pub fn encode_v2(header: MavHeader, message: &MavMessage) -> Result<Vec<u8>, LinkError> {
    let mut buf = Vec::with_capacity(64);
    mavlink::write_v2_msg(&mut buf, header, message)
        .map_err(|e| LinkError::Encode(e.to_string()))?;
    Ok(buf)
}

/// Serialise one message as a signed MAVLink 2 frame.
pub fn encode_v2_signed(
    header: MavHeader,
    message: &MavMessage,
    signer: &Signer,
) -> Result<Vec<u8>, LinkError> {
    let mut buf = Vec::with_capacity(80);
    mavlink::write_v2_msg_signed(&mut buf, header, message, Some(signer.data()))
        .map_err(|e| LinkError::Encode(e.to_string()))?;
    Ok(buf)
}

pub(crate) fn header_of(raw: &MAVLinkMessageRaw) -> MavHeader {
    MavHeader {
        system_id: raw.system_id(),
        component_id: raw.component_id(),
        sequence: raw.sequence(),
    }
}

pub(crate) fn version_of(raw: &MAVLinkMessageRaw) -> MavlinkVersion {
    match raw {
        MAVLinkMessageRaw::V1(_) => MavlinkVersion::V1,
        MAVLinkMessageRaw::V2(_) => MavlinkVersion::V2,
    }
}

/// Turn an accepted raw packet into a [`Frame`]. `None` if the payload does not parse
/// (unknown message id or malformed payload).
pub(crate) fn frame_from_raw(
    raw: &MAVLinkMessageRaw,
    signature: Signature,
    received_at: Instant,
) -> Option<Frame> {
    let version = version_of(raw);
    let message = MavMessage::parse(version, raw.message_id(), raw.payload()).ok()?;
    Some(Frame {
        header: header_of(raw),
        message,
        version,
        signature,
        received_at,
    })
}

/// Exact wire bytes of a raw packet.
pub(crate) fn raw_bytes(raw: &MAVLinkMessageRaw) -> &[u8] {
    match raw {
        MAVLinkMessageRaw::V1(m) => m.raw_bytes(),
        MAVLinkMessageRaw::V2(m) => m.raw_bytes(),
    }
}

/// Byte length of a raw packet on the wire (for link statistics).
pub(crate) fn raw_len(raw: &MAVLinkMessageRaw) -> usize {
    raw_bytes(raw).len()
}

/// Every CRC-valid packet in one datagram. Garbage between packets is skipped.
pub(crate) fn raw_packets(buf: &[u8]) -> Vec<MAVLinkMessageRaw> {
    let mut reader = MavlinkReader::new(buf);
    let mut out = Vec::new();
    while let Ok(raw) = reader.read_any_raw_message::<MavMessage>() {
        out.push(raw);
    }
    out
}

/// One CRC-valid MAVLink packet parsed from a datagram along with its exact wire bytes.
#[derive(Debug, Clone)]
pub struct DecodedPacket {
    pub header: MavHeader,
    pub message_id: u32,
    pub frame: Option<Frame>,
    pub raw_bytes: Vec<u8>,
}

/// Decode a datagram without any signing policy (tools and tests).
/// Each entry is the packet header plus the frame if its payload parsed.
pub fn decode_datagram(buf: &[u8], received_at: Instant) -> Vec<(MavHeader, Option<Frame>)> {
    raw_packets(buf)
        .iter()
        .map(|raw| {
            let signature = security::check(raw, None).unwrap_or(Signature::None);
            (header_of(raw), frame_from_raw(raw, signature, received_at))
        })
        .collect()
}

/// Decode every CRC-valid packet in one datagram without signing enforcement, preserving raw bytes.
pub fn decode_datagram_raw(buf: &[u8], received_at: Instant) -> Vec<DecodedPacket> {
    raw_packets(buf)
        .iter()
        .map(|raw| {
            let signature = security::check(raw, None).unwrap_or(Signature::None);
            DecodedPacket {
                header: header_of(raw),
                message_id: raw.message_id(),
                frame: frame_from_raw(raw, signature, received_at),
                raw_bytes: raw_bytes(raw).to_vec(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::dialects::ardupilotmega::{
        HEARTBEAT_DATA, MavAutopilot, MavModeFlag, MavState, MavType,
    };

    fn heartbeat() -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 4,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        })
    }

    #[test]
    fn encode_then_decode_round_trips() {
        let header = MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 42,
        };
        let bytes = encode_v2(header, &heartbeat()).unwrap();
        let frames = decode_datagram(&bytes, Instant::now());
        assert_eq!(frames.len(), 1);
        let (h, frame) = &frames[0];
        assert_eq!(*h, header);
        let frame = frame.as_ref().unwrap();
        assert_eq!(frame.version, MavlinkVersion::V2);
        assert_eq!(frame.signature, Signature::None);
        assert!(matches!(
            &frame.message,
            MavMessage::HEARTBEAT(hb) if hb.custom_mode == 4
        ));
    }

    #[test]
    fn skips_garbage_and_reads_multiple_packets() {
        let h = |seq| MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: seq,
        };
        let mut buf = vec![0x00, 0x13, 0x37, 0xFD, 0x02];
        buf.extend(encode_v2(h(1), &heartbeat()).unwrap());
        buf.extend([0xAA, 0xBB]);
        buf.extend(encode_v2(h(2), &heartbeat()).unwrap());
        let frames = decode_datagram(&buf, Instant::now());
        let seqs: Vec<u8> = frames.iter().map(|(h, _)| h.sequence).collect();
        assert_eq!(seqs, vec![1, 2]);
    }

    #[test]
    fn corrupted_crc_is_dropped() {
        let mut bytes = encode_v2(MavHeader::default(), &heartbeat()).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        assert!(decode_datagram(&bytes, Instant::now()).is_empty());
    }
}
