//! RTK correction source runner (`Ntrip` and `Serial` base stations).

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_serial::SerialPortBuilderExt;

use crate::connection::VehicleIdentity;
use crate::lang::{describe_io_error, pick};
use crate::link::{LinkError, LinkSender, MavMessage, ZeroReadRetry};

use super::inject::rtcm_to_mavlink;
use super::ntrip::{ChunkedDecoder, NtripConfig, connect_ntrip_stream, gga_sentence};
use super::rtcm::RtcmParser;

const RATE_WINDOW: Duration = Duration::from_secs(2);
const INITIAL_BACKOFF: Duration = Duration::from_secs(2);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const GGA_INTERVAL: Duration = Duration::from_secs(10);

/// Source configuration for RTK correction injection.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RtkSource {
    Ntrip {
        host: String,
        port: u16,
        mountpoint: String,
        username: String,
        password: String,
        send_gga: bool,
    },
    Serial {
        port: String,
        baud: u32,
    },
}

/// Vehicle position snapshot used to emit NMEA `$GPGGA` sentences for VRS NTRIP casters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RtkPosition {
    pub lat: f64,
    pub lon: f64,
    pub alt_msl: f32,
    pub fix: u8,
    pub sats: u8,
}

/// Connection/streaming state of the RTK injector.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum RtkState {
    Connecting,
    Streaming,
    Error(String),
    #[default]
    Stopped,
}

/// Live RTK injection telemetry and counters.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RtkStatus {
    pub state: RtkState,
    pub bytes_per_s: f32,
    pub total_bytes: u64,
    pub frames_by_type: BTreeMap<u16, u64>,
    pub dropped: u64,
    pub last_frame_at: Option<Instant>,
}

/// Handle to a running RTK correction forwarder. Dropping it stops the background task.
#[derive(Debug)]
pub struct RtkHandle {
    status_rx: watch::Receiver<RtkStatus>,
    status_tx: watch::Sender<RtkStatus>,
    stop_tx: watch::Sender<bool>,
    task: Arc<std::sync::Mutex<Option<JoinHandle<()>>>>,
}

impl RtkHandle {
    /// Returns the latest RTK injector status snapshot.
    pub fn status(&self) -> RtkStatus {
        self.status_rx.borrow().clone()
    }

    /// Stops the RTK injector and sets its state to [`RtkState::Stopped`].
    pub fn stop(&self) {
        let _ = self.stop_tx.send(true);
        if let Some(handle) = self
            .task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            handle.abort();
        }
        self.status_tx.send_modify(|s| {
            s.state = RtkState::Stopped;
            s.bytes_per_s = 0.0;
        });
    }
}

impl Drop for RtkHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Entry point for starting an RTK correction injection task.
pub struct RtkInjector;

impl RtkInjector {
    /// Starts forwarding RTCM3 frames from `source` to the vehicle link as `GPS_RTCM_DATA`.
    ///
    /// Must be called from within a Tokio runtime context.
    pub fn start(
        source: RtkSource,
        sender: LinkSender,
        target: VehicleIdentity,
        position_rx: watch::Receiver<Option<RtkPosition>>,
    ) -> RtkHandle {
        let initial = RtkStatus {
            state: RtkState::Connecting,
            ..Default::default()
        };
        let (status_tx, status_rx) = watch::channel(initial);
        let (stop_tx, stop_rx) = watch::channel(false);

        tracing::info!(
            sysid = target.system_id,
            compid = target.component_id,
            "starting RTK correction injector"
        );

        let status_tx_task = status_tx.clone();
        let handle = tokio::spawn(async move {
            run_injector(source, sender, position_rx, status_tx_task, stop_rx).await;
        });

        RtkHandle {
            status_rx,
            status_tx,
            stop_tx,
            task: Arc::new(std::sync::Mutex::new(Some(handle))),
        }
    }
}

struct InjectorTracker {
    status: RtkStatus,
    rate_samples: VecDeque<(Instant, usize)>,
    seq: u8,
    parser: RtcmParser,
    status_tx: watch::Sender<RtkStatus>,
}

impl InjectorTracker {
    fn new(status_tx: watch::Sender<RtkStatus>) -> Self {
        let status = status_tx.borrow().clone();
        Self {
            status,
            rate_samples: VecDeque::new(),
            seq: 0,
            parser: RtcmParser::new(),
            status_tx,
        }
    }

    fn set_state(&mut self, state: RtkState) {
        if state != RtkState::Streaming {
            self.rate_samples.clear();
            self.status.bytes_per_s = 0.0;
        }
        self.status.state = state;
        self.publish();
    }

    fn refresh_rate(&mut self, now: Instant) {
        while let Some(&(t, _)) = self.rate_samples.front() {
            if now.saturating_duration_since(t) > RATE_WINDOW {
                self.rate_samples.pop_front();
            } else {
                break;
            }
        }
        let sum: usize = self.rate_samples.iter().map(|(_, n)| *n).sum();
        let window_secs = self
            .rate_samples
            .front()
            .map(|&(oldest, _)| {
                now.saturating_duration_since(oldest)
                    .as_secs_f32()
                    .clamp(0.25, RATE_WINDOW.as_secs_f32())
            })
            .unwrap_or(1.0);
        let new_rate = if sum == 0 {
            0.0
        } else {
            sum as f32 / window_secs
        };
        if (self.status.bytes_per_s - new_rate).abs() > 0.1 {
            self.status.bytes_per_s = new_rate;
            self.publish();
        }
    }

    /// Processes incoming RTCM bytes and sends `GPS_RTCM_DATA` frames.
    /// Returns `Err(())` only if the vehicle `LinkSender` is closed.
    async fn process_bytes(&mut self, bytes: &[u8], sender: &LinkSender) -> Result<(), ()> {
        if bytes.is_empty() {
            return Ok(());
        }
        let now = Instant::now();
        self.status.total_bytes = self.status.total_bytes.saturating_add(bytes.len() as u64);
        self.rate_samples.push_back((now, bytes.len()));
        self.refresh_rate(now);

        let frames = self.parser.push(bytes);
        for frame in frames {
            let msgs = rtcm_to_mavlink(&frame.raw, &mut self.seq);
            if msgs.is_empty() {
                self.status.dropped = self.status.dropped.saturating_add(1);
                tracing::warn!(
                    len = frame.raw.len(),
                    msg_type = ?frame.message_type,
                    "dropped oversized RTCM3 frame (>719 bytes)"
                );
                continue;
            }
            if let Some(mt) = frame.message_type {
                *self.status.frames_by_type.entry(mt).or_insert(0) += 1;
            }
            self.status.last_frame_at = Some(now);
            for data in msgs {
                if let Err(err) = sender.send(&MavMessage::GPS_RTCM_DATA(data)).await {
                    tracing::warn!(%err, "failed to send GPS_RTCM_DATA to vehicle");
                    if matches!(err, LinkError::Closed) {
                        return Err(());
                    }
                }
            }
        }
        self.publish();
        Ok(())
    }

    fn publish(&self) {
        self.status_tx.send_replace(self.status.clone());
    }
}

fn current_utc_hms() -> (u8, u8, u8) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let rem = secs % 86_400;
    let h = (rem / 3_600) as u8;
    let m = ((rem % 3_600) / 60) as u8;
    let s = (rem % 60) as u8;
    (h, m, s)
}

async fn wait_backoff_or_stop(backoff: Duration, stop_rx: &mut watch::Receiver<bool>) -> bool {
    if *stop_rx.borrow() {
        return true;
    }
    tokio::select! {
        _ = tokio::time::sleep(backoff) => *stop_rx.borrow(),
        _ = stop_rx.changed() => *stop_rx.borrow(),
    }
}

async fn run_injector(
    source: RtkSource,
    sender: LinkSender,
    position_rx: watch::Receiver<Option<RtkPosition>>,
    status_tx: watch::Sender<RtkStatus>,
    mut stop_rx: watch::Receiver<bool>,
) {
    let mut tracker = InjectorTracker::new(status_tx);

    match source {
        RtkSource::Ntrip {
            host,
            port,
            mountpoint,
            username,
            password,
            send_gga,
        } => {
            let cfg = NtripConfig {
                host,
                port,
                mountpoint,
                username,
                password,
                send_gga,
            };
            run_ntrip_loop(cfg, sender, position_rx, &mut tracker, &mut stop_rx).await;
        }
        RtkSource::Serial { port, baud } => {
            run_serial_loop(port, baud, sender, &mut tracker, &mut stop_rx).await;
        }
    }

    tracker.set_state(RtkState::Stopped);
}

async fn run_ntrip_loop(
    cfg: NtripConfig,
    sender: LinkSender,
    position_rx: watch::Receiver<Option<RtkPosition>>,
    tracker: &mut InjectorTracker,
    stop_rx: &mut watch::Receiver<bool>,
) {
    let mut backoff = INITIAL_BACKOFF;
    let mut first_attempt = true;

    loop {
        if *stop_rx.borrow() {
            return;
        }
        if first_attempt {
            tracker.set_state(RtkState::Connecting);
            first_attempt = false;
        }

        let stream_res = tokio::select! {
            res = connect_ntrip_stream(&cfg) => res,
            _ = stop_rx.changed() => return,
        };

        let mut stream = match stream_res {
            Ok(s) => s,
            Err(err) => {
                let fatal = err.is_fatal();
                let msg = err.to_string();
                tracing::warn!(error = %msg, fatal, "NTRIP connection failed");
                tracker.set_state(RtkState::Error(msg));
                if fatal {
                    // Wait until stopped so the UI continues displaying the configuration error.
                    let _ = stop_rx.changed().await;
                    return;
                }
                if wait_backoff_or_stop(backoff, stop_rx).await {
                    return;
                }
                backoff = (backoff * 2).min(MAX_BACKOFF);
                tracker.set_state(RtkState::Connecting);
                continue;
            }
        };

        backoff = INITIAL_BACKOFF;
        tracker.parser.reset();
        tracker.set_state(RtkState::Streaming);
        let mut chunked = ChunkedDecoder::new();

        if !stream.leftover.is_empty() {
            let initial_payload = if stream.chunked {
                match chunked.push(&stream.leftover) {
                    Ok(p) => p,
                    Err(e) => {
                        tracker.set_state(RtkState::Error(e.to_string()));
                        if wait_backoff_or_stop(backoff, stop_rx).await {
                            return;
                        }
                        backoff = (backoff * 2).min(MAX_BACKOFF);
                        continue;
                    }
                }
            } else {
                std::mem::take(&mut stream.leftover)
            };
            if tracker
                .process_bytes(&initial_payload, &sender)
                .await
                .is_err()
            {
                return;
            }
        }

        let mut buf = [0u8; 4096];
        let mut gga_ticker = tokio::time::interval(GGA_INTERVAL);
        gga_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut rate_ticker = tokio::time::interval(Duration::from_millis(500));
        rate_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        let disconnected_err: Option<String> = loop {
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        return;
                    }
                }
                _ = rate_ticker.tick() => {
                    tracker.refresh_rate(Instant::now());
                }
                _ = gga_ticker.tick(), if cfg.send_gga => {
                    let pos_opt = *position_rx.borrow();
                    if let Some(pos) = pos_opt {
                        let gga = gga_sentence(
                            pos.lat,
                            pos.lon,
                            pos.alt_msl,
                            pos.fix,
                            pos.sats,
                            current_utc_hms(),
                        );
                        if let Err(err) = stream.writer.write_all(gga.as_bytes()).await {
                            tracing::debug!(%err, "failed to send GPGGA to NTRIP caster");
                            break Some(describe_io_error(&err));
                        }
                    }
                }
                read_res = stream.reader.read(&mut buf) => {
                    match read_res {
                        Ok(0) => {
                            break Some(
                                pick(
                                    "NTRIP sunucusu bağlantıyı kapattı",
                                    "NTRIP caster closed the connection",
                                )
                                .to_string(),
                            );
                        }
                        Ok(n) => {
                            let payload = if stream.chunked {
                                match chunked.push(&buf[..n]) {
                                    Ok(p) => p,
                                    Err(e) => break Some(e.to_string()),
                                }
                            } else {
                                buf[..n].to_vec()
                            };
                            if tracker.process_bytes(&payload, &sender).await.is_err() {
                                return;
                            }
                            if stream.chunked && chunked.is_done() {
                                break Some(
                                    pick("NTRIP akışı sonlandı", "NTRIP stream ended")
                                        .to_string(),
                                );
                            }
                        }
                        Err(err) => {
                            break Some(describe_io_error(&err));
                        }
                    }
                }
            }
        };

        if let Some(err_msg) = disconnected_err {
            tracing::warn!(error = %err_msg, "NTRIP stream interrupted, reconnecting");
            tracker.set_state(RtkState::Error(err_msg));
            if wait_backoff_or_stop(backoff, stop_rx).await {
                return;
            }
            backoff = (backoff * 2).min(MAX_BACKOFF);
            tracker.set_state(RtkState::Connecting);
        }
    }
}

async fn run_serial_loop(
    port: String,
    baud: u32,
    sender: LinkSender,
    tracker: &mut InjectorTracker,
    stop_rx: &mut watch::Receiver<bool>,
) {
    let trimmed_port = port.trim().to_string();
    if trimmed_port.is_empty() {
        tracker.set_state(RtkState::Error(
            pick("Seri port seçilmedi", "No serial port selected").to_string(),
        ));
        let _ = stop_rx.changed().await;
        return;
    }
    if baud == 0 {
        tracker.set_state(RtkState::Error(
            pick("Geçersiz baud hızı", "Invalid baud rate").to_string(),
        ));
        let _ = stop_rx.changed().await;
        return;
    }

    let mut backoff = INITIAL_BACKOFF;
    let mut first_attempt = true;

    loop {
        if *stop_rx.borrow() {
            return;
        }
        if first_attempt {
            tracker.set_state(RtkState::Connecting);
            first_attempt = false;
        }

        let stream = match tokio_serial::new(&trimmed_port, baud).open_native_async() {
            Ok(s) => ZeroReadRetry::serial(s),
            Err(err) => {
                let msg = format!("{trimmed_port}: {err}");
                tracing::warn!(error = %msg, "failed to open RTK serial base port");
                tracker.set_state(RtkState::Error(msg));
                if wait_backoff_or_stop(backoff, stop_rx).await {
                    return;
                }
                backoff = (backoff * 2).min(MAX_BACKOFF);
                tracker.set_state(RtkState::Connecting);
                continue;
            }
        };

        backoff = INITIAL_BACKOFF;
        tracker.parser.reset();
        tracker.set_state(RtkState::Streaming);

        let mut reader = stream;
        let mut buf = [0u8; 2048];
        let mut rate_ticker = tokio::time::interval(Duration::from_millis(500));
        rate_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        let err_msg = loop {
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        return;
                    }
                }
                _ = rate_ticker.tick() => {
                    tracker.refresh_rate(Instant::now());
                }
                res = reader.read(&mut buf) => {
                    match res {
                        Ok(0) => {
                            break pick(
                                "Seri baz istasyonu bağlantısı kesildi",
                                "Serial base station disconnected",
                            )
                            .to_string();
                        }
                        Ok(n) => {
                            if tracker.process_bytes(&buf[..n], &sender).await.is_err() {
                                return;
                            }
                        }
                        Err(err) => {
                            break describe_io_error(&err);
                        }
                    }
                }
            }
        };

        tracing::warn!(error = %err_msg, port = %trimmed_port, "RTK serial base interrupted");
        tracker.set_state(RtkState::Error(err_msg));
        if wait_backoff_or_stop(backoff, stop_rx).await {
            return;
        }
        backoff = (backoff * 2).min(MAX_BACKOFF);
        tracker.set_state(RtkState::Connecting);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{Link, LinkConfig, decode_datagram};
    use crate::rtk::rtcm::build_rtcm_frame;
    use mavlink::dialects::ardupilotmega::{MavAutopilot, MavType};
    use tokio::net::{TcpListener, UdpSocket};

    fn make_typed_rtcm(msg_type: u16, extra: &[u8]) -> Vec<u8> {
        let mut p = Vec::with_capacity(2 + extra.len());
        p.push(((msg_type >> 4) & 0xFF) as u8);
        p.push(((msg_type & 0x0F) << 4) as u8);
        p.extend_from_slice(extra);
        build_rtcm_frame(&p).unwrap()
    }

    #[tokio::test]
    #[ignore = "E2E NTRIP fake caster to fake vehicle UDP socket"]
    async fn ntrip_fake_caster_forwards_two_rtcm_frames_to_vehicle() {
        let caster = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let caster_addr = caster.local_addr().unwrap();

        let vehicle_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let vehicle_addr = vehicle_sock.local_addr().unwrap();

        let frame1 = make_typed_rtcm(1005, &[0x11, 0x22, 0x33, 0x44]);
        let frame2 = make_typed_rtcm(1077, &[0x55, 0x66, 0x77, 0x88, 0x99]);
        let f1_clone = frame1.clone();
        let f2_clone = frame2.clone();

        tokio::spawn(async move {
            let (mut sock, _) = caster.accept().await.unwrap();
            let mut req_buf = [0u8; 1024];
            let n = sock.read(&mut req_buf).await.unwrap();
            let req_text = String::from_utf8_lossy(&req_buf[..n]);
            assert!(req_text.starts_with("GET /TESTMNT HTTP/1.1\r\n"));
            sock.write_all(b"ICY 200 OK\r\n\r\n").await.unwrap();
            sock.write_all(&f1_clone).await.unwrap();
            sock.write_all(&f2_clone).await.unwrap();
            tokio::time::sleep(Duration::from_secs(2)).await;
        });

        let link = Link::open(LinkConfig::UdpClient {
            remote: vehicle_addr,
        })
        .await
        .unwrap();
        let (_pos_tx, pos_rx) = watch::channel(None);
        let handle = RtkInjector::start(
            RtkSource::Ntrip {
                host: caster_addr.ip().to_string(),
                port: caster_addr.port(),
                mountpoint: "TESTMNT".to_string(),
                username: "u".to_string(),
                password: "p".to_string(),
                send_gga: false,
            },
            link.sender(),
            VehicleIdentity {
                system_id: 1,
                component_id: 1,
                mav_type: MavType::MAV_TYPE_QUADROTOR,
                autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            },
            pos_rx,
        );

        let mut received_frames = Vec::new();
        let mut udp_buf = [0u8; 2048];
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        while received_frames.len() < 2 && tokio::time::Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            let (n, _) = tokio::time::timeout(remaining, vehicle_sock.recv_from(&mut udp_buf))
                .await
                .unwrap()
                .unwrap();
            for (_, frame) in decode_datagram(&udp_buf[..n], Instant::now()) {
                if let Some(f) = frame
                    && let MavMessage::GPS_RTCM_DATA(rtcm) = f.message
                {
                    received_frames.push(rtcm.data[..usize::from(rtcm.len)].to_vec());
                }
            }
        }

        assert_eq!(received_frames.len(), 2);
        assert_eq!(received_frames[0], frame1);
        assert_eq!(received_frames[1], frame2);

        let st = handle.status();
        assert_eq!(st.state, RtkState::Streaming);
        assert_eq!(st.frames_by_type.get(&1005), Some(&1));
        assert_eq!(st.frames_by_type.get(&1077), Some(&1));
        assert_eq!(st.dropped, 0);

        handle.stop();
        assert_eq!(handle.status().state, RtkState::Stopped);
    }
}
