//! End-to-end test of the built-in simulation (Simulation page backend): downloads ArduPilot
//! SITL from firmware.ardupilot.org (cached under ~/.lunaruav/sitl), launches it, shares it on
//! the LAN through the UDP forwarder, and talks to it as two separate GCS clients. For each
//! frame it checks FRAME_CLASS/FRAME_TYPE, the motor-test order on real servo outputs, and
//! flies a GUIDED takeoff to prove the physics model and the firmware frame agree.
//!
//! Network + a few minutes. Run with:
//! LUNAR_MUTE=1 cargo test -p lunar-app --test sim_e2e -- --ignored --nocapture
//!
//! Uses SITL instance 1 (TCP 5770) and UDP 14560 so it does not clash with a SITL that is
//! already running on 5760 or a GCS listening on 14550.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::net::Ipv4Addr;
use std::time::Duration;

use lunar_app::sim::{SimConfig, SimFrame, SimManager, SimStatus, collect_lan_ipv4_addrs};
use lunar_core::connection::{
    Connection, ConnectionEvent, ConnectionOptions, set_message_interval,
};
use lunar_core::link::{LinkConfig, MavMessage};
use lunar_core::vehicle::{MODE_GUIDED, MODE_LAND};

const UDP_PORT: u16 = 14560;

async fn wait_running(sim: &SimManager, timeout: Duration) {
    let deadline = tokio::time::Instant::now() + timeout;
    let mut last = String::new();
    loop {
        let snap = sim.snapshot();
        if let Some(err) = &snap.last_error {
            panic!("simulation failed: {err}\nlogs: {:#?}", snap.logs);
        }
        let now = match &snap.status {
            SimStatus::Downloading {
                file_name,
                bytes_done,
                ..
            } => format!("Downloading {file_name} ({} kB)", bytes_done / 1024),
            other => format!("{other:?}"),
        };
        if now.split(" (").next() != last.split(" (").next() {
            println!("[sim] {now}");
        }
        last = now;
        if matches!(snap.status, SimStatus::Running { .. }) {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "SITL not running in time; logs: {:#?}",
            snap.logs
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Opens a GCS link and waits for the vehicle heartbeat.
async fn connect(link: &str) -> Connection {
    let cfg: LinkConfig = link.parse().unwrap();
    let opts = ConnectionOptions {
        allow_blocked_arm: true,
        ..ConnectionOptions::default()
    };
    let mut conn = Connection::open(cfg, opts).await.unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        match tokio::time::timeout_at(deadline, conn.next_event()).await {
            Ok(Some(ConnectionEvent::VehicleConnected(v))) => {
                println!("[{link}] vehicle sysid {} {:?}", v.system_id, v.mav_type);
                // The GCS stream set has no SERVO_OUTPUT_RAW (id 36); the motor check needs it.
                conn.sender()
                    .send(&set_message_interval(&v, 36, 10.0))
                    .await
                    .unwrap();
                return conn;
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => panic!("no heartbeat on {link}"),
        }
    }
}

/// Drains link events for `dur`, handing every message to `f`.
async fn pump(conn: &mut Connection, dur: Duration, mut f: impl FnMut(&MavMessage)) {
    let end = tokio::time::Instant::now() + dur;
    while let Ok(Some(ev)) = tokio::time::timeout_at(end, conn.next_event()).await {
        if let ConnectionEvent::Message(frame) = ev {
            f(&frame.message);
        }
    }
}

/// Runs a command future to completion while keeping the link's events drained.
async fn run_cmd<T: Send + 'static>(
    conn: &mut Connection,
    fut: impl std::future::Future<Output = T> + Send + 'static,
) -> T {
    let task = tokio::spawn(fut);
    while !task.is_finished() {
        pump(conn, Duration::from_millis(100), |_| {}).await;
    }
    task.await.unwrap()
}

/// Sends MAV_CMD_DO_MOTOR_TEST for `seq` and returns the servo outputs that rose above idle.
async fn spun_outputs(conn: &mut Connection, seq: u8) -> Vec<usize> {
    pump(conn, Duration::from_millis(1200), |_| {}).await;
    let client = conn.commands();
    let fire = tokio::spawn(async move { client.motor_test(seq, 10.0, 1.2).await });
    let mut max = [0u16; 8];
    pump(conn, Duration::from_millis(1300), |m| {
        if let MavMessage::SERVO_OUTPUT_RAW(s) = m {
            let v = [
                s.servo1_raw,
                s.servo2_raw,
                s.servo3_raw,
                s.servo4_raw,
                s.servo5_raw,
                s.servo6_raw,
                s.servo7_raw,
                s.servo8_raw,
            ];
            for (mx, x) in max.iter_mut().zip(v) {
                *mx = (*mx).max(x);
            }
        }
    })
    .await;
    let ack = fire.await.unwrap();
    assert!(ack.is_ok(), "motor test seq {seq} rejected: {ack:?}");
    max.iter()
        .enumerate()
        .filter(|(_, v)| **v > 1050)
        .map(|(i, _)| i + 1)
        .collect()
}

/// GUIDED takeoff to 5 m and a 10 s hover: a frame/model mismatch flips or drifts the vehicle.
async fn fly_check(conn: &mut Connection) {
    let client = conn.commands();
    let c = client.clone();
    let mode = run_cmd(conn, async move { c.set_mode(MODE_GUIDED).await }).await;
    println!("[fly] GUIDED: {mode:?}");

    // Fresh SITL needs GPS lock + EKF convergence before pre-arm checks pass.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(150);
    loop {
        let c = client.clone();
        let res = run_cmd(conn, async move { c.arm(false).await }).await;
        if matches!(&res, Ok(r) if format!("{r:?}") == "MAV_RESULT_ACCEPTED") {
            println!("[fly] armed");
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "could not arm: {res:?}"
        );
        pump(conn, Duration::from_secs(3), |m| {
            if let MavMessage::STATUSTEXT(t) = m {
                let txt = String::from_utf8_lossy(&t.text.to_vec())
                    .trim_end_matches('\0')
                    .to_string();
                if txt.contains("PreArm") {
                    println!("[fly] {txt}");
                }
            }
        })
        .await;
    }

    let c = client.clone();
    let res = run_cmd(conn, async move { c.takeoff(5.0).await }).await;
    println!("[fly] takeoff: {res:?}");
    assert!(res.is_ok());

    let mut max_tilt_deg = 0.0_f32;
    let mut alt_m = 0.0_f32;
    // Climb, then hover; tilt is measured over the whole window.
    pump(conn, Duration::from_secs(18), |m| match m {
        MavMessage::ATTITUDE(a) => {
            let tilt = a.roll.abs().max(a.pitch.abs()).to_degrees();
            max_tilt_deg = max_tilt_deg.max(tilt);
        }
        MavMessage::GLOBAL_POSITION_INT(p) => alt_m = p.relative_alt as f32 / 1000.0,
        _ => {}
    })
    .await;
    println!("[fly] altitude {alt_m:.1} m, max tilt {max_tilt_deg:.1} deg");
    assert!(alt_m > 4.0, "did not reach takeoff altitude: {alt_m:.1} m");
    assert!(max_tilt_deg < 20.0, "unstable: tilt {max_tilt_deg:.1} deg");

    let c = client.clone();
    let _ = run_cmd(conn, async move { c.set_mode(MODE_LAND).await }).await;
}

async fn run_frame(frame: SimFrame, frame_params: (f64, f64), seq_to_output: &[usize]) {
    println!("===== {frame:?} =====");
    let sim = SimManager::new(Some(tokio::runtime::Handle::current()), || {});
    let config = SimConfig {
        frame,
        instance: 1,
        lan_share: true,
        udp_port: UDP_PORT,
        ..SimConfig::default()
    };
    sim.start(config).unwrap();
    wait_running(&sim, Duration::from_secs(900)).await;

    // The app's own auto-connect link (through the forwarder).
    let link = sim.take_pending_connect().expect("pending connect link");
    println!("[sim] app connect link: {link}");
    assert_eq!(link, format!("udpout:127.0.0.1:{UDP_PORT}"));
    let mut local = connect(&link).await;

    // A second GCS on the LAN: same forwarder, reached via this PC's LAN address.
    let lan_ip = collect_lan_ipv4_addrs()
        .into_iter()
        .find(|ip| !ip.is_loopback())
        .unwrap_or(Ipv4Addr::LOCALHOST);
    let lan_link = format!("udpout:{lan_ip}:{UDP_PORT}");
    let mut lan = connect(&lan_link).await;

    // Both clients receive live telemetry at the same time.
    for (name, conn) in [("local", &mut local), ("lan", &mut lan)] {
        let mut got = false;
        pump(conn, Duration::from_secs(5), |m| {
            got |= matches!(m, MavMessage::ATTITUDE(_));
        })
        .await;
        assert!(got, "{name} client got no ATTITUDE");
    }
    if let SimStatus::Running { lan_clients, .. } = sim.snapshot().status {
        println!("[sim] lan clients reported: {lan_clients}");
        assert!(lan_clients >= 2, "forwarder should see both clients");
    }

    // Frame chosen on the Simulation page arrives as FRAME_CLASS/FRAME_TYPE.
    let params = local.params();
    let c = params.clone();
    run_cmd(&mut local, async move { c.pull_all().await })
        .await
        .unwrap();
    let class = params.get("FRAME_CLASS").await.map(|p| p.value);
    let ftype = params.get("FRAME_TYPE").await.map(|p| p.value);
    println!("[sim] FRAME_CLASS {class:?} FRAME_TYPE {ftype:?}");
    assert_eq!((class, ftype), (Some(frame_params.0), Some(frame_params.1)));

    // Motor-test sequence N must spin the output ArduPilot's matrix table says.
    for (i, expected) in seq_to_output.iter().enumerate() {
        let seq = (i + 1) as u8;
        let spun = spun_outputs(&mut local, seq).await;
        println!("[motor] test seq {seq} -> outputs {spun:?}");
        assert_eq!(spun, vec![*expected], "test seq {seq}");
    }

    fly_check(&mut local).await;

    drop(local);
    drop(lan);
    sim.stop_blocking(Duration::from_secs(10));
    assert!(matches!(sim.snapshot().status, SimStatus::Idle));
    // The SITL TCP port is free again, i.e. the process is gone.
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(
        tokio::net::TcpStream::connect(("127.0.0.1", 5770))
            .await
            .is_err(),
        "SITL still listening after stop"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "downloads ArduPilot SITL and runs it (network, a few minutes)"]
async fn simulation_quad_x_and_hexa_x_end_to_end() {
    // Quad X (AP_MotorsMatrix): seq A..D = M1, M4, M2, M3.
    run_frame(SimFrame::QuadX, (1.0, 1.0), &[1, 4, 2, 3]).await;
    // Hexa X: seq A..F = M5, M1, M4, M6, M2, M3.
    run_frame(SimFrame::Hexa, (2.0, 1.0), &[5, 1, 4, 6, 2, 3]).await;
}
