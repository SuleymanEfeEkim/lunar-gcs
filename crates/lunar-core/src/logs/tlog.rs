//! Standard MAVLink `.tlog` telemetry log writer and reader.
//!
//! Format: plain concatenation of records with no file header.
//! Each record is an 8-byte big-endian `u64` (Unix time in microseconds)
//! followed by one complete MAVLink v1 or v2 packet as on the wire.

use std::fmt;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mavlink::dialects::ardupilotmega::MavMessage;
use mavlink::{MAVLinkMessageRaw, MavHeader, MavlinkReader, MavlinkVersion, Message};

use crate::lang::{describe_io_error, pick};
use crate::link::encode_v2;

const CHANNEL_CAPACITY: usize = 2048;
const FLUSH_INTERVAL: Duration = Duration::from_secs(1);

/// Errors returned when creating or writing a `.tlog` telemetry file.
#[derive(Debug)]
pub enum TlogError {
    Io(std::io::Error),
    ThreadSpawn(std::io::Error),
}

impl fmt::Display for TlogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => {
                let desc = describe_io_error(err);
                write!(
                    f,
                    "{}: {desc}",
                    pick(
                        "Telemetri kaydı dosyası açılamadı",
                        "Could not open telemetry log file"
                    )
                )
            }
            Self::ThreadSpawn(err) => {
                let desc = describe_io_error(err);
                write!(
                    f,
                    "{}: {desc}",
                    pick(
                        "Telemetri kayıt iş parçacığı başlatılamadı",
                        "Could not start telemetry log writer thread"
                    )
                )
            }
        }
    }
}

impl std::error::Error for TlogError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) | Self::ThreadSpawn(e) => Some(e),
        }
    }
}

impl From<std::io::Error> for TlogError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

struct TlogRecord {
    t_us: u64,
    packet: Vec<u8>,
}

struct TlogSinkInner {
    tx: Mutex<Option<mpsc::SyncSender<TlogRecord>>>,
    path: PathBuf,
    dropped: AtomicU64,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for TlogSinkInner {
    fn drop(&mut self) {
        if let Ok(mut tx_guard) = self.tx.lock() {
            let _ = tx_guard.take();
        }
        if let Ok(mut join_guard) = self.join.lock()
            && let Some(handle) = join_guard.take()
        {
            let _ = handle.join();
        }
    }
}

/// Non-blocking background `.tlog` writer.
///
/// Cheap to clone. [`TlogSink::record`] never blocks; on channel overflow it drops the
/// packet and increments [`TlogSink::dropped`]. When all clones are dropped, the writer
/// thread drains remaining queued records, flushes, and exits cleanly.
#[derive(Clone)]
pub struct TlogSink {
    inner: Arc<TlogSinkInner>,
}

impl fmt::Debug for TlogSink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TlogSink")
            .field("path", &self.inner.path)
            .field("dropped", &self.dropped())
            .finish()
    }
}

impl TlogSink {
    /// Creates parent directories, opens `path` for writing, and starts the background writer thread.
    pub fn create(path: &Path) -> Result<Self, TlogError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        let file = File::create(path)?;
        let (tx, rx) = mpsc::sync_channel::<TlogRecord>(CHANNEL_CAPACITY);

        let thread_path = path.to_path_buf();
        let handle = std::thread::Builder::new()
            .name("lunar-tlog-writer".to_string())
            .spawn(move || writer_loop(file, rx, &thread_path))
            .map_err(TlogError::ThreadSpawn)?;

        Ok(Self {
            inner: Arc::new(TlogSinkInner {
                tx: Mutex::new(Some(tx)),
                path: path.to_path_buf(),
                dropped: AtomicU64::new(0),
                join: Mutex::new(Some(handle)),
            }),
        })
    }

    /// Timestamps `msg` with the current wall-clock Unix time (microseconds) and queues it
    /// as a MAVLink v2 packet. Never blocks.
    pub fn record(&self, header: MavHeader, msg: &MavMessage) {
        let t_us = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
            .unwrap_or(0);

        let Ok(packet) = encode_v2(header, msg) else {
            self.inner.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };

        let send_res = match self.inner.tx.lock() {
            Ok(guard) => match guard.as_ref() {
                Some(tx) => tx.try_send(TlogRecord { t_us, packet }),
                None => Err(mpsc::TrySendError::Disconnected(TlogRecord {
                    t_us,
                    packet: Vec::new(),
                })),
            },
            Err(_) => {
                self.inner.dropped.fetch_add(1, Ordering::Relaxed);
                return;
            }
        };

        if send_res.is_err() {
            self.inner.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Path of the `.tlog` file being written.
    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    /// Total number of packets dropped due to backpressure or encoding failure.
    pub fn dropped(&self) -> u64 {
        self.inner.dropped.load(Ordering::Relaxed)
    }
}

fn writer_loop(file: File, rx: mpsc::Receiver<TlogRecord>, path: &Path) {
    let mut writer = BufWriter::new(file);
    let mut last_flush = Instant::now();
    let mut write_failed = false;

    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(rec) => {
                if !write_failed && let Err(err) = write_record(&mut writer, rec.t_us, &rec.packet)
                {
                    tracing::warn!(%err, path = %path.display(), "failed writing tlog record");
                    write_failed = true;
                }
                if !write_failed && last_flush.elapsed() >= FLUSH_INTERVAL {
                    if let Err(err) = writer.flush() {
                        tracing::warn!(%err, path = %path.display(), "failed flushing tlog file");
                        write_failed = true;
                    }
                    last_flush = Instant::now();
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if !write_failed && last_flush.elapsed() >= FLUSH_INTERVAL {
                    if let Err(err) = writer.flush() {
                        tracing::warn!(%err, path = %path.display(), "failed flushing tlog file");
                        write_failed = true;
                    }
                    last_flush = Instant::now();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if !write_failed {
                    let _ = writer.flush();
                }
                break;
            }
        }
    }
}

fn write_record(writer: &mut BufWriter<File>, t_us: u64, packet: &[u8]) -> std::io::Result<()> {
    writer.write_all(&t_us.to_be_bytes())?;
    writer.write_all(packet)?;
    Ok(())
}

/// One decoded record from a `.tlog` file.
#[derive(Debug, Clone)]
pub struct TlogEntry {
    pub t_us: u64,
    pub header: MavHeader,
    pub msg: MavMessage,
}

/// Computes the expected wire byte length of a MAVLink v1 or v2 packet starting at `pkt[0]`,
/// if `pkt` has enough header bytes to determine its length.
fn expected_packet_len(pkt: &[u8]) -> Option<usize> {
    let stx = *pkt.first()?;
    match stx {
        // MAVLink v1: STX(1) + len(1) + seq(1) + sys(1) + comp(1) + msgid(1) + payload(len) + crc(2)
        0xFE => {
            let payload_len = usize::from(*pkt.get(1)?);
            Some(8 + payload_len)
        }
        // MAVLink v2: STX(1) + len(1) + incompat(1) + compat(1) + seq(1) + sys(1) + comp(1)
        // + msgid(3) + payload(len) + crc(2) [+ sig(13) if incompat & 0x01]
        0xFD => {
            let payload_len = usize::from(*pkt.get(1)?);
            let incompat = *pkt.get(2)?;
            let sig_len = if incompat & 0x01 != 0 { 13 } else { 0 };
            Some(12 + payload_len + sig_len)
        }
        _ => None,
    }
}

/// Parses a `.tlog` byte buffer into [`TlogEntry`] records.
///
/// Robust against corrupted byte runs, unknown/undecodable packets, and truncated trailing
/// records; never panics.
pub fn read_tlog(bytes: &[u8]) -> Result<Vec<TlogEntry>, TlogError> {
    let mut out = Vec::new();
    let mut pos: usize = 0;

    // Minimum record = 8-byte timestamp + 8-byte MAVLink v1 packet (0 payload).
    while pos + 16 <= bytes.len() {
        let pkt_slice = &bytes[pos + 8..];
        let Some(pkt_len) = expected_packet_len(pkt_slice) else {
            pos += 1;
            continue;
        };

        if pkt_len > pkt_slice.len() {
            pos += 1;
            continue;
        }

        let candidate = &pkt_slice[..pkt_len];
        let mut reader = MavlinkReader::new(candidate);
        let Ok(raw) = reader.read_any_raw_message::<MavMessage>() else {
            pos += 1;
            continue;
        };

        let actual_len = match &raw {
            MAVLinkMessageRaw::V1(m) => m.raw_bytes().len(),
            MAVLinkMessageRaw::V2(m) => m.raw_bytes().len(),
        };
        if actual_len != pkt_len {
            pos += 1;
            continue;
        }

        let ts_bytes: [u8; 8] = match bytes[pos..pos + 8].try_into() {
            Ok(b) => b,
            Err(_) => {
                pos += 1;
                continue;
            }
        };
        let t_us = u64::from_be_bytes(ts_bytes);

        let version = match &raw {
            MAVLinkMessageRaw::V1(_) => MavlinkVersion::V1,
            MAVLinkMessageRaw::V2(_) => MavlinkVersion::V2,
        };
        let header = MavHeader {
            system_id: raw.system_id(),
            component_id: raw.component_id(),
            sequence: raw.sequence(),
        };

        if let Ok(msg) = MavMessage::parse(version, raw.message_id(), raw.payload()) {
            out.push(TlogEntry { t_us, header, msg });
        }

        pos += 8 + pkt_len;
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::dialects::ardupilotmega::{
        ATTITUDE_DATA, GLOBAL_POSITION_INT_DATA, HEARTBEAT_DATA, MavAutopilot, MavModeFlag,
        MavState, MavType,
    };

    fn sample_hb(custom_mode: u32) -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    fn sample_att(roll: f32) -> MavMessage {
        MavMessage::ATTITUDE(ATTITUDE_DATA {
            time_boot_ms: 100,
            roll,
            pitch: 0.1,
            yaw: 0.2,
            rollspeed: 0.0,
            pitchspeed: 0.0,
            yawspeed: 0.0,
        })
    }

    fn sample_gpi(lat: i32, lon: i32) -> MavMessage {
        MavMessage::GLOBAL_POSITION_INT(GLOBAL_POSITION_INT_DATA {
            time_boot_ms: 200,
            lat,
            lon,
            alt: 50_000,
            relative_alt: 12_000,
            vx: 100,
            vy: 0,
            vz: 0,
            hdg: 9000,
        })
    }

    #[test]
    fn sink_write_drop_and_read_tlog_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("flight.tlog");
        let sink = TlogSink::create(&path).unwrap();
        assert_eq!(sink.path(), path);

        let h1 = MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 10,
        };
        let h2 = MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 11,
        };
        let h3 = MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 12,
        };

        sink.record(h1, &sample_hb(4));
        sink.record(h2, &sample_att(0.25));
        sink.record(h3, &sample_gpi(390_000_000, 350_000_000));
        assert_eq!(sink.dropped(), 0);

        drop(sink);

        let bytes = std::fs::read(&path).unwrap();
        let entries = read_tlog(&bytes).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].header, h1);
        assert_eq!(entries[1].header, h2);
        assert_eq!(entries[2].header, h3);
        assert!(entries[0].t_us <= entries[1].t_us && entries[1].t_us <= entries[2].t_us);
        assert!(matches!(
            entries[0].msg,
            MavMessage::HEARTBEAT(ref hb) if hb.custom_mode == 4
        ));
        assert!(matches!(
            entries[1].msg,
            MavMessage::ATTITUDE(ref a) if (a.roll - 0.25).abs() < 1e-6
        ));
        assert!(matches!(
            entries[2].msg,
            MavMessage::GLOBAL_POSITION_INT(ref g) if g.lat == 390_000_000 && g.lon == 350_000_000
        ));
    }

    #[test]
    fn skips_junk_between_records_and_ignores_truncated_tail() {
        let mut buf = Vec::new();
        let h = |seq| MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: seq,
        };

        let p1 = encode_v2(h(1), &sample_hb(0)).unwrap();
        let p2 = encode_v2(h(2), &sample_hb(5)).unwrap();
        let p3 = encode_v2(h(3), &sample_att(0.5)).unwrap();

        // Record 1
        buf.extend_from_slice(&1_700_000_000_000_000u64.to_be_bytes());
        buf.extend_from_slice(&p1);

        // Junk bytes (including fake STX)
        buf.extend_from_slice(&[0x00, 0xAA, 0xFD, 0x10, 0xFE, 0x05, 0x99]);

        // Record 2
        buf.extend_from_slice(&1_700_000_001_000_000u64.to_be_bytes());
        buf.extend_from_slice(&p2);

        // Truncated Record 3
        buf.extend_from_slice(&1_700_000_002_000_000u64.to_be_bytes());
        buf.extend_from_slice(&p3[..p3.len() - 3]);

        let entries = read_tlog(&buf).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].t_us, 1_700_000_000_000_000);
        assert_eq!(entries[1].t_us, 1_700_000_001_000_000);
        assert!(matches!(
            entries[0].msg,
            MavMessage::HEARTBEAT(ref hb) if hb.custom_mode == 0
        ));
        assert!(matches!(
            entries[1].msg,
            MavMessage::HEARTBEAT(ref hb) if hb.custom_mode == 5
        ));
    }

    #[test]
    fn random_bytes_never_panic() {
        let mut state: u64 = 0x1234_5678_9ABC_DEF0;
        let mut noise = vec![0u8; 4096];
        for b in &mut noise {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            *b = (state >> 24) as u8;
        }
        let res = read_tlog(&noise);
        assert!(res.is_ok());
        assert!(read_tlog(&[]).unwrap().is_empty());
        assert!(read_tlog(&[0xFD; 10]).unwrap().is_empty());
    }

    #[test]
    fn tlog_error_displays_in_both_languages() {
        let io_err = TlogError::Io(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "denied",
        ));
        let tr = crate::lang::with_language(false, || io_err.to_string());
        let en = crate::lang::with_language(true, || io_err.to_string());
        assert!(tr.contains("Telemetri kaydı"), "{tr}");
        assert!(en.contains("telemetry log"), "{en}");
    }
}
