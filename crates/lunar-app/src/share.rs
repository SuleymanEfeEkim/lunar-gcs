//! MAVLink network sharing (forwarding) server, ReadOnly/FullControl packet filter,
//! and peer tracking with expiry and kick-ban support.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lunar_core::ftp::{FtpOpcode, FtpPacket};
use lunar_core::link::{DecodedPacket, LinkSender, MavMessage, decode_datagram_raw};
use tokio::net::UdpSocket;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;

pub use crate::settings::{DEFAULT_SHARE_PORT, ShareConfig, ShareMode};

/// Idle duration after which a sharing peer stops receiving forwarded vehicle packets.
pub const SHARE_PEER_TTL: Duration = Duration::from_secs(30);
/// Maximum number of concurrent dynamic sharing peers remembered (oldest evicted first).
pub const SHARE_MAX_PEERS: usize = 16;
/// Duration a kicked peer is ignored after clicking Kick.
pub const SHARE_KICK_BAN_DURATION: Duration = Duration::from_secs(60);

const MAX_DATAGRAM: usize = 65_536;
const SNAPSHOT_SYNC_INTERVAL: Duration = Duration::from_millis(250);
const MAX_KICKED_ENTRIES: usize = 256;

/// MAVLink `MAV_CMD_REQUEST_MESSAGE` numeric ID.
const MAV_CMD_REQUEST_MESSAGE_ID: u32 = 512;

/// Live statistics for one connected UDP sharing peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareClientInfo {
    pub addr: SocketAddr,
    pub sysid: Option<u8>,
    pub packets_in: u64,
    pub packets_out: u64,
    pub dropped_count: u64,
    pub last_seen: Instant,
}

/// Live status snapshot of the MAVLink sharing server for UI rendering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShareSnapshot {
    pub enabled: bool,
    pub running: bool,
    pub bound_port: Option<u16>,
    pub mode: ShareMode,
    pub link_is_signing: bool,
    pub error: Option<String>,
    pub clients: Vec<ShareClientInfo>,
}

/// Tracks dynamic UDP sharing peers, per-peer counters, expiry, and kick bans.
#[derive(Debug, Clone)]
pub struct SharePeerTable {
    peers: HashMap<SocketAddr, ShareClientInfo>,
    kicked: HashMap<SocketAddr, Instant>,
    ttl: Duration,
    max_peers: usize,
    kick_ban: Duration,
}

impl Default for SharePeerTable {
    fn default() -> Self {
        Self::new(SHARE_PEER_TTL, SHARE_MAX_PEERS, SHARE_KICK_BAN_DURATION)
    }
}

impl SharePeerTable {
    /// Creates an empty peer table with explicit TTL, max peer cap, and kick-ban duration.
    pub fn new(ttl: Duration, max_peers: usize, kick_ban: Duration) -> Self {
        Self {
            peers: HashMap::new(),
            kicked: HashMap::new(),
            ttl,
            max_peers: max_peers.max(1),
            kick_ban,
        }
    }

    /// Prunes expired peers and expired kick bans relative to `now`.
    pub fn prune_expired(&mut self, now: Instant) -> usize {
        let ttl = self.ttl;
        let kick_ban = self.kick_ban;
        let before = self.peers.len();
        self.peers
            .retain(|_, info| now.saturating_duration_since(info.last_seen) < ttl);
        self.kicked
            .retain(|_, kicked_at| now.saturating_duration_since(*kicked_at) < kick_ban);
        before.saturating_sub(self.peers.len())
    }

    /// Returns `true` if `addr` is currently within its kick-ban window.
    pub fn is_kicked(&mut self, addr: SocketAddr, now: Instant) -> bool {
        let kick_ban = self.kick_ban;
        self.kicked
            .retain(|_, kicked_at| now.saturating_duration_since(*kicked_at) < kick_ban);
        self.kicked.contains_key(&addr)
    }

    /// Removes `addr` from active peers and ignores it for `kick_ban` (60 s default).
    pub fn kick(&mut self, addr: SocketAddr, now: Instant) {
        self.peers.remove(&addr);
        if self.kicked.len() >= MAX_KICKED_ENTRIES && !self.kicked.contains_key(&addr) {
            let kick_ban = self.kick_ban;
            self.kicked
                .retain(|_, kicked_at| now.saturating_duration_since(*kicked_at) < kick_ban);
            if self.kicked.len() >= MAX_KICKED_ENTRIES
                && let Some(oldest) = self.kicked.iter().min_by_key(|(_, t)| *t).map(|(&a, _)| a)
            {
                self.kicked.remove(&oldest);
            }
        }
        self.kicked.insert(addr, now);
    }

    /// Records one received MAVLink packet from `addr`. Returns `false` if `addr` is kicked.
    pub fn record_rx(
        &mut self,
        addr: SocketAddr,
        sysid: Option<u8>,
        forwarded: bool,
        now: Instant,
    ) -> bool {
        if self.is_kicked(addr, now) {
            return false;
        }
        if let Some(entry) = self.peers.get_mut(&addr) {
            if sysid.is_some() {
                entry.sysid = sysid;
            }
            entry.packets_in = entry.packets_in.saturating_add(1);
            if !forwarded {
                entry.dropped_count = entry.dropped_count.saturating_add(1);
            }
            entry.last_seen = now;
            return true;
        }

        self.prune_expired(now);
        while self.peers.len() >= self.max_peers {
            if let Some(oldest_addr) = self
                .peers
                .iter()
                .min_by_key(|(_, info)| info.last_seen)
                .map(|(&a, _)| a)
            {
                self.peers.remove(&oldest_addr);
            } else {
                break;
            }
        }

        self.peers.insert(
            addr,
            ShareClientInfo {
                addr,
                sysid,
                packets_in: 1,
                packets_out: 0,
                dropped_count: u64::from(!forwarded),
                last_seen: now,
            },
        );
        true
    }

    /// Increments `packets_out` for `addr` if it is a tracked peer.
    pub fn record_tx(&mut self, addr: SocketAddr) {
        if let Some(entry) = self.peers.get_mut(&addr) {
            entry.packets_out = entry.packets_out.saturating_add(1);
        }
    }

    /// Prunes expired peers and returns all live peer addresses.
    pub fn live_addrs(&mut self, now: Instant) -> Vec<SocketAddr> {
        self.prune_expired(now);
        self.peers.keys().copied().collect()
    }

    /// Returns a deterministically sorted list of currently tracked clients.
    pub fn clients_snapshot(&self) -> Vec<ShareClientInfo> {
        let mut list: Vec<ShareClientInfo> = self.peers.values().cloned().collect();
        list.sort_by_key(|a| a.addr.to_string());
        list
    }

    /// Returns the number of currently tracked peers (without pruning).
    pub fn len(&self) -> usize {
        self.peers.len()
    }

    /// Returns `true` when no peers are tracked.
    pub fn is_empty(&self) -> bool {
        self.peers.is_empty()
    }
}

/// Validates and parses an `ip:port` push target string.
pub fn parse_target_addr(raw: &str) -> Result<SocketAddr, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(lunar_core::lang::pick(
            "Hedef adresi boş olamaz",
            "Target address cannot be empty",
        )
        .to_string());
    }
    let addr: SocketAddr = trimmed.parse().map_err(|_| {
        lunar_core::lang::pick(
            "Geçersiz ip:port biçimi (ör. 192.168.1.50:14550)",
            "Invalid ip:port format (e.g. 192.168.1.50:14550)",
        )
        .to_string()
    })?;
    if addr.port() == 0 {
        return Err(lunar_core::lang::pick(
            "Hedef port 1 ile 65535 arasında olmalı",
            "Target port must be between 1 and 65535",
        )
        .to_string());
    }
    Ok(addr)
}

/// Parses configured target strings, ignoring invalid entries.
pub fn parse_targets(targets: &[String]) -> Vec<SocketAddr> {
    let mut out = Vec::new();
    for raw in targets {
        if let Ok(addr) = parse_target_addr(raw)
            && !out.contains(&addr)
        {
            out.push(addr);
        }
    }
    out
}

/// Outcome of filtering one incoming packet from a sharing client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterDecision {
    Forward,
    DropDisallowed,
    DropOwnGcsSysid,
    DropVehicleSpoof,
}

/// Returns `true` when `msg` is permitted from a ReadOnly sharing client.
///
/// Stream-rate requests (REQUEST_DATA_STREAM, SET_MESSAGE_INTERVAL) are never allowed: rates
/// are per vehicle port, so an observer could switch off the pilot's telemetry on the shared
/// radio. Log and FTP reads are only allowed while the vehicle is disarmed (`vehicle_armed`
/// false) so bulk transfers cannot saturate a slow radio in flight.
#[allow(deprecated)]
pub fn is_readonly_allowed(msg: &MavMessage, vehicle_armed: bool) -> bool {
    match msg {
        MavMessage::HEARTBEAT(_)
        | MavMessage::TIMESYNC(_)
        | MavMessage::SYSTEM_TIME(_)
        | MavMessage::PARAM_REQUEST_READ(_)
        | MavMessage::PARAM_REQUEST_LIST(_)
        | MavMessage::MISSION_REQUEST_LIST(_)
        | MavMessage::MISSION_REQUEST_INT(_)
        | MavMessage::MISSION_REQUEST(_)
        | MavMessage::MISSION_ACK(_) => true,
        MavMessage::LOG_REQUEST_LIST(_)
        | MavMessage::LOG_REQUEST_DATA(_)
        | MavMessage::LOG_REQUEST_END(_) => !vehicle_armed,
        MavMessage::COMMAND_LONG(c) => c.command as u32 == MAV_CMD_REQUEST_MESSAGE_ID,
        MavMessage::COMMAND_INT(c) => c.command as u32 == MAV_CMD_REQUEST_MESSAGE_ID,
        MavMessage::FILE_TRANSFER_PROTOCOL(ftp) if !vehicle_armed => {
            let pkt = FtpPacket::decode(&ftp.payload);
            matches!(
                FtpOpcode::from_u8(pkt.opcode),
                Some(
                    FtpOpcode::TerminateSession
                        | FtpOpcode::ResetSessions
                        | FtpOpcode::ListDirectory
                        | FtpOpcode::OpenFileRO
                        | FtpOpcode::ReadFile
                        | FtpOpcode::CalcFileCRC32
                        | FtpOpcode::BurstReadFile
                )
            )
        }
        _ => false,
    }
}

/// Filters one client MAVLink packet according to the active [`ShareMode`],
/// our own GCS system ID, and the connected vehicle's system ID.
pub fn filter_client_packet(
    pkt: &DecodedPacket,
    mode: ShareMode,
    own_gcs_sysid: u8,
    vehicle_sysid: Option<u8>,
    vehicle_armed: bool,
) -> FilterDecision {
    if vehicle_sysid.is_some_and(|v| pkt.header.system_id == u32::from(v)) {
        return FilterDecision::DropVehicleSpoof;
    }
    match mode {
        ShareMode::FullControl => FilterDecision::Forward,
        ShareMode::ReadOnly => {
            if pkt.header.system_id == u32::from(own_gcs_sysid) {
                return FilterDecision::DropOwnGcsSysid;
            }
            match pkt.frame.as_ref() {
                Some(frame) if is_readonly_allowed(&frame.message, vehicle_armed) => {
                    FilterDecision::Forward
                }
                _ => FilterDecision::DropDisallowed,
            }
        }
    }
}

/// Armed flag from a tapped packet if it is the vehicle autopilot's HEARTBEAT.
fn vehicle_armed_from_packet(
    bytes: &[u8],
    vehicle_sysid: Option<u8>,
    now: Instant,
) -> Option<bool> {
    let vehicle = vehicle_sysid?;
    decode_datagram_raw(bytes, now).into_iter().find_map(|pkt| {
        if pkt.message_id != 0
            || pkt.header.system_id != u32::from(vehicle)
            || pkt.header.component_id != 1
        {
            return None;
        }
        match pkt.frame?.message {
            MavMessage::HEARTBEAT(hb) => Some(hb.base_mode.bits() & 0x80 != 0),
            _ => None,
        }
    })
}

/// Live parameters that can be updated without rebinding the UDP socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareLiveParams {
    pub mode: ShareMode,
    pub targets: Vec<SocketAddr>,
    pub vehicle_sysid: Option<u8>,
    pub own_gcs_sysid: u8,
}

/// Running MAVLink UDP sharing server. Dropping it stops the background task and closes the port.
pub struct ShareServer {
    port: u16,
    live_tx: watch::Sender<ShareLiveParams>,
    kick_tx: mpsc::UnboundedSender<SocketAddr>,
    stop_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl ShareServer {
    /// Validates `port` against `own_udp_listen_port`, binds `0.0.0.0:<port>`, and starts
    /// forwarding vehicle packets and filtering client packets.
    #[allow(clippy::too_many_arguments)]
    pub async fn start(
        port: u16,
        own_udp_listen_port: Option<u16>,
        live: ShareLiveParams,
        raw_tap_rx: broadcast::Receiver<Arc<[u8]>>,
        link_sender: LinkSender,
        on_snapshot: Arc<dyn Fn(ShareSnapshot) + Send + Sync>,
    ) -> Result<Self, String> {
        Self::start_with_bind(
            Ipv4Addr::UNSPECIFIED,
            port,
            true,
            own_udp_listen_port,
            live,
            raw_tap_rx,
            link_sender,
            on_snapshot,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn start_with_bind(
        bind_ip: Ipv4Addr,
        port: u16,
        reject_zero_port: bool,
        own_udp_listen_port: Option<u16>,
        live: ShareLiveParams,
        raw_tap_rx: broadcast::Receiver<Arc<[u8]>>,
        link_sender: LinkSender,
        on_snapshot: Arc<dyn Fn(ShareSnapshot) + Send + Sync>,
    ) -> Result<Self, String> {
        if reject_zero_port && port == 0 {
            return Err(lunar_core::lang::pick(
                "Paylaşım portu 1 ile 65535 arasında olmalı",
                "Share port must be between 1 and 65535",
            )
            .to_string());
        }
        if own_udp_listen_port.is_some_and(|p| p == port) {
            return Err(if lunar_core::lang::is_english() {
                format!("Share port cannot be the same as the session's UDP listen port ({port})")
            } else {
                format!("Paylaşım portu oturumun kendi UDP dinleme portu ({port}) ile aynı olamaz")
            });
        }

        let bind_addr = SocketAddr::from((bind_ip, port));
        let socket = UdpSocket::bind(bind_addr).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::AddrInUse {
                if lunar_core::lang::is_english() {
                    format!("Share port {port} is already in use by another program")
                } else {
                    format!("Paylaşım portu ({port}) başka bir program tarafından kullanılıyor")
                }
            } else {
                let detail = lunar_core::lang::describe_io_error(&e);
                if lunar_core::lang::is_english() {
                    format!("Could not bind share UDP port {port}: {detail}")
                } else {
                    format!("Paylaşım UDP portu ({port}) açılamadı: {detail}")
                }
            }
        })?;

        let actual_port = socket.local_addr().map(|a| a.port()).unwrap_or(port);
        let link_is_signing = link_sender.is_signing();
        let initial_snap = ShareSnapshot {
            enabled: true,
            running: true,
            bound_port: Some(actual_port),
            mode: live.mode,
            link_is_signing,
            error: None,
            clients: Vec::new(),
        };
        on_snapshot(initial_snap);

        let (live_tx, live_rx) = watch::channel(live);
        let (kick_tx, kick_rx) = mpsc::unbounded_channel();
        let (stop_tx, stop_rx) = watch::channel(false);

        tracing::info!(port = actual_port, "MAVLink share server started");
        let task = tokio::spawn(run_share_loop(
            socket,
            actual_port,
            live_rx,
            raw_tap_rx,
            link_sender,
            kick_rx,
            stop_rx,
            on_snapshot,
        ));

        Ok(Self {
            port: actual_port,
            live_tx,
            kick_tx,
            stop_tx,
            task,
        })
    }

    /// Port this server is bound to.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Updates mode, push targets, or active vehicle sysid without restarting the UDP socket.
    pub fn update_live(&self, live: ShareLiveParams) {
        self.live_tx.send_if_modified(|cur| {
            if *cur == live {
                false
            } else {
                *cur = live;
                true
            }
        });
    }

    /// Kicks a peer by address and ignores it for 60 seconds.
    pub fn kick(&self, addr: SocketAddr) {
        let _ = self.kick_tx.send(addr);
    }

    /// Stops the sharing server task immediately.
    pub fn stop(self) {
        let _ = self.stop_tx.send(true);
        self.task.abort();
    }
}

impl Drop for ShareServer {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
        self.task.abort();
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_share_loop(
    socket: UdpSocket,
    bound_port: u16,
    mut live_rx: watch::Receiver<ShareLiveParams>,
    mut raw_tap_rx: broadcast::Receiver<Arc<[u8]>>,
    link_sender: LinkSender,
    mut kick_rx: mpsc::UnboundedReceiver<SocketAddr>,
    mut stop_rx: watch::Receiver<bool>,
    on_snapshot: Arc<dyn Fn(ShareSnapshot) + Send + Sync>,
) {
    let mut peer_table = SharePeerTable::default();
    let mut buf = vec![0u8; MAX_DATAGRAM];
    let mut sync_tick = tokio::time::interval(SNAPSHOT_SYNC_INTERVAL);
    sync_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let link_is_signing = link_sender.is_signing();
    let mut live = live_rx.borrow().clone();
    let mut last_published = ShareSnapshot {
        enabled: true,
        running: true,
        bound_port: Some(bound_port),
        mode: live.mode,
        link_is_signing,
        error: None,
        clients: Vec::new(),
    };
    let mut dirty = false;
    // Unknown counts as armed until the vehicle's own HEARTBEAT says otherwise.
    let mut vehicle_armed = true;

    loop {
        if *stop_rx.borrow() {
            break;
        }

        tokio::select! {
            tap_res = raw_tap_rx.recv() => {
                match tap_res {
                    Ok(bytes) => {
                        let now = Instant::now();
                        if let Some(armed) = vehicle_armed_from_packet(&bytes, live.vehicle_sysid, now) {
                            vehicle_armed = armed;
                        }
                        let mut dests = peer_table.live_addrs(now);
                        for &target in &live.targets {
                            if !dests.contains(&target) && !peer_table.is_kicked(target, now) {
                                dests.push(target);
                            }
                        }
                        for dest in dests {
                            if socket.send_to(&bytes, dest).await.is_ok() {
                                peer_table.record_tx(dest);
                                dirty = true;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        tracing::debug!(lagged = n, "MAVLink share tap lagged");
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            recv_res = socket.recv_from(&mut buf) => {
                match recv_res {
                    Ok((len, from)) => {
                        let now = Instant::now();
                        if peer_table.is_kicked(from, now) {
                            continue;
                        }
                        let packets = decode_datagram_raw(&buf[..len], now);
                        let prev_peers = peer_table.len();
                        let mut force_publish = false;
                        for pkt in packets {
                            let sysid = u8::try_from(pkt.header.system_id).ok();
                            let decision = filter_client_packet(
                                &pkt,
                                live.mode,
                                live.own_gcs_sysid,
                                live.vehicle_sysid,
                                vehicle_armed,
                            );
                            let forward = decision == FilterDecision::Forward;
                            if peer_table.record_rx(from, sysid, forward, now) {
                                dirty = true;
                            }
                            if !forward {
                                force_publish = true;
                            } else if let Err(err) = link_sender.send_raw(pkt.raw_bytes).await {
                                tracing::debug!(%err, %from, "share send_raw failed");
                            }
                        }
                        if peer_table.len() != prev_peers || force_publish {
                            publish_snapshot(
                                &peer_table,
                                bound_port,
                                live.mode,
                                link_is_signing,
                                &mut last_published,
                                &on_snapshot,
                            );
                            dirty = false;
                        }
                    }
                    Err(err) => {
                        tracing::debug!(%err, "share udp recv error");
                    }
                }
            }
            kick_opt = kick_rx.recv() => {
                let Some(addr) = kick_opt else { break };
                peer_table.kick(addr, Instant::now());
                publish_snapshot(
                    &peer_table,
                    bound_port,
                    live.mode,
                    link_is_signing,
                    &mut last_published,
                    &on_snapshot,
                );
                dirty = false;
            }
            changed_res = live_rx.changed() => {
                if changed_res.is_err() {
                    break;
                }
                live = live_rx.borrow().clone();
                publish_snapshot(
                    &peer_table,
                    bound_port,
                    live.mode,
                    link_is_signing,
                    &mut last_published,
                    &on_snapshot,
                );
                dirty = false;
            }
            _ = sync_tick.tick() => {
                let pruned = peer_table.prune_expired(Instant::now());
                if dirty || pruned > 0 {
                    publish_snapshot(
                        &peer_table,
                        bound_port,
                        live.mode,
                        link_is_signing,
                        &mut last_published,
                        &on_snapshot,
                    );
                    dirty = false;
                }
            }
            stop_res = stop_rx.changed() => {
                if stop_res.is_err() || *stop_rx.borrow() {
                    break;
                }
            }
        }
    }

    tracing::info!(port = bound_port, "MAVLink share server stopped");
}

fn publish_snapshot(
    peer_table: &SharePeerTable,
    bound_port: u16,
    mode: ShareMode,
    link_is_signing: bool,
    last_published: &mut ShareSnapshot,
    on_snapshot: &Arc<dyn Fn(ShareSnapshot) + Send + Sync>,
) {
    let next = ShareSnapshot {
        enabled: true,
        running: true,
        bound_port: Some(bound_port),
        mode,
        link_is_signing,
        error: None,
        clients: peer_table.clients_snapshot(),
    };
    if next != *last_published {
        *last_published = next.clone();
        on_snapshot(next);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, deprecated)]
mod tests {
    use super::*;
    use lunar_core::link::{Link, LinkConfig, LinkOptions, MavHeader, encode_v2};
    use mavlink::dialects::ardupilotmega::{
        COMMAND_INT_DATA, COMMAND_LONG_DATA, FILE_TRANSFER_PROTOCOL_DATA, HEARTBEAT_DATA,
        LOG_REQUEST_DATA_DATA, LOG_REQUEST_END_DATA, LOG_REQUEST_LIST_DATA, MISSION_ACK_DATA,
        MISSION_CLEAR_ALL_DATA, MISSION_COUNT_DATA, MISSION_ITEM_INT_DATA, MISSION_REQUEST_DATA,
        MISSION_REQUEST_INT_DATA, MISSION_REQUEST_LIST_DATA, MavAutopilot, MavCmd, MavDataStream,
        MavFrame, MavMissionResult, MavMissionType, MavModeFlag, MavState, MavType,
        PARAM_REQUEST_LIST_DATA, PARAM_REQUEST_READ_DATA, PARAM_SET_DATA, REQUEST_DATA_STREAM_DATA,
        SET_MODE_DATA, SYSTEM_TIME_DATA, TIMESYNC_DATA,
    };

    fn decode_one(sysid: u8, msg: &MavMessage) -> DecodedPacket {
        let bytes = encode_v2(
            MavHeader {
                system_id: u32::from(sysid),
                component_id: 190,
                sequence: 1,
            },
            msg,
        )
        .unwrap();
        let mut pkts = decode_datagram_raw(&bytes, Instant::now());
        assert_eq!(pkts.len(), 1);
        pkts.pop().unwrap()
    }

    fn cmd_long(command: MavCmd) -> MavMessage {
        MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
            target_system: 1,
            target_component: 1,
            command,
            confirmation: 0,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            param5: 0.0,
            param6: 0.0,
            param7: 0.0,
        })
    }

    fn cmd_int(command: MavCmd) -> MavMessage {
        MavMessage::COMMAND_INT(COMMAND_INT_DATA {
            target_system: 1,
            target_component: 1,
            frame: MavFrame::MAV_FRAME_GLOBAL,
            command,
            current: 0,
            autocontinue: 0,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: 0,
            y: 0,
            z: 0.0,
        })
    }

    fn ftp_msg(opcode: FtpOpcode) -> MavMessage {
        let pkt = FtpPacket::request(1, 0, opcode, 0, b"/");
        MavMessage::FILE_TRANSFER_PROTOCOL(FILE_TRANSFER_PROTOCOL_DATA {
            target_network: 0,
            target_system: 1,
            target_component: 1,
            payload: pkt.encode(),
        })
    }

    #[test]
    fn readonly_allowlist_passes_every_allowed_message() {
        #[allow(deprecated)]
        let allowed_msgs: Vec<MavMessage> = vec![
            MavMessage::HEARTBEAT(HEARTBEAT_DATA {
                custom_mode: 0,
                mavtype: MavType::MAV_TYPE_GCS,
                autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
                base_mode: MavModeFlag::empty(),
                system_status: MavState::MAV_STATE_ACTIVE,
                mavlink_version: 3,
            }),
            MavMessage::TIMESYNC(TIMESYNC_DATA {
                tc1: 0,
                ts1: 12345,
                target_system: 1,
                target_component: 1,
            }),
            MavMessage::SYSTEM_TIME(SYSTEM_TIME_DATA {
                time_unix_usec: 1000,
                time_boot_ms: 50,
            }),
            MavMessage::PARAM_REQUEST_READ(PARAM_REQUEST_READ_DATA {
                target_system: 1,
                target_component: 1,
                param_id: [0u8; 16].into(),
                param_index: 0,
            }),
            MavMessage::PARAM_REQUEST_LIST(PARAM_REQUEST_LIST_DATA {
                target_system: 1,
                target_component: 1,
            }),
            MavMessage::MISSION_REQUEST_LIST(MISSION_REQUEST_LIST_DATA {
                target_system: 1,
                target_component: 1,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
            }),
            MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
                target_system: 1,
                target_component: 1,
                seq: 0,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
            }),
            MavMessage::MISSION_REQUEST(MISSION_REQUEST_DATA {
                target_system: 1,
                target_component: 1,
                seq: 0,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
            }),
            MavMessage::MISSION_ACK(MISSION_ACK_DATA {
                target_system: 1,
                target_component: 1,
                mavtype: MavMissionResult::MAV_MISSION_ACCEPTED,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
                opaque_id: 0,
            }),
            MavMessage::LOG_REQUEST_LIST(LOG_REQUEST_LIST_DATA {
                target_system: 1,
                target_component: 1,
                start: 0,
                end: 10,
            }),
            MavMessage::LOG_REQUEST_DATA(LOG_REQUEST_DATA_DATA {
                target_system: 1,
                target_component: 1,
                id: 1,
                ofs: 0,
                count: 90,
            }),
            MavMessage::LOG_REQUEST_END(LOG_REQUEST_END_DATA {
                target_system: 1,
                target_component: 1,
            }),
            cmd_long(MavCmd::MAV_CMD_REQUEST_MESSAGE),
            cmd_int(MavCmd::MAV_CMD_REQUEST_MESSAGE),
            ftp_msg(FtpOpcode::TerminateSession),
            ftp_msg(FtpOpcode::ResetSessions),
            ftp_msg(FtpOpcode::ListDirectory),
            ftp_msg(FtpOpcode::OpenFileRO),
            ftp_msg(FtpOpcode::ReadFile),
            ftp_msg(FtpOpcode::CalcFileCRC32),
            ftp_msg(FtpOpcode::BurstReadFile),
        ];

        for msg in &allowed_msgs {
            let pkt = decode_one(254, msg);
            assert_eq!(
                filter_client_packet(&pkt, ShareMode::ReadOnly, 255, Some(1), false),
                FilterDecision::Forward,
                "expected ReadOnly allow for {:?}",
                msg
            );
        }
    }

    #[test]
    fn readonly_drops_commands_writes_and_ftp_mutating_opcodes() {
        let disallowed_msgs: Vec<MavMessage> = vec![
            MavMessage::REQUEST_DATA_STREAM(REQUEST_DATA_STREAM_DATA {
                target_system: 1,
                target_component: 1,
                req_stream_id: MavDataStream::MAV_DATA_STREAM_ALL,
                req_message_rate: 0,
                start_stop: 0,
            }),
            cmd_long(MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL),
            cmd_int(MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL),
            cmd_long(MavCmd::MAV_CMD_COMPONENT_ARM_DISARM),
            cmd_long(MavCmd::MAV_CMD_DO_SET_MODE),
            cmd_long(MavCmd::MAV_CMD_NAV_TAKEOFF),
            cmd_int(MavCmd::MAV_CMD_COMPONENT_ARM_DISARM),
            MavMessage::SET_MODE(SET_MODE_DATA {
                target_system: 1,
                base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
                custom_mode: 4,
            }),
            MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
                target_system: 1,
                target_component: 1,
                count: 1,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
                opaque_id: 0,
            }),
            MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
                target_system: 1,
                target_component: 1,
                seq: 0,
                frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
                command: MavCmd::MAV_CMD_NAV_WAYPOINT,
                current: 0,
                autocontinue: 1,
                param1: 0.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                x: 0,
                y: 0,
                z: 10.0,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
            }),
            MavMessage::MISSION_CLEAR_ALL(MISSION_CLEAR_ALL_DATA {
                target_system: 1,
                target_component: 1,
                mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
            }),
            MavMessage::PARAM_SET(PARAM_SET_DATA {
                target_system: 1,
                target_component: 1,
                param_id: [0u8; 16].into(),
                param_value: 1.0,
                param_type: mavlink::dialects::ardupilotmega::MavParamType::MAV_PARAM_TYPE_REAL32,
            }),
            ftp_msg(FtpOpcode::CreateFile),
            ftp_msg(FtpOpcode::WriteFile),
            ftp_msg(FtpOpcode::RemoveFile),
            ftp_msg(FtpOpcode::CreateDirectory),
            ftp_msg(FtpOpcode::RemoveDirectory),
            ftp_msg(FtpOpcode::OpenFileWO),
            ftp_msg(FtpOpcode::TruncateFile),
            ftp_msg(FtpOpcode::Rename),
        ];

        for msg in &disallowed_msgs {
            let pkt = decode_one(254, msg);
            assert_eq!(
                filter_client_packet(&pkt, ShareMode::ReadOnly, 255, Some(1), false),
                FilterDecision::DropDisallowed,
                "expected ReadOnly drop for {:?}",
                msg
            );
        }
    }

    #[test]
    fn own_sysid_dropped_in_readonly_and_vehicle_spoof_dropped_in_full_control() {
        let param_req = decode_one(
            255,
            &MavMessage::PARAM_REQUEST_LIST(PARAM_REQUEST_LIST_DATA {
                target_system: 1,
                target_component: 1,
            }),
        );
        assert_eq!(
            filter_client_packet(&param_req, ShareMode::ReadOnly, 255, Some(1), false),
            FilterDecision::DropOwnGcsSysid
        );

        let arm_254 = decode_one(254, &cmd_long(MavCmd::MAV_CMD_COMPONENT_ARM_DISARM));
        assert_eq!(
            filter_client_packet(&arm_254, ShareMode::FullControl, 255, Some(1), false),
            FilterDecision::Forward
        );

        let spoof_arm = decode_one(1, &cmd_long(MavCmd::MAV_CMD_COMPONENT_ARM_DISARM));
        assert_eq!(
            filter_client_packet(&spoof_arm, ShareMode::FullControl, 255, Some(1), false),
            FilterDecision::DropVehicleSpoof
        );
        assert_eq!(
            filter_client_packet(&spoof_arm, ShareMode::ReadOnly, 255, Some(1), false),
            FilterDecision::DropVehicleSpoof
        );
    }

    #[test]
    fn peer_table_expiry_cap_and_kick_ban() {
        let t0 = Instant::now();
        let mut table = SharePeerTable::default();
        let a: SocketAddr = "192.168.1.10:14550".parse().unwrap();
        let b: SocketAddr = "192.168.1.11:14550".parse().unwrap();

        assert!(table.record_rx(a, Some(254), true, t0));
        assert!(table.record_rx(a, Some(254), false, t0 + Duration::from_secs(1)));
        assert!(table.record_rx(b, Some(253), true, t0 + Duration::from_secs(20)));
        table.record_tx(a);

        let snap = table.clients_snapshot();
        assert_eq!(snap.len(), 2);
        assert_eq!(snap[0].packets_in, 2);
        assert_eq!(snap[0].packets_out, 1);
        assert_eq!(snap[0].dropped_count, 1);

        // At t0 + 35 s, `a` (last seen at t0 + 1 s) is expired (>30 s), `b` (t0 + 20 s) stays.
        let live = table.live_addrs(t0 + Duration::from_secs(35));
        assert_eq!(live, vec![b]);

        // Kick `b` at t0 + 35 s: removed and ignored for 60 s.
        table.kick(b, t0 + Duration::from_secs(35));
        assert!(table.is_empty());
        assert!(!table.record_rx(b, Some(253), true, t0 + Duration::from_secs(50)));
        assert!(table.is_empty());

        // After 60 s ban expires, `b` can reconnect.
        assert!(table.record_rx(b, Some(253), true, t0 + Duration::from_secs(96)));
        assert_eq!(table.len(), 1);

        // Cap at 16 peers (oldest evicted first).
        for i in 0..20u16 {
            let addr: SocketAddr = format!("10.0.0.{}:14550", i + 1).parse().unwrap();
            assert!(table.record_rx(
                addr,
                Some(200),
                true,
                t0 + Duration::from_secs(100) + Duration::from_millis(u64::from(i))
            ));
        }
        assert_eq!(table.len(), SHARE_MAX_PEERS);
    }

    #[tokio::test]
    async fn share_server_forwards_tap_and_filters_clients() {
        let vehicle_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let vehicle_addr = vehicle_sock.local_addr().unwrap();

        let (tap_tx, tap_rx) = broadcast::channel::<Arc<[u8]>>(32);
        let link = Link::open_with(
            LinkConfig::UdpClient {
                remote: vehicle_addr,
            },
            LinkOptions {
                raw_tap: Some(tap_tx),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        let fixed_target_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let fixed_target_addr = fixed_target_sock.local_addr().unwrap();

        let latest_snap = Arc::new(std::sync::Mutex::new(ShareSnapshot::default()));
        let snap_ref = Arc::clone(&latest_snap);

        let server = ShareServer::start_with_bind(
            Ipv4Addr::LOCALHOST,
            0,
            false,
            None,
            ShareLiveParams {
                mode: ShareMode::ReadOnly,
                targets: vec![fixed_target_addr],
                vehicle_sysid: Some(1),
                own_gcs_sysid: 255,
            },
            tap_rx,
            link.sender(),
            Arc::new(move |s| {
                *snap_ref.lock().unwrap() = s;
            }),
        )
        .await
        .unwrap();
        let share_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, server.port()));

        let client_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();

        // 1) In ReadOnly, client sends ARM (must be dropped + counted) and PARAM_REQUEST_LIST (must forward).
        let arm_bytes = encode_v2(
            MavHeader {
                system_id: 254,
                component_id: 190,
                sequence: 1,
            },
            &cmd_long(MavCmd::MAV_CMD_COMPONENT_ARM_DISARM),
        )
        .unwrap();
        let param_req_bytes = encode_v2(
            MavHeader {
                system_id: 254,
                component_id: 190,
                sequence: 2,
            },
            &MavMessage::PARAM_REQUEST_LIST(PARAM_REQUEST_LIST_DATA {
                target_system: 1,
                target_component: 1,
            }),
        )
        .unwrap();

        client_sock.send_to(&arm_bytes, share_addr).await.unwrap();
        client_sock
            .send_to(&param_req_bytes, share_addr)
            .await
            .unwrap();

        let mut vbuf = [0u8; 512];
        let (n, _) =
            tokio::time::timeout(Duration::from_secs(2), vehicle_sock.recv_from(&mut vbuf))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(&vbuf[..n], param_req_bytes.as_slice());

        // Verify drop counter rose to 1. Forwarded packets are only published on the
        // 250 ms snapshot tick, so wait for it instead of a fixed short sleep.
        let snap_deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < snap_deadline {
            let done = {
                let s = latest_snap.lock().unwrap();
                s.clients.first().is_some_and(|c| c.packets_in >= 2)
            };
            if done {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        {
            let s = latest_snap.lock().unwrap();
            assert_eq!(s.clients.len(), 1);
            assert_eq!(s.clients[0].dropped_count, 1);
            assert_eq!(s.clients[0].packets_in, 2);
            assert_eq!(s.clients[0].sysid, Some(254));
        }

        // 2) Vehicle sends HEARTBEAT -> tapped and forwarded to both client and fixed target.
        let veh_hb = encode_v2(
            MavHeader {
                system_id: 1,
                component_id: 1,
                sequence: 5,
            },
            &MavMessage::HEARTBEAT(HEARTBEAT_DATA {
                custom_mode: 0,
                mavtype: MavType::MAV_TYPE_QUADROTOR,
                autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
                base_mode: MavModeFlag::empty(),
                system_status: MavState::MAV_STATE_STANDBY,
                mavlink_version: 3,
            }),
        )
        .unwrap();
        let link_dest = SocketAddr::from((Ipv4Addr::LOCALHOST, link.local_addr().unwrap().port()));
        vehicle_sock.send_to(&veh_hb, link_dest).await.unwrap();

        let mut cbuf = [0u8; 512];
        let (cn, _) =
            tokio::time::timeout(Duration::from_secs(2), client_sock.recv_from(&mut cbuf))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(&cbuf[..cn], veh_hb.as_slice());

        let mut tbuf = [0u8; 512];
        let (tn, _) = tokio::time::timeout(
            Duration::from_secs(2),
            fixed_target_sock.recv_from(&mut tbuf),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(&tbuf[..tn], veh_hb.as_slice());

        // 3) Switch to FullControl -> client ARM arrives at vehicle unchanged.
        server.update_live(ShareLiveParams {
            mode: ShareMode::FullControl,
            targets: vec![fixed_target_addr],
            vehicle_sysid: Some(1),
            own_gcs_sysid: 255,
        });
        // Give the server loop time to apply the new mode (slow CI runners).
        tokio::time::sleep(Duration::from_millis(250)).await;
        client_sock.send_to(&arm_bytes, share_addr).await.unwrap();
        let (n2, _) =
            tokio::time::timeout(Duration::from_secs(2), vehicle_sock.recv_from(&mut vbuf))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(&vbuf[..n2], arm_bytes.as_slice());

        // 4) Kick client -> removed from client list.
        let client_addr = client_sock.local_addr().unwrap();
        server.kick(client_addr);
        let kick_deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < kick_deadline
            && !latest_snap.lock().unwrap().clients.is_empty()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(latest_snap.lock().unwrap().clients.is_empty());

        server.stop();
    }
}

#[cfg(test)]
mod armed_filter_tests {
    use super::*;
    use lunar_core::link::{GCS_COMPONENT_ID, encode_v2};
    use mavlink::MavHeader;
    use mavlink::dialects::ardupilotmega::{
        FILE_TRANSFER_PROTOCOL_DATA, HEARTBEAT_DATA, LOG_REQUEST_LIST_DATA, MavAutopilot,
        MavModeFlag, MavState, MavType, PARAM_REQUEST_LIST_DATA,
    };

    fn pkt(sysid: u8, compid: u8, msg: &MavMessage) -> DecodedPacket {
        let header = MavHeader {
            system_id: u32::from(sysid),
            component_id: compid,
            sequence: 0,
        };
        let bytes = encode_v2(header, msg).unwrap();
        decode_datagram_raw(&bytes, Instant::now()).remove(0)
    }

    #[test]
    fn readonly_bulk_reads_only_while_disarmed() {
        let log_list = MavMessage::LOG_REQUEST_LIST(LOG_REQUEST_LIST_DATA {
            start: 0,
            end: 0xffff,
            target_system: 1,
            target_component: 1,
        });
        let ftp_read = MavMessage::FILE_TRANSFER_PROTOCOL(FILE_TRANSFER_PROTOCOL_DATA {
            target_network: 0,
            target_system: 1,
            target_component: 1,
            payload: FtpPacket::request(1, 0, FtpOpcode::BurstReadFile, 0, b"").encode(),
        });
        let params = MavMessage::PARAM_REQUEST_LIST(PARAM_REQUEST_LIST_DATA {
            target_system: 1,
            target_component: 1,
        });
        for msg in [&log_list, &ftp_read] {
            let p = pkt(254, GCS_COMPONENT_ID, msg);
            assert_eq!(
                filter_client_packet(&p, ShareMode::ReadOnly, 255, Some(1), false),
                FilterDecision::Forward
            );
            assert_eq!(
                filter_client_packet(&p, ShareMode::ReadOnly, 255, Some(1), true),
                FilterDecision::DropDisallowed
            );
        }
        let p = pkt(254, GCS_COMPONENT_ID, &params);
        assert_eq!(
            filter_client_packet(&p, ShareMode::ReadOnly, 255, Some(1), true),
            FilterDecision::Forward
        );
    }

    #[test]
    fn armed_state_read_from_vehicle_heartbeat_only() {
        let hb = |armed: bool| {
            MavMessage::HEARTBEAT(HEARTBEAT_DATA {
                custom_mode: 0,
                mavtype: MavType::MAV_TYPE_QUADROTOR,
                autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
                base_mode: if armed {
                    MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED
                } else {
                    MavModeFlag::empty()
                },
                system_status: MavState::MAV_STATE_ACTIVE,
                mavlink_version: 3,
            })
        };
        let bytes = |sysid: u8, compid: u8, armed: bool| {
            let header = MavHeader {
                system_id: u32::from(sysid),
                component_id: compid,
                sequence: 0,
            };
            encode_v2(header, &hb(armed)).unwrap()
        };
        let now = Instant::now();
        assert_eq!(
            vehicle_armed_from_packet(&bytes(1, 1, true), Some(1), now),
            Some(true)
        );
        assert_eq!(
            vehicle_armed_from_packet(&bytes(1, 1, false), Some(1), now),
            Some(false)
        );
        assert_eq!(
            vehicle_armed_from_packet(&bytes(2, 1, false), Some(1), now),
            None
        );
        assert_eq!(
            vehicle_armed_from_packet(&bytes(1, 154, false), Some(1), now),
            None
        );
        assert_eq!(
            vehicle_armed_from_packet(&bytes(1, 1, false), None, now),
            None
        );
    }
}
