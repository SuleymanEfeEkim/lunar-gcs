//! Background session managing vehicle connection, telemetry updates,
//! and event logs without blocking the UI thread.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use lunar_core::command::CommandClient;
use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
use lunar_core::link::{LinkConfig, LinkError, MavMessage};

use crate::commands::{CommandOutcome, UiError};
use crate::telemetry::Telemetry;

/// Status of the active GCS session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionStatus {
    #[default]
    Idle,
    Connecting,
    Waiting,
    Connected,
    Lost,
}

/// Severity level for event log entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSeverity {
    Emergency,
    Alert,
    Critical,
    Error,
    Warning,
    Notice,
    Info,
    Debug,
}

/// Converts MAVLink severity integer (0–7) to [`EventSeverity`].
pub fn from_mav_severity(sev: u8) -> EventSeverity {
    match sev {
        0 => EventSeverity::Emergency,
        1 => EventSeverity::Alert,
        2 => EventSeverity::Critical,
        3 => EventSeverity::Error,
        4 => EventSeverity::Warning,
        5 => EventSeverity::Notice,
        6 => EventSeverity::Info,
        _ => EventSeverity::Debug,
    }
}

/// Source of an event log entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSource {
    Vehicle,
    Gcs,
}

/// A single bounded event log entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventItem {
    pub time: SystemTime,
    pub severity: EventSeverity,
    pub text: String,
    pub source: EventSource,
}

/// Snapshot of link layer statistics.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinkStatsSnapshot {
    pub rx_packets: u64,
    pub tx_packets: u64,
    pub lost_packets: u64,
    pub loss_percent: f32,
    pub rx_bytes_per_sec: f32,
}

impl From<lunar_core::link::LinkStats> for LinkStatsSnapshot {
    fn from(s: lunar_core::link::LinkStats) -> Self {
        Self {
            rx_packets: s.rx_packets,
            tx_packets: s.tx_packets,
            lost_packets: s.lost_packets,
            loss_percent: s.loss_percent,
            rx_bytes_per_sec: s.rx_bytes_per_sec,
        }
    }
}

/// Shared state snapshot readable by the UI thread without blocking.
#[derive(Debug, Clone, Default)]
pub struct SessionSnapshot {
    pub status: SessionStatus,
    pub telemetry: Telemetry,
    pub telemetry_at: Option<Instant>,
    pub link_stats: Option<LinkStatsSnapshot>,
    pub is_signing: bool,
    pub lost_silent_for_s: Option<f32>,
    pub last_error: Option<String>,
    pub events: VecDeque<EventItem>,
}

impl SessionSnapshot {
    pub fn push_event(&mut self, severity: EventSeverity, text: String, source: EventSource) {
        if self.events.len() >= 200 {
            self.events.pop_front();
        }
        self.events.push_back(EventItem {
            time: SystemTime::now(),
            severity,
            text,
            source,
        });
    }
}

/// Maps transport and link errors to friendly Turkish user explanations.
pub fn map_link_error(err: &LinkError) -> String {
    match err {
        LinkError::Io(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            "Bu port başka bir program tarafından kullanılıyor (Mission Planner veya başka bir GCS açık olabilir). Farklı bir port seçin.".to_string()
        }
        LinkError::Io(e) => {
            format!("Giriş/çıkış (I/O) bağlantı hatası: {e}")
        }
        LinkError::InvalidAddress(addr) => {
            format!("Geçersiz bağlantı adresi: {addr}")
        }
        LinkError::ConnectTimeout(addr) => {
            format!("Bağlantı zaman aşımına uğradı: {addr}")
        }
        LinkError::Serial(e) => {
            let lower = e.to_lowercase();
            if lower.contains("access is denied")
                || lower.contains("permission denied")
                || lower.contains("os error 5")
                || lower.contains("ebusy")
                || lower.contains("eacces")
                || lower.contains("device or resource busy")
            {
                let port = e.split(':').next().unwrap_or("Port").trim();
                format!("{port} başka bir program tarafından kullanılıyor (Mission Planner açık olabilir)")
            } else {
                format!("Seri port hatası: {e}")
            }
        }
        LinkError::Closed => "Bağlantı koptu veya kapandı".to_string(),
        LinkError::Encode(e) => format!("Mesaj kodlama hatası: {e}"),
    }
}

enum SessionCmd {
    Connect {
        link: String,
        options: Option<ConnectionOptions>,
    },
    Disconnect,
    Shutdown,
}

/// The main application session. Owns a background worker thread with a tokio runtime.
pub struct Session {
    cmd_tx: tokio::sync::mpsc::UnboundedSender<SessionCmd>,
    shared: Arc<std::sync::RwLock<SessionSnapshot>>,
    commands: Arc<std::sync::RwLock<Option<CommandClient>>>,
    outcome_tx: tokio::sync::mpsc::UnboundedSender<CommandOutcome>,
    outcome_rx: Arc<std::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<CommandOutcome>>>,
    rt_handle: Option<tokio::runtime::Handle>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    _bg_thread: Option<std::thread::JoinHandle<()>>,
}

impl Session {
    /// Creates a new session with default connection options.
    pub fn new(repaint: impl Fn() + Send + Sync + 'static) -> Self {
        Self::with_default_options(repaint, None)
    }

    /// Creates a new session with custom default connection options (useful for testing).
    pub fn with_default_options(
        repaint: impl Fn() + Send + Sync + 'static,
        custom_opts: Option<ConnectionOptions>,
    ) -> Self {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<SessionCmd>();
        let shared = Arc::new(std::sync::RwLock::new(SessionSnapshot::default()));
        let shared_clone = Arc::clone(&shared);
        let commands = Arc::new(std::sync::RwLock::new(None));
        let commands_clone = Arc::clone(&commands);
        let (outcome_tx, outcome_rx) = tokio::sync::mpsc::unbounded_channel::<CommandOutcome>();
        let outcome_rx = Arc::new(std::sync::Mutex::new(outcome_rx));
        let repaint_box: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        let repaint_for_thread = Arc::clone(&repaint_box);

        let (handle_tx, handle_rx) = std::sync::mpsc::sync_channel::<tokio::runtime::Handle>(1);

        let bg_thread = std::thread::Builder::new()
            .name("lunar-session-worker".to_string())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(r) => r,
                    Err(e) => {
                        tracing::error!("Failed to create tokio runtime for session: {e}");
                        return;
                    }
                };

                let _ = handle_tx.send(rt.handle().clone());

                rt.block_on(async move {
                    run_session_worker(
                        &mut cmd_rx,
                        &shared_clone,
                        &commands_clone,
                        repaint_for_thread,
                        custom_opts,
                    )
                    .await;
                });
            })
            .ok();

        let rt_handle = handle_rx.recv().ok();

        Self {
            cmd_tx,
            shared,
            commands,
            outcome_tx,
            outcome_rx,
            rt_handle,
            repaint: repaint_box,
            _bg_thread: bg_thread,
        }
    }

    /// Returns the currently active `CommandClient`, if any.
    pub fn command_client(&self) -> Option<CommandClient> {
        self.commands
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Polls a single pending command outcome.
    pub fn poll_outcome(&self) -> Option<CommandOutcome> {
        self.outcome_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .try_recv()
            .ok()
    }

    /// Drains and returns all pending command outcomes.
    pub fn poll_outcomes(&self) -> Vec<CommandOutcome> {
        let mut list = Vec::new();
        if let Ok(mut rx) = self.outcome_rx.lock() {
            while let Ok(outcome) = rx.try_recv() {
                list.push(outcome);
            }
        }
        list
    }

    /// Asynchronously executes a command future on the session runtime and posts the outcome.
    pub fn execute_command(
        &self,
        name: impl Into<String>,
        fut: impl std::future::Future<Output = Result<(), UiError>> + Send + 'static,
    ) {
        let name = name.into();
        let outcome_tx = self.outcome_tx.clone();
        let repaint = Arc::clone(&self.repaint);
        if let Some(handle) = &self.rt_handle {
            handle.spawn(async move {
                let result = fut.await;
                let _ = outcome_tx.send(CommandOutcome { name, result });
                repaint();
            });
        } else {
            let _ = outcome_tx.send(CommandOutcome {
                name,
                result: Err(UiError::new("Bağlı araç yok", "runtime not available")),
            });
            repaint();
        }
    }

    /// Dispatches an Arm command.
    pub fn send_arm(&self, force: bool) {
        let client = self.command_client();
        self.execute_command("Arm", async move {
            crate::commands::arm(client.as_ref(), force).await
        });
    }

    /// Dispatches a Disarm command.
    pub fn send_disarm(&self, force: bool) {
        let client = self.command_client();
        self.execute_command("Disarm", async move {
            crate::commands::disarm(client.as_ref(), force).await
        });
    }

    /// Dispatches a mode change command.
    pub fn send_set_mode(&self, mode: u32) {
        let client = self.command_client();
        let mode_name = lunar_core::vehicle::copter_mode_name(mode).unwrap_or("Mod");
        self.execute_command(format!("Mod ({mode_name})"), async move {
            crate::commands::set_mode(client.as_ref(), mode).await
        });
    }

    /// Dispatches a Takeoff command.
    pub fn send_takeoff(&self, alt_m: f32) {
        let client = self.command_client();
        self.execute_command("Kalkış", async move {
            crate::commands::takeoff(client.as_ref(), alt_m).await
        });
    }

    /// Dispatches a Land command.
    pub fn send_land(&self) {
        let client = self.command_client();
        self.execute_command("İniş", async move {
            crate::commands::land(client.as_ref()).await
        });
    }

    /// Dispatches an RTL command.
    pub fn send_rtl(&self) {
        let client = self.command_client();
        self.execute_command(
            "RTL",
            async move { crate::commands::rtl(client.as_ref()).await },
        );
    }

    /// Dispatches a start mission command.
    pub fn send_start_mission(&self) {
        let client = self.command_client();
        self.execute_command("Görev başlat", async move {
            crate::commands::start_mission(client.as_ref()).await
        });
    }

    /// Dispatches a Pause command (sets BRAKE mode 17).
    pub fn send_pause(&self) {
        let client = self.command_client();
        self.execute_command("Duraklat", async move {
            crate::commands::set_mode(client.as_ref(), 17).await
        });
    }

    /// Dispatches a Goto command.
    pub fn send_goto(&self, lat: f64, lon: f64, alt: f32) {
        let client = self.command_client();
        self.execute_command("Buraya git", async move {
            crate::commands::goto(client.as_ref(), lat, lon, alt).await
        });
    }

    /// Returns active arm blockers if connected.
    pub fn arm_blockers(&self) -> Result<Vec<String>, UiError> {
        let client = self.command_client();
        crate::commands::arm_blockers(client.as_ref())
    }

    /// Asynchronously initiates a connection to the specified link target.
    pub fn connect(&self, link: &str) {
        let _ = self.cmd_tx.send(SessionCmd::Connect {
            link: link.to_string(),
            options: None,
        });
    }

    /// Asynchronously initiates a connection with custom options.
    pub fn connect_with_options(&self, link: &str, options: ConnectionOptions) {
        let _ = self.cmd_tx.send(SessionCmd::Connect {
            link: link.to_string(),
            options: Some(options),
        });
    }

    /// Disconnects from the current vehicle.
    pub fn disconnect(&self) {
        let _ = self.cmd_tx.send(SessionCmd::Disconnect);
    }

    /// Returns a non-blocking clone of the latest shared state.
    pub fn snapshot(&self) -> SessionSnapshot {
        self.shared
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Clears the last recorded error.
    pub fn clear_error(&self) {
        let mut lock = self
            .shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.last_error = None;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(SessionCmd::Shutdown);
    }
}

async fn run_session_worker(
    cmd_rx: &mut tokio::sync::mpsc::UnboundedReceiver<SessionCmd>,
    shared: &Arc<std::sync::RwLock<SessionSnapshot>>,
    commands: &Arc<std::sync::RwLock<Option<CommandClient>>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    default_custom_opts: Option<ConnectionOptions>,
) {
    let mut current_conn: Option<Connection> = None;
    let mut last_repaint = Instant::now();
    let mut ticker = tokio::time::interval(Duration::from_millis(100));

    loop {
        if let Some(conn) = current_conn.as_mut() {
            tokio::select! {
                cmd = cmd_rx.recv() => {
                    let Some(cmd) = cmd else { break };
                    match cmd {
                        SessionCmd::Connect { link, options } => {
                            current_conn = None;
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            handle_connect(&link, options.or(default_custom_opts.clone()), shared, commands, &repaint, &mut current_conn).await;
                        }
                        SessionCmd::Disconnect => {
                            current_conn = None;
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Idle;
                            lock.push_event(EventSeverity::Info, "Bağlantı kesildi".to_string(), EventSource::Gcs);
                            drop(lock);
                            repaint();
                        }
                        SessionCmd::Shutdown => {
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            break;
                        }
                    }
                }
                ev = conn.next_event() => {
                    let mut dirty = false;
                    match ev {
                        Some(ConnectionEvent::VehicleConnected(v)) => {
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Connected;
                            lock.lost_silent_for_s = None;
                            let text = format!("Araç bağlandı (Sistem ID: {})", v.system_id);
                            lock.push_event(EventSeverity::Info, text, EventSource::Gcs);
                            dirty = true;
                        }
                        Some(ConnectionEvent::VehicleLost { system_id: _, silent_for }) => {
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Lost;
                            lock.lost_silent_for_s = Some(silent_for.as_secs_f32());
                            let text = format!("Bağlantı koptu ({:.0} sn sessiz)", silent_for.as_secs_f32());
                            lock.push_event(EventSeverity::Warning, text, EventSource::Vehicle);
                            dirty = true;
                        }
                        Some(ConnectionEvent::Message(frame)) => {
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            if crate::telemetry::apply(&mut lock.telemetry, &frame) {
                                lock.telemetry_at = Some(Instant::now());
                                dirty = true;
                            }
                            if let MavMessage::STATUSTEXT(t) = &frame.message {
                                let raw_bytes: Vec<u8> = t.text.iter().copied().take_while(|&b| b != 0).collect();
                                let text = String::from_utf8_lossy(&raw_bytes).trim().to_string();
                                let sev = from_mav_severity(t.severity as u8);
                                lock.push_event(sev, text, EventSource::Vehicle);
                                dirty = true;
                            }
                        }
                        Some(ConnectionEvent::LinkClosed) | None => {
                            current_conn = None;
                            *commands.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                            let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                            lock.status = SessionStatus::Idle;
                            lock.push_event(EventSeverity::Warning, "Bağlantı kapandı".to_string(), EventSource::Gcs);
                            dirty = true;
                        }
                        _ => {}
                    }
                    if dirty && last_repaint.elapsed() >= Duration::from_millis(33) {
                        last_repaint = Instant::now();
                        repaint();
                    }
                }
                _ = ticker.tick() => {
                    let mut lock = shared.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.link_stats = Some(conn.stats().into());
                    drop(lock);
                    if last_repaint.elapsed() >= Duration::from_millis(33) {
                        last_repaint = Instant::now();
                        repaint();
                    }
                }
            }
        } else {
            let Some(cmd) = cmd_rx.recv().await else {
                break;
            };
            match cmd {
                SessionCmd::Connect { link, options } => {
                    handle_connect(
                        &link,
                        options.or(default_custom_opts.clone()),
                        shared,
                        commands,
                        &repaint,
                        &mut current_conn,
                    )
                    .await;
                }
                SessionCmd::Disconnect => {
                    *commands
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    let mut lock = shared
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    lock.status = SessionStatus::Idle;
                    drop(lock);
                    repaint();
                }
                SessionCmd::Shutdown => {
                    *commands
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    break;
                }
            }
        }
    }
}

async fn handle_connect(
    link_str: &str,
    options: Option<ConnectionOptions>,
    shared: &Arc<std::sync::RwLock<SessionSnapshot>>,
    commands: &Arc<std::sync::RwLock<Option<CommandClient>>>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
    conn_out: &mut Option<Connection>,
) {
    {
        let mut lock = shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock.status = SessionStatus::Connecting;
        lock.last_error = None;
        lock.push_event(
            EventSeverity::Info,
            format!("Bağlanılıyor: {link_str}"),
            EventSource::Gcs,
        );
    }
    repaint();

    let config: LinkConfig = match link_str.parse() {
        Ok(c) => c,
        Err(e) => {
            let err_msg = map_link_error(&e);
            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.status = SessionStatus::Idle;
            lock.last_error = Some(err_msg.clone());
            lock.push_event(EventSeverity::Error, err_msg, EventSource::Gcs);
            drop(lock);
            repaint();
            return;
        }
    };

    let opts = options.unwrap_or_else(|| ConnectionOptions {
        request_streams: true,
        auto_param_pull: false,
        ..Default::default()
    });

    let link_opts = lunar_core::link::LinkOptions::default();

    match Connection::open_with(config, link_opts, opts).await {
        Ok(c) => {
            let is_signing = c.is_signing();
            let cmd_client = c.commands();
            *conn_out = Some(c);
            *commands
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(cmd_client);
            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.status = SessionStatus::Waiting;
            lock.is_signing = is_signing;
            lock.last_error = None;
            lock.push_event(
                EventSeverity::Info,
                "Bağlantı açıldı, araç bekleniyor…".to_string(),
                EventSource::Gcs,
            );
            drop(lock);
            repaint();
        }
        Err(e) => {
            let err_msg = map_link_error(&e);
            *commands
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            let mut lock = shared
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lock.status = SessionStatus::Idle;
            lock.last_error = Some(err_msg.clone());
            lock.push_event(EventSeverity::Error, err_msg, EventSource::Gcs);
            drop(lock);
            repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::MavHeader;
    use mavlink::dialects::ardupilotmega::{
        HEARTBEAT_DATA, MavAutopilot, MavMessage, MavModeFlag, MavState, MavType,
    };
    use tokio::net::UdpSocket;

    fn vehicle_heartbeat(custom_mode: u32, armed: bool) -> MavMessage {
        let mut base_mode = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
        if armed {
            base_mode |= MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED;
        }
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    struct FakeVehicle {
        socket: UdpSocket,
        gcs_addr: std::net::SocketAddr,
        seq: u8,
    }

    impl FakeVehicle {
        async fn new(gcs_addr: std::net::SocketAddr) -> Self {
            let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            Self {
                socket,
                gcs_addr,
                seq: 0,
            }
        }

        async fn send(&mut self, msg: &MavMessage) {
            let header = MavHeader {
                system_id: 1,
                component_id: 1,
                sequence: self.seq,
            };
            self.seq = self.seq.wrapping_add(1);
            let bytes = lunar_core::link::encode_v2(header, msg).unwrap();
            self.socket.send_to(&bytes, self.gcs_addr).await.unwrap();
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_connect_and_heartbeat_to_connected() {
        // Ephemeral GCS bind port
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Session::new(|| ());
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"));

        // Wait until Waiting or Connecting
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            let st = session.snapshot().status;
            if st == SessionStatus::Waiting {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        // Send heartbeats from vehicle
        for _ in 0..5 {
            vehicle.send(&vehicle_heartbeat(0, true)).await;
            tokio::time::sleep(Duration::from_millis(30)).await;
        }

        // Verify connected and mode set
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut connected = false;
        while Instant::now() < deadline {
            let snap = session.snapshot();
            if snap.status == SessionStatus::Connected {
                assert_eq!(snap.telemetry.armed, Some(true));
                assert_eq!(snap.telemetry.mode_name, Some("STABILIZE"));
                connected = true;
                break;
            }
            vehicle.send(&vehicle_heartbeat(0, true)).await;
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert!(connected, "session did not transition to Connected");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_silence_leads_to_lost() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let fast_opts = ConnectionOptions {
            vehicle_timeout: Duration::from_millis(250),
            ..Default::default()
        };
        let session = Session::with_default_options(|| (), Some(fast_opts));
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"));

        // Wait until connected
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat(0, true)).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Stop sending heartbeats; after >250ms silence it must transition to Lost
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut lost = false;
        while Instant::now() < deadline {
            if session.snapshot().status == SessionStatus::Lost {
                lost = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert!(lost, "session did not transition to Lost after silence");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_invalid_address_error() {
        let session = Session::new(|| ());
        session.connect("invalid_address_string");

        let deadline = Instant::now() + Duration::from_secs(1);
        let mut got_err = false;
        while Instant::now() < deadline {
            let snap = session.snapshot();
            if let Some(err) = snap.last_error {
                assert!(err.contains("Geçersiz bağlantı adresi"));
                assert_eq!(snap.status, SessionStatus::Idle);
                got_err = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(got_err, "expected invalid address error");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_session_disconnect() {
        let session = Session::new(|| ());
        session.disconnect();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(session.snapshot().status, SessionStatus::Idle);
    }
}
