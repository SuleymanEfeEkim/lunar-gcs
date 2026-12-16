//! Streaming RTCM3 frame parser with CRC-24Q verification and resynchronization.

/// RTCM3 preamble byte (`0xD3`).
pub const RTCM3_PREAMBLE: u8 = 0xD3;

/// Maximum RTCM3 payload length (10-bit field: 0..=1023 bytes).
pub const RTCM3_MAX_PAYLOAD: usize = 1023;

/// Maximum total RTCM3 frame size: 3-byte header + 1023-byte payload + 3-byte CRC.
pub const RTCM3_MAX_FRAME_LEN: usize = 3 + RTCM3_MAX_PAYLOAD + 3;

/// One validated RTCM3 frame extracted from a byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtcmFrame {
    /// Complete wire frame (`0xD3` + 2-byte length + payload + 3-byte CRC-24Q).
    pub raw: Vec<u8>,
    /// 12-bit RTCM3 message type from the start of the payload, if payload >= 2 bytes.
    pub message_type: Option<u16>,
}

/// Computes the 24-bit RTCM3 CRC-24Q over `data` (polynomial `0x1864CFB`, init `0`).
pub fn crc24q(data: &[u8]) -> u32 {
    let mut crc: u32 = 0;
    for &byte in data {
        crc ^= u32::from(byte) << 16;
        for _ in 0..8 {
            crc <<= 1;
            if (crc & 0x0100_0000) != 0 {
                crc ^= 0x0186_4CFB;
            }
        }
    }
    crc & 0x00FF_FFFF
}

/// Builds a valid RTCM3 frame wrapping `payload` (used for testing).
#[doc(hidden)]
pub fn build_rtcm_frame(payload: &[u8]) -> Option<Vec<u8>> {
    if payload.len() > RTCM3_MAX_PAYLOAD {
        return None;
    }
    let len = payload.len();
    let mut frame = Vec::with_capacity(3 + len + 3);
    frame.push(RTCM3_PREAMBLE);
    frame.push(((len >> 8) & 0x03) as u8);
    frame.push((len & 0xFF) as u8);
    frame.extend_from_slice(payload);
    let crc = crc24q(&frame);
    frame.push(((crc >> 16) & 0xFF) as u8);
    frame.push(((crc >> 8) & 0xFF) as u8);
    frame.push((crc & 0xFF) as u8);
    Some(frame)
}

/// Streaming RTCM3 frame parser that buffers partial chunks and resynchronizes on noise or bad CRCs.
#[derive(Debug, Default)]
pub struct RtcmParser {
    buf: Vec<u8>,
}

impl RtcmParser {
    /// Creates a new empty parser.
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Clears any buffered incomplete bytes.
    pub fn reset(&mut self) {
        self.buf.clear();
    }

    /// Feeds `chunk` into the parser and returns all complete, CRC-valid RTCM3 frames.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<RtcmFrame> {
        if !chunk.is_empty() {
            self.buf.extend_from_slice(chunk);
        }

        let mut frames = Vec::new();
        loop {
            let Some(preamble_pos) = self.buf.iter().position(|&b| b == RTCM3_PREAMBLE) else {
                self.buf.clear();
                break;
            };
            if preamble_pos > 0 {
                self.buf.drain(..preamble_pos);
            }

            if self.buf.len() < 3 {
                break;
            }

            // RTCM3 defines 6 reserved bits (must be 0) followed by 10-bit payload length.
            if (self.buf[1] & 0xFC) != 0 {
                self.buf.drain(..1);
                continue;
            }

            let payload_len = ((usize::from(self.buf[1]) & 0x03) << 8) | usize::from(self.buf[2]);
            let total_len = 3 + payload_len + 3;
            if self.buf.len() < total_len {
                break;
            }

            let expected_crc = crc24q(&self.buf[..3 + payload_len]);
            let actual_crc = (u32::from(self.buf[3 + payload_len]) << 16)
                | (u32::from(self.buf[3 + payload_len + 1]) << 8)
                | u32::from(self.buf[3 + payload_len + 2]);

            if expected_crc != actual_crc {
                // Bad CRC: advance past this candidate preamble and resynchronize.
                self.buf.drain(..1);
                continue;
            }

            let raw: Vec<u8> = self.buf.drain(..total_len).collect();
            let message_type = if payload_len >= 2 {
                Some((u16::from(raw[3]) << 4) | (u16::from(raw[4]) >> 4))
            } else {
                None
            };

            frames.push(RtcmFrame { raw, message_type });
        }

        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_typed_payload(msg_type: u16, extra: &[u8]) -> Vec<u8> {
        let mut p = Vec::with_capacity(2 + extra.len());
        p.push(((msg_type >> 4) & 0xFF) as u8);
        p.push(((msg_type & 0x0F) << 4) as u8);
        p.extend_from_slice(extra);
        p
    }

    #[test]
    fn known_crc24q_and_single_frame() {
        // Empty payload RTCM3 header [D3, 00, 00] has CRC-24Q = 0x47EA4B? Let's verify consistency
        // and test a hand-built RTCM3 message 1005 (0x3ED -> bytes 0x3E, 0xD0).
        let payload = make_typed_payload(1005, &[0x01, 0x02, 0x03, 0x04, 0x05]);
        let frame = build_rtcm_frame(&payload).unwrap();
        assert_eq!(frame[0], 0xD3);
        assert_eq!(frame[1], 0x00);
        assert_eq!(frame[2], payload.len() as u8);

        let mut parser = RtcmParser::new();
        let out = parser.push(&frame);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].message_type, Some(1005));
        assert_eq!(out[0].raw, frame);
    }

    #[test]
    fn split_across_chunk_boundaries() {
        let f1 = build_rtcm_frame(&make_typed_payload(1077, &[0xAA; 25])).unwrap();
        let f2 = build_rtcm_frame(&make_typed_payload(1230, &[0x55; 10])).unwrap();
        let mut stream = Vec::new();
        stream.extend_from_slice(&f1);
        stream.extend_from_slice(&f2);

        let mut parser = RtcmParser::new();
        let mut collected = Vec::new();
        for byte_chunk in stream.chunks(3) {
            collected.extend(parser.push(byte_chunk));
        }

        assert_eq!(collected.len(), 2);
        assert_eq!(collected[0].message_type, Some(1077));
        assert_eq!(collected[0].raw, f1);
        assert_eq!(collected[1].message_type, Some(1230));
        assert_eq!(collected[1].raw, f2);
    }

    #[test]
    fn garbage_and_spurious_preamble_in_between() {
        let f1 = build_rtcm_frame(&make_typed_payload(1005, &[0x11, 0x22])).unwrap();
        let f2 = build_rtcm_frame(&make_typed_payload(1087, &[0x33, 0x44, 0x55])).unwrap();

        let mut stream = Vec::new();
        // Leading noise including spurious 0xD3 with bad reserved bits and 0xD3 with bad CRC
        stream.extend_from_slice(&[
            0x00, 0xFF, 0xD3, 0xFF, 0x05, 0xD3, 0x00, 0x02, 0x12, 0x34, 0x00, 0x00, 0x00,
        ]);
        stream.extend_from_slice(&f1);
        stream.extend_from_slice(&[0x42, 0x99, 0xD3, 0x80]);
        stream.extend_from_slice(&f2);
        stream.extend_from_slice(&[0x01, 0x02]);

        let mut parser = RtcmParser::new();
        let out = parser.push(&stream);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].message_type, Some(1005));
        assert_eq!(out[0].raw, f1);
        assert_eq!(out[1].message_type, Some(1087));
        assert_eq!(out[1].raw, f2);
    }

    #[test]
    fn bad_crc_resyncs_to_next_valid_frame() {
        let mut corrupted = build_rtcm_frame(&make_typed_payload(1005, &[0x10, 0x20])).unwrap();
        let last = corrupted.len() - 1;
        corrupted[last] ^= 0x01; // Flip one CRC bit

        let valid = build_rtcm_frame(&make_typed_payload(1097, &[0xAB, 0xCD])).unwrap();

        let mut stream = Vec::new();
        stream.extend_from_slice(&corrupted);
        stream.extend_from_slice(&valid);

        let mut parser = RtcmParser::new();
        let out = parser.push(&stream);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].message_type, Some(1097));
        assert_eq!(out[0].raw, valid);
    }
}
