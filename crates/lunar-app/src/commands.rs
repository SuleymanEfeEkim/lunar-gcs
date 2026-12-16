//! Vehicle flight commands, error mappings, and command dispatch logic.

use lunar_core::command::{CommandClient, CommandError};
use lunar_core::link::LinkError;
use lunar_core::security::arm_gate::ArmBlocker;

/// UI error with a Turkish user explanation and technical detail string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiError {
    pub message_tr: String,
    pub detail: String,
}

impl UiError {
    pub fn new(message_tr: impl Into<String>, detail: impl ToString) -> Self {
        Self {
            message_tr: message_tr.into(),
            detail: detail.to_string(),
        }
    }
}

impl std::fmt::Display for UiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.message_tr, self.detail)
    }
}

impl std::error::Error for UiError {}

/// Outcome of an executed flight command delivered to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutcome {
    pub name: String,
    pub result: Result<(), UiError>,
}

/// Maps transport and link errors to friendly user explanations in the current language
/// (`lunar_core::lang`). OS error texts are replaced by our own wording because Windows
/// returns them in the system locale, not the UI language.
pub fn map_link_error(err: &LinkError) -> UiError {
    use lunar_core::lang::{describe_io_error, pick};
    match err {
        LinkError::Io(e) if e.kind() == std::io::ErrorKind::AddrInUse => UiError::new(
            pick(
                "Bu port başka bir program tarafından kullanılıyor (Mission Planner veya başka bir GCS açık olabilir). Farklı bir port seçin.",
                "This port is already used by another program (Mission Planner or another GCS may be open). Choose a different port.",
            ),
            describe_io_error(e),
        ),
        LinkError::Io(e) => UiError::new(
            pick("Bağlantı hatası", "Connection error"),
            describe_io_error(e),
        ),
        LinkError::InvalidAddress(addr) => UiError::new(
            pick("Geçersiz bağlantı adresi", "Invalid connection address"),
            addr.to_string(),
        ),
        LinkError::ConnectTimeout(addr) => UiError::new(
            pick("Bağlantı zaman aşımına uğradı", "The connection timed out"),
            addr.to_string(),
        ),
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
                UiError::new(
                    if lunar_core::lang::is_english() {
                        format!("{port} is used by another program (Mission Planner may be open)")
                    } else {
                        format!(
                            "{port} başka bir program tarafından kullanılıyor (Mission Planner açık olabilir)"
                        )
                    },
                    e.to_string(),
                )
            } else {
                UiError::new(
                    format!("{}: {e}", pick("Seri port hatası", "Serial port error")),
                    e.to_string(),
                )
            }
        }
        LinkError::Closed => UiError::new(
            pick(
                "Bağlantı koptu veya kapandı",
                "The connection was lost or closed",
            ),
            "link closed".to_string(),
        ),
        LinkError::Encode(e) => UiError::new(
            pick("Mesaj kodlama hatası", "Message encoding error"),
            e.to_string(),
        ),
    }
}

fn arm_blocker_label(blocker: &ArmBlocker, detailed_params: bool) -> &'static str {
    use lunar_core::lang::pick;
    match blocker {
        ArmBlocker::UnsignedLink => pick(
            "İmzasız bağlantı (link signing kapalı)",
            "Unsigned link (link signing disabled)",
        ),
        ArmBlocker::VehicleNotSigning => pick(
            "Araç imzalamıyor (doğrulanmış imza yok)",
            "Vehicle is not signing (no verified signature)",
        ),
        ArmBlocker::Mavlink1Link => pick(
            "MAVLink 1 trafiği tespit edildi",
            "MAVLink 1 traffic detected",
        ),
        ArmBlocker::ForeignGcsActive => pick(
            "Son 30 sn içinde yabancı GCS veya yetkisiz komut tespit edildi",
            "Foreign GCS or unauthorized command detected in the last 30 s",
        ),
        ArmBlocker::LinkDegraded => pick(
            "Bağlantı kalitesi bozuk (yüksek paket kaybı)",
            "Link quality degraded (high packet loss)",
        ),
        ArmBlocker::ParamsNotLoaded => {
            if detailed_params {
                pick(
                    "Parametreler henüz tam olarak indirilmedi",
                    "Parameters have not finished downloading yet",
                )
            } else {
                pick("Parametreler henüz yüklenmedi", "Parameters not loaded yet")
            }
        }
        ArmBlocker::FailsafeMisconfigured => pick(
            "Kritik failsafe ayarları hatalı veya devre dışı",
            "Critical failsafe settings are misconfigured or disabled",
        ),
    }
}

/// Maps command execution errors from `lunar_core` to UI errors in the current language.
pub fn map_cmd_error(err: CommandError) -> UiError {
    use lunar_core::lang::{is_english, pick};
    match err {
        CommandError::Rejected { result, reasons } => {
            let detail = if reasons.is_empty() {
                format!("{result:?}")
            } else {
                format!("{result:?}: {}", reasons.join("; "))
            };
            let message_tr = if reasons.is_empty() {
                pick("Araç reddetti", "Vehicle rejected").to_string()
            } else if is_english() {
                format!("Vehicle rejected: {}", reasons.join(", "))
            } else {
                format!("Araç reddetti: {}", reasons.join(", "))
            };
            UiError::new(message_tr, detail)
        }
        CommandError::Timeout => UiError::new(
            pick(
                "Araç yanıt vermedi (zaman aşımı)",
                "Vehicle did not respond (timeout)",
            ),
            "command timed out with no ACK",
        ),
        CommandError::NoVehicle => UiError::new(
            pick("Bağlı araç yok", "No vehicle connected"),
            "no vehicle connected",
        ),
        CommandError::Blocked(blockers) => {
            let reasons: Vec<&'static str> = blockers
                .iter()
                .map(|b| arm_blocker_label(b, false))
                .collect();
            let msg = if is_english() {
                format!("Arm blocked: {}", reasons.join(", "))
            } else {
                format!("Arm engellendi: {}", reasons.join(", "))
            };
            UiError::new(msg, format!("{blockers:?}"))
        }
        CommandError::InvalidInput(msg) => {
            let err_msg = if is_english() {
                format!("Invalid parameter: {msg}")
            } else {
                format!("Geçersiz parametre: {msg}")
            };
            UiError::new(err_msg, msg)
        }
        CommandError::PreconditionFailed(msg) => {
            let text = match msg.as_str() {
                "vehicle must be armed before takeoff" => pick(
                    "Kalkış için araç önce arm edilmeli",
                    "Vehicle must be armed before takeoff",
                )
                .to_string(),
                "vehicle must be in GUIDED mode for takeoff" => pick(
                    "Kalkış için GUIDED modunda olmalı",
                    "Vehicle must be in GUIDED mode for takeoff",
                )
                .to_string(),
                "vehicle must be armed before starting mission" => pick(
                    "Görevi başlatmak için araç önce arm edilmeli",
                    "Vehicle must be armed before starting mission",
                )
                .to_string(),
                "vehicle must be disarmed before reboot" => pick(
                    "Yeniden başlatmak için araç önce disarm edilmeli",
                    "Vehicle must be disarmed before reboot",
                )
                .to_string(),
                _ => msg.clone(),
            };
            UiError::new(text, msg)
        }
        CommandError::Link(err) => map_link_error(&err),
    }
}

/// Helper function to ensure an active vehicle connection exists.
fn require_client(client: Option<&CommandClient>) -> Result<&CommandClient, UiError> {
    client.ok_or_else(|| {
        UiError::new(
            lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected"),
            "no vehicle connected",
        )
    })
}

/// Arm vehicle motors.
pub async fn arm(client: Option<&CommandClient>, force: bool) -> Result<(), UiError> {
    let client = require_client(client)?;
    client.arm(force).await.map_err(map_cmd_error)?;
    Ok(())
}

/// Disarm vehicle motors.
pub async fn disarm(client: Option<&CommandClient>, force: bool) -> Result<(), UiError> {
    let client = require_client(client)?;
    client.disarm(force).await.map_err(map_cmd_error)?;
    Ok(())
}

/// Set vehicle flight mode.
pub async fn set_mode(client: Option<&CommandClient>, mode: u32) -> Result<(), UiError> {
    let client = require_client(client)?;
    client.set_mode(mode).await.map_err(map_cmd_error)?;
    Ok(())
}

/// Arm vehicle then takeoff to relative altitude (1..=120 m).
pub async fn takeoff(client: Option<&CommandClient>, alt_m: f32) -> Result<(), UiError> {
    let client = require_client(client)?;
    if !client.is_armed() {
        client.arm(false).await.map_err(map_cmd_error)?;
    }
    client.takeoff(alt_m).await.map_err(map_cmd_error)?;
    Ok(())
}

/// Command vehicle to land at current location.
pub async fn land(client: Option<&CommandClient>) -> Result<(), UiError> {
    let client = require_client(client)?;
    client.land().await.map_err(map_cmd_error)?;
    Ok(())
}

/// Command vehicle to Return to Launch.
pub async fn rtl(client: Option<&CommandClient>) -> Result<(), UiError> {
    let client = require_client(client)?;
    client.rtl().await.map_err(map_cmd_error)?;
    Ok(())
}

/// Start active mission on the vehicle (switches to AUTO mode and starts mission).
pub async fn start_mission(client: Option<&CommandClient>) -> Result<(), UiError> {
    let client = require_client(client)?;
    client.start_mission().await.map_err(map_cmd_error)?;
    Ok(())
}

/// Navigate to target coordinate in GUIDED mode.
pub async fn goto(
    client: Option<&CommandClient>,
    lat: f64,
    lon: f64,
    alt: f32,
) -> Result<(), UiError> {
    let client = require_client(client)?;
    client.goto(lat, lon, alt).await.map_err(map_cmd_error)?;
    Ok(())
}

/// Returns list of active pre-arm blockers in the current language.
pub fn arm_blockers(client: Option<&CommandClient>) -> Result<Vec<String>, UiError> {
    let client = require_client(client)?;
    let blockers = client.arm_blockers();
    let list = blockers
        .iter()
        .map(|b| arm_blocker_label(b, true).to_string())
        .collect();
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
    use lunar_core::link::{LinkConfig, LinkOptions, decode_datagram, encode_v2};
    use mavlink::MavHeader;
    use mavlink::dialects::ardupilotmega::{
        COMMAND_ACK_DATA, COMMAND_LONG_DATA, HEARTBEAT_DATA, MavAutopilot, MavCmd, MavMessage,
        MavModeFlag, MavResult, MavState, MavType, STATUSTEXT_DATA,
    };
    use std::time::Duration;
    use tokio::net::UdpSocket;

    struct TestFakeVehicle {
        socket: UdpSocket,
        gcs_addr: std::net::SocketAddr,
        seq: u8,
    }

    impl TestFakeVehicle {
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
            let bytes = encode_v2(header, msg).unwrap();
            self.socket.send_to(&bytes, self.gcs_addr).await.unwrap();
        }

        async fn wait_command_long(&self, dur: Duration) -> Option<COMMAND_LONG_DATA> {
            let deadline = tokio::time::Instant::now() + dur;
            let mut buf = vec![0u8; 2048];
            while let Ok(Ok((n, _))) =
                tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buf)).await
            {
                for (_, f) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    if let Some(f) = f
                        && let MavMessage::COMMAND_LONG(c) = f.message
                    {
                        return Some(c);
                    }
                }
            }
            None
        }
    }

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

    fn command_ack(command: MavCmd, result: MavResult) -> MavMessage {
        MavMessage::COMMAND_ACK(COMMAND_ACK_DATA {
            command,
            result,
            progress: 0,
            result_param2: 0,
            target_system: 255,
            target_component: 190,
        })
    }

    fn statustext(text: &str) -> MavMessage {
        let mut bytes = [0u8; 50];
        let src = text.as_bytes();
        let len = src.len().min(50);
        bytes[..len].copy_from_slice(&src[..len]);
        MavMessage::STATUSTEXT(STATUSTEXT_DATA {
            severity: mavlink::dialects::ardupilotmega::MavSeverity::MAV_SEVERITY_WARNING,
            text: bytes.into(),
            id: 0,
            chunk_seq: 0,
        })
    }

    async fn setup_test_rig(
        allow_blocked_arm: bool,
    ) -> (Connection, TestFakeVehicle, CommandClient) {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = TestFakeVehicle::new(gcs_addr).await;

        let config: LinkConfig = format!("udp:127.0.0.1:{gcs_port}").parse().unwrap();
        let link_opts = LinkOptions::default();
        let conn_opts = ConnectionOptions {
            allow_blocked_arm,
            auto_param_pull: false,
            request_streams: false,
            ..Default::default()
        };

        let mut conn = Connection::open_with(config, link_opts, conn_opts)
            .await
            .unwrap();
        let client = conn.commands();

        // Send initial heartbeat to get vehicle recognized
        vehicle.send(&vehicle_heartbeat(0, false)).await;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        loop {
            let ev = tokio::time::timeout_at(deadline, conn.next_event())
                .await
                .expect("timeout waiting for vehicle")
                .expect("link closed");
            if matches!(ev, ConnectionEvent::VehicleConnected(_)) {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;

        (conn, vehicle, client)
    }

    // 1. arm ACK accepted → Ok
    #[tokio::test(flavor = "multi_thread")]
    async fn test_arm_ack_accepted() {
        let (mut conn, mut vehicle, client) = setup_test_rig(true).await;
        let pump = tokio::spawn(async move { while let Some(_ev) = conn.next_event().await {} });

        let arm_task = tokio::spawn(async move { arm(Some(&client), false).await });

        let cmd = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive ARM command");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_COMPONENT_ARM_DISARM);
        assert_eq!(cmd.param1, 1.0);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = arm_task.await.unwrap();
        assert!(res.is_ok(), "expected Ok, got {res:?}");
        pump.abort();
    }

    // 2. rejected with STATUSTEXT reasons → Err containing the reasons
    #[tokio::test(flavor = "multi_thread")]
    async fn test_rejected_with_statustext_reasons() {
        let (mut conn, mut vehicle, client) = setup_test_rig(true).await;
        let pump = tokio::spawn(async move { while let Some(_ev) = conn.next_event().await {} });

        vehicle
            .send(&statustext("PreArm: Compass not calibrated"))
            .await;
        tokio::time::sleep(Duration::from_millis(40)).await;

        let arm_task = tokio::spawn(async move { arm(Some(&client), false).await });

        let cmd = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive ARM command");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_COMPONENT_ARM_DISARM);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                MavResult::MAV_RESULT_DENIED,
            ))
            .await;

        let res = arm_task.await.unwrap();
        match res {
            Err(e) => {
                assert!(
                    e.message_tr.contains("Compass not calibrated")
                        || e.detail.contains("Compass not calibrated")
                );
            }
            Ok(()) => panic!("expected Err with rejection reasons, got Ok"),
        }
        pump.abort();
    }

    // 3. takeoff sends arm then takeoff
    #[tokio::test(flavor = "multi_thread")]
    async fn test_takeoff_sends_arm_then_takeoff() {
        let (mut conn, mut vehicle, client) = setup_test_rig(true).await;
        let pump = tokio::spawn(async move { while let Some(_ev) = conn.next_event().await {} });

        // Vehicle is in GUIDED mode (mode 4) but disarmed
        vehicle.send(&vehicle_heartbeat(4, false)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;

        let takeoff_task = tokio::spawn(async move { takeoff(Some(&client), 15.0).await });

        // 1. Must receive ARM command first
        let cmd1 = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive initial ARM command");
        assert_eq!(cmd1.command, MavCmd::MAV_CMD_COMPONENT_ARM_DISARM);
        assert_eq!(cmd1.param1, 1.0);

        // Acknowledge ARM and send heartbeat showing armed + GUIDED
        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;
        vehicle.send(&vehicle_heartbeat(4, true)).await;

        // 2. Must receive TAKEOFF command second
        let cmd2 = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive NAV_TAKEOFF command");
        assert_eq!(cmd2.command, MavCmd::MAV_CMD_NAV_TAKEOFF);
        assert_eq!(cmd2.param7, 15.0);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_NAV_TAKEOFF,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = takeoff_task.await.unwrap();
        assert!(res.is_ok(), "takeoff failed: {res:?}");
        pump.abort();
    }

    // 4. set_mode(17) sent for pause
    #[tokio::test(flavor = "multi_thread")]
    async fn test_set_mode_17_sent_for_pause() {
        let (mut conn, mut vehicle, client) = setup_test_rig(false).await;
        let pump = tokio::spawn(async move { while let Some(_ev) = conn.next_event().await {} });

        let pause_task = tokio::spawn(async move { set_mode(Some(&client), 17).await });

        let cmd = vehicle
            .wait_command_long(Duration::from_millis(500))
            .await
            .expect("vehicle did not receive DO_SET_MODE command");
        assert_eq!(cmd.command, MavCmd::MAV_CMD_DO_SET_MODE);
        assert_eq!(cmd.param2, 17.0);

        vehicle
            .send(&command_ack(
                MavCmd::MAV_CMD_DO_SET_MODE,
                MavResult::MAV_RESULT_ACCEPTED,
            ))
            .await;

        let res = pause_task.await.unwrap();
        assert!(res.is_ok(), "pause command failed: {res:?}");
        pump.abort();
    }

    // 5. no vehicle → Turkish "Bağlı araç yok"
    #[tokio::test]
    async fn test_no_vehicle_returns_turkish_bagli_arac_yok() {
        let arm_res = arm(None, false).await;
        assert_eq!(
            arm_res,
            Err(UiError::new("Bağlı araç yok", "no vehicle connected"))
        );

        let disarm_res = disarm(None, false).await;
        assert_eq!(
            disarm_res,
            Err(UiError::new("Bağlı araç yok", "no vehicle connected"))
        );

        let mode_res = set_mode(None, 4).await;
        assert_eq!(
            mode_res,
            Err(UiError::new("Bağlı araç yok", "no vehicle connected"))
        );

        let takeoff_res = takeoff(None, 10.0).await;
        assert_eq!(
            takeoff_res,
            Err(UiError::new("Bağlı araç yok", "no vehicle connected"))
        );

        let land_res = land(None).await;
        assert_eq!(
            land_res,
            Err(UiError::new("Bağlı araç yok", "no vehicle connected"))
        );

        let rtl_res = rtl(None).await;
        assert_eq!(
            rtl_res,
            Err(UiError::new("Bağlı araç yok", "no vehicle connected"))
        );

        let mission_res = start_mission(None).await;
        assert_eq!(
            mission_res,
            Err(UiError::new("Bağlı araç yok", "no vehicle connected"))
        );

        let goto_res = goto(None, 39.0, 35.0, 10.0).await;
        assert_eq!(
            goto_res,
            Err(UiError::new("Bağlı araç yok", "no vehicle connected"))
        );

        let blockers_res = arm_blockers(None);
        assert_eq!(
            blockers_res,
            Err(UiError::new("Bağlı araç yok", "no vehicle connected"))
        );
    }

    #[test]
    fn test_english_error_mapping_and_reset() {
        // Thread-local language: other tests running in parallel keep Turkish.
        lunar_core::lang::with_language(true, || {
            let link_err = map_link_error(&LinkError::Closed);
            assert_eq!(link_err.message_tr, "The connection was lost or closed");

            let cmd_err = map_cmd_error(CommandError::Timeout);
            assert_eq!(cmd_err.message_tr, "Vehicle did not respond (timeout)");
        });
        assert!(!lunar_core::lang::is_english());
    }
}
