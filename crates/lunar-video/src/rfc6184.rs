//! RFC 6184 RTP payload format for H.264 video.
//!
//! Implements depacketisation for:
//! - Single NAL unit packets (NAL types 1..=23)
//! - STAP-A (Single-Time Aggregation Packet type A, NAL type 24)
//! - FU-A (Fragmentation Unit type A, NAL type 28)
//!
//! Produces H.264 Access Units (AU) formatted in Annex-B (`00 00 00 01` start codes),
//! with keyframe detection (IDR slice type 5 or SPS type 7).

use thiserror::Error;

/// RTP parsing and depacketisation errors.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RtpError {
    #[error("packet too short ({0} bytes, minimum is 12)")]
    PacketTooShort(usize),
    #[error("unsupported RTP version {0} (expected 2)")]
    UnsupportedVersion(u8),
    #[error("truncated header: need {0} bytes, got {1}")]
    TruncatedHeader(usize, usize),
    #[error("truncated RTP extension")]
    TruncatedExtension,
    #[error("invalid padding count")]
    InvalidPadding,
    #[error("malformed NAL payload: {0}")]
    MalformedPayload(&'static str),
}

/// Parsed RTP header fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtpHeader {
    pub version: u8,
    pub padding: bool,
    pub extension: bool,
    pub csrc_count: u8,
    pub marker: bool,
    pub payload_type: u8,
    pub sequence: u16,
    pub timestamp: u32,
    pub ssrc: u32,
}

/// A parsed RTP packet with header and payload slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtpPacket<'a> {
    pub header: RtpHeader,
    pub payload: &'a [u8],
}

impl<'a> RtpPacket<'a> {
    /// Parses an RTP packet from raw bytes according to RFC 3550.
    pub fn parse(data: &'a [u8]) -> Result<Self, RtpError> {
        if data.len() < 12 {
            return Err(RtpError::PacketTooShort(data.len()));
        }

        let b0 = data[0];
        let version = (b0 >> 6) & 0x03;
        if version != 2 {
            return Err(RtpError::UnsupportedVersion(version));
        }

        let padding = (b0 & 0x20) != 0;
        let extension = (b0 & 0x10) != 0;
        let csrc_count = b0 & 0x0F;

        let b1 = data[1];
        let marker = (b1 & 0x80) != 0;
        let payload_type = b1 & 0x7F;

        let sequence = u16::from_be_bytes([data[2], data[3]]);
        let timestamp = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
        let ssrc = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);

        let mut offset = 12 + (csrc_count as usize) * 4;
        if data.len() < offset {
            return Err(RtpError::TruncatedHeader(offset, data.len()));
        }

        if extension {
            if data.len() < offset + 4 {
                return Err(RtpError::TruncatedExtension);
            }
            let ext_len_words = u16::from_be_bytes([data[offset + 2], data[offset + 3]]) as usize;
            offset += 4 + ext_len_words * 4;
            if data.len() < offset {
                return Err(RtpError::TruncatedExtension);
            }
        }

        let payload_end = if padding {
            if data.len() <= offset {
                return Err(RtpError::InvalidPadding);
            }
            let pad_len = data[data.len() - 1] as usize;
            if pad_len == 0 || offset + pad_len > data.len() {
                return Err(RtpError::InvalidPadding);
            }
            data.len() - pad_len
        } else {
            data.len()
        };

        let payload = &data[offset..payload_end];

        Ok(Self {
            header: RtpHeader {
                version,
                padding,
                extension,
                csrc_count,
                marker,
                payload_type,
                sequence,
                timestamp,
                ssrc,
            },
            payload,
        })
    }
}

/// Annex-B 4-byte start code.
pub const ANNEX_B_START_CODE: [u8; 4] = [0x00, 0x00, 0x00, 0x01];

/// Upper bound for one access unit / fragmented NAL. A broken or hostile stream that never
/// sets the marker bit must not grow memory without limit.
pub const MAX_ACCESS_UNIT_BYTES: usize = 4 * 1024 * 1024;

/// State machine for FU-A reassembly.
#[derive(Debug, Default)]
struct FuAssembly {
    timestamp: u32,
    last_sequence: u16,
    buffer: Vec<u8>,
}

/// A complete H.264 Access Unit ready for WebCodecs decode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessUnit {
    pub is_keyframe: bool,
    pub rtp_timestamp: u32,
    pub data: Vec<u8>,
}

/// Stateful RFC 6184 depacketiser and Access Unit assembler.
#[derive(Debug, Default)]
pub struct H264Depacketizer {
    fu_state: Option<FuAssembly>,
    current_au: Vec<u8>,
    current_timestamp: Option<u32>,
    current_is_keyframe: bool,
}

impl H264Depacketizer {
    /// Creates a new H264 depacketiser instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets the internal state (e.g. after stream reconnect).
    pub fn reset(&mut self) {
        self.fu_state = None;
        self.current_au.clear();
        self.current_timestamp = None;
        self.current_is_keyframe = false;
    }

    /// Processes an incoming raw RTP datagram.
    ///
    /// If processing this packet completes an Access Unit (e.g. marker bit is set
    /// or timestamp changes), returns `Some(AccessUnit)`.
    pub fn process_packet(&mut self, data: &[u8]) -> Result<Option<AccessUnit>, RtpError> {
        let packet = RtpPacket::parse(data)?;
        self.process_rtp(&packet)
    }

    /// Processes an already parsed [`RtpPacket`].
    pub fn process_rtp(&mut self, packet: &RtpPacket<'_>) -> Result<Option<AccessUnit>, RtpError> {
        let ts = packet.header.timestamp;
        let seq = packet.header.sequence;
        let marker = packet.header.marker;

        // Check if timestamp changed without a marker bit (emit previously accumulated AU)
        let mut completed_au = None;
        if let Some(prev_ts) = self.current_timestamp
            && prev_ts != ts
            && !self.current_au.is_empty()
        {
            completed_au = Some(self.flush_current_au(prev_ts));
        }
        self.current_timestamp = Some(ts);

        let payload = packet.payload;
        if payload.is_empty() {
            return Ok(completed_au);
        }

        let nal_type = payload[0] & 0x1F;

        match nal_type {
            // Single NAL unit packet (RFC 6184 § 5.6)
            1..=23 => {
                self.append_nal(payload);
            }

            // STAP-A: Single-Time Aggregation Packet type A (RFC 6184 § 5.7.1)
            24 => {
                let mut offset = 1;
                while offset + 2 <= payload.len() {
                    let nalu_size =
                        u16::from_be_bytes([payload[offset], payload[offset + 1]]) as usize;
                    offset += 2;
                    if offset + nalu_size > payload.len() {
                        return Err(RtpError::MalformedPayload("STAP-A size exceeds payload"));
                    }
                    let nalu = &payload[offset..offset + nalu_size];
                    offset += nalu_size;
                    self.append_nal(nalu);
                }
            }

            // FU-A: Fragmentation Unit type A (RFC 6184 § 5.8)
            28 => {
                if payload.len() < 2 {
                    return Err(RtpError::MalformedPayload("FU-A packet too short"));
                }
                let fu_indicator = payload[0];
                let fu_header = payload[1];
                let s_bit = (fu_header & 0x80) != 0;
                let e_bit = (fu_header & 0x40) != 0;
                let orig_nal_type = fu_header & 0x1F;
                let orig_nal_header = (fu_indicator & 0xE0) | orig_nal_type;
                let fu_payload = &payload[2..];

                if s_bit {
                    // Start of fragment
                    if e_bit {
                        return Err(RtpError::MalformedPayload("FU-A S and E bits both set"));
                    }
                    let mut buffer = Vec::with_capacity(1 + fu_payload.len());
                    buffer.push(orig_nal_header);
                    buffer.extend_from_slice(fu_payload);

                    self.fu_state = Some(FuAssembly {
                        timestamp: ts,
                        last_sequence: seq,
                        buffer,
                    });
                } else if let Some(fu) = &mut self.fu_state {
                    // Middle or end fragment: verify continuity
                    if fu.timestamp == ts && seq == fu.last_sequence.wrapping_add(1) {
                        fu.last_sequence = seq;
                        if fu.buffer.len() + fu_payload.len() > MAX_ACCESS_UNIT_BYTES {
                            tracing::warn!("FU-A NAL exceeds size limit, dropping");
                            self.fu_state = None;
                            return Ok(completed_au);
                        }
                        fu.buffer.extend_from_slice(fu_payload);

                        if e_bit {
                            let complete_nalu = std::mem::take(&mut fu.buffer);
                            self.fu_state = None;
                            self.append_nal(&complete_nalu);
                        }
                    } else {
                        // Sequence gap or timestamp change: drop damaged fragment
                        tracing::debug!(
                            expected_seq = fu.last_sequence.wrapping_add(1),
                            got_seq = seq,
                            "FU-A sequence gap detected, dropping incomplete NAL"
                        );
                        self.fu_state = None;
                    }
                }
            }

            // Other NAL types (STAP-B, MTAP, etc.) ignored or unsupported
            _ => {
                tracing::trace!(nal_type, "ignoring unsupported RFC 6184 NAL type");
            }
        }

        if marker && !self.current_au.is_empty() {
            let au = self.flush_current_au(ts);
            return Ok(Some(au));
        }

        Ok(completed_au)
    }

    fn append_nal(&mut self, nalu: &[u8]) {
        if nalu.is_empty() {
            return;
        }
        let nal_type = nalu[0] & 0x1F;
        // Keyframe check: IDR slice (type 5) or SPS (type 7)
        if nal_type == 5 || nal_type == 7 {
            self.current_is_keyframe = true;
        }

        if self.current_au.len() + ANNEX_B_START_CODE.len() + nalu.len() > MAX_ACCESS_UNIT_BYTES {
            tracing::warn!("access unit exceeds size limit, dropping");
            self.current_au.clear();
            self.current_is_keyframe = false;
            return;
        }
        self.current_au.extend_from_slice(&ANNEX_B_START_CODE);
        self.current_au.extend_from_slice(nalu);
    }

    fn flush_current_au(&mut self, timestamp: u32) -> AccessUnit {
        let data = std::mem::take(&mut self.current_au);
        let is_keyframe = self.current_is_keyframe;
        self.current_is_keyframe = false;
        self.current_timestamp = None;

        AccessUnit {
            is_keyframe,
            rtp_timestamp: timestamp,
            data,
        }
    }
}

/// Helper to serialize a video frame for Tauri IPC channel transmission.
///
/// Header:
/// - Byte 0: `0x01` if keyframe, `0x00` if delta frame
/// - Bytes 1..9: `timestamp_us: u64` in big-endian format
/// - Bytes 9..: Annex-B NAL bitstream
pub fn pack_frame(is_keyframe: bool, timestamp_us: u64, annex_b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 + annex_b.len());
    out.push(if is_keyframe { 1 } else { 0 });
    out.extend_from_slice(&timestamp_us.to_be_bytes());
    out.extend_from_slice(annex_b);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_rtp_packet(
        marker: bool,
        seq: u16,
        ts: u32,
        payload_type: u8,
        payload: &[u8],
    ) -> Vec<u8> {
        let mut pkt = Vec::with_capacity(12 + payload.len());
        pkt.push(0x80); // Version 2, no padding, no extension, CC=0
        pkt.push((if marker { 0x80 } else { 0x00 }) | (payload_type & 0x7F));
        pkt.extend_from_slice(&seq.to_be_bytes());
        pkt.extend_from_slice(&ts.to_be_bytes());
        pkt.extend_from_slice(&0x12345678u32.to_be_bytes()); // SSRC
        pkt.extend_from_slice(payload);
        pkt
    }

    #[test]
    fn test_rtp_header_parse() {
        let raw = build_rtp_packet(true, 42, 90000, 96, &[0x05, 0xAA, 0xBB]);
        let parsed = RtpPacket::parse(&raw).expect("valid RTP packet");
        assert_eq!(parsed.header.version, 2);
        assert!(!parsed.header.padding);
        assert!(!parsed.header.extension);
        assert_eq!(parsed.header.csrc_count, 0);
        assert!(parsed.header.marker);
        assert_eq!(parsed.header.sequence, 42);
        assert_eq!(parsed.header.timestamp, 90000);
        assert_eq!(parsed.header.ssrc, 0x12345678);
        assert_eq!(parsed.payload, &[0x05, 0xAA, 0xBB]);
    }

    #[test]
    fn test_single_nal_depacketisation() {
        let mut depack = H264Depacketizer::new();

        // SPS (NAL type 7) - marker false
        let sps_pkt = build_rtp_packet(false, 1, 1000, 96, &[0x67, 0x42, 0x00, 0x1F]);
        let res = depack.process_packet(&sps_pkt).expect("ok");
        assert!(res.is_none());

        // PPS (NAL type 8) - marker false
        let pps_pkt = build_rtp_packet(false, 2, 1000, 96, &[0x68, 0xCE, 0x38, 0x80]);
        let res = depack.process_packet(&pps_pkt).expect("ok");
        assert!(res.is_none());

        // IDR Slice (NAL type 5) - marker true
        let idr_pkt = build_rtp_packet(true, 3, 1000, 96, &[0x65, 0x88, 0x84, 0x00]);
        let res = depack.process_packet(&idr_pkt).expect("ok");
        assert!(res.is_some());

        let au = res.unwrap();
        assert!(au.is_keyframe);
        assert_eq!(au.rtp_timestamp, 1000);

        // Verify Annex-B start codes for 3 NAL units
        let mut expected = Vec::new();
        expected.extend_from_slice(&ANNEX_B_START_CODE);
        expected.extend_from_slice(&[0x67, 0x42, 0x00, 0x1F]);
        expected.extend_from_slice(&ANNEX_B_START_CODE);
        expected.extend_from_slice(&[0x68, 0xCE, 0x38, 0x80]);
        expected.extend_from_slice(&ANNEX_B_START_CODE);
        expected.extend_from_slice(&[0x65, 0x88, 0x84, 0x00]);

        assert_eq!(au.data, expected);
    }

    #[test]
    fn test_stap_a_depacketisation() {
        let mut depack = H264Depacketizer::new();

        // Build STAP-A packet: NAL type 24 + (len1, nalu1) + (len2, nalu2)
        let nalu1 = [0x67, 0x42, 0x00, 0x1F]; // SPS
        let nalu2 = [0x68, 0xCE, 0x38, 0x80]; // PPS

        let mut stap_payload = vec![24]; // STAP-A header
        stap_payload.extend_from_slice(&(nalu1.len() as u16).to_be_bytes());
        stap_payload.extend_from_slice(&nalu1);
        stap_payload.extend_from_slice(&(nalu2.len() as u16).to_be_bytes());
        stap_payload.extend_from_slice(&nalu2);

        let stap_pkt = build_rtp_packet(true, 10, 2000, 96, &stap_payload);
        let res = depack.process_packet(&stap_pkt).expect("ok");
        assert!(res.is_some());

        let au = res.unwrap();
        assert!(au.is_keyframe); // Contains SPS
        assert_eq!(au.rtp_timestamp, 2000);

        let mut expected = Vec::new();
        expected.extend_from_slice(&ANNEX_B_START_CODE);
        expected.extend_from_slice(&nalu1);
        expected.extend_from_slice(&ANNEX_B_START_CODE);
        expected.extend_from_slice(&nalu2);
        assert_eq!(au.data, expected);
    }

    #[test]
    fn test_fu_a_fragmentation_and_reassembly() {
        let mut depack = H264Depacketizer::new();

        // Original NAL unit: IDR slice (type 5, NRI 3 -> 0x65) + 6 bytes data
        let orig_header = 0x65u8;
        let orig_payload = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];

        // Fragment 1: S=1, E=0, type=5, FU indicator=0x7C (NRI=3, type=28)
        let fu_ind = (orig_header & 0xE0) | 28;
        let fu_hdr_start = 0x80 | (orig_header & 0x1F); // S=1, E=0
        let mut frag1 = vec![fu_ind, fu_hdr_start];
        frag1.extend_from_slice(&orig_payload[0..2]);
        let pkt1 = build_rtp_packet(false, 100, 3000, 96, &frag1);

        // Fragment 2: S=0, E=0
        let fu_hdr_mid = orig_header & 0x1F;
        let mut frag2 = vec![fu_ind, fu_hdr_mid];
        frag2.extend_from_slice(&orig_payload[2..4]);
        let pkt2 = build_rtp_packet(false, 101, 3000, 96, &frag2);

        // Fragment 3: S=0, E=1, marker=true
        let fu_hdr_end = 0x40 | (orig_header & 0x1F); // S=0, E=1
        let mut frag3 = vec![fu_ind, fu_hdr_end];
        frag3.extend_from_slice(&orig_payload[4..6]);
        let pkt3 = build_rtp_packet(true, 102, 3000, 96, &frag3);

        assert!(depack.process_packet(&pkt1).unwrap().is_none());
        assert!(depack.process_packet(&pkt2).unwrap().is_none());

        let res = depack.process_packet(&pkt3).unwrap();
        assert!(res.is_some());

        let au = res.unwrap();
        assert!(au.is_keyframe);
        assert_eq!(au.rtp_timestamp, 3000);

        let mut expected = Vec::new();
        expected.extend_from_slice(&ANNEX_B_START_CODE);
        expected.push(orig_header);
        expected.extend_from_slice(&orig_payload);

        assert_eq!(au.data, expected);
    }

    #[test]
    fn test_fu_a_packet_loss_recovery() {
        let mut depack = H264Depacketizer::new();

        let orig_header = 0x61u8; // Non-IDR slice (type 1)
        let fu_ind = (orig_header & 0xE0) | 28;

        // Frag 1 (seq 200)
        let mut frag1 = vec![fu_ind, 0x80 | 1];
        frag1.extend_from_slice(&[0xAA, 0xBB]);
        let pkt1 = build_rtp_packet(false, 200, 4000, 96, &frag1);

        // Packet 201 dropped!
        // Frag 3 (seq 202, E=1) arrives
        let mut frag3 = vec![fu_ind, 0x40 | 1];
        frag3.extend_from_slice(&[0xEE, 0xFF]);
        let pkt3 = build_rtp_packet(true, 202, 4000, 96, &frag3);

        depack.process_packet(&pkt1).unwrap();
        // Since seq jumped from 200 to 202, packet loss occurred and fragment is dropped
        let res = depack.process_packet(&pkt3).unwrap();
        assert!(res.is_none());
    }

    #[test]
    fn test_pack_frame_layout() {
        let annex_b = [0x00, 0x00, 0x00, 0x01, 0x65, 0x99];
        let packed = pack_frame(true, 1_234_567_890, &annex_b);
        assert_eq!(packed.len(), 9 + annex_b.len());
        assert_eq!(packed[0], 1); // Keyframe
        let ts = u64::from_be_bytes(packed[1..9].try_into().unwrap());
        assert_eq!(ts, 1_234_567_890);
        assert_eq!(&packed[9..], &annex_b);
    }
}
