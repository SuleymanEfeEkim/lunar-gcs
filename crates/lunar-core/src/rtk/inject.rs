//! RTCM3 frame fragmentation into MAVLink `GPS_RTCM_DATA` (message 233) payloads.

use mavlink::dialects::ardupilotmega::GPS_RTCM_DATA_DATA;

/// Maximum RTCM payload bytes carried in one `GPS_RTCM_DATA` message.
pub const MAX_FRAGMENT_BYTES: usize = 180;
/// Maximum number of fragments supported by the `GPS_RTCM_DATA` flags layout (2-bit fragment id).
pub const MAX_FRAGMENTS: usize = 4;
/// Maximum RTCM3 frame size that can be forwarded via `GPS_RTCM_DATA` (719 bytes: ArduPilot ends a fragmented message at the first fragment shorter than 180 bytes, so a frame that fills whole fragments needs a trailing empty fragment, as QGC sends; 720 would need a fifth).
pub const MAX_RTCM_FRAME_BYTES: usize = MAX_FRAGMENT_BYTES * MAX_FRAGMENTS - 1;

/// Converts one RTCM3 `frame` into `GPS_RTCM_DATA` messages per the MAVLink specification.
///
/// - `1..=180` bytes: single unfragmented message (`flags = (seq & 0x1F) << 3`).
/// - `181..=719` bytes: up to 4 fragments (plus an empty one when the length is a multiple of 180) of 180 bytes (`flags = 1 | (frag_idx << 1) | ((seq & 0x1F) << 3)`).
/// - `0` or `> 719` bytes: returns an empty vector (frame is dropped).
///
/// `seq` is incremented mod 32 (5-bit sequence ID) whenever messages are produced.
pub fn rtcm_to_mavlink(frame: &[u8], seq: &mut u8) -> Vec<GPS_RTCM_DATA_DATA> {
    if frame.is_empty() || frame.len() > MAX_RTCM_FRAME_BYTES {
        return Vec::new();
    }

    let seq_id = *seq & 0x1F;
    *seq = seq.wrapping_add(1) & 0x1F;

    if frame.len() <= MAX_FRAGMENT_BYTES {
        let mut data = [0u8; MAX_FRAGMENT_BYTES];
        data[..frame.len()].copy_from_slice(frame);
        return vec![GPS_RTCM_DATA_DATA {
            flags: seq_id << 3,
            len: frame.len() as u8,
            data,
        }];
    }

    let mut chunks: Vec<&[u8]> = frame.chunks(MAX_FRAGMENT_BYTES).collect();
    if frame.len().is_multiple_of(MAX_FRAGMENT_BYTES) {
        chunks.push(&[]);
    }
    chunks
        .into_iter()
        .enumerate()
        .map(|(frag_idx, chunk)| {
            let mut data = [0u8; MAX_FRAGMENT_BYTES];
            data[..chunk.len()].copy_from_slice(chunk);
            GPS_RTCM_DATA_DATA {
                flags: 0x01 | ((frag_idx as u8 & 0x03) << 1) | (seq_id << 3),
                len: chunk.len() as u8,
                data,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_fragment_under_and_equal_180() {
        let mut seq = 5;
        let frame: Vec<u8> = (0..100).map(|i| i as u8).collect();
        let msgs = rtcm_to_mavlink(&frame, &mut seq);
        assert_eq!(msgs.len(), 1);
        assert_eq!(seq, 6);
        assert_eq!(msgs[0].flags, 5 << 3);
        assert_eq!(msgs[0].len, 100);
        assert_eq!(&msgs[0].data[..100], &frame[..]);
        assert!(msgs[0].data[100..].iter().all(|&b| b == 0));

        let exact_180 = vec![0xAA; 180];
        let msgs2 = rtcm_to_mavlink(&exact_180, &mut seq);
        assert_eq!(msgs2.len(), 1);
        assert_eq!(seq, 7);
        assert_eq!(msgs2[0].flags, 6 << 3);
        assert_eq!(msgs2[0].len, 180);
    }

    #[test]
    fn two_fragments() {
        let mut seq = 3;
        let frame: Vec<u8> = (0..250).map(|i| (i % 251) as u8).collect();
        let msgs = rtcm_to_mavlink(&frame, &mut seq);
        assert_eq!(msgs.len(), 2);
        assert_eq!(seq, 4);

        assert_eq!(msgs[0].flags, 0x01 | (3 << 3));
        assert_eq!(msgs[0].len, 180);
        assert_eq!(&msgs[0].data[..180], &frame[..180]);

        assert_eq!(msgs[1].flags, 0x01 | (1 << 1) | (3 << 3));
        assert_eq!(msgs[1].len, 70);
        assert_eq!(&msgs[1].data[..70], &frame[180..]);
        assert!(msgs[1].data[70..].iter().all(|&b| b == 0));
    }

    #[test]
    fn four_fragments_max_size() {
        let mut seq = 12;
        let frame = vec![0x7E; 719];
        let msgs = rtcm_to_mavlink(&frame, &mut seq);
        assert_eq!(msgs.len(), 4);
        assert_eq!(seq, 13);
        for (idx, msg) in msgs.iter().enumerate() {
            assert_eq!(msg.len, if idx == 3 { 179 } else { 180 });
            assert_eq!(msg.flags, 0x01 | ((idx as u8) << 1) | (12 << 3));
        }
    }

    #[test]
    fn whole_fragments_get_trailing_empty_fragment() {
        let mut seq = 2;
        let frame = vec![0x55; 360];
        let msgs = rtcm_to_mavlink(&frame, &mut seq);
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0].len, 180);
        assert_eq!(msgs[1].len, 180);
        assert_eq!(msgs[2].len, 0);
        assert_eq!(msgs[2].flags, 0x01 | (2 << 1) | (2 << 3));
    }

    #[test]
    fn over_719_bytes_and_empty_are_dropped() {
        let mut seq = 9;
        assert!(rtcm_to_mavlink(&[], &mut seq).is_empty());
        assert_eq!(seq, 9);

        let too_big = vec![0x11; 720];
        assert!(rtcm_to_mavlink(&too_big, &mut seq).is_empty());
        assert_eq!(seq, 9);
    }

    #[test]
    fn sequence_wraps_at_32() {
        let mut seq = 31;
        let frame = vec![0x42; 10];
        let m1 = rtcm_to_mavlink(&frame, &mut seq);
        assert_eq!(m1[0].flags, 31 << 3);
        assert_eq!(seq, 0);

        let m2 = rtcm_to_mavlink(&frame, &mut seq);
        assert_eq!(m2[0].flags, 0);
        assert_eq!(seq, 1);
    }
}
