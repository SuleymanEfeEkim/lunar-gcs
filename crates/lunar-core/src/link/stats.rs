use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Snapshot of link health, computed only from real traffic (never estimated).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LinkStats {
    pub rx_packets: u64,
    pub tx_packets: u64,
    /// Packets missing according to per-(sysid, compid) sequence gaps.
    pub lost_packets: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    /// Bytes/s received over the last [`RATE_WINDOW`].
    pub rx_bytes_per_sec: f32,
    /// `lost / (received + lost)` in percent; 0 when nothing was received.
    pub loss_percent: f32,
    pub last_rx: Option<Instant>,
    /// Packets refused by the signing policy (included in `rx_packets`).
    pub rejected_unsigned: u64,
    pub rejected_bad_signature: u64,
    pub rejected_mavlink1: u64,
}

impl LinkStats {
    pub fn rejected_total(&self) -> u64 {
        self.rejected_unsigned + self.rejected_bad_signature + self.rejected_mavlink1
    }
}

/// Window for the byte-rate figure.
pub const RATE_WINDOW: Duration = Duration::from_secs(2);

/// Accumulates link statistics. Not thread-safe by itself; the link wraps it in a mutex.
#[derive(Debug, Default)]
pub struct StatsTracker {
    stats: LinkStats,
    last_seq: HashMap<(u32, u8), u8>,
    rx_window: VecDeque<(Instant, usize)>,
}

impl StatsTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one received packet. `bytes` is its size on the wire.
    pub fn on_rx(
        &mut self,
        system_id: u32,
        component_id: u8,
        sequence: u8,
        bytes: usize,
        now: Instant,
    ) {
        let s = &mut self.stats;
        s.rx_packets += 1;
        s.rx_bytes += bytes as u64;
        s.last_rx = Some(now);

        if let Some(prev) = self.last_seq.insert((system_id, component_id), sequence) {
            let gap = sequence.wrapping_sub(prev.wrapping_add(1));
            // gap == 255 means "same sequence again": a duplicate, not 255 lost packets.
            if gap != u8::MAX {
                s.lost_packets += u64::from(gap);
            }
        }

        self.rx_window.push_back((now, bytes));
        self.prune(now);
    }

    pub fn on_rejected(&mut self, reason: crate::security::RejectReason) {
        use crate::security::RejectReason;
        match reason {
            RejectReason::Unsigned => self.stats.rejected_unsigned += 1,
            RejectReason::BadSignature => self.stats.rejected_bad_signature += 1,
            RejectReason::MavlinkV1 => self.stats.rejected_mavlink1 += 1,
        }
    }

    pub fn on_tx(&mut self, bytes: usize) {
        self.stats.tx_packets += 1;
        self.stats.tx_bytes += bytes as u64;
    }

    /// Current figures. `now` drives the byte-rate window.
    pub fn snapshot(&mut self, now: Instant) -> LinkStats {
        self.prune(now);
        let mut s = self.stats;
        let window_bytes: usize = self.rx_window.iter().map(|(_, b)| *b).sum();
        s.rx_bytes_per_sec = window_bytes as f32 / RATE_WINDOW.as_secs_f32();
        let total = s.rx_packets + s.lost_packets;
        s.loss_percent = if total == 0 {
            0.0
        } else {
            s.lost_packets as f32 * 100.0 / total as f32
        };
        s
    }

    fn prune(&mut self, now: Instant) {
        while let Some(&(t, _)) = self.rx_window.front() {
            if now.saturating_duration_since(t) > RATE_WINDOW {
                self.rx_window.pop_front();
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(t: &mut StatsTracker, seqs: &[u8]) {
        let now = Instant::now();
        for &s in seqs {
            t.on_rx(1, 1, s, 20, now);
        }
    }

    #[test]
    fn consecutive_sequences_lose_nothing() {
        let mut t = StatsTracker::new();
        feed(&mut t, &[10, 11, 12, 13]);
        let s = t.snapshot(Instant::now());
        assert_eq!(s.rx_packets, 4);
        assert_eq!(s.lost_packets, 0);
        assert_eq!(s.loss_percent, 0.0);
    }

    #[test]
    fn gaps_are_counted() {
        let mut t = StatsTracker::new();
        feed(&mut t, &[1, 2, 5, 6, 10]); // missing 3,4 and 7,8,9
        assert_eq!(t.snapshot(Instant::now()).lost_packets, 5);
    }

    #[test]
    fn sequence_wraps_without_loss() {
        let mut t = StatsTracker::new();
        feed(&mut t, &[254, 255, 0, 1]);
        assert_eq!(t.snapshot(Instant::now()).lost_packets, 0);
    }

    #[test]
    fn duplicates_are_not_loss() {
        let mut t = StatsTracker::new();
        feed(&mut t, &[7, 7, 8]);
        assert_eq!(t.snapshot(Instant::now()).lost_packets, 0);
    }

    #[test]
    fn sources_are_tracked_separately() {
        let mut t = StatsTracker::new();
        let now = Instant::now();
        // Interleaved autopilot (1,1) and gimbal (1,154) streams with independent counters.
        t.on_rx(1, 1, 10, 10, now);
        t.on_rx(1, 154, 200, 10, now);
        t.on_rx(1, 1, 11, 10, now);
        t.on_rx(1, 154, 201, 10, now);
        assert_eq!(t.snapshot(now).lost_packets, 0);
    }

    #[test]
    fn loss_percent_and_byte_rate() {
        let mut t = StatsTracker::new();
        let now = Instant::now();
        t.on_rx(1, 1, 0, 100, now);
        t.on_rx(1, 1, 2, 100, now); // one lost
        let s = t.snapshot(now);
        assert!((s.loss_percent - 100.0 / 3.0).abs() < 0.01);
        assert!((s.rx_bytes_per_sec - 100.0).abs() < 0.01); // 200 B over a 2 s window
        let later = t.snapshot(now + RATE_WINDOW + Duration::from_millis(1));
        assert_eq!(later.rx_bytes_per_sec, 0.0);
        assert_eq!(later.rx_packets, 2);
    }
}
