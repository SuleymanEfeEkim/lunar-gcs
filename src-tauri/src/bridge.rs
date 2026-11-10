//! Rust ↔ UI bridge for the live connection (SPEC 3).
//!
//! The UI calls `connect` with a [`Channel`] and receives [`UiEvent`]s. Every value in an event
//! comes from a real vehicle message; fields stay `null` until the matching message arrives.
//!
//! TS mirror: `ui/src/lib/telemetry.ts` (hand-written for now; generated with ts-rs/specta later).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use lunar_core::command::{CommandClient, CommandError};
use lunar_core::connection::{Connection, ConnectionEvent, ConnectionOptions};
use lunar_core::link::{
    LinkConfig, LinkOptions, LinkStats, MavMessage, RejectReason, Signature, usb_ids,
};
use lunar_core::security::arm_gate::ArmBlocker;
use lunar_core::security::{KeyStore, Signer};
use lunar_core::vehicle::copter_mode_name;
use serde::Serialize;
use tauri::async_runtime::JoinHandle;
use tauri::ipc::Channel;

/// UI error contract (SPEC 3): Turkish message for the user + technical detail.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiError {
    pub code: &'static str,
    pub message_tr: String,
    pub detail: String,
}

impl UiError {
    fn new(code: &'static str, message_tr: impl Into<String>, detail: impl ToString) -> Self {
        Self {
            code,
            message_tr: message_tr.into(),
            detail: detail.to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Telemetry {
    pub system_id: Option<u8>,
    pub armed: Option<bool>,
    pub custom_mode: Option<u32>,
    pub mode_name: Option<&'static str>,
    pub heartbeat_signature: Option<&'static str>,
    pub roll_deg: Option<f32>,
    pub pitch_deg: Option<f32>,
    pub yaw_deg: Option<f32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt_rel_m: Option<f32>,
    pub heading_deg: Option<f32>,
    pub groundspeed_ms: Option<f32>,
    pub climb_ms: Option<f32>,
    pub gps_fix: Option<String>,
    pub satellites: Option<u8>,
    pub hdop: Option<f32>,
    pub battery_voltage_v: Option<f32>,
    pub battery_current_a: Option<f32>,
    pub battery_remaining_pct: Option<i8>,
    pub home_lat: Option<f64>,
    pub home_lon: Option<f64>,
    pub home_alt_m: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiLinkStats {
    pub rx_packets: u64,
    pub tx_packets: u64,
    pub lost_packets: u64,
    pub loss_percent: f32,
    pub rx_bytes_per_sec: f32,
    pub rejected_unsigned: u64,
    pub rejected_bad_signature: u64,
    pub rejected_mavlink1: u64,
}

impl From<LinkStats> for UiLinkStats {
    fn from(s: LinkStats) -> Self {
        Self {
            rx_packets: s.rx_packets,
            tx_packets: s.tx_packets,
            lost_packets: s.lost_packets,
            loss_percent: s.loss_percent,
            rx_bytes_per_sec: s.rx_bytes_per_sec,
            rejected_unsigned: s.rejected_unsigned,
            rejected_bad_signature: s.rejected_bad_signature,
            rejected_mavlink1: s.rejected_mavlink1,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UiEvent {
    LinkOpened {
        link: String,
        signing: bool,
        key_fingerprint: Option<String>,
    },
    LinkClosed {
        reason: Option<String>,
    },
    VehicleConnected {
        system_id: u8,
        vehicle_type: String,
        autopilot: String,
    },
    VehicleLost {
        system_id: u8,
        silent_for_s: f32,
    },
    Telemetry(Telemetry),
    Stats(UiLinkStats),
    SecurityAlert {
        system_id: u32,
        component_id: u8,
        /// "unsigned" | "badSignature" | "mavlink1"
        reason: &'static str,
        count: u64,
        message_id: u32,
    },
    Security {
        kind: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        system_id: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        component_id: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message_id: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        command: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        count: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        from_name: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to_name: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        expected: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        loss_percent: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        rssi: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        remrssi: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        noise: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        remnoise: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        radio_reason: Option<&'static str>,
    },
    StatusText {
        /// 0 = emergency … 7 = debug (MAV_SEVERITY)
        severity: u8,
        text: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyInfo {
    pub name: String,
    pub fingerprint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortInfo {
    pub name: String,
    pub autopilot: Option<&'static str>,
    pub product: Option<String>,
}

/// The active connection state, in-flight commands, and dev settings.
pub struct BridgeState {
    task: Mutex<Option<JoinHandle<()>>>,
    commands: Mutex<Option<CommandClient>>,
    allow_blocked_arm: AtomicBool,
}

impl Default for BridgeState {
    fn default() -> Self {
        Self {
            task: Mutex::new(None),
            commands: Mutex::new(None),
            allow_blocked_arm: AtomicBool::new(false),
        }
    }
}

impl BridgeState {
    fn replace(&self, task: Option<JoinHandle<()>>, commands: Option<CommandClient>) {
        let mut guard = self
            .task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(old) = guard.take() {
            old.abort();
        }
        *guard = task;

        let mut cmd_guard = self
            .commands
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *cmd_guard = commands;
    }
}

fn strip_prefix(debug: String, prefix: &str) -> String {
    debug
        .strip_prefix(prefix)
        .map(str::to_owned)
        .unwrap_or(debug)
}

fn signature_name(s: Signature) -> &'static str {
    match s {
        Signature::None => "none",
        Signature::Verified => "verified",
        Signature::Unverified => "unverified",
    }
}

fn reason_name(r: RejectReason) -> &'static str {
    match r {
        RejectReason::Unsigned => "unsigned",
        RejectReason::BadSignature => "badSignature",
        RejectReason::MavlinkV1 => "mavlink1",
    }
}

fn get_client(state: &BridgeState) -> Result<CommandClient, UiError> {
    state
        .commands
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .cloned()
        .ok_or_else(|| UiError::new("noVehicle", "Bağlı araç yok", "no active connection"))
}

fn map_cmd_error(err: CommandError) -> UiError {
    match err {
        CommandError::Rejected { result, reasons } => {
            let detail = if reasons.is_empty() {
                format!("{result:?}")
            } else {
                format!("{result:?}: {}", reasons.join("; "))
            };
            let message_tr = if reasons.is_empty() {
                "Komut araç tarafından reddedildi".to_string()
            } else {
                format!("Komut reddedildi: {}", reasons.join(", "))
            };
            UiError::new("rejected", message_tr, detail)
        }
        CommandError::Timeout => UiError::new(
            "timeout",
            "Komut zaman aşımına uğradı (araçtan yanıt gelmedi)",
            "command timed out with no ACK",
        ),
        CommandError::NoVehicle => {
            UiError::new("noVehicle", "Bağlı araç yok", "no vehicle connected")
        }
        CommandError::Blocked(blockers) => {
            let tr_reasons: Vec<&'static str> = blockers
                .iter()
                .map(|b| match b {
                    ArmBlocker::UnsignedLink => "İmzasız bağlantı (link signing kapalı)",
                    ArmBlocker::VehicleNotSigning => "Araç imzalamıyor (doğrulanmış imza yok)",
                    ArmBlocker::Mavlink1Link => "MAVLink 1 trafiği tespit edildi",
                    ArmBlocker::ForeignGcsActive => {
                        "Son 30 sn içinde yabancı GCS veya yetkisiz komut tespit edildi"
                    }
                    ArmBlocker::LinkDegraded => "Bağlantı kalitesi bozuk (yüksek paket kaybı)",
                })
                .collect();
            UiError::new(
                "blocked",
                format!("Arm engellendi: {}", tr_reasons.join(", ")),
                format!("{blockers:?}"),
            )
        }
        CommandError::InvalidInput(msg) => {
            UiError::new("invalidInput", format!("Geçersiz girdi: {msg}"), msg)
        }
        CommandError::PreconditionFailed(msg) => UiError::new(
            "preconditionFailed",
            format!("İşlem koşulu sağlanamadı: {msg}"),
            msg,
        ),
        CommandError::Link(err) => UiError::new("link", "Bağlantı hatası", err),
    }
}

#[tauri::command]
pub fn list_signing_keys() -> Result<Vec<KeyInfo>, UiError> {
    let store = KeyStore::default_location();
    let names = store
        .list()
        .map_err(|e| UiError::new("keys", "Anahtar klasörü okunamadı", e))?;
    Ok(names
        .into_iter()
        .filter_map(|name| {
            let fingerprint = store.load(&name).ok()?.fingerprint();
            Some(KeyInfo { name, fingerprint })
        })
        .collect())
}

#[tauri::command]
pub fn list_serial_ports() -> Vec<PortInfo> {
    usb_ids::list_serial_ports()
        .into_iter()
        .map(|p| PortInfo {
            name: p.name,
            autopilot: p.autopilot,
            product: p.product,
        })
        .collect()
}

#[tauri::command]
pub fn disconnect(state: tauri::State<'_, BridgeState>) {
    state.replace(None, None);
}

#[tauri::command]
pub async fn connect(
    link: String,
    key_name: Option<String>,
    on_event: Channel<UiEvent>,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    state.replace(None, None);

    let config: LinkConfig = link
        .parse()
        .map_err(|e| UiError::new("address", "Bağlantı adresi geçersiz", e))?;
    let signer = match key_name.as_deref().filter(|s| !s.is_empty()) {
        Some(name) => {
            let key = KeyStore::default_location()
                .load(name)
                .map_err(|e| UiError::new("key", format!("'{name}' anahtarı yüklenemedi"), e))?;
            Some(Signer::new(&key, 0))
        }
        None => None,
    };
    let fingerprint = signer.as_ref().map(|s| s.fingerprint().to_owned());
    let allow_blocked_arm = state.allow_blocked_arm.load(Ordering::Relaxed);
    let conn = Connection::open_with(
        config.clone(),
        LinkOptions { signer },
        ConnectionOptions {
            allow_blocked_arm,
            ..ConnectionOptions::default()
        },
    )
    .await
    .map_err(|e| UiError::new("open", "Bağlantı açılamadı", e))?;

    let commands = conn.commands();

    let _ = on_event.send(UiEvent::LinkOpened {
        link: config.to_string(),
        signing: conn.is_signing(),
        key_fingerprint: fingerprint,
    });
    let task = tauri::async_runtime::spawn(pump(conn, on_event));
    state.replace(Some(task), Some(commands));
    Ok(())
}

#[tauri::command]
pub async fn cmd_arm(
    force: Option<bool>,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client
        .arm(force.unwrap_or(false))
        .await
        .map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_disarm(
    force: Option<bool>,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client
        .disarm(force.unwrap_or(false))
        .await
        .map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_set_mode(mode: u32, state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.set_mode(mode).await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_takeoff(alt: f32, state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.takeoff(alt).await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_land(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.land().await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_rtl(state: tauri::State<'_, BridgeState>) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.rtl().await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub async fn cmd_goto(
    lat: f64,
    lon: f64,
    alt: f32,
    state: tauri::State<'_, BridgeState>,
) -> Result<(), UiError> {
    let client = get_client(&state)?;
    client.goto(lat, lon, alt).await.map_err(map_cmd_error)?;
    Ok(())
}

#[tauri::command]
pub fn set_allow_blocked_arm(allow: bool, state: tauri::State<'_, BridgeState>) {
    state.allow_blocked_arm.store(allow, Ordering::Relaxed);
    if let Ok(client) = get_client(&state) {
        client.set_allow_blocked_arm(allow);
    }
}

#[tauri::command]
pub fn get_allow_blocked_arm(state: tauri::State<'_, BridgeState>) -> bool {
    state.allow_blocked_arm.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn get_arm_blockers(state: tauri::State<'_, BridgeState>) -> Result<Vec<String>, UiError> {
    let client = get_client(&state)?;
    let blockers = client.arm_blockers();
    let tr_blockers = blockers
        .iter()
        .map(|b| match b {
            ArmBlocker::UnsignedLink => "İmzasız bağlantı (link signing kapalı)".to_string(),
            ArmBlocker::VehicleNotSigning => "Araç imzalamıyor (doğrulanmış imza yok)".to_string(),
            ArmBlocker::Mavlink1Link => "MAVLink 1 trafiği tespit edildi".to_string(),
            ArmBlocker::ForeignGcsActive => {
                "Son 30 sn içinde yabancı GCS veya yetkisiz komut tespit edildi".to_string()
            }
            ArmBlocker::LinkDegraded => "Bağlantı kalitesi bozuk (yüksek paket kaybı)".to_string(),
        })
        .collect();
    Ok(tr_blockers)
}

/// Forward connection events to the UI; telemetry is coalesced to 10 Hz, stats to 1 Hz.
async fn pump(mut conn: Connection, ui: Channel<UiEvent>) {
    let mut telemetry = Telemetry::default();
    let mut dirty = false;
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    let mut ticks: u32 = 0;

    loop {
        tokio::select! {
            ev = conn.next_event() => {
                let Some(ev) = ev else { break };
                let out = match ev {
                    ConnectionEvent::VehicleConnected(v) => Some(UiEvent::VehicleConnected {
                        system_id: v.system_id,
                        vehicle_type: strip_prefix(format!("{:?}", v.mav_type), "MAV_TYPE_"),
                        autopilot: strip_prefix(format!("{:?}", v.autopilot), "MAV_AUTOPILOT_"),
                    }),
                    ConnectionEvent::VehicleLost { system_id, silent_for } => Some(UiEvent::VehicleLost {
                        system_id,
                        silent_for_s: silent_for.as_secs_f32(),
                    }),
                    ConnectionEvent::SecurityAlert(a) => Some(UiEvent::SecurityAlert {
                        system_id: a.system_id,
                        component_id: a.component_id,
                        reason: reason_name(a.reason),
                        count: a.count,
                        message_id: a.last_message_id,
                    }),
                    ConnectionEvent::Security(ev) => Some(match ev {
                        lunar_core::security::SecurityEvent::ForeignGcs {
                            system_id,
                            component_id,
                        } => UiEvent::Security {
                            kind: "foreignGcs",
                            system_id: Some(system_id),
                            component_id: Some(component_id),
                            message_id: None,
                            command: None,
                            count: None,
                            from: None,
                            to: None,
                            from_name: None,
                            to_name: None,
                            expected: None,
                            loss_percent: None,
                            rssi: None,
                            remrssi: None,
                            noise: None,
                            remnoise: None,
                            radio_reason: None,
                        },
                        lunar_core::security::SecurityEvent::ForeignCommand {
                            system_id,
                            component_id,
                            message_id,
                            command,
                            count,
                        } => UiEvent::Security {
                            kind: "foreignCommand",
                            system_id: Some(system_id),
                            component_id: Some(component_id),
                            message_id: Some(message_id),
                            command,
                            count: Some(count),
                            from: None,
                            to: None,
                            from_name: None,
                            to_name: None,
                            expected: None,
                            loss_percent: None,
                            rssi: None,
                            remrssi: None,
                            noise: None,
                            remnoise: None,
                            radio_reason: None,
                        },
                        lunar_core::security::SecurityEvent::ModeChanged { from, to, expected } => {
                            UiEvent::Security {
                                kind: "modeChanged",
                                system_id: None,
                                component_id: None,
                                message_id: None,
                                command: None,
                                count: None,
                                from: Some(from),
                                to: Some(to),
                                from_name: copter_mode_name(from),
                                to_name: copter_mode_name(to),
                                expected: Some(expected),
                                loss_percent: None,
                                rssi: None,
                                remrssi: None,
                                noise: None,
                                remnoise: None,
                                radio_reason: None,
                            }
                        }
                        lunar_core::security::SecurityEvent::LinkDegraded { loss_percent } => {
                            UiEvent::Security {
                                kind: "linkDegraded",
                                system_id: None,
                                component_id: None,
                                message_id: None,
                                command: None,
                                count: None,
                                from: None,
                                to: None,
                                from_name: None,
                                to_name: None,
                                expected: None,
                                loss_percent: Some(loss_percent),
                                rssi: None,
                                remrssi: None,
                                noise: None,
                                remnoise: None,
                                radio_reason: None,
                            }
                        }
                        lunar_core::security::SecurityEvent::LinkRecovered => UiEvent::Security {
                            kind: "linkRecovered",
                            system_id: None,
                            component_id: None,
                            message_id: None,
                            command: None,
                            count: None,
                            from: None,
                            to: None,
                            from_name: None,
                            to_name: None,
                            expected: None,
                            loss_percent: None,
                            rssi: None,
                            remrssi: None,
                            noise: None,
                            remnoise: None,
                            radio_reason: None,
                        },
                        lunar_core::security::SecurityEvent::RadioInterference {
                            rssi,
                            remrssi,
                            noise,
                            remnoise,
                            reason,
                        } => UiEvent::Security {
                            kind: "radioInterference",
                            system_id: None,
                            component_id: None,
                            message_id: None,
                            command: None,
                            count: None,
                            from: None,
                            to: None,
                            from_name: None,
                            to_name: None,
                            expected: None,
                            loss_percent: None,
                            rssi: Some(rssi),
                            remrssi: Some(remrssi),
                            noise: Some(noise),
                            remnoise: Some(remnoise),
                            radio_reason: Some(match reason {
                                lunar_core::security::RadioReason::LowMargin => "lowMargin",
                                lunar_core::security::RadioReason::RssiDrop => "rssiDrop",
                            }),
                        },
                    }),
                    ConnectionEvent::LinkClosed => {
                        let _ = ui.send(UiEvent::LinkClosed { reason: Some("transport closed".into()) });
                        return;
                    }
                    ConnectionEvent::Message(frame) => {
                        dirty |= apply(&mut telemetry, &frame);
                        match &frame.message {
                            MavMessage::STATUSTEXT(t) => Some(UiEvent::StatusText {
                                severity: t.severity as u8,
                                text: t.text.iter().take_while(|&&b| b != 0).map(|&b| char::from(b)).collect(),
                            }),
                            _ => None,
                        }
                    }
                };
                if let Some(out) = out && ui.send(out).is_err() {
                    return;
                }
            }
            _ = tick.tick() => {
                ticks = ticks.wrapping_add(1);
                if dirty {
                    dirty = false;
                    if ui.send(UiEvent::Telemetry(telemetry.clone())).is_err() {
                        return;
                    }
                }
                if ticks.is_multiple_of(10) && ui.send(UiEvent::Stats(conn.stats().into())).is_err() {
                    return;
                }
            }
        }
    }
    let _ = ui.send(UiEvent::LinkClosed { reason: None });
}

/// Update the snapshot from one frame. Returns true if anything changed.
fn apply(t: &mut Telemetry, frame: &lunar_core::link::Frame) -> bool {
    let sysid = u8::try_from(frame.header.system_id).ok();
    if t.system_id.is_some() && t.system_id != sysid {
        return false;
    }
    match &frame.message {
        MavMessage::HEARTBEAT(hb) if hb.autopilot as u32 != 8 => {
            t.system_id = sysid;
            t.armed = Some(hb.base_mode.bits() & 0x80 != 0);
            t.custom_mode = Some(hb.custom_mode);
            t.mode_name = copter_mode_name(hb.custom_mode);
            t.heartbeat_signature = Some(signature_name(frame.signature));
        }
        MavMessage::ATTITUDE(a) => {
            t.roll_deg = Some(a.roll.to_degrees());
            t.pitch_deg = Some(a.pitch.to_degrees());
            t.yaw_deg = Some(a.yaw.to_degrees());
        }
        MavMessage::GLOBAL_POSITION_INT(p) => {
            t.lat = Some(f64::from(p.lat) / 1e7);
            t.lon = Some(f64::from(p.lon) / 1e7);
            t.alt_rel_m = Some(p.relative_alt as f32 / 1000.0);
            if p.hdg != u16::MAX {
                t.heading_deg = Some(f32::from(p.hdg) / 100.0);
            }
        }
        MavMessage::VFR_HUD(v) => {
            t.groundspeed_ms = Some(v.groundspeed);
            t.climb_ms = Some(v.climb);
        }
        MavMessage::GPS_RAW_INT(g) => {
            t.gps_fix = Some(strip_prefix(format!("{:?}", g.fix_type), "GPS_FIX_TYPE_"));
            t.satellites = (g.satellites_visible != u8::MAX).then_some(g.satellites_visible);
            t.hdop = (g.eph != u16::MAX).then(|| f32::from(g.eph) / 100.0);
        }
        MavMessage::SYS_STATUS(s) => {
            t.battery_voltage_v =
                (s.voltage_battery != u16::MAX).then(|| f32::from(s.voltage_battery) / 1000.0);
            t.battery_current_a =
                (s.current_battery >= 0).then(|| f32::from(s.current_battery) / 100.0);
            t.battery_remaining_pct = (s.battery_remaining >= 0).then_some(s.battery_remaining);
        }
        MavMessage::HOME_POSITION(h) => {
            t.home_lat = Some(f64::from(h.latitude) / 1e7);
            t.home_lon = Some(f64::from(h.longitude) / 1e7);
            t.home_alt_m = Some(h.altitude as f32 / 1000.0);
        }
        _ => return false,
    }
    true
}
