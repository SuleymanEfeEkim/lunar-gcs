//! SITL integration test for stage 7 mission planning (SPEC 2.7).
//!
//! Needs a running ArduCopter SITL:
//! ```text
//! LUNAR_SITL_LINK=udp:0.0.0.0:14550 cargo test -p lunar-core --test sitl_mission -- --ignored --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions, VehicleIdentity};
use lunar_core::link::LinkOptions;
use lunar_core::mission::{
    MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION, MAV_CMD_NAV_RALLY_POINT, MissionItem, MissionType,
};
use lunar_core::vehicle::MODE_GUIDED;

fn link() -> String {
    std::env::var("LUNAR_SITL_LINK").unwrap_or_else(|_| "udp:0.0.0.0:14550".into())
}

async fn open_sitl() -> (Connection, VehicleIdentity) {
    let mut conn = Connection::open_with(
        link().parse().unwrap(),
        LinkOptions { signer: None },
        ConnectionOptions {
            request_streams: true,
            allow_blocked_arm: true,
            ..ConnectionOptions::default()
        },
    )
    .await
    .unwrap();

    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    loop {
        match tokio::time::timeout_at(deadline, conn.next_event()).await {
            Ok(Some(ConnectionEvent::VehicleConnected(v))) => return (conn, v),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => panic!("no vehicle heartbeat on {} — is SITL running?", link()),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_mission_upload_download_clear_and_flight() {
    let (mut conn, _v) = open_sitl().await;
    let missions = conn.missions();
    let commands = conn.commands();

    // 1. Upload 4-waypoint mission (TAKEOFF + 3 WAYPOINTs)
    println!("[SITL] uploading 4-waypoint mission...");
    // Around the default ArduPilot SITL location (CMAC, Canberra). The first version used
    // Istanbul coordinates and the SITL copter set off on a 15 000 km leg — a ~40 m box keeps
    // the flight short and realistic.
    let (h_lat, h_lon) = (-35.363_262, 149.165_237);
    let home = (h_lat, h_lon, 584.0);
    let items = vec![
        MissionItem::takeoff(1, h_lat, h_lon, 10.0),
        MissionItem::waypoint(2, h_lat + 0.000_35, h_lon, 15.0),
        MissionItem::waypoint(3, h_lat + 0.000_35, h_lon + 0.000_45, 15.0),
        MissionItem::waypoint(4, h_lat, h_lon + 0.000_45, 10.0),
    ];
    missions
        .upload(MissionType::Mission, items.clone(), Some(home), false)
        .await
        .expect("mission upload failed");

    // 2. Upload Fence (simple 4-vertex inclusion polygon)
    println!("[SITL] uploading geofence...");
    let fence_items = vec![
        MissionItem {
            seq: 0,
            frame: 0,
            command: MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION,
            current: 0,
            autocontinue: 1,
            param1: 4.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: 409990000,
            y: 289990000,
            z: 0.0,
            mission_type: MissionType::Fence as u8,
        },
        MissionItem {
            seq: 1,
            frame: 0,
            command: MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION,
            current: 0,
            autocontinue: 1,
            param1: 4.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: 410020000,
            y: 289990000,
            z: 0.0,
            mission_type: MissionType::Fence as u8,
        },
        MissionItem {
            seq: 2,
            frame: 0,
            command: MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION,
            current: 0,
            autocontinue: 1,
            param1: 4.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: 410020000,
            y: 290020000,
            z: 0.0,
            mission_type: MissionType::Fence as u8,
        },
        MissionItem {
            seq: 3,
            frame: 0,
            command: MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION,
            current: 0,
            autocontinue: 1,
            param1: 4.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: 409990000,
            y: 290020000,
            z: 0.0,
            mission_type: MissionType::Fence as u8,
        },
    ];
    missions
        .upload(MissionType::Fence, fence_items.clone(), None, false)
        .await
        .expect("fence upload failed");

    // 3. Upload 1 Rally point
    println!("[SITL] uploading rally point...");
    let rally_items = vec![MissionItem {
        seq: 0,
        frame: 3,
        command: MAV_CMD_NAV_RALLY_POINT,
        current: 0,
        autocontinue: 1,
        param1: 0.0,
        param2: 0.0,
        param3: 0.0,
        param4: 0.0,
        x: 410002000,
        y: 290002000,
        z: 20.0,
        mission_type: MissionType::Rally as u8,
    }];
    missions
        .upload(MissionType::Rally, rally_items.clone(), None, false)
        .await
        .expect("rally upload failed");

    // 4. Download and compare each type
    println!("[SITL] downloading and verifying items...");
    let dl_mission = missions
        .download(MissionType::Mission)
        .await
        .expect("download mission failed");
    // Seq 0 is home, seq 1..=4 are waypoints -> 5 items
    assert_eq!(dl_mission.len(), 5);

    let dl_fence = missions
        .download(MissionType::Fence)
        .await
        .expect("download fence failed");
    assert_eq!(dl_fence.len(), 4);

    let dl_rally = missions
        .download(MissionType::Rally)
        .await
        .expect("download rally failed");
    assert_eq!(dl_rally.len(), 1);

    // 5. Clear all types
    println!("[SITL] clearing mission, fence, rally...");
    missions
        .clear(MissionType::Mission)
        .await
        .expect("clear mission failed");
    missions
        .clear(MissionType::Fence)
        .await
        .expect("clear fence failed");
    missions
        .clear(MissionType::Rally)
        .await
        .expect("clear rally failed");

    // Re-upload the 4-waypoint mission for optional flight test
    missions
        .upload(MissionType::Mission, items, Some(home), false)
        .await
        .expect("mission re-upload failed");

    // 6. Optional flight: GUIDED -> arm -> takeoff 10 m -> start mission -> wait last waypoint -> RTL
    println!("[SITL] executing flight cycle: GUIDED -> ARM -> TAKEOFF -> START MISSION...");
    commands.set_mode(MODE_GUIDED).await.expect("set GUIDED");
    commands.arm(false).await.expect("arm");
    commands.takeoff(10.0).await.expect("takeoff 10m");

    // Wait until reached ~10m alt
    tokio::time::sleep(Duration::from_secs(5)).await;

    commands.start_mission().await.expect("start mission");

    println!("[SITL] waiting for MISSION_ITEM_REACHED (seq 4) timeout 180s...");
    let flight_deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    let mut reached_final = false;

    while tokio::time::Instant::now() < flight_deadline {
        if let Ok(Some(ConnectionEvent::Mission(
            lunar_core::mission::MissionEvent::ItemReached { seq },
        ))) = tokio::time::timeout(Duration::from_secs(2), conn.next_event()).await
        {
            println!("[SITL] reached waypoint #{seq}");
            if seq >= 4 {
                reached_final = true;
                break;
            }
        }
    }

    assert!(
        reached_final,
        "timed out waiting for last waypoint to be reached"
    );

    println!("[SITL] mission finished, commanding RTL...");
    commands.rtl().await.expect("command RTL");
}
