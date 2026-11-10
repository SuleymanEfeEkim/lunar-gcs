//! Vehicle connection on top of a [`Link`]: GCS heartbeat, vehicle discovery,
//! loss detection (SPEC 2.1) and telemetry rate requests (SPEC 2.3).

use std::collections::HashMap;
use std::time::Duration;

use mavlink::dialects::ardupilotmega::{
    COMMAND_LONG_DATA, HEARTBEAT_DATA, MavAutopilot, MavCmd, MavModeFlag, MavState, MavType,
};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until};

use crate::link::{
    Frame, Incoming, Link, LinkConfig, LinkError, LinkOptions, LinkSender, LinkStats, MavMessage,
    RejectReason, RejectedFrame,
};

/// Timing knobs. Defaults follow SPEC 2.1; tests shorten them.
#[derive(Debug, Clone)]
pub struct ConnectionOptions {
    pub heartbeat_interval: Duration,
    /// No vehicle HEARTBEAT for this long ⇒ [`ConnectionEvent::VehicleLost`].
    pub vehicle_timeout: Duration,
    /// Send `SET_MESSAGE_INTERVAL` requests when a vehicle appears.
    pub request_streams: bool,
    /// Re-send the rate requests if no ATTITUDE arrived this long after asking.
    pub stream_retry_after: Duration,
    pub stream_max_retries: u8,
    pub monitor: crate::security::MonitorConfig,
}

impl Default for ConnectionOptions {
    fn default() -> Self {
        Self {
            heartbeat_interval: Duration::from_secs(1),
            vehicle_timeout: Duration::from_secs(3),
            request_streams: true,
            stream_retry_after: Duration::from_secs(2),
            stream_max_retries: 3,
            monitor: crate::security::MonitorConfig::default(),
        }
    }
}

/// Telemetry rates requested from the vehicle (SPEC 2.3): (message id, Hz).
pub const DEFAULT_STREAM_RATES: &[(u32, f32)] = &[
    (30, 20.0), // ATTITUDE
    (33, 10.0), // GLOBAL_POSITION_INT
    (74, 10.0), // VFR_HUD
    (1, 2.0),   // SYS_STATUS
    (24, 2.0),  // GPS_RAW_INT
    (147, 2.0), // BATTERY_STATUS
    (193, 2.0), // EKF_STATUS_REPORT
    (241, 1.0), // VIBRATION
    (65, 5.0),  // RC_CHANNELS
    (242, 0.2), // HOME_POSITION every 5 s
];

const ATTITUDE_ID: u32 = 30;

/// The vehicle we are talking to, identified from its HEARTBEAT.
#[derive(Debug, Clone, PartialEq)]
pub struct VehicleIdentity {
    pub system_id: u8,
    pub component_id: u8,
    pub mav_type: MavType,
    pub autopilot: MavAutopilot,
}

#[derive(Debug, Clone)]
pub enum ConnectionEvent {
    /// First HEARTBEAT from an autopilot, or the first one after it was lost.
    VehicleConnected(VehicleIdentity),
    /// No HEARTBEAT from the vehicle within `vehicle_timeout`.
    VehicleLost { system_id: u8, silent_for: Duration },
    /// Every accepted frame, including heartbeats.
    Message(Box<Frame>),
    /// Security monitor detection events (foreign GCS, foreign commands, link degradation, etc.).
    Security(crate::security::SecurityEvent),
    /// Packets refused by the signing policy (throttled per source and reason).
    SecurityAlert(SecurityAlert),
    /// The transport closed (e.g. TCP peer disconnected). No more events follow.
    LinkClosed,
}

/// "Someone is talking on this link without our key." Raised on the first rejected packet from a
/// source, then at most every [`ALERT_REPEAT`] while it continues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityAlert {
    pub system_id: u32,
    pub component_id: u8,
    pub reason: RejectReason,
    /// Rejected packets from this source/reason since the previous alert (≥ 1).
    pub count: u64,
    /// Last rejected message id, e.g. 0 = HEARTBEAT, 76 = COMMAND_LONG.
    pub last_message_id: u32,
}

/// Minimum spacing between repeated alerts for the same source and reason.
pub const ALERT_REPEAT: Duration = Duration::from_secs(5);

/// Throttles rejected-packet reports into [`SecurityAlert`]s.
#[derive(Debug, Default)]
struct AlertThrottle {
    sources: HashMap<(u32, u8, RejectReason), (Option<Instant>, u64)>,
}

impl AlertThrottle {
    fn on_rejected(&mut self, r: &RejectedFrame, now: Instant) -> Option<SecurityAlert> {
        let key = (r.header.system_id, r.header.component_id, r.reason);
        let (last, count) = self.sources.entry(key).or_insert((None, 0));
        *count += 1;
        if last.is_some_and(|t| now.duration_since(t) < ALERT_REPEAT) {
            return None;
        }
        *last = Some(now);
        let alert = SecurityAlert {
            system_id: r.header.system_id,
            component_id: r.header.component_id,
            reason: r.reason,
            count: *count,
            last_message_id: r.message_id,
        };
        *count = 0;
        Some(alert)
    }
}

/// A running connection. Dropping it closes the link.
#[derive(Debug)]
pub struct Connection {
    config: LinkConfig,
    local_addr: Option<std::net::SocketAddr>,
    events: mpsc::Receiver<ConnectionEvent>,
    sender: LinkSender,
    stats: tokio::sync::watch::Receiver<LinkStats>,
    task: JoinHandle<()>,
}

impl Connection {
    pub async fn open(config: LinkConfig, options: ConnectionOptions) -> Result<Self, LinkError> {
        Self::open_with(config, LinkOptions::default(), options).await
    }

    /// Open with link options, e.g. a signing key.
    pub async fn open_with(
        config: LinkConfig,
        link_options: LinkOptions,
        options: ConnectionOptions,
    ) -> Result<Self, LinkError> {
        let link = Link::open_with(config, link_options).await?;
        Ok(Self::start(link, options))
    }

    /// Whether outgoing packets are signed and unsigned incoming ones rejected.
    pub fn is_signing(&self) -> bool {
        self.sender.is_signing()
    }

    /// Run on an already opened link.
    pub fn start(link: Link, options: ConnectionOptions) -> Self {
        let config = link.config().clone();
        let local_addr = link.local_addr();
        let sender = link.sender();
        let (event_tx, events) = mpsc::channel(1024);
        let (stats_tx, stats) = tokio::sync::watch::channel(link.stats());
        let task = tokio::spawn(run(link, options, event_tx, stats_tx));
        Self {
            config,
            local_addr,
            events,
            sender,
            stats,
            task,
        }
    }

    pub fn config(&self) -> &LinkConfig {
        &self.config
    }

    /// Actual bound local address of the link.
    pub fn local_addr(&self) -> Option<std::net::SocketAddr> {
        self.local_addr
    }

    pub async fn next_event(&mut self) -> Option<ConnectionEvent> {
        self.events.recv().await
    }

    pub fn sender(&self) -> LinkSender {
        self.sender.clone()
    }

    /// Latest link statistics (refreshed with every GCS heartbeat tick).
    pub fn stats(&self) -> LinkStats {
        *self.stats.borrow()
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Is this HEARTBEAT from a flight controller (not another GCS, gimbal, camera ...)?
fn is_autopilot_heartbeat(hb: &HEARTBEAT_DATA) -> bool {
    hb.autopilot != MavAutopilot::MAV_AUTOPILOT_INVALID
        && !matches!(
            hb.mavtype,
            MavType::MAV_TYPE_GCS
                | MavType::MAV_TYPE_GIMBAL
                | MavType::MAV_TYPE_CAMERA
                | MavType::MAV_TYPE_ADSB
                | MavType::MAV_TYPE_ONBOARD_CONTROLLER
        )
}

pub fn gcs_heartbeat() -> MavMessage {
    MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        custom_mode: 0,
        mavtype: MavType::MAV_TYPE_GCS,
        autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
        base_mode: MavModeFlag::empty(),
        system_status: MavState::MAV_STATE_ACTIVE,
        mavlink_version: 3,
    })
}

/// `MAV_CMD_SET_MESSAGE_INTERVAL` for one message at `hz` (0 ⇒ disable).
pub fn set_message_interval(target: &VehicleIdentity, message_id: u32, hz: f32) -> MavMessage {
    let interval_us = if hz > 0.0 { 1_000_000.0 / hz } else { -1.0 };
    MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: target.system_id,
        target_component: target.component_id,
        command: MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
        confirmation: 0,
        param1: message_id as f32,
        param2: interval_us,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    })
}

struct VehicleTrack {
    identity: VehicleIdentity,
    last_heartbeat: Instant,
    connected: bool,
    streams_requested_at: Option<Instant>,
    stream_retries: u8,
    attitude_seen: bool,
}

async fn request_streams(sender: &LinkSender, target: &VehicleIdentity) {
    for &(id, hz) in DEFAULT_STREAM_RATES {
        if let Err(err) = sender.send(&set_message_interval(target, id, hz)).await {
            tracing::warn!(%err, id, "failed to queue SET_MESSAGE_INTERVAL");
            return;
        }
    }
    tracing::info!(sysid = target.system_id, "requested telemetry rates");
}

async fn run(
    mut link: Link,
    options: ConnectionOptions,
    events: mpsc::Sender<ConnectionEvent>,
    stats: tokio::sync::watch::Sender<LinkStats>,
) {
    let sender = link.sender();
    let mut heartbeat = interval(options.heartbeat_interval);
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut vehicle: Option<VehicleTrack> = None;
    let mut alerts = AlertThrottle::default();
    let mut monitor = crate::security::SecurityMonitor::new(options.monitor.clone());

    loop {
        let lost_deadline = vehicle
            .as_ref()
            .filter(|v| v.connected)
            .map(|v| v.last_heartbeat + options.vehicle_timeout);

        tokio::select! {
            incoming = link.recv() => {
                let frame = match incoming {
                    None => {
                        let _ = events.send(ConnectionEvent::LinkClosed).await;
                        return;
                    }
                    Some(Incoming::Rejected(rejected)) => {
                        if let Some(alert) = alerts.on_rejected(&rejected, Instant::now()) {
                            tracing::warn!(?alert, "packet rejected by signing policy");
                            if events.send(ConnectionEvent::SecurityAlert(alert)).await.is_err() {
                                return;
                            }
                        }
                        continue;
                    }
                    Some(Incoming::Frame(frame)) => *frame,
                };
                let now = Instant::now();
                if let MavMessage::HEARTBEAT(hb) = &frame.message
                    && is_autopilot_heartbeat(hb)
                {
                    let sysid = u8::try_from(frame.header.system_id).unwrap_or(u8::MAX);
                    let identity = VehicleIdentity {
                        system_id: sysid,
                        component_id: frame.header.component_id,
                        mav_type: hb.mavtype,
                        autopilot: hb.autopilot,
                    };
                    match &mut vehicle {
                        // First vehicle seen: lock onto it. Others are still forwarded as messages
                        // (foreign-vehicle / foreign-GCS detection belongs to the security layer).
                        None => {
                            monitor.set_vehicle(sysid);
                            vehicle = Some(VehicleTrack {
                                identity: identity.clone(),
                                last_heartbeat: now,
                                connected: false,
                                streams_requested_at: None,
                                stream_retries: 0,
                                attitude_seen: false,
                            });
                        }
                        Some(v) if v.identity.system_id == sysid => {
                            monitor.set_vehicle(sysid);
                            v.last_heartbeat = now;
                        }
                        Some(_) => {}
                    }
                    if let Some(v) = vehicle.as_mut().filter(|v| v.identity.system_id == sysid && !v.connected) {
                        v.connected = true;
                        v.identity = identity.clone();
                        v.attitude_seen = false;
                        v.stream_retries = 0;
                        tracing::info!(sysid, ?identity.mav_type, "vehicle connected");
                        if events.send(ConnectionEvent::VehicleConnected(identity)).await.is_err() {
                            return;
                        }
                        if options.request_streams {
                            request_streams(&sender, &v.identity).await;
                            v.streams_requested_at = Some(now);
                        }
                    }
                }
                if let Some(v) = vehicle.as_mut()
                    && u32::from(v.identity.system_id) == frame.header.system_id
                    && mavlink::Message::message_id(&frame.message) == ATTITUDE_ID
                {
                    v.attitude_seen = true;
                }
                for sec_ev in monitor.on_frame(&frame, now) {
                    if events.send(ConnectionEvent::Security(sec_ev)).await.is_err() {
                        return;
                    }
                }
                if events.send(ConnectionEvent::Message(Box::new(frame))).await.is_err() {
                    return;
                }
            }

            _ = heartbeat.tick() => {
                if let Err(err) = sender.send(&gcs_heartbeat()).await {
                    tracing::warn!(%err, "failed to queue GCS heartbeat");
                }
                let current_stats = link.stats();
                stats.send_replace(current_stats);
                for sec_ev in monitor.on_stats(&current_stats, Instant::now()) {
                    if events.send(ConnectionEvent::Security(sec_ev)).await.is_err() {
                        return;
                    }
                }

                if let Some(v) = vehicle.as_mut().filter(|v| v.connected && options.request_streams)
                    && !v.attitude_seen
                    && v.stream_retries < options.stream_max_retries
                    && v.streams_requested_at.is_some_and(|t| t.elapsed() >= options.stream_retry_after)
                {
                    v.stream_retries += 1;
                    tracing::info!(retry = v.stream_retries, "no ATTITUDE yet, re-requesting telemetry rates");
                    request_streams(&sender, &v.identity).await;
                    v.streams_requested_at = Some(Instant::now());
                }
            }

            _ = async { if let Some(d) = lost_deadline { sleep_until(d).await } }, if lost_deadline.is_some() => {
                if let Some(v) = vehicle.as_mut() {
                    v.connected = false;
                    let silent_for = v.last_heartbeat.elapsed();
                    tracing::warn!(sysid = v.identity.system_id, ?silent_for, "vehicle lost");
                    if events
                        .send(ConnectionEvent::VehicleLost { system_id: v.identity.system_id, silent_for })
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{MavHeader, decode_datagram, encode_v2};
    use tokio::net::UdpSocket;

    fn vehicle_heartbeat() -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        })
    }

    fn fast_options() -> ConnectionOptions {
        ConnectionOptions {
            heartbeat_interval: Duration::from_millis(50),
            vehicle_timeout: Duration::from_millis(300),
            request_streams: true,
            stream_retry_after: Duration::from_secs(60),
            stream_max_retries: 0,
            monitor: crate::security::MonitorConfig::default(),
        }
    }

    /// A fake autopilot on a UDP socket that talks to the GCS's listening port.
    struct FakeVehicle {
        socket: UdpSocket,
        gcs: std::net::SocketAddr,
        seq: u8,
        signer: Option<crate::security::Signer>,
        system_id: u8,
        component_id: u8,
    }

    impl FakeVehicle {
        async fn new(gcs: std::net::SocketAddr) -> Self {
            Self {
                socket: UdpSocket::bind("127.0.0.1:0").await.unwrap(),
                gcs,
                seq: 0,
                signer: None,
                system_id: 1,
                component_id: 1,
            }
        }

        async fn send(&mut self, msg: &MavMessage) {
            let header = MavHeader {
                system_id: u32::from(self.system_id),
                component_id: self.component_id,
                sequence: self.seq,
            };
            self.seq = self.seq.wrapping_add(1);
            let bytes = match &self.signer {
                Some(s) => crate::link::encode_v2_signed(header, msg, s).unwrap(),
                None => encode_v2(header, msg).unwrap(),
            };
            self.socket.send_to(&bytes, self.gcs).await.unwrap();
        }

        /// Signature check results of everything the GCS sends us for `dur`.
        async fn collect_checked(
            &self,
            dur: Duration,
        ) -> Vec<Result<crate::security::Signature, RejectReason>> {
            let mut out = Vec::new();
            let mut buf = vec![0u8; 2048];
            let deadline = Instant::now() + dur;
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for raw in crate::link::codec_raw_packets_for_tests(&buf[..n]) {
                    out.push(crate::security::check(&raw, self.signer.as_ref()));
                }
            }
            out
        }

        /// Collect everything the GCS sends us for `dur`.
        async fn collect(&self, dur: Duration) -> Vec<MavMessage> {
            let mut out = Vec::new();
            let mut buf = vec![0u8; 2048];
            let deadline = Instant::now() + dur;
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f {
                        out.push(f.message);
                    }
                }
            }
            out
        }
    }

    async fn next_non_message(conn: &mut Connection) -> ConnectionEvent {
        loop {
            let ev = tokio::time::timeout(Duration::from_secs(5), conn.next_event())
                .await
                .expect("timed out waiting for event")
                .expect("connection closed");
            if !matches!(ev, ConnectionEvent::Message(_)) {
                return ev;
            }
        }
    }

    async fn open_local() -> Connection {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        Connection::start(link, fast_options())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn detects_vehicle_requests_streams_and_heartbeats() {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let mut conn = Connection::start(link, fast_options());
        let mut vehicle = FakeVehicle::new(addr).await;

        vehicle.send(&vehicle_heartbeat()).await;
        match next_non_message(&mut conn).await {
            ConnectionEvent::VehicleConnected(id) => {
                assert_eq!(id.system_id, 1);
                assert_eq!(id.mav_type, MavType::MAV_TYPE_QUADROTOR);
            }
            other => panic!("expected VehicleConnected, got {other:?}"),
        }

        let received = vehicle.collect(Duration::from_millis(250)).await;
        let gcs_heartbeats = received
            .iter()
            .filter(
                |m| matches!(m, MavMessage::HEARTBEAT(hb) if hb.mavtype == MavType::MAV_TYPE_GCS),
            )
            .count();
        assert!(
            gcs_heartbeats >= 2,
            "expected periodic GCS heartbeats, got {gcs_heartbeats}"
        );

        let requested: Vec<u32> = received
            .iter()
            .filter_map(|m| match m {
                MavMessage::COMMAND_LONG(c)
                    if c.command == MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL =>
                {
                    assert_eq!(c.target_system, 1);
                    Some(c.param1 as u32)
                }
                _ => None,
            })
            .collect();
        for (id, _) in DEFAULT_STREAM_RATES {
            assert!(requested.contains(id), "missing interval request for {id}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reports_loss_and_reconnect() {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let mut conn = Connection::start(link, fast_options());
        let mut vehicle = FakeVehicle::new(addr).await;

        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        // Go silent: loss must be reported after ~vehicle_timeout.
        match next_non_message(&mut conn).await {
            ConnectionEvent::VehicleLost {
                system_id,
                silent_for,
            } => {
                assert_eq!(system_id, 1);
                assert!(silent_for >= Duration::from_millis(300));
            }
            other => panic!("expected VehicleLost, got {other:?}"),
        }

        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gcs_heartbeats_do_not_count_as_vehicle() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut other_gcs = FakeVehicle::new(addr).await;
        other_gcs.send(&gcs_heartbeat()).await;
        // A foreign GCS is reported (security monitor), its frame is forwarded as a message,
        // and it is never treated as a vehicle.
        let mut saw_message = false;
        let mut saw_foreign = false;
        for _ in 0..2 {
            let ev = tokio::time::timeout(Duration::from_secs(2), conn.next_event())
                .await
                .unwrap()
                .unwrap();
            match ev {
                ConnectionEvent::Message(_) => saw_message = true,
                ConnectionEvent::Security(crate::security::SecurityEvent::ForeignGcs {
                    ..
                }) => {
                    saw_foreign = true;
                }
                other => panic!("unexpected event {other:?}"),
            }
        }
        assert!(saw_message && saw_foreign);
        let next = tokio::time::timeout(Duration::from_millis(400), conn.next_event()).await;
        assert!(next.is_err(), "unexpected event {next:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn stats_count_received_packets() {
        let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = link.local_addr().unwrap();
        let mut conn = Connection::start(link, fast_options());
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        vehicle.seq = vehicle.seq.wrapping_add(2); // drop two sequence numbers
        vehicle.send(&vehicle_heartbeat()).await;
        let _ = next_non_message(&mut conn).await;
        tokio::time::sleep(Duration::from_millis(150)).await; // let a heartbeat tick publish stats
        let s = conn.stats();
        assert_eq!(s.rx_packets, 2);
        assert_eq!(s.lost_packets, 2);
        assert!(s.tx_packets >= 1);
    }

    use crate::security::{Signature, Signer, SigningKey};

    async fn open_signed(passphrase: &str) -> Connection {
        let key = SigningKey::from_passphrase(passphrase).unwrap();
        Connection::open_with(
            "udp:127.0.0.1:0".parse().unwrap(),
            LinkOptions {
                signer: Some(Signer::new(&key, 0)),
            },
            fast_options(),
        )
        .await
        .unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn signed_link_rejects_unsigned_vehicle_and_alerts() {
        let mut conn = open_signed("team").await;
        assert!(conn.is_signing());
        let mut vehicle = FakeVehicle::new(conn.local_addr().unwrap()).await;
        for _ in 0..3 {
            vehicle.send(&vehicle_heartbeat()).await;
        }
        match next_non_message(&mut conn).await {
            ConnectionEvent::SecurityAlert(a) => {
                assert_eq!(a.reason, RejectReason::Unsigned);
                assert_eq!(a.system_id, 1);
                assert_eq!(a.last_message_id, 0);
            }
            other => panic!("expected SecurityAlert, got {other:?}"),
        }
        // Throttled: the next two packets do not raise new alerts, and the vehicle never "connects".
        let next = tokio::time::timeout(Duration::from_millis(400), conn.next_event()).await;
        assert!(next.is_err(), "unexpected event {next:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(conn.stats().rejected_unsigned, 3);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn signed_link_rejects_wrong_key() {
        let mut conn = open_signed("team").await;
        let mut vehicle = FakeVehicle::new(conn.local_addr().unwrap()).await;
        vehicle.signer = Some(Signer::new(
            &SigningKey::from_passphrase("attacker").unwrap(),
            0,
        ));
        vehicle.send(&vehicle_heartbeat()).await;
        match next_non_message(&mut conn).await {
            ConnectionEvent::SecurityAlert(a) => assert_eq!(a.reason, RejectReason::BadSignature),
            other => panic!("expected SecurityAlert, got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn signed_link_with_matching_key_connects_and_signs_outgoing() {
        let mut conn = open_signed("team").await;
        let mut vehicle = FakeVehicle::new(conn.local_addr().unwrap()).await;
        vehicle.signer = Some(Signer::new(
            &SigningKey::from_passphrase("team").unwrap(),
            7,
        ));
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));
        let checked = vehicle.collect_checked(Duration::from_millis(200)).await;
        assert!(!checked.is_empty());
        assert!(
            checked.iter().all(|c| *c == Ok(Signature::Verified)),
            "every GCS packet must carry a valid signature: {checked:?}"
        );
    }

    #[test]
    fn alert_throttle_counts_between_alerts() {
        let rejected = RejectedFrame {
            header: MavHeader {
                system_id: 9,
                component_id: 190,
                sequence: 0,
            },
            message_id: 76,
            version: mavlink::MavlinkVersion::V2,
            reason: RejectReason::Unsigned,
        };
        let mut t = AlertThrottle::default();
        let t0 = Instant::now();
        assert_eq!(t.on_rejected(&rejected, t0).map(|a| a.count), Some(1));
        assert!(
            t.on_rejected(&rejected, t0 + Duration::from_secs(1))
                .is_none()
        );
        assert!(
            t.on_rejected(&rejected, t0 + Duration::from_secs(2))
                .is_none()
        );
        let again = t.on_rejected(&rejected, t0 + ALERT_REPEAT).unwrap();
        assert_eq!(again.count, 3);
        assert_eq!(again.last_message_id, 76);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn foreign_gcs_heartbeat_emits_security_event() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut other_gcs = FakeVehicle::new(addr).await;
        other_gcs.system_id = 255;
        other_gcs.component_id = 190;
        other_gcs.send(&gcs_heartbeat()).await;

        match next_non_message(&mut conn).await {
            ConnectionEvent::Security(crate::security::SecurityEvent::ForeignGcs {
                system_id,
                component_id,
            }) => {
                assert_eq!(system_id, 255);
                assert_eq!(component_id, 190);
            }
            other => panic!("expected Security(ForeignGcs), got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn foreign_command_long_emits_security_event() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        let mut other_gcs = FakeVehicle::new(addr).await;
        other_gcs.system_id = 255;
        other_gcs.component_id = 190;
        let cmd = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
            target_system: 1,
            target_component: 1,
            command: MavCmd::MAV_CMD_DO_SET_MODE,
            confirmation: 0,
            param1: 4.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            param5: 0.0,
            param6: 0.0,
            param7: 0.0,
        });
        other_gcs.send(&cmd).await;

        match next_non_message(&mut conn).await {
            ConnectionEvent::Security(crate::security::SecurityEvent::ForeignCommand {
                system_id,
                component_id,
                message_id,
                command,
                count,
            }) => {
                assert_eq!(system_id, 255);
                assert_eq!(component_id, 190);
                assert_eq!(message_id, 76);
                assert_eq!(command, Some(176));
                assert_eq!(count, 1);
            }
            other => panic!("expected Security(ForeignCommand), got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn vehicle_mode_change_emits_mode_changed() {
        let mut conn = open_local().await;
        let addr = conn.local_addr().unwrap();
        let mut vehicle = FakeVehicle::new(addr).await;
        vehicle.send(&vehicle_heartbeat()).await;
        assert!(matches!(
            next_non_message(&mut conn).await,
            ConnectionEvent::VehicleConnected(_)
        ));

        let mut hb4 = vehicle_heartbeat();
        if let MavMessage::HEARTBEAT(ref mut d) = hb4 {
            d.custom_mode = 4;
        }
        vehicle.send(&hb4).await;

        match next_non_message(&mut conn).await {
            ConnectionEvent::Security(crate::security::SecurityEvent::ModeChanged {
                from,
                to,
                expected,
            }) => {
                assert_eq!(from, 0);
                assert_eq!(to, 4);
                assert!(!expected);
            }
            other => panic!("expected Security(ModeChanged), got {other:?}"),
        }
    }
}
