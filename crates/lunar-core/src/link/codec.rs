use std::time::Instant;

use mavlink::{MAVLinkMessageRaw, MavHeader, MavlinkReader, MavlinkVersion, Message};

use super::{Frame, LinkError, MavMessage};

/// GCS identity (SPEC 2.1).
pub const GCS_SYSTEM_ID: u8 = 255;
/// `MAV_COMP_ID_MISSIONPLANNER` — what ArduPilot expects from a GCS.
pub const GCS_COMPONENT_ID: u8 = 190;

/// MAVLink 2 incompatibility flag: packet carries a signature.
const IFLAG_SIGNED: u8 = 0x01;

/// Serialise one message as a MAVLink 2 frame.
pub fn encode_v2(header: MavHeader, message: &MavMessage) -> Result<Vec<u8>, LinkError> {
    let mut buf = Vec::with_capacity(64);
    mavlink::write_v2_msg(&mut buf, header, message)
        .map_err(|e| LinkError::Encode(e.to_string()))?;
    Ok(buf)
}

/// Turn a CRC-validated raw packet into a [`Frame`]. `None` if the payload does not parse
/// (unknown message id or malformed payload).
pub(crate) fn frame_from_raw(raw: &MAVLinkMessageRaw, received_at: Instant) -> Option<Frame> {
    let (version, signed) = match raw {
        MAVLinkMessageRaw::V1(_) => (MavlinkVersion::V1, false),
        MAVLinkMessageRaw::V2(v2) => (
            MavlinkVersion::V2,
            v2.incompatibility_flags() & IFLAG_SIGNED != 0,
        ),
    };
    let message = MavMessage::parse(version, raw.message_id(), raw.payload()).ok()?;
    Some(Frame {
        header: MavHeader {
            system_id: raw.system_id(),
            component_id: raw.component_id(),
            sequence: raw.sequence(),
        },
        message,
        version,
        signed,
        received_at,
    })
}

/// Byte length of a raw packet on the wire (for link statistics).
pub(crate) fn raw_len(raw: &MAVLinkMessageRaw) -> usize {
    match raw {
        MAVLinkMessageRaw::V1(m) => m.raw_bytes().len(),
        MAVLinkMessageRaw::V2(m) => m.raw_bytes().len(),
    }
}

/// Decode every CRC-valid packet in one datagram. Garbage between packets is skipped.
/// Returns the decoded frames plus the raw packets (for sequence tracking of
/// messages this dialect cannot parse).
pub fn decode_datagram(buf: &[u8], received_at: Instant) -> Vec<(MavHeader, Option<Frame>)> {
    let mut reader = MavlinkReader::new(buf);
    let mut out = Vec::new();
    while let Ok(raw) = reader.read_any_raw_message::<MavMessage>() {
        let header = MavHeader {
            system_id: raw.system_id(),
            component_id: raw.component_id(),
            sequence: raw.sequence(),
        };
        out.push((header, frame_from_raw(&raw, received_at)));
    }
    out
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
        assert!(!frame.signed);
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
