use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mavlink::{AsyncMavlinkReader, MAVLinkMessageRaw, MavHeader};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::codec;
use super::{Incoming, LinkConfig, LinkError, LinkStats, MavMessage, RejectedFrame, StatsTracker};
use crate::identity::SourceIdentity;
use crate::security::{self, Signer};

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

/// Per-link options.
#[derive(Debug, Clone, Default)]
pub struct LinkOptions {
    /// `Some` ⇒ sign everything we send and reject anything not signed with this key.
    pub signer: Option<Signer>,
    /// MAVLink source identity (system ID, component ID, HEARTBEAT type). Defaults to GCS.
    pub source: SourceIdentity,
    /// Optional non-blocking tap receiving exact wire bytes for every incoming packet
    /// that passed the security check.
    pub raw_tap: Option<tokio::sync::broadcast::Sender<Arc<[u8]>>>,
}

/// An open MAVLink transport. Dropping it stops its background tasks.
#[derive(Debug)]
pub struct Link {
    config: LinkConfig,
    local_addr: Option<SocketAddr>,
    incoming: mpsc::Receiver<Incoming>,
    sender: LinkSender,
    stats: SharedStats,
    signing: bool,
    tasks: Vec<JoinHandle<()>>,
}

/// Cheap, cloneable handle for sending messages with the link's [`SourceIdentity`].
/// All clones share one sequence counter, as MAVLink requires per sender.
#[derive(Debug, Clone)]
pub struct LinkSender {
    outgoing: mpsc::Sender<Vec<u8>>,
    sequence: Arc<AtomicU8>,
    signer: Option<Signer>,
    source: SourceIdentity,
}

impl LinkSender {
    pub async fn send(&self, message: &MavMessage) -> Result<(), LinkError> {
        let header = MavHeader {
            system_id: u32::from(self.source.system_id),
            component_id: self.source.component_id,
            sequence: self.sequence.fetch_add(1, Ordering::Relaxed),
        };
        let bytes = match &self.signer {
            Some(signer) => codec::encode_v2_signed(header, message, signer)?,
            None => codec::encode_v2(header, message)?,
        };
        self.outgoing
            .send(bytes)
            .await
            .map_err(|_| LinkError::Closed)
    }

    /// Sends pre-encoded MAVLink wire bytes without modification.
    ///
    /// **Never re-signs and never rewrites sequence or system ID**: forwarded packets
    /// keep the client's original identity and signature, because re-signing would hand
    /// our signing key to anyone on the network.
    pub async fn send_raw(&self, bytes: Vec<u8>) -> Result<(), LinkError> {
        self.outgoing
            .send(bytes)
            .await
            .map_err(|_| LinkError::Closed)
    }

    /// Whether outgoing packets are signed.
    pub fn is_signing(&self) -> bool {
        self.signer.is_some()
    }

    /// Configured source identity for outgoing frames.
    pub fn source(&self) -> SourceIdentity {
        self.source
    }
}

/// Shared receive path: statistics, signing policy, decoding.
#[derive(Clone)]
struct RxContext {
    in_tx: mpsc::Sender<Incoming>,
    stats: SharedStats,
    signer: Option<Signer>,
    raw_tap: Option<tokio::sync::broadcast::Sender<Arc<[u8]>>>,
}

impl RxContext {
    /// Returns `false` when the consumer is gone and the reader should stop.
    async fn deliver(&self, raw: &MAVLinkMessageRaw, wire_len: usize, now: Instant) -> bool {
        with_stats(&self.stats, |s| {
            s.on_rx(
                raw.system_id(),
                raw.component_id(),
                raw.sequence(),
                wire_len,
                now,
            );
        });
        let item = match security::check(raw, self.signer.as_ref()) {
            Ok(signature) => {
                if let Some(tap) = &self.raw_tap
                    && tap.receiver_count() > 0
                {
                    let _ = tap.send(Arc::from(codec::raw_bytes(raw)));
                }
                match codec::frame_from_raw(raw, signature, now) {
                    Some(frame) => Incoming::Frame(Box::new(frame)),
                    None => return true, // unknown/malformed payload: counted, not delivered
                }
            }
            Err(reason) => {
                with_stats(&self.stats, |s| s.on_rejected(reason));
                Incoming::Rejected(RejectedFrame {
                    header: codec::header_of(raw),
                    message_id: raw.message_id(),
                    version: codec::version_of(raw),
                    reason,
                })
            }
        };
        self.in_tx.send(item).await.is_ok()
    }
}

impl Link {
    /// Open without signing.
    pub async fn open(config: LinkConfig) -> Result<Self, LinkError> {
        Self::open_with(config, LinkOptions::default()).await
    }

    pub async fn open_with(config: LinkConfig, options: LinkOptions) -> Result<Self, LinkError> {
        let stats: SharedStats = Arc::new(Mutex::new(StatsTracker::new()));
        let (in_tx, incoming) = mpsc::channel(CHANNEL_DEPTH);
        let (outgoing, out_rx) = mpsc::channel(CHANNEL_DEPTH);
        let rx = RxContext {
            in_tx,
            stats: stats.clone(),
            signer: options.signer.clone(),
            raw_tap: options.raw_tap,
        };

        let (local_addr, tasks) = match &config {
            LinkConfig::Udp { bind } => {
                let socket = Arc::new(UdpSocket::bind(bind).await?);
                let local = socket.local_addr()?;
                (
                    Some(local),
                    spawn_udp(socket, None, rx, out_rx, stats.clone()),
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
                    spawn_udp(socket, Some(*remote), rx, out_rx, stats.clone()),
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
                    spawn_stream(stream, rx, out_rx, stats.clone(), false),
                )
            }
            LinkConfig::Serial { port, baud } => {
                if let Some(provider) = super::external_serial::external_serial_provider() {
                    let ext_port = provider
                        .open(port, *baud)
                        .map_err(|e| LinkError::Serial(format!("{port}: {e}")))?;
                    let stream = super::external_serial::ExternalSerialStream::new(ext_port);
                    (None, spawn_stream(stream, rx, out_rx, stats.clone(), true))
                } else {
                    use tokio_serial::SerialPortBuilderExt;
                    let stream = tokio_serial::new(port, *baud)
                        .open_native_async()
                        .map_err(|e| LinkError::Serial(format!("{port}: {e}")))?;
                    (None, spawn_stream(stream, rx, out_rx, stats.clone(), true))
                }
            }
        };

        let signing = options.signer.is_some();
        tracing::info!(link = %config, ?local_addr, signing, key = ?options.signer, "link opened");
        Ok(Self {
            config,
            local_addr,
            incoming,
            sender: LinkSender {
                outgoing,
                sequence: Arc::new(AtomicU8::new(0)),
                signer: options.signer,
                source: options.source,
            },
            stats,
            signing,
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

    /// Whether this link enforces MAVLink 2 signing.
    pub fn is_signing(&self) -> bool {
        self.signing
    }

    /// Next accepted frame or rejected-packet report. `None` once the transport has closed.
    pub async fn recv(&mut self) -> Option<Incoming> {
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

/// A listen-mode UDP peer that has been silent this long no longer gets our packets.
const UDP_PEER_TTL: Duration = Duration::from_secs(10);
/// Upper bound on remembered UDP peers (oldest dropped first).
const UDP_MAX_PEERS: usize = 16;

/// Records that `from` just sent us a datagram.
fn note_udp_peer(peers: &mut Vec<(SocketAddr, Instant)>, from: SocketAddr, now: Instant) {
    if let Some(entry) = peers.iter_mut().find(|(a, _)| *a == from) {
        entry.1 = now;
        return;
    }
    tracing::info!(%from, "udp peer");
    peers.push((from, now));
    if peers.len() > UDP_MAX_PEERS {
        peers.sort_by_key(|(_, t)| std::cmp::Reverse(*t));
        peers.truncate(UDP_MAX_PEERS);
    }
}

/// Peers heard from within [`UDP_PEER_TTL`]. If all are stale, the most recent one is kept
/// so a quiet link still reaches its last vehicle.
fn live_udp_peers(peers: &[(SocketAddr, Instant)], now: Instant) -> Vec<SocketAddr> {
    let live: Vec<SocketAddr> = peers
        .iter()
        .filter(|(_, t)| now.saturating_duration_since(*t) < UDP_PEER_TTL)
        .map(|(a, _)| *a)
        .collect();
    if !live.is_empty() {
        return live;
    }
    peers
        .iter()
        .max_by_key(|(_, t)| *t)
        .map(|(a, _)| vec![*a])
        .unwrap_or_default()
}

fn spawn_udp(
    socket: Arc<UdpSocket>,
    fixed_peer: Option<SocketAddr>,
    rx: RxContext,
    mut out_rx: mpsc::Receiver<Vec<u8>>,
    stats: SharedStats,
) -> Vec<JoinHandle<()>> {
    // In listen mode replies go to every address heard from in the last UDP_PEER_TTL, like
    // MAVProxy and QGC: several vehicles (each its own UDP source) can share one port, and
    // MAVLink target ids pick the vehicle. Signing protects the vehicle; peer hijacking is
    // handled by foreign GCS detection.
    let peers: Arc<Mutex<Vec<(SocketAddr, Instant)>>> = Arc::new(Mutex::new(Vec::new()));

    let reader = {
        let socket = socket.clone();
        let peers = peers.clone();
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
                    let mut p = peers
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    note_udp_peer(&mut p, from, Instant::now());
                }
                let now = Instant::now();
                let packets = codec::raw_packets(&buf[..len]);
                // Spread the datagram size over its packets for the byte counter.
                let per_packet = len / packets.len().max(1);
                for raw in &packets {
                    if !rx.deliver(raw, per_packet, now).await {
                        return;
                    }
                }
            }
        })
    };

    let writer = tokio::spawn(async move {
        while let Some(bytes) = out_rx.recv().await {
            let targets: Vec<SocketAddr> = match fixed_peer {
                Some(p) => vec![p],
                None => live_udp_peers(
                    &peers
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                    Instant::now(),
                ),
            };
            if targets.is_empty() {
                tracing::trace!("no udp peer yet, dropping outgoing packet");
                continue;
            }
            for target in targets {
                match socket.send_to(&bytes, target).await {
                    Ok(n) => with_stats(&stats, |s| s.on_tx(n)),
                    Err(err) => tracing::debug!(%err, %target, "udp send failed"),
                }
            }
        }
    });

    vec![reader, writer]
}

/// Byte-stream transports (TCP, serial): one reader task, one writer task.
/// On Windows a USB serial (CDC) read can complete with 0 bytes when nothing is waiting
/// (mio-serial's COMMTIMEOUTS). For a serial port that is not end-of-file: wait briefly and
/// read again. A real unplug surfaces as an I/O error, which still closes the link.
pub struct ZeroReadRetry<R> {
    inner: R,
    enabled: bool,
    backoff: Option<std::pin::Pin<Box<tokio::time::Sleep>>>,
}

impl<R> ZeroReadRetry<R> {
    /// Wraps a serial stream so 0-byte reads wait and retry instead of looking like EOF
    /// (also needed by the firmware bootloader client, which uses `read_exact`).
    pub fn serial(inner: R) -> Self {
        Self {
            inner,
            enabled: true,
            backoff: None,
        }
    }
}

impl<R: AsyncWrite + Unpin> AsyncWrite for ZeroReadRetry<R> {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        std::pin::Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for ZeroReadRetry<R> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        use std::future::Future;
        use std::task::Poll;
        loop {
            if let Some(sleep) = self.backoff.as_mut() {
                match sleep.as_mut().poll(cx) {
                    Poll::Ready(()) => self.backoff = None,
                    Poll::Pending => return Poll::Pending,
                }
            }
            let before = buf.filled().len();
            match std::pin::Pin::new(&mut self.inner).poll_read(cx, buf) {
                Poll::Ready(Ok(())) => {
                    if !self.enabled || buf.filled().len() > before || buf.remaining() == 0 {
                        return Poll::Ready(Ok(()));
                    }
                    self.backoff = Some(Box::pin(tokio::time::sleep(Duration::from_millis(2))));
                }
                other => return other,
            }
        }
    }
}

fn spawn_stream<S>(
    stream: S,
    rx: RxContext,
    mut out_rx: mpsc::Receiver<Vec<u8>>,
    stats: SharedStats,
    retry_zero_reads: bool,
) -> Vec<JoinHandle<()>>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (read_half, mut write_half) = tokio::io::split(stream);

    let reader = tokio::spawn(async move {
        let mut reader = AsyncMavlinkReader::new(ZeroReadRetry {
            inner: read_half,
            enabled: retry_zero_reads,
            backoff: None,
        });
        loop {
            match reader.read_any_raw_message::<MavMessage>().await {
                Ok(raw) => {
                    if !rx.deliver(&raw, codec::raw_len(&raw), Instant::now()).await {
                        return;
                    }
                }
                Err(mavlink::error::MessageReadError::Io(err)) => {
                    tracing::warn!(%err, "stream link closed");
                    return; // dropping the sender makes Link::recv return None
                }
                Err(err) => tracing::debug!(%err, "stream parse error"),
            }
        }
    });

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

#[cfg(test)]
mod udp_peer_tests {
    use super::*;

    #[test]
    fn several_live_peers_all_receive() {
        let t0 = Instant::now();
        let a: SocketAddr = "127.0.0.1:5001".parse().unwrap();
        let b: SocketAddr = "127.0.0.1:5002".parse().unwrap();
        let mut peers = Vec::new();
        note_udp_peer(&mut peers, a, t0);
        note_udp_peer(&mut peers, b, t0);
        note_udp_peer(&mut peers, a, t0);
        assert_eq!(peers.len(), 2);
        let live = live_udp_peers(&peers, t0 + Duration::from_secs(1));
        assert!(live.contains(&a) && live.contains(&b));
    }

    #[test]
    fn stale_peer_dropped_but_last_one_kept() {
        let t0 = Instant::now();
        let a: SocketAddr = "127.0.0.1:5001".parse().unwrap();
        let b: SocketAddr = "127.0.0.1:5002".parse().unwrap();
        let mut peers = Vec::new();
        note_udp_peer(&mut peers, a, t0);
        note_udp_peer(&mut peers, b, t0 + Duration::from_secs(8));
        assert_eq!(
            live_udp_peers(&peers, t0 + Duration::from_secs(12)),
            vec![b]
        );
        assert_eq!(
            live_udp_peers(&peers, t0 + Duration::from_secs(60)),
            vec![b]
        );
    }

    #[test]
    fn peer_list_is_capped() {
        let t0 = Instant::now();
        let mut peers = Vec::new();
        for i in 0..40u16 {
            let addr: SocketAddr = format!("127.0.0.1:{}", 6000 + i).parse().unwrap();
            note_udp_peer(&mut peers, addr, t0 + Duration::from_millis(u64::from(i)));
        }
        assert_eq!(peers.len(), UDP_MAX_PEERS);
    }

    #[tokio::test]
    async fn raw_tap_receives_accepted_packets_and_skips_rejected() {
        use crate::security::{Signer, SigningKey};
        use mavlink::dialects::ardupilotmega::{
            HEARTBEAT_DATA, MavAutopilot, MavModeFlag, MavState, MavType,
        };

        let key = SigningKey::from_passphrase("tap-secret").unwrap();
        let wrong_key = SigningKey::from_passphrase("wrong-secret").unwrap();
        let link_signer = Signer::new(&key, 0);
        let peer_signer = Signer::new(&key, 1);
        let wrong_signer = Signer::new(&wrong_key, 2);

        let (tap_tx, mut tap_rx) = tokio::sync::broadcast::channel::<Arc<[u8]>>(16);
        let mut link = Link::open_with(
            LinkConfig::Udp {
                bind: "127.0.0.1:0".parse().unwrap(),
            },
            LinkOptions {
                signer: Some(link_signer),
                raw_tap: Some(tap_tx),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let link_addr = link.local_addr().unwrap();

        let peer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let hb = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 4,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::empty(),
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        });
        let header = MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 9,
        };

        let unsigned_bytes = codec::encode_v2(header, &hb).unwrap();
        let accepted_bytes = codec::encode_v2_signed(
            MavHeader {
                sequence: 10,
                ..header
            },
            &hb,
            &peer_signer,
        )
        .unwrap();
        let bad_sig_bytes = codec::encode_v2_signed(
            MavHeader {
                sequence: 11,
                ..header
            },
            &hb,
            &wrong_signer,
        )
        .unwrap();

        peer.send_to(&unsigned_bytes, link_addr).await.unwrap();
        peer.send_to(&accepted_bytes, link_addr).await.unwrap();
        peer.send_to(&bad_sig_bytes, link_addr).await.unwrap();

        assert!(matches!(link.recv().await, Some(Incoming::Rejected(_))));
        assert!(matches!(link.recv().await, Some(Incoming::Frame(_))));
        assert!(matches!(link.recv().await, Some(Incoming::Rejected(_))));

        let tapped = tap_rx.try_recv().expect("accepted packet should be tapped");
        assert_eq!(tapped.as_ref(), accepted_bytes.as_slice());
        assert!(
            tap_rx.try_recv().is_err(),
            "rejected packets must not reach raw_tap"
        );
    }

    #[tokio::test]
    async fn send_raw_bytes_arrive_unchanged_on_udp_peer() {
        use crate::security::{Signer, SigningKey};
        use mavlink::dialects::ardupilotmega::{
            HEARTBEAT_DATA, MavAutopilot, MavModeFlag, MavState, MavType,
        };

        let peer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let peer_addr = peer.local_addr().unwrap();

        let key = SigningKey::from_passphrase("link-own-key").unwrap();
        let link = Link::open_with(
            LinkConfig::UdpClient { remote: peer_addr },
            LinkOptions {
                signer: Some(Signer::new(&key, 0)),
                source: SourceIdentity::gcs(),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        // Craft an unsigned packet from a different GCS sysid (254) and sequence (77).
        let raw_bytes = codec::encode_v2(
            MavHeader {
                system_id: 254,
                component_id: 190,
                sequence: 77,
            },
            &MavMessage::HEARTBEAT(HEARTBEAT_DATA {
                custom_mode: 0,
                mavtype: MavType::MAV_TYPE_GCS,
                autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
                base_mode: MavModeFlag::empty(),
                system_status: MavState::MAV_STATE_ACTIVE,
                mavlink_version: 3,
            }),
        )
        .unwrap();

        link.sender().send_raw(raw_bytes.clone()).await.unwrap();

        let mut buf = [0u8; 512];
        let (len, _) = tokio::time::timeout(Duration::from_secs(2), peer.recv_from(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&buf[..len], raw_bytes.as_slice());
    }
}
