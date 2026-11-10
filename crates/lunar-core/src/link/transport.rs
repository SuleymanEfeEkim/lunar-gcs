use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mavlink::{AsyncMavlinkReader, MavHeader};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::codec::{self, GCS_COMPONENT_ID, GCS_SYSTEM_ID};
use super::{Frame, LinkConfig, LinkError, LinkStats, MavMessage, StatsTracker};

const TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const CHANNEL_DEPTH: usize = 1024;
const MAX_DATAGRAM: usize = 65_536;

type SharedStats = Arc<Mutex<StatsTracker>>;

fn with_stats<T>(stats: &SharedStats, f: impl FnOnce(&mut StatsTracker) -> T) -> T {
    // A poisoned lock only means another task panicked mid-update; the counters are still usable.
    let mut guard = stats
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f(&mut guard)
}

/// An open MAVLink transport. Dropping it stops its background tasks.
#[derive(Debug)]
pub struct Link {
    config: LinkConfig,
    local_addr: Option<SocketAddr>,
    incoming: mpsc::Receiver<Frame>,
    sender: LinkSender,
    stats: SharedStats,
    tasks: Vec<JoinHandle<()>>,
}

/// Cheap, cloneable handle for sending messages as the GCS (sysid 255 / compid 190).
/// All clones share one sequence counter, as MAVLink requires per sender.
#[derive(Debug, Clone)]
pub struct LinkSender {
    outgoing: mpsc::Sender<Vec<u8>>,
    sequence: Arc<AtomicU8>,
}

impl LinkSender {
    pub async fn send(&self, message: &MavMessage) -> Result<(), LinkError> {
        let header = MavHeader {
            system_id: u32::from(GCS_SYSTEM_ID),
            component_id: GCS_COMPONENT_ID,
            sequence: self.sequence.fetch_add(1, Ordering::Relaxed),
        };
        let bytes = codec::encode_v2(header, message)?;
        self.outgoing
            .send(bytes)
            .await
            .map_err(|_| LinkError::Closed)
    }
}

impl Link {
    pub async fn open(config: LinkConfig) -> Result<Self, LinkError> {
        let stats: SharedStats = Arc::new(Mutex::new(StatsTracker::new()));
        let (in_tx, incoming) = mpsc::channel(CHANNEL_DEPTH);
        let (outgoing, out_rx) = mpsc::channel(CHANNEL_DEPTH);

        let (local_addr, tasks) = match &config {
            LinkConfig::Udp { bind } => {
                let socket = Arc::new(UdpSocket::bind(bind).await?);
                let local = socket.local_addr()?;
                (
                    Some(local),
                    spawn_udp(socket, None, in_tx, out_rx, stats.clone()),
                )
            }
            LinkConfig::UdpClient { remote } => {
                let bind: SocketAddr = if remote.is_ipv4() {
                    SocketAddr::from(([0, 0, 0, 0], 0))
                } else {
                    SocketAddr::from(([0u16; 8], 0))
                };
                let socket = Arc::new(UdpSocket::bind(bind).await?);
                let local = socket.local_addr()?;
                (
                    Some(local),
                    spawn_udp(socket, Some(*remote), in_tx, out_rx, stats.clone()),
                )
            }
            LinkConfig::Tcp { remote } => {
                let stream = tokio::time::timeout(TCP_CONNECT_TIMEOUT, TcpStream::connect(remote))
                    .await
                    .map_err(|_| LinkError::ConnectTimeout(remote.to_string()))??;
                stream.set_nodelay(true)?;
                let local = stream.local_addr()?;
                (
                    Some(local),
                    spawn_stream(stream, in_tx, out_rx, stats.clone()),
                )
            }
            LinkConfig::Serial { port, baud } => {
                use tokio_serial::SerialPortBuilderExt;
                let stream = tokio_serial::new(port, *baud)
                    .open_native_async()
                    .map_err(|e| LinkError::Serial(format!("{port}: {e}")))?;
                (None, spawn_stream(stream, in_tx, out_rx, stats.clone()))
            }
        };

        tracing::info!(link = %config, ?local_addr, "link opened");
        Ok(Self {
            config,
            local_addr,
            incoming,
            sender: LinkSender {
                outgoing,
                sequence: Arc::new(AtomicU8::new(0)),
            },
            stats,
            tasks,
        })
    }

    pub fn config(&self) -> &LinkConfig {
        &self.config
    }

    /// Bound local address (useful when binding to port 0 in tests).
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.local_addr
    }

    /// Next decoded frame. `None` once the transport has closed (e.g. TCP peer gone).
    pub async fn recv(&mut self) -> Option<Frame> {
        self.incoming.recv().await
    }

    pub fn sender(&self) -> LinkSender {
        self.sender.clone()
    }

    pub fn stats(&self) -> LinkStats {
        with_stats(&self.stats, |s| s.snapshot(Instant::now()))
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

fn spawn_udp(
    socket: Arc<UdpSocket>,
    fixed_peer: Option<SocketAddr>,
    in_tx: mpsc::Sender<Frame>,
    mut out_rx: mpsc::Receiver<Vec<u8>>,
    stats: SharedStats,
) -> Vec<JoinHandle<()>> {
    // In listen mode replies go to whoever spoke last (same behaviour as other GCSs).
    let peer = Arc::new(Mutex::new(fixed_peer));

    let reader = {
        let socket = socket.clone();
        let peer = peer.clone();
        let stats = stats.clone();
        tokio::spawn(async move {
            let mut buf = vec![0u8; MAX_DATAGRAM];
            loop {
                let (len, from) = match socket.recv_from(&mut buf).await {
                    Ok(v) => v,
                    Err(err) => {
                        // Windows reports ICMP "port unreachable" as a recv error on UDP; keep going.
                        tracing::debug!(%err, "udp recv error");
                        continue;
                    }
                };
                if fixed_peer.is_none() {
                    let mut p = peer
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if *p != Some(from) {
                        tracing::info!(%from, "udp peer");
                        *p = Some(from);
                    }
                }
                let now = Instant::now();
                let packets = codec::decode_datagram(&buf[..len], now);
                // Spread the datagram size over its packets for the byte counter.
                let per_packet = len / packets.len().max(1);
                for (header, frame) in packets {
                    with_stats(&stats, |s| {
                        s.on_rx(
                            header.system_id,
                            header.component_id,
                            header.sequence,
                            per_packet,
                            now,
                        );
                    });
                    if let Some(frame) = frame
                        && in_tx.send(frame).await.is_err()
                    {
                        return;
                    }
                }
            }
        })
    };

    let writer = tokio::spawn(async move {
        while let Some(bytes) = out_rx.recv().await {
            let target = *peer
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(target) = target else {
                tracing::trace!("no udp peer yet, dropping outgoing packet");
                continue;
            };
            match socket.send_to(&bytes, target).await {
                Ok(n) => with_stats(&stats, |s| s.on_tx(n)),
                Err(err) => tracing::debug!(%err, %target, "udp send failed"),
            }
        }
    });

    vec![reader, writer]
}

/// Byte-stream transports (TCP, serial): one reader task, one writer task.
fn spawn_stream<S>(
    stream: S,
    in_tx: mpsc::Sender<Frame>,
    mut out_rx: mpsc::Receiver<Vec<u8>>,
    stats: SharedStats,
) -> Vec<JoinHandle<()>>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (read_half, mut write_half) = tokio::io::split(stream);

    let reader = {
        let stats = stats.clone();
        tokio::spawn(async move {
            let mut reader = AsyncMavlinkReader::new(read_half);
            loop {
                match reader.read_any_raw_message::<MavMessage>().await {
                    Ok(raw) => {
                        let now = Instant::now();
                        with_stats(&stats, |s| {
                            s.on_rx(
                                raw.system_id(),
                                raw.component_id(),
                                raw.sequence(),
                                codec::raw_len(&raw),
                                now,
                            );
                        });
                        if let Some(frame) = codec::frame_from_raw(&raw, now)
                            && in_tx.send(frame).await.is_err()
                        {
                            return;
                        }
                    }
                    Err(mavlink::error::MessageReadError::Io(err)) => {
                        tracing::warn!(%err, "stream link closed");
                        return; // dropping in_tx makes Link::recv return None
                    }
                    Err(err) => tracing::debug!(%err, "stream parse error"),
                }
            }
        })
    };

    let writer = tokio::spawn(async move {
        while let Some(bytes) = out_rx.recv().await {
            if let Err(err) = write_half.write_all(&bytes).await {
                tracing::warn!(%err, "stream write failed");
                return;
            }
            with_stats(&stats, |s| s.on_tx(bytes.len()));
        }
    });

    vec![reader, writer]
}
