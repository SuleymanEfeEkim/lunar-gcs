//! Chunk assembly and gap detection for MAVLink DataFlash log downloads.

/// Assembles 90-byte chunks of a DataFlash log file and detects missing gaps.
#[derive(Debug, Clone)]
pub struct ChunkAssembler {
    total_size: usize,
    data: Vec<u8>,
    // Sorted, non-overlapping intervals: [start, end)
    received_ranges: Vec<(usize, usize)>,
    received_bytes: usize,
}

impl ChunkAssembler {
    pub fn new(total_size: usize) -> Self {
        Self {
            total_size,
            data: vec![0u8; total_size],
            received_ranges: Vec::new(),
            received_bytes: 0,
        }
    }

    pub fn total_size(&self) -> usize {
        self.total_size
    }

    pub fn received_bytes(&self) -> usize {
        self.received_bytes
    }

    pub fn pct(&self) -> f32 {
        if self.total_size == 0 {
            100.0
        } else {
            ((self.received_bytes as f64 / self.total_size as f64) * 100.0) as f32
        }
    }

    pub fn is_complete(&self) -> bool {
        self.received_bytes >= self.total_size
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Add a received chunk at `offset`. Chunks can arrive out of order,
    /// be duplicate, or overlap.
    pub fn add_chunk(&mut self, offset: usize, bytes: &[u8]) {
        if offset >= self.total_size || bytes.is_empty() {
            return;
        }
        let end = (offset + bytes.len()).min(self.total_size);
        let valid_len = end - offset;

        // Copy bytes into buffer
        self.data[offset..end].copy_from_slice(&bytes[..valid_len]);

        // Merge range [offset, end) into received_ranges
        self.insert_range((offset, end));
    }

    fn insert_range(&mut self, (mut start, mut end): (usize, usize)) {
        let mut new_ranges = Vec::new();
        let mut inserted = false;

        for &(r_start, r_end) in &self.received_ranges {
            if end < r_start {
                if !inserted {
                    new_ranges.push((start, end));
                    inserted = true;
                }
                new_ranges.push((r_start, r_end));
            } else if start > r_end {
                new_ranges.push((r_start, r_end));
            } else {
                // Overlapping or adjacent, merge
                start = start.min(r_start);
                end = end.max(r_end);
            }
        }
        if !inserted {
            new_ranges.push((start, end));
        }

        self.received_ranges = new_ranges;
        self.received_bytes = self.received_ranges.iter().map(|(s, e)| e - s).sum();
    }

    /// Compute missing gaps that need to be re-requested via LOG_REQUEST_DATA.
    /// Returns a list of `(offset, count)` tuples.
    pub fn missing_gaps(&self) -> Vec<(u32, u32)> {
        let mut gaps = Vec::new();
        let mut current_offset = 0;

        for &(r_start, r_end) in &self.received_ranges {
            if r_start > current_offset {
                gaps.push((current_offset as u32, (r_start - current_offset) as u32));
            }
            current_offset = current_offset.max(r_end);
        }

        if current_offset < self.total_size {
            gaps.push((
                current_offset as u32,
                (self.total_size - current_offset) as u32,
            ));
        }

        gaps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chunk_assembly_in_order() {
        let mut asm = ChunkAssembler::new(180);
        assert_eq!(asm.received_bytes(), 0);
        assert!(!asm.is_complete());
        assert_eq!(asm.missing_gaps(), vec![(0, 180)]);

        let chunk1 = [1u8; 90];
        let chunk2 = [2u8; 90];

        asm.add_chunk(0, &chunk1);
        assert_eq!(asm.received_bytes(), 90);
        assert_eq!(asm.pct(), 50.0);
        assert_eq!(asm.missing_gaps(), vec![(90, 90)]);

        asm.add_chunk(90, &chunk2);
        assert_eq!(asm.received_bytes(), 180);
        assert_eq!(asm.pct(), 100.0);
        assert!(asm.is_complete());
        assert!(asm.missing_gaps().is_empty());
        assert_eq!(&asm.data()[0..90], &chunk1);
        assert_eq!(&asm.data()[90..180], &chunk2);
    }

    #[test]
    fn test_chunk_assembly_out_of_order_and_gaps() {
        let mut asm = ChunkAssembler::new(270);

        // Receive chunk 0 (0..90) and chunk 2 (180..270), missing chunk 1 (90..180)
        let chunk0 = vec![10u8; 90];
        let chunk2 = vec![30u8; 90];

        asm.add_chunk(0, &chunk0);
        asm.add_chunk(180, &chunk2);

        assert_eq!(asm.received_bytes(), 180);
        assert!(!asm.is_complete());
        assert_eq!(asm.missing_gaps(), vec![(90, 90)]);

        // Duplicate of chunk 0 should not double count or corrupt
        asm.add_chunk(0, &chunk0);
        assert_eq!(asm.received_bytes(), 180);
        assert_eq!(asm.missing_gaps(), vec![(90, 90)]);

        // Now missing chunk arrives
        let chunk1 = vec![20u8; 90];
        asm.add_chunk(90, &chunk1);

        assert_eq!(asm.received_bytes(), 270);
        assert!(asm.is_complete());
        assert!(asm.missing_gaps().is_empty());
        assert_eq!(&asm.data()[0..90], &chunk0[..]);
        assert_eq!(&asm.data()[90..180], &chunk1[..]);
        assert_eq!(&asm.data()[180..270], &chunk2[..]);
    }

    #[test]
    fn test_chunk_assembly_overlapping_chunks() {
        let mut asm = ChunkAssembler::new(100);
        let b1 = [1u8; 50];
        let b2 = [2u8; 60];

        asm.add_chunk(0, &b1); // 0..50
        assert_eq!(asm.received_bytes(), 50);

        asm.add_chunk(40, &b2); // 40..100 (overlaps by 10)
        assert_eq!(asm.received_bytes(), 100);
        assert!(asm.is_complete());
        assert!(asm.missing_gaps().is_empty());
    }

    #[test]
    fn test_chunk_assembly_out_of_bounds_clipped() {
        let mut asm = ChunkAssembler::new(50);
        let b = [9u8; 90];
        asm.add_chunk(30, &b); // only 30..50 should be stored
        assert_eq!(asm.received_bytes(), 20);
        assert_eq!(asm.missing_gaps(), vec![(0, 30)]);
    }
}
