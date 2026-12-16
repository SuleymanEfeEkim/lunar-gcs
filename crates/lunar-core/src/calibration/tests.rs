#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;
use tokio::net::UdpSocket;

use mavlink::dialects::ardupilotmega::{
    COMMAND_ACK_DATA, COMMAND_LONG_DATA, COMPASSMOT_STATUS_DATA, HEARTBEAT_DATA,
    MAG_CAL_PROGRESS_DATA, MAG_CAL_REPORT_DATA, MagCalStatus, MavAutopilot, MavCmd, MavModeFlag,
    MavResult, MavSensorOrientation, MavSeverity, MavState, MavType, RC_CHANNELS_DATA,
    STATUSTEXT_DATA,
};

use crate::calibration::{ACCEL_POS_LEVEL, ACCEL_POS_SUCCESS, CalibrationEvent};
use crate::connection::{Connection, ConnectionEvent, ConnectionOptions};
use crate::link::{Link, MavHeader, MavMessage, decode_datagram, encode_v2};

fn fast_options(allow_blocked_arm: bool) -> ConnectionOptions {
    ConnectionOptions {
        heartbeat_interval: Duration::from_millis(50),
        vehicle_timeout: Duration::from_millis(500),
        request_streams: false,
        stream_retry_after: Duration::from_secs(60),
        stream_max_retries: 0,
        monitor: crate::security::MonitorConfig::default(),
        allow_blocked_arm,
        ..ConnectionOptions::default()
    }
}

fn vehicle_heartbeat(custom_mode: u32, armed: bool) -> MavMessage {
    let mut base_mode = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
    if armed {
        base_mode = MavModeFlag::from_bits_truncate(base_mode.bits() | 0x80);
    }
    MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        custom_mode,
        mavtype: MavType::MAV_TYPE_QUADROTOR,
        autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
        base_mode,
        system_status: MavState::MAV_STATE_STANDBY,
        mavlink_version: 3,
    })
}

fn command_ack(cmd: MavCmd, result: MavResult) -> MavMessage {
    MavMessage::COMMAND_ACK(COMMAND_ACK_DATA {
        command: cmd,
        result,
        progress: 0,
        result_param2: 0,
        target_system: 255,
        target_component: 190,
    })
}

struct FakeVehicle {
    socket: UdpSocket,
    gcs: std::net::SocketAddr,
    seq: u8,
    system_id: u8,
    component_id: u8,
}

impl FakeVehicle {
    async fn new(gcs: std::net::SocketAddr) -> Self {
        Self {
            socket: UdpSocket::bind("127.0.0.1:0").await.unwrap(),
            gcs,
            seq: 0,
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
        let bytes = encode_v2(header, msg).unwrap();
        self.socket.send_to(&bytes, self.gcs).await.unwrap();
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

async fn setup_test_conn(allow_blocked_arm: bool) -> (Connection, FakeVehicle) {
    let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let addr = link.local_addr().unwrap();
    let conn = Connection::start(link, fast_options(allow_blocked_arm));
    let vehicle = FakeVehicle::new(addr).await;
    (conn, vehicle)
}

async fn wait_vehicle_connected(conn: &mut Connection, vehicle: &mut FakeVehicle) {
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
    tokio::time::sleep(Duration::from_millis(30)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn test_accel_position_handshake() {
    let (mut conn, mut vehicle) = setup_test_conn(false).await;
    wait_vehicle_connected(&mut conn, &mut vehicle).await;

    let calib = conn.calibrations();
    let mut events = calib.subscribe();

    // 1. Vehicle sends COMMAND_LONG MAV_CMD_ACCELCAL_VEHICLE_POS with param1 = 1 (Level)
    let pos_msg = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: 255,
        target_component: 190,
        command: MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS,
        confirmation: 0,
        param1: ACCEL_POS_LEVEL as f32,
        param2: 0.0,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    });
    vehicle.send(&pos_msg).await;

    // 2. GCS receives event AccelPosRequested with pos = 1
    let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("timeout waiting for accel pos event")
        .expect("channel error");

    match ev {
        CalibrationEvent::AccelPosRequested { pos, pos_name, .. } => {
            assert_eq!(pos, 1);
            assert_eq!(pos_name, "Level");
        }
        other => panic!("expected AccelPosRequested, got {other:?}"),
    }

    // 3. User responds with "Hazır" -> sends position 1
    calib
        .send_accel_pos(1)
        .await
        .expect("send_accel_pos failed");

    // 4. Vehicle receives COMMAND_LONG with MAV_CMD_ACCELCAL_VEHICLE_POS param1 = 1.0
    let cmd = vehicle
        .wait_command_long(Duration::from_secs(2))
        .await
        .expect("vehicle did not receive accel pos command");
    assert_eq!(cmd.command, MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS);
    assert_eq!(cmd.param1.round() as u32, 1);

    // 5. Vehicle completes with SUCCESS code
    let success_msg = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: 255,
        target_component: 190,
        command: MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS,
        confirmation: 0,
        param1: ACCEL_POS_SUCCESS as f32,
        param2: 0.0,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    });
    vehicle.send(&success_msg).await;

    // 6. GCS receives AccelComplete { success: true }
    let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("timeout waiting for accel complete")
        .expect("channel error");

    match ev {
        CalibrationEvent::AccelComplete { success, .. } => {
            assert!(success);
        }
        other => panic!("expected AccelComplete, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_compass_progress_report_accept() {
    let (mut conn, mut vehicle) = setup_test_conn(false).await;
    wait_vehicle_connected(&mut conn, &mut vehicle).await;

    let calib = conn.calibrations();
    let mut events = calib.subscribe();

    // 1. Vehicle sends MAG_CAL_PROGRESS
    let progress_msg = MavMessage::MAG_CAL_PROGRESS(MAG_CAL_PROGRESS_DATA {
        compass_id: 0,
        cal_mask: 1,
        cal_status: MagCalStatus::MAG_CAL_RUNNING_STEP_ONE,
        attempt: 1,
        completion_pct: 65,
        completion_mask: [0; 10],
        direction_x: 0.0,
        direction_y: 0.0,
        direction_z: 0.0,
    });
    vehicle.send(&progress_msg).await;

    let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("timeout waiting for compass progress")
        .expect("channel error");

    match ev {
        CalibrationEvent::CompassProgress {
            compass_id, pct, ..
        } => {
            assert_eq!(compass_id, 0);
            assert_eq!(pct, 65);
        }
        other => panic!("expected CompassProgress, got {other:?}"),
    }

    // 2. Vehicle sends MAG_CAL_REPORT (not autosaved)
    let report_msg = MavMessage::MAG_CAL_REPORT(MAG_CAL_REPORT_DATA {
        compass_id: 0,
        cal_mask: 1,
        cal_status: MagCalStatus::MAG_CAL_SUCCESS,
        fitness: 12.5,
        ofs_x: 10.0,
        ofs_y: -20.0,
        ofs_z: 5.0,
        diag_x: 1.0,
        diag_y: 1.0,
        diag_z: 1.0,
        offdiag_x: 0.0,
        offdiag_y: 0.0,
        offdiag_z: 0.0,
        orientation_confidence: 1.0,
        old_orientation: MavSensorOrientation::MAV_SENSOR_ROTATION_NONE,
        new_orientation: MavSensorOrientation::MAV_SENSOR_ROTATION_NONE,
        scale_factor: 1.0,
        autosaved: 0,
    });
    vehicle.send(&report_msg).await;

    let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("timeout waiting for compass report")
        .expect("channel error");

    match ev {
        CalibrationEvent::CompassReport {
            compass_id,
            fitness,
            autosaved,
            ..
        } => {
            assert_eq!(compass_id, 0);
            assert!((fitness - 12.5).abs() < 0.001);
            assert!(!autosaved);
        }
        other => panic!("expected CompassReport, got {other:?}"),
    }

    // 3. GCS accepts calibration
    let accept_handle = tokio::spawn({
        let calib = calib.clone();
        async move { calib.accept_compass_cal().await }
    });

    let cmd = vehicle
        .wait_command_long(Duration::from_secs(2))
        .await
        .expect("vehicle did not receive accept command");
    assert_eq!(cmd.command, MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL);
    vehicle
        .send(&command_ack(
            MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL,
            MavResult::MAV_RESULT_ACCEPTED,
        ))
        .await;

    accept_handle
        .await
        .unwrap()
        .expect("accept_compass_cal failed");

    // 4. Verify CompassComplete event
    let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("timeout waiting for compass complete")
        .expect("channel error");

    match ev {
        CalibrationEvent::CompassComplete {
            success,
            reboot_required,
        } => {
            assert!(success);
            assert!(reboot_required);
        }
        other => panic!("expected CompassComplete, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_rc_min_max_recording() {
    let (mut conn, mut vehicle) = setup_test_conn(false).await;
    wait_vehicle_connected(&mut conn, &mut vehicle).await;

    let calib = conn.calibrations();

    // 1. Initial channels packet to seed
    let initial_rc = MavMessage::RC_CHANNELS(RC_CHANNELS_DATA {
        time_boot_ms: 100,
        chan1_raw: 1500,
        chan2_raw: 1500,
        chan3_raw: 1000,
        chan4_raw: 1500,
        chan5_raw: 1500,
        chan6_raw: 1500,
        chan7_raw: 1500,
        chan8_raw: 1500,
        chan9_raw: 0,
        chan10_raw: 0,
        chan11_raw: 0,
        chan12_raw: 0,
        chan13_raw: 0,
        chan14_raw: 0,
        chan15_raw: 0,
        chan16_raw: 0,
        chan17_raw: 0,
        chan18_raw: 0,
        chancount: 8,
        rssi: 200,
    });
    vehicle.send(&initial_rc).await;
    tokio::time::sleep(Duration::from_millis(30)).await;

    // 2. Start calibration
    calib.start_rc_cal().await.expect("start_rc_cal failed");

    // 3. Send extreme stick positions: low extremes
    let rc_low = MavMessage::RC_CHANNELS(RC_CHANNELS_DATA {
        time_boot_ms: 200,
        chan1_raw: 1100,
        chan2_raw: 1050,
        chan3_raw: 980,
        chan4_raw: 1120,
        chan5_raw: 1500,
        chan6_raw: 1500,
        chan7_raw: 1500,
        chan8_raw: 1500,
        chan9_raw: 0,
        chan10_raw: 0,
        chan11_raw: 0,
        chan12_raw: 0,
        chan13_raw: 0,
        chan14_raw: 0,
        chan15_raw: 0,
        chan16_raw: 0,
        chan17_raw: 0,
        chan18_raw: 0,
        chancount: 8,
        rssi: 200,
    });
    vehicle.send(&rc_low).await;
    tokio::time::sleep(Duration::from_millis(30)).await;

    // 4. Send high extremes
    let rc_high = MavMessage::RC_CHANNELS(RC_CHANNELS_DATA {
        time_boot_ms: 300,
        chan1_raw: 1920,
        chan2_raw: 1950,
        chan3_raw: 2010,
        chan4_raw: 1890,
        chan5_raw: 1500,
        chan6_raw: 1500,
        chan7_raw: 1500,
        chan8_raw: 1500,
        chan9_raw: 0,
        chan10_raw: 0,
        chan11_raw: 0,
        chan12_raw: 0,
        chan13_raw: 0,
        chan14_raw: 0,
        chan15_raw: 0,
        chan16_raw: 0,
        chan17_raw: 0,
        chan18_raw: 0,
        chancount: 8,
        rssi: 200,
    });
    vehicle.send(&rc_high).await;
    tokio::time::sleep(Duration::from_millis(30)).await;

    // 5. Center sticks for trim
    let rc_center = MavMessage::RC_CHANNELS(RC_CHANNELS_DATA {
        time_boot_ms: 400,
        chan1_raw: 1510,
        chan2_raw: 1495,
        chan3_raw: 1000,
        chan4_raw: 1502,
        chan5_raw: 1500,
        chan6_raw: 1500,
        chan7_raw: 1500,
        chan8_raw: 1500,
        chan9_raw: 0,
        chan10_raw: 0,
        chan11_raw: 0,
        chan12_raw: 0,
        chan13_raw: 0,
        chan14_raw: 0,
        chan15_raw: 0,
        chan16_raw: 0,
        chan17_raw: 0,
        chan18_raw: 0,
        chancount: 8,
        rssi: 200,
    });
    vehicle.send(&rc_center).await;
    tokio::time::sleep(Duration::from_millis(30)).await;

    let trim_summary = calib.save_rc_trim().await.expect("save_rc_trim failed");
    assert_eq!(trim_summary.trim[0], 1510);
    assert_eq!(trim_summary.trim[1], 1495);
    assert_eq!(trim_summary.trim[2], 1000);
    assert_eq!(trim_summary.trim[3], 1502);

    // 6. Stop calibration and check full summary
    let final_summary = calib.stop_rc_cal().await.expect("stop_rc_cal failed");
    assert_eq!(final_summary.min[0], 1100);
    assert_eq!(final_summary.min[1], 1050);
    assert_eq!(final_summary.min[2], 980);
    assert_eq!(final_summary.min[3], 1120);

    assert_eq!(final_summary.max[0], 1920);
    assert_eq!(final_summary.max[1], 1950);
    assert_eq!(final_summary.max[2], 2010);
    assert_eq!(final_summary.max[3], 1890);
}

#[tokio::test(flavor = "multi_thread")]
async fn test_motor_test_refused_when_armed() {
    let (mut conn, mut vehicle) = setup_test_conn(false).await;

    // Send armed heartbeat
    vehicle.send(&vehicle_heartbeat(0, true)).await;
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
    tokio::time::sleep(Duration::from_millis(30)).await;

    let calib = conn.calibrations();

    // 1. Motor test must fail immediately while armed
    let res = calib.motor_test(1, 10.0, 2.0).await;
    assert!(res.is_err(), "motor test should be refused while armed");
    let err_str = res.unwrap_err().to_string();
    assert!(
        err_str.contains("armed"),
        "expected error to mention armed state, got: {err_str}"
    );

    // 2. Disarm vehicle
    vehicle.send(&vehicle_heartbeat(0, false)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;

    // 3. Motor test when disarmed succeeds
    let test_handle = tokio::spawn({
        let calib = calib.clone();
        async move { calib.motor_test(1, 10.0, 2.0).await }
    });

    let cmd = vehicle
        .wait_command_long(Duration::from_secs(2))
        .await
        .expect("vehicle did not receive motor test command");
    assert_eq!(cmd.command, MavCmd::MAV_CMD_DO_MOTOR_TEST);
    assert_eq!(cmd.param1 as u8, 1);
    assert_eq!(cmd.param3, 10.0);
    assert_eq!(cmd.param4, 2.0);

    vehicle
        .send(&command_ack(
            MavCmd::MAV_CMD_DO_MOTOR_TEST,
            MavResult::MAV_RESULT_ACCEPTED,
        ))
        .await;

    test_handle.await.unwrap().expect("motor test failed");
}

#[tokio::test(flavor = "multi_thread")]
async fn test_compassmot_status_decoding() {
    let (mut conn, mut vehicle) = setup_test_conn(false).await;
    wait_vehicle_connected(&mut conn, &mut vehicle).await;

    let calib = conn.calibrations();
    let mut events = calib.subscribe();

    let status_msg = MavMessage::COMPASSMOT_STATUS(COMPASSMOT_STATUS_DATA {
        throttle: 625, // 62.5 % (decipercent)
        current: 18.5,
        interference: 24,
        CompensationX: 0.12,
        CompensationY: -0.05,
        CompensationZ: 0.31,
    });
    vehicle.send(&status_msg).await;

    let ev = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("timeout waiting for compassmot status")
        .expect("channel error");

    match ev {
        CalibrationEvent::CompassMotStatus {
            throttle_pct,
            current_a,
            interference_pct,
            comp_x,
            comp_y,
            comp_z,
        } => {
            assert!((throttle_pct - 62.5).abs() < 0.01);
            assert!((current_a - 18.5).abs() < 0.01);
            assert_eq!(interference_pct, 24);
            assert!((comp_x - 0.12).abs() < 0.001);
            assert!((comp_y - (-0.05)).abs() < 0.001);
            assert!((comp_z - 0.31).abs() < 0.001);
        }
        other => panic!("expected CompassMotStatus, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_start_compassmot_command_and_ack() {
    let (mut conn, mut vehicle) = setup_test_conn(false).await;
    wait_vehicle_connected(&mut conn, &mut vehicle).await;

    let calib = conn.calibrations();

    let start_handle = tokio::spawn({
        let calib = calib.clone();
        async move { calib.start_compassmot().await }
    });

    let cmd = vehicle
        .wait_command_long(Duration::from_secs(2))
        .await
        .expect("vehicle did not receive compassmot command");
    assert_eq!(cmd.command, MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION);
    assert_eq!(cmd.target_system, 1);
    assert_eq!(cmd.target_component, 1);
    assert_eq!(cmd.param1, 0.0);
    assert_eq!(cmd.param2, 0.0);
    assert_eq!(cmd.param3, 0.0);
    assert_eq!(cmd.param4, 0.0);
    assert_eq!(cmd.param5, 0.0);
    assert_eq!(cmd.param6, 1.0);
    assert_eq!(cmd.param7, 0.0);

    vehicle
        .send(&command_ack(
            MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
            MavResult::MAV_RESULT_ACCEPTED,
        ))
        .await;

    let ack = start_handle
        .await
        .unwrap()
        .expect("start_compassmot failed");
    assert_eq!(ack, MavResult::MAV_RESULT_ACCEPTED);
}

#[tokio::test(flavor = "multi_thread")]
async fn test_start_compassmot_rejected_with_statustext() {
    let (mut conn, mut vehicle) = setup_test_conn(false).await;
    wait_vehicle_connected(&mut conn, &mut vehicle).await;

    let calib = conn.calibrations();

    let start_handle = tokio::spawn({
        let calib = calib.clone();
        async move { calib.start_compassmot().await }
    });

    let cmd = vehicle
        .wait_command_long(Duration::from_secs(2))
        .await
        .expect("vehicle did not receive compassmot command");
    assert_eq!(cmd.command, MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION);
    assert_eq!(cmd.param6, 1.0);

    let mut text_bytes = [0u8; 50];
    let msg = b"Throttle not zero";
    text_bytes[..msg.len()].copy_from_slice(msg);
    vehicle
        .send(&MavMessage::STATUSTEXT(STATUSTEXT_DATA {
            severity: MavSeverity::MAV_SEVERITY_CRITICAL,
            text: text_bytes.into(),
            id: 0,
            chunk_seq: 0,
        }))
        .await;
    vehicle
        .send(&command_ack(
            MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
            MavResult::MAV_RESULT_DENIED,
        ))
        .await;

    let err = start_handle
        .await
        .unwrap()
        .expect_err("expected rejected error");
    match err {
        crate::calibration::CalibrationError::Command(crate::command::CommandError::Rejected {
            result,
            reasons,
        }) => {
            assert_eq!(result, MavResult::MAV_RESULT_DENIED);
            assert!(reasons.iter().any(|r| r.contains("Throttle not zero")));
        }
        other => panic!("expected Command::Rejected, got {other:?}"),
    }
}

#[test]
fn compassmot_finish_is_command_ack_to_vehicle() {
    use mavlink::dialects::ardupilotmega::{MavAutopilot, MavCmd, MavMessage, MavResult, MavType};
    let target = crate::connection::VehicleIdentity {
        system_id: 7,
        component_id: 1,
        mav_type: MavType::MAV_TYPE_QUADROTOR,
        autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
    };
    match super::compassmot_finish_msg(&target) {
        MavMessage::COMMAND_ACK(ack) => {
            assert_eq!(ack.command, MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION);
            assert_eq!(ack.result, MavResult::MAV_RESULT_ACCEPTED);
            assert_eq!(ack.target_system, 7);
            assert_eq!(ack.target_component, 1);
        }
        other => panic!("expected COMMAND_ACK, got {other:?}"),
    }
}
