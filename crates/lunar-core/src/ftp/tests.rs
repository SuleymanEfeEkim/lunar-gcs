#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mavlink::dialects::ardupilotmega::{
    AUTOPILOT_VERSION_DATA, FILE_TRANSFER_PROTOCOL_DATA, HEARTBEAT_DATA, MavAutopilot, MavCmd,
    MavMessage, MavModeFlag, MavParamType, MavProtocolCapability, MavState, MavType,
    PARAM_VALUE_DATA,
};
use tokio::net::UdpSocket;
use tokio::time::Instant;

use super::*;
use crate::connection::{Connection, ConnectionEvent, ConnectionOptions};
use crate::link::{Link, LinkOptions, MavHeader, decode_datagram, encode_v2};
use crate::params::{ParamPullMethod, ParamPullStatus};

#[derive(Debug, Clone)]
enum FsNode {
    Dir(BTreeMap<String, FsNode>),
    File(Vec<u8>),
}

#[derive(Debug, Default)]
struct OpenSession {
    path: String,
    data: Vec<u8>,
    writable: bool,
}

#[derive(Debug, Default)]
struct FakeFtpState {
    root: Option<FsNode>,
    sessions: HashMap<u8, OpenSession>,
    next_session: u8,
    /// Drop the next N incoming FTP requests matching any opcode.
    drop_next_requests: usize,
    /// Drop a burst reply packet matching this offset once.
    drop_burst_offset_once: Option<u32>,
    /// If true, NAK BurstReadFile with UnknownCommand.
    nak_burst_as_unsupported: bool,
    /// History of `(opcode, seq)` received from GCS.
    received_ops: Vec<(u8, u16)>,
    /// Session IDs terminated via `TerminateSession`.
    terminated_sessions: Vec<u8>,
}

impl FakeFtpState {
    fn new() -> Self {
        let mut root = BTreeMap::new();
        root.insert("APM".to_string(), FsNode::Dir(BTreeMap::new()));
        Self {
            root: Some(FsNode::Dir(root)),
            sessions: HashMap::new(),
            next_session: 1,
            drop_next_requests: 0,
            drop_burst_offset_once: None,
            nak_burst_as_unsupported: false,
            received_ops: Vec::new(),
            terminated_sessions: Vec::new(),
        }
    }

    fn insert_file(&mut self, path: &str, data: Vec<u8>) {
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let Some(mut cur) = self.root.as_mut() else {
            return;
        };
        for (i, part) in parts.iter().enumerate() {
            let is_last = i + 1 == parts.len();
            match cur {
                FsNode::Dir(map) => {
                    if is_last {
                        map.insert((*part).to_string(), FsNode::File(data));
                        return;
                    }
                    cur = map
                        .entry((*part).to_string())
                        .or_insert_with(|| FsNode::Dir(BTreeMap::new()));
                }
                FsNode::File(_) => return,
            }
        }
    }

    fn insert_dir(&mut self, path: &str) {
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let Some(mut cur) = self.root.as_mut() else {
            return;
        };
        for part in parts {
            match cur {
                FsNode::Dir(map) => {
                    cur = map
                        .entry(part.to_string())
                        .or_insert_with(|| FsNode::Dir(BTreeMap::new()));
                }
                FsNode::File(_) => return,
            }
        }
    }

    fn get_node(&self, path: &str) -> Option<&FsNode> {
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let mut cur = self.root.as_ref()?;
        for part in parts {
            match cur {
                FsNode::Dir(map) => cur = map.get(part)?,
                FsNode::File(_) => return None,
            }
        }
        Some(cur)
    }

    fn parent_and_name(path: &str) -> Option<(Vec<&str>, &str)> {
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let last = *parts.last()?;
        let parent = parts[..parts.len() - 1].to_vec();
        Some((parent, last))
    }

    fn get_dir_mut(&mut self, parts: &[&str]) -> Option<&mut BTreeMap<String, FsNode>> {
        let mut cur = self.root.as_mut()?;
        for part in parts {
            match cur {
                FsNode::Dir(map) => cur = map.get_mut(*part)?,
                FsNode::File(_) => return None,
            }
        }
        match cur {
            FsNode::Dir(map) => Some(map),
            FsNode::File(_) => None,
        }
    }

    fn handle_packet(&mut self, req: &FtpPacket) -> Vec<FtpPacket> {
        self.received_ops.push((req.opcode, req.seq));
        if self.drop_next_requests > 0 {
            self.drop_next_requests -= 1;
            return Vec::new();
        }

        let Some(op) = FtpOpcode::from_u8(req.opcode) else {
            return vec![nak(req, FtpErrorCode::UnknownCommand)];
        };

        match op {
            FtpOpcode::ListDirectory => {
                let path = String::from_utf8_lossy(req.payload_data()).to_string();
                let Some(FsNode::Dir(map)) = self.get_node(&path) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                let mut entries: Vec<String> = Vec::new();
                if path != "/" {
                    entries.push("S.".to_string());
                    entries.push("S..".to_string());
                }
                for (name, node) in map {
                    match node {
                        FsNode::Dir(_) => entries.push(format!("D{name}")),
                        FsNode::File(data) => entries.push(format!("F{name}\t{}", data.len())),
                    }
                }
                let start = req.offset as usize;
                if start >= entries.len() {
                    return vec![nak(req, FtpErrorCode::Eof)];
                }
                let mut payload = Vec::new();
                for entry in &entries[start..] {
                    let item_len = entry.len() + 1;
                    if !payload.is_empty() && payload.len() + item_len > FTP_DATA_MAX {
                        break;
                    }
                    if item_len > FTP_DATA_MAX {
                        break;
                    }
                    payload.extend_from_slice(entry.as_bytes());
                    payload.push(0);
                }
                vec![ack(req, req.session, req.offset, &payload, 0)]
            }
            FtpOpcode::OpenFileRO => {
                let path = String::from_utf8_lossy(req.payload_data()).to_string();
                let Some(FsNode::File(data)) = self.get_node(&path).cloned() else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                let sid = self.next_session;
                self.next_session = self.next_session.wrapping_add(1).max(1);
                let size_bytes = (data.len() as u32).to_le_bytes();
                self.sessions.insert(
                    sid,
                    OpenSession {
                        path,
                        data,
                        writable: false,
                    },
                );
                vec![ack(req, sid, 0, &size_bytes, 0)]
            }
            FtpOpcode::ReadFile => {
                let Some(sess) = self.sessions.get(&req.session) else {
                    return vec![nak(req, FtpErrorCode::InvalidSession)];
                };
                let ofs = req.offset as usize;
                if ofs >= sess.data.len() {
                    return vec![nak(req, FtpErrorCode::Eof)];
                }
                let want = (req.size as usize).clamp(1, FTP_DATA_MAX);
                let end = (ofs + want).min(sess.data.len());
                vec![ack(req, req.session, req.offset, &sess.data[ofs..end], 0)]
            }
            FtpOpcode::BurstReadFile => {
                if self.nak_burst_as_unsupported {
                    return vec![nak(req, FtpErrorCode::UnknownCommand)];
                }
                let Some(sess) = self.sessions.get(&req.session) else {
                    return vec![nak(req, FtpErrorCode::InvalidSession)];
                };
                let mut ofs = req.offset as usize;
                if ofs >= sess.data.len() {
                    return vec![nak(req, FtpErrorCode::Eof)];
                }
                let mut out = Vec::new();
                let mut seq = req.seq.wrapping_add(1);
                let max_packets = 4usize;
                for i in 0..max_packets {
                    if ofs >= sess.data.len() {
                        break;
                    }
                    let end = (ofs + FTP_DATA_MAX).min(sess.data.len());
                    let is_last = end == sess.data.len() || i + 1 == max_packets;
                    let mut pkt = ack(
                        req,
                        req.session,
                        ofs as u32,
                        &sess.data[ofs..end],
                        u8::from(is_last),
                    );
                    pkt.seq = seq;
                    seq = seq.wrapping_add(1);
                    if self.drop_burst_offset_once == Some(ofs as u32) {
                        self.drop_burst_offset_once = None;
                    } else {
                        out.push(pkt);
                    }
                    ofs = end;
                }
                out
            }
            FtpOpcode::CreateFile => {
                let path = String::from_utf8_lossy(req.payload_data()).to_string();
                let Some((parent, name)) = Self::parent_and_name(&path) else {
                    return vec![nak(req, FtpErrorCode::InvalidDataSize)];
                };
                let Some(dir) = self.get_dir_mut(&parent) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                dir.insert(name.to_string(), FsNode::File(Vec::new()));
                let sid = self.next_session;
                self.next_session = self.next_session.wrapping_add(1).max(1);
                self.sessions.insert(
                    sid,
                    OpenSession {
                        path,
                        data: Vec::new(),
                        writable: true,
                    },
                );
                vec![ack(req, sid, 0, &[], 0)]
            }
            FtpOpcode::WriteFile => {
                let Some(sess) = self.sessions.get_mut(&req.session) else {
                    return vec![nak(req, FtpErrorCode::InvalidSession)];
                };
                if !sess.writable {
                    return vec![nak(req, FtpErrorCode::Fail)];
                }
                let ofs = req.offset as usize;
                let chunk = req.payload_data();
                if sess.data.len() < ofs + chunk.len() {
                    sess.data.resize(ofs + chunk.len(), 0);
                }
                sess.data[ofs..ofs + chunk.len()].copy_from_slice(chunk);
                let path = sess.path.clone();
                let data = sess.data.clone();
                self.insert_file(&path, data);
                vec![ack(req, req.session, req.offset, &[], 0)]
            }
            FtpOpcode::TerminateSession => {
                self.terminated_sessions.push(req.session);
                self.sessions.remove(&req.session);
                vec![ack(req, req.session, 0, &[], 0)]
            }
            FtpOpcode::RemoveFile => {
                let path = String::from_utf8_lossy(req.payload_data()).to_string();
                let Some((parent, name)) = Self::parent_and_name(&path) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                let Some(dir) = self.get_dir_mut(&parent) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                match dir.get(name) {
                    Some(FsNode::File(_)) => {
                        dir.remove(name);
                        vec![ack(req, 0, 0, &[], 0)]
                    }
                    _ => vec![nak(req, FtpErrorCode::FileNotFound)],
                }
            }
            FtpOpcode::CreateDirectory => {
                let path = String::from_utf8_lossy(req.payload_data()).to_string();
                let Some((parent, name)) = Self::parent_and_name(&path) else {
                    return vec![nak(req, FtpErrorCode::Fail)];
                };
                let Some(dir) = self.get_dir_mut(&parent) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                if dir.contains_key(name) {
                    return vec![nak(req, FtpErrorCode::FileExists)];
                }
                dir.insert(name.to_string(), FsNode::Dir(BTreeMap::new()));
                vec![ack(req, 0, 0, &[], 0)]
            }
            FtpOpcode::RemoveDirectory => {
                let path = String::from_utf8_lossy(req.payload_data()).to_string();
                let Some((parent, name)) = Self::parent_and_name(&path) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                let Some(dir) = self.get_dir_mut(&parent) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                match dir.get(name) {
                    Some(FsNode::Dir(sub)) if sub.is_empty() => {
                        dir.remove(name);
                        vec![ack(req, 0, 0, &[], 0)]
                    }
                    Some(FsNode::Dir(_)) => vec![nak(req, FtpErrorCode::Fail)],
                    _ => vec![nak(req, FtpErrorCode::FileNotFound)],
                }
            }
            FtpOpcode::Rename => {
                let raw = req.payload_data();
                let Some(sep) = raw.iter().position(|&b| b == 0) else {
                    return vec![nak(req, FtpErrorCode::InvalidDataSize)];
                };
                let old_path = String::from_utf8_lossy(&raw[..sep]).to_string();
                let new_path = String::from_utf8_lossy(&raw[sep + 1..]).to_string();
                let Some((old_parent, old_name)) = Self::parent_and_name(&old_path) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                let node = {
                    let Some(dir) = self.get_dir_mut(&old_parent) else {
                        return vec![nak(req, FtpErrorCode::FileNotFound)];
                    };
                    let Some(node) = dir.remove(old_name) else {
                        return vec![nak(req, FtpErrorCode::FileNotFound)];
                    };
                    node
                };
                let Some((new_parent, new_name)) = Self::parent_and_name(&new_path) else {
                    return vec![nak(req, FtpErrorCode::Fail)];
                };
                let Some(new_dir) = self.get_dir_mut(&new_parent) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                new_dir.insert(new_name.to_string(), node);
                vec![ack(req, 0, 0, &[], 0)]
            }
            FtpOpcode::CalcFileCRC32 => {
                let path = String::from_utf8_lossy(req.payload_data()).to_string();
                let Some(FsNode::File(data)) = self.get_node(&path) else {
                    return vec![nak(req, FtpErrorCode::FileNotFound)];
                };
                let crc = crc32(data).to_le_bytes();
                vec![ack(req, 0, 0, &crc, 0)]
            }
            _ => vec![nak(req, FtpErrorCode::UnknownCommand)],
        }
    }
}

fn ack(req: &FtpPacket, session: u8, offset: u32, payload: &[u8], burst_complete: u8) -> FtpPacket {
    let mut data = [0u8; FTP_DATA_MAX];
    let len = payload.len().min(FTP_DATA_MAX);
    data[..len].copy_from_slice(&payload[..len]);
    FtpPacket {
        seq: req.seq.wrapping_add(1),
        session,
        opcode: FtpOpcode::Ack as u8,
        size: len as u8,
        req_opcode: req.opcode,
        burst_complete,
        padding: 0,
        offset,
        data,
    }
}

fn nak(req: &FtpPacket, code: FtpErrorCode) -> FtpPacket {
    let mut data = [0u8; FTP_DATA_MAX];
    data[0] = code.to_u8();
    FtpPacket {
        seq: req.seq.wrapping_add(1),
        session: req.session,
        opcode: FtpOpcode::Nak as u8,
        size: 1,
        req_opcode: req.opcode,
        burst_complete: 0,
        padding: 0,
        offset: req.offset,
        data,
    }
}

struct FakeVehicle {
    socket: Arc<UdpSocket>,
    gcs: std::net::SocketAddr,
    seq: Arc<Mutex<u8>>,
    ftp_state: Arc<Mutex<FakeFtpState>>,
    fallback_params: Arc<Mutex<Vec<(String, f32, MavParamType)>>>,
    advertise_ftp: bool,
}

impl FakeVehicle {
    async fn new(gcs: std::net::SocketAddr, advertise_ftp: bool) -> Self {
        Self {
            socket: Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap()),
            gcs,
            seq: Arc::new(Mutex::new(0)),
            ftp_state: Arc::new(Mutex::new(FakeFtpState::new())),
            fallback_params: Arc::new(Mutex::new(Vec::new())),
            advertise_ftp,
        }
    }

    async fn send(&self, msg: &MavMessage) {
        let seq = {
            let mut g = self.seq.lock().unwrap();
            let s = *g;
            *g = s.wrapping_add(1);
            s
        };
        let header = MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: seq,
        };
        let bytes = encode_v2(header, msg).unwrap();
        self.socket.send_to(&bytes, self.gcs).await.unwrap();
    }

    fn spawn_server(&self) -> tokio::task::JoinHandle<()> {
        let sock = Arc::clone(&self.socket);
        let gcs = self.gcs;
        let seq = Arc::clone(&self.seq);
        let ftp = Arc::clone(&self.ftp_state);
        let params = Arc::clone(&self.fallback_params);
        let advertise_ftp = self.advertise_ftp;

        tokio::spawn(async move {
            let mut buf = vec![0u8; 4096];
            loop {
                let Ok((n, _)) = sock.recv_from(&mut buf).await else {
                    break;
                };
                for (_, frame) in decode_datagram(&buf[..n], std::time::Instant::now()) {
                    let Some(frame) = frame else { continue };
                    match frame.message {
                        MavMessage::COMMAND_LONG(cl)
                            if cl.command == MavCmd::MAV_CMD_REQUEST_MESSAGE
                                && (cl.param1 as u32) == 148 =>
                        {
                            let caps = if advertise_ftp {
                                MavProtocolCapability::MAV_PROTOCOL_CAPABILITY_FTP
                            } else {
                                MavProtocolCapability::empty()
                            };
                            let av = MavMessage::AUTOPILOT_VERSION(AUTOPILOT_VERSION_DATA {
                                capabilities: caps,
                                uid: 0,
                                flight_sw_version: 0,
                                middleware_sw_version: 0,
                                os_sw_version: 0,
                                board_version: 0,
                                vendor_id: 0,
                                product_id: 0,
                                flight_custom_version: [0; 8],
                                middleware_custom_version: [0; 8],
                                os_custom_version: [0; 8],
                                uid2: [0; 18],
                            });
                            send_raw(&sock, gcs, &seq, &av).await;
                        }
                        MavMessage::PARAM_REQUEST_LIST(_) => {
                            let list = params.lock().unwrap().clone();
                            let total = list.len() as u16;
                            for (idx, (name, val, ptype)) in list.into_iter().enumerate() {
                                let pv = MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
                                    param_value: val,
                                    param_count: total,
                                    param_index: idx as u16,
                                    param_id: crate::params::str_to_param_id(&name).into(),
                                    param_type: ptype,
                                });
                                send_raw(&sock, gcs, &seq, &pv).await;
                            }
                        }
                        MavMessage::FILE_TRANSFER_PROTOCOL(ftp_data) => {
                            let req = FtpPacket::decode(&ftp_data.payload);
                            let replies = ftp.lock().unwrap().handle_packet(&req);
                            for reply in replies {
                                let msg = MavMessage::FILE_TRANSFER_PROTOCOL(
                                    FILE_TRANSFER_PROTOCOL_DATA {
                                        target_network: 0,
                                        target_system: 255,
                                        target_component: 190,
                                        payload: reply.encode(),
                                    },
                                );
                                send_raw(&sock, gcs, &seq, &msg).await;
                            }
                        }
                        _ => {}
                    }
                }
            }
        })
    }
}

async fn send_raw(sock: &UdpSocket, gcs: std::net::SocketAddr, seq: &Mutex<u8>, msg: &MavMessage) {
    let s = {
        let mut g = seq.lock().unwrap();
        let cur = *g;
        *g = cur.wrapping_add(1);
        cur
    };
    let header = MavHeader {
        system_id: 1,
        component_id: 1,
        sequence: s,
    };
    let bytes = encode_v2(header, msg).unwrap();
    let _ = sock.send_to(&bytes, gcs).await;
}

fn vehicle_heartbeat(armed: bool) -> MavMessage {
    let mut base_mode = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
    if armed {
        base_mode |= MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED;
    }
    MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        custom_mode: 0,
        mavtype: MavType::MAV_TYPE_QUADROTOR,
        autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
        base_mode,
        system_status: MavState::MAV_STATE_STANDBY,
        mavlink_version: 3,
    })
}

async fn open_connected_ftp(
    advertise_ftp: bool,
) -> (Connection, FakeVehicle, tokio::task::JoinHandle<()>) {
    let link = Link::open("udp:127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let addr = link.local_addr().unwrap();
    let mut conn = Connection::start(
        link,
        ConnectionOptions {
            heartbeat_interval: Duration::from_millis(50),
            vehicle_timeout: Duration::from_secs(2),
            request_streams: true,
            stream_retry_after: Duration::from_secs(60),
            stream_max_retries: 0,
            monitor: crate::security::MonitorConfig::default(),
            allow_blocked_arm: false,
            auto_param_pull: false,
            tlog: None,
            ftp_capability_wait: Duration::from_secs(1),
        },
    );
    let vehicle = FakeVehicle::new(addr, advertise_ftp).await;
    let server = vehicle.spawn_server();
    vehicle.send(&vehicle_heartbeat(false)).await;

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let ev = tokio::time::timeout_at(deadline, conn.next_event())
            .await
            .expect("timed out waiting for VehicleConnected")
            .expect("connection closed");
        if matches!(ev, ConnectionEvent::VehicleConnected(_)) {
            break;
        }
    }
    tokio::time::sleep(Duration::from_millis(40)).await;
    (conn, vehicle, server)
}

#[tokio::test(flavor = "multi_thread")]
async fn ftp_list_paging_returns_all_entries() {
    let (mut conn, vehicle, server) = open_connected_ftp(true).await;
    {
        let mut st = vehicle.ftp_state.lock().unwrap();
        st.insert_dir("/APM/scripts");
        for i in 0..24 {
            st.insert_file(
                &format!("/APM/scripts/script_{i:02}.lua"),
                vec![i as u8; 128],
            );
        }
    }
    let ftp = conn.ftp();
    let pump = tokio::spawn(async move { while conn.next_event().await.is_some() {} });

    let cancel = FtpCancelToken::new();
    let entries = ftp.list("/APM/scripts", &cancel).await.unwrap();
    let files: Vec<_> = entries
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .collect();
    assert_eq!(files.len(), 24);
    assert_eq!(files[0].name, "script_00.lua");
    assert_eq!(files[0].size, 128);
    assert_eq!(files[23].name, "script_23.lua");

    // Verify multiple ListDirectory packets were sent (paging)
    let list_count = vehicle
        .ftp_state
        .lock()
        .unwrap()
        .received_ops
        .iter()
        .filter(|&&(op, _)| op == FtpOpcode::ListDirectory as u8)
        .count();
    assert!(
        list_count >= 3,
        "expected paged ListDirectory requests, got {list_count}"
    );

    pump.abort();
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn ftp_burst_read_recovers_missing_chunk_and_retries() {
    let (mut conn, vehicle, server) = open_connected_ftp(true).await;
    let data: Vec<u8> = (0..1200).map(|i| (i % 251) as u8).collect();
    {
        let mut st = vehicle.ftp_state.lock().unwrap();
        st.insert_file("/APM/test.bin", data.clone());
        // Drop packet at offset 239 during first burst
        st.drop_burst_offset_once = Some(239);
        // Also drop the first 2 incoming FTP packets to verify retry with same seq
        st.drop_next_requests = 2;
    }

    let ftp = conn.ftp();
    let pump = tokio::spawn(async move { while conn.next_event().await.is_some() {} });

    let cancel = FtpCancelToken::new();
    let mut progress_updates = Vec::new();
    let downloaded = ftp
        .read("/APM/test.bin", &cancel, |p| progress_updates.push(p))
        .await
        .unwrap();

    assert_eq!(downloaded, data);
    assert!(!progress_updates.is_empty());

    // Check that the retried OpenFileRO kept the exact same seq
    let st = vehicle.ftp_state.lock().unwrap();
    let open_seqs: Vec<u16> = st
        .received_ops
        .iter()
        .filter(|&&(op, _)| op == FtpOpcode::OpenFileRO as u8)
        .map(|&(_, seq)| seq)
        .collect();
    assert_eq!(open_seqs.len(), 3);
    assert_eq!(open_seqs[0], open_seqs[1]);
    assert_eq!(open_seqs[1], open_seqs[2]);
    assert!(!st.terminated_sessions.is_empty());

    pump.abort();
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn ftp_burst_falls_back_to_read_file_when_naked() {
    let (mut conn, vehicle, server) = open_connected_ftp(true).await;
    let data: Vec<u8> = (0..600).map(|i| ((i * 7) % 255) as u8).collect();
    {
        let mut st = vehicle.ftp_state.lock().unwrap();
        st.insert_file("/APM/fallback.dat", data.clone());
        st.nak_burst_as_unsupported = true;
    }

    let ftp = conn.ftp();
    let pump = tokio::spawn(async move { while conn.next_event().await.is_some() {} });

    let cancel = FtpCancelToken::new();
    let downloaded = ftp
        .read("/APM/fallback.dat", &cancel, |_| {})
        .await
        .unwrap();
    assert_eq!(downloaded, data);

    let st = vehicle.ftp_state.lock().unwrap();
    assert!(
        st.received_ops
            .iter()
            .any(|&(op, _)| op == FtpOpcode::ReadFile as u8)
    );
    assert!(!st.terminated_sessions.is_empty());

    pump.abort();
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn ftp_write_and_crc32_verify() {
    let (mut conn, vehicle, server) = open_connected_ftp(true).await;
    let ftp = conn.ftp();
    let pump = tokio::spawn(async move { while conn.next_event().await.is_some() {} });

    let payload = b"print('hello ardupilot')\n".repeat(30);
    let cancel = FtpCancelToken::new();
    ftp.write("/APM/hello.lua", &payload, &cancel, |_| {})
        .await
        .unwrap();

    let remote_crc = ftp.crc32("/APM/hello.lua", &cancel).await.unwrap();
    assert_eq!(remote_crc, crc32(&payload));

    let st = vehicle.ftp_state.lock().unwrap();
    assert!(!st.terminated_sessions.is_empty());

    pump.abort();
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn ftp_nak_file_not_found_mapped_to_clear_error() {
    let (mut conn, _vehicle, server) = open_connected_ftp(true).await;
    let ftp = conn.ftp();
    let pump = tokio::spawn(async move { while conn.next_event().await.is_some() {} });

    let cancel = FtpCancelToken::new();
    let err = ftp
        .read("/APM/missing.txt", &cancel, |_| {})
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        FtpError::Nak(FtpErrorCode::FileNotFound, None)
    ));
    let tr = crate::lang::with_language(false, || err.to_string());
    assert!(tr.contains("bulunamadı"), "got: {tr}");
    let en = crate::lang::with_language(true, || err.to_string());
    assert!(en.contains("not found"), "got: {en}");

    pump.abort();
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn ftp_terminate_session_sent_on_cancel() {
    let (mut conn, vehicle, server) = open_connected_ftp(true).await;
    let data = vec![0x42u8; 4096];
    {
        let mut st = vehicle.ftp_state.lock().unwrap();
        st.insert_file("/APM/big.bin", data);
    }
    let ftp = conn.ftp();
    let pump = tokio::spawn(async move { while conn.next_event().await.is_some() {} });

    let cancel = FtpCancelToken::new();
    let cancel_clone = cancel.clone();
    let err = ftp
        .read("/APM/big.bin", &cancel, move |p| {
            if p.done_bytes > 0 {
                cancel_clone.cancel();
            }
        })
        .await
        .unwrap_err();
    assert!(matches!(err, FtpError::Cancelled));

    let st = vehicle.ftp_state.lock().unwrap();
    assert!(
        !st.terminated_sessions.is_empty(),
        "TerminateSession must be sent even when cancelled"
    );

    pump.abort();
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn ftp_mkdir_rmdir_remove_rename_work_and_refused_while_armed() {
    let (mut conn, vehicle, server) = open_connected_ftp(true).await;
    let ftp = conn.ftp();
    let pump = tokio::spawn(async move { while conn.next_event().await.is_some() {} });

    let cancel = FtpCancelToken::new();
    ftp.mkdir("/APM/tmp", &cancel).await.unwrap();
    ftp.write("/APM/tmp/a.txt", b"abc", &cancel, |_| {})
        .await
        .unwrap();
    ftp.rename("/APM/tmp/a.txt", "/APM/tmp/b.txt", &cancel)
        .await
        .unwrap();
    let entries = ftp.list("/APM/tmp", &cancel).await.unwrap();
    assert!(entries.iter().any(|e| e.name == "b.txt"));

    ftp.remove("/APM/tmp/b.txt", &cancel).await.unwrap();
    ftp.rmdir("/APM/tmp", &cancel).await.unwrap();

    // Now arm the vehicle: writes/deletes/mkdir must be refused
    vehicle.send(&vehicle_heartbeat(true)).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(matches!(
        ftp.mkdir("/APM/blocked", &cancel).await.unwrap_err(),
        FtpError::Armed
    ));
    assert!(matches!(
        ftp.write("/APM/blocked.txt", b"x", &cancel, |_| {})
            .await
            .unwrap_err(),
        FtpError::Armed
    ));
    assert!(matches!(
        ftp.remove("/APM/blocked.txt", &cancel).await.unwrap_err(),
        FtpError::Armed
    ));

    pump.abort();
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn param_pull_uses_ftp_when_capable_and_falls_back_on_error() {
    // Build a valid @PARAM/param.pck buffer
    let mut pck = Vec::new();
    pck.extend_from_slice(&PARAM_PCK_MAGIC.to_le_bytes());
    pck.extend_from_slice(&2u16.to_le_bytes());
    pck.extend_from_slice(&2u16.to_le_bytes());
    // SCR_ENABLE = 1 (INT8 = 1)
    pck.push(1);
    pck.push((10u8 - 1) << 4);
    pck.extend_from_slice(b"SCR_ENABLE");
    pck.push(1);
    // RTL_ALT = 1500 (FLOAT = 4)
    pck.push(4);
    pck.push((7u8 - 1) << 4);
    pck.extend_from_slice(b"RTL_ALT");
    pck.extend_from_slice(&1500.0f32.to_le_bytes());

    // 1. FTP capable + @PARAM/param.pck present -> ParamPullMethod::Ftp
    let (mut conn, vehicle, server) = open_connected_ftp(true).await;
    vehicle
        .ftp_state
        .lock()
        .unwrap()
        .insert_file("@PARAM/param.pck", pck);
    let params = conn.params();
    let pump = tokio::spawn(async move { while conn.next_event().await.is_some() {} });

    params.pull_all().await.unwrap();
    assert_eq!(params.status(), ParamPullStatus::Complete { total: 2 });
    assert_eq!(params.get("SCR_ENABLE").await.unwrap().value, 1.0);
    assert_eq!(params.get("RTL_ALT").await.unwrap().value, 1500.0);
    assert_eq!(
        params.last_pull_info().unwrap().method,
        ParamPullMethod::Ftp
    );

    pump.abort();
    server.abort();

    // 2. FTP capable but @PARAM/param.pck missing -> falls back to PARAM_REQUEST_LIST (Mavlink)
    let (mut conn2, vehicle2, server2) = open_connected_ftp(true).await;
    *vehicle2.fallback_params.lock().unwrap() = vec![(
        "ARMING_CHECK".to_string(),
        1.0,
        MavParamType::MAV_PARAM_TYPE_UINT8,
    )];
    let params2 = conn2.params();
    let pump2 = tokio::spawn(async move { while conn2.next_event().await.is_some() {} });

    params2.pull_all().await.unwrap();
    assert_eq!(params2.status(), ParamPullStatus::Complete { total: 1 });
    assert_eq!(params2.get("ARMING_CHECK").await.unwrap().value, 1.0);
    assert_eq!(
        params2.last_pull_info().unwrap().method,
        ParamPullMethod::Mavlink
    );

    pump2.abort();
    server2.abort();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs running ArduCopter SITL"]
async fn sitl_ftp_params_and_list() {
    let link_str = std::env::var("LUNAR_SITL_LINK").unwrap_or_else(|_| "udp:0.0.0.0:14550".into());
    let mut conn = Connection::open_with(
        link_str.parse().unwrap(),
        LinkOptions::default(),
        ConnectionOptions {
            request_streams: true,
            allow_blocked_arm: true,
            ..ConnectionOptions::default()
        },
    )
    .await
    .unwrap();

    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        match tokio::time::timeout_at(deadline, conn.next_event()).await {
            Ok(Some(ConnectionEvent::VehicleConnected(_))) => break,
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => panic!("no vehicle heartbeat on {link_str}"),
        }
    }

    let params = conn.params();
    let ftp = conn.ftp();
    let pump = tokio::spawn(async move { while conn.next_event().await.is_some() {} });

    // Pull via FTP
    params.pull_all().await.unwrap();
    let info = params.last_pull_info().expect("pull info should be set");
    assert_eq!(info.method, ParamPullMethod::Ftp);
    let ftp_count = params.get_all().await.len();
    assert!(
        ftp_count > 500,
        "expected > 500 params via FTP, got {ftp_count}"
    );

    // List / and @PARAM
    let cancel = FtpCancelToken::new();
    let root_entries = ftp.list("/", &cancel).await.unwrap();
    assert!(!root_entries.is_empty());
    // @PARAM is a virtual directory: ArduPilot serves param.pck but does not list it.

    // Compare count with classic PARAM_REQUEST_LIST
    // on a second SITL port (a TCP serial port accepts one client), without
    // request_streams so the FTP capability is never learned there.
    let classic_link =
        std::env::var("LUNAR_SITL_LINK2").unwrap_or_else(|_| "tcp:127.0.0.1:5781".into());
    let mut classic_conn = Connection::open_with(
        classic_link.parse().unwrap(),
        LinkOptions::default(),
        ConnectionOptions {
            request_streams: false,
            allow_blocked_arm: true,
            ..ConnectionOptions::default()
        },
    )
    .await
    .unwrap();
    let classic_params = classic_conn.params();
    let classic_pump =
        tokio::spawn(async move { while classic_conn.next_event().await.is_some() {} });
    tokio::time::sleep(Duration::from_millis(500)).await;
    classic_params.pull_all().await.unwrap();
    let classic_count = classic_params.get_all().await.len();
    assert_eq!(ftp_count, classic_count);

    classic_pump.abort();
    pump.abort();
}
