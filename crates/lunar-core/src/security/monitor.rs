//! Security monitor: foreign GCS, foreign commands, unexpected mode changes,
//! link degradation, and radio interference detection (ROADMAP 8.3).
//!
//! Pure detection logic: no I/O, no clock reads. Every method takes `now: tokio::time::Instant`.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;
use tokio::time::Instant;

use mavlink::dialects::ardupilotmega::{MavAutopilot, MavMessage, MavType};

use crate::link::{Frame, LinkStats};
use crate::security::gnss::{GnssIntegrityConfig, GnssIntegrityMonitor, GnssReason, GnssSuspicion};

pub const MSG_ID_SET_MODE: u32 = 11;
pub const MSG_ID_PARAM_SET: u32 = 23;
pub const MSG_ID_MISSION_COUNT: u32 = 44;
pub const MSG_ID_MISSION_CLEAR_ALL: u32 = 45;
pub const MSG_ID_MANUAL_CONTROL: u32 = 69;
pub const MSG_ID_RC_CHANNELS_OVERRIDE: u32 = 70;
pub const MSG_ID_MISSION_ITEM_INT: u32 = 73;
pub const MSG_ID_COMMAND_INT: u32 = 75;
pub const MSG_ID_COMMAND_LONG: u32 = 76;
pub const MSG_ID_SET_POSITION_TARGET_LOCAL_NED: u32 = 84;
pub const MSG_ID_SET_POSITION_TARGET_GLOBAL_INT: u32 = 86;
pub const MSG_ID_SETUP_SIGNING: u32 = 256;

/// Command-type message ids with names for detection and reporting.
pub const COMMAND_MESSAGE_IDS: &[(u32, &str)] = &[
    (MSG_ID_SET_MODE, "SET_MODE"),
    (MSG_ID_PARAM_SET, "PARAM_SET"),
    (MSG_ID_MISSION_COUNT, "MISSION_COUNT"),
    (MSG_ID_MISSION_CLEAR_ALL, "MISSION_CLEAR_ALL"),
    (MSG_ID_MANUAL_CONTROL, "MANUAL_CONTROL"),
    (MSG_ID_RC_CHANNELS_OVERRIDE, "RC_CHANNELS_OVERRIDE"),
    (MSG_ID_MISSION_ITEM_INT, "MISSION_ITEM_INT"),
    (MSG_ID_COMMAND_INT, "COMMAND_INT"),
    (MSG_ID_COMMAND_LONG, "COMMAND_LONG"),
    (
        MSG_ID_SET_POSITION_TARGET_LOCAL_NED,
        "SET_POSITION_TARGET_LOCAL_NED",
    ),
    (
        MSG_ID_SET_POSITION_TARGET_GLOBAL_INT,
        "SET_POSITION_TARGET_GLOBAL_INT",
    ),
    (MSG_ID_SETUP_SIGNING, "SETUP_SIGNING"),
];

#[derive(Debug, Clone)]
pub struct MonitorConfig {
    /// Extra GCS systems we trust (e.g. a team laptop), as (sysid, compid). Default: empty.
    pub trusted_gcs: Vec<(u32, u8)>,
    /// Rolling window for link-loss evaluation. Default 5 s.
    pub loss_window: Duration,
    /// Loss % within the window that raises LinkDegraded. Default 20.0.
    pub loss_threshold_pct: f32,
    /// Minimum packets (received + lost) in the window before judging loss. Default 20.
    pub loss_min_packets: u64,
    /// RADIO_STATUS: alert when rssi - noise (local or remote) falls below this margin. Default 10.
    pub radio_margin: u8,
    /// RADIO_STATUS: alert when rssi (local or remote) drops by at least this much vs. the
    /// max seen in the last `loss_window`. Default 30.
    pub radio_drop: u8,
    /// A mode change within this long after our own mode request is "expected". Default 3 s.
    pub mode_request_grace: Duration,
    /// Minimum spacing between repeated events of the same kind+source. Default 5 s (`ALERT_REPEAT`).
    pub repeat: Duration,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self {
            trusted_gcs: Vec::new(),
            loss_window: Duration::from_secs(5),
            loss_threshold_pct: 20.0,
            loss_min_packets: 20,
            radio_margin: 10,
            radio_drop: 30,
            mode_request_grace: Duration::from_secs(3),
            repeat: Duration::from_secs(5),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SecurityEvent {
    /// HEARTBEAT with mavtype GCS from a non-trusted source.
    ForeignGcs {
        system_id: u32,
        component_id: u8,
    },
    /// Command-type message from a non-trusted source addressed to our vehicle
    /// (target_system == vehicle sysid or 0 = broadcast). `command` = MAV_CMD number for
    /// COMMAND_LONG / COMMAND_INT, else None. `count` = occurrences since the last event of this kind+source.
    ForeignCommand {
        system_id: u32,
        component_id: u8,
        message_id: u32,
        command: Option<u32>,
        count: u64,
    },
    /// Vehicle custom_mode changed. `expected` = we requested exactly `to` within `mode_request_grace`.
    ModeChanged {
        from: u32,
        to: u32,
        expected: bool,
    },
    /// Loss % over `loss_window` above threshold. Raised again (throttled) while it stays high;
    /// `LinkRecovered` once when it falls back below threshold/2.
    LinkDegraded {
        loss_percent: f32,
    },
    LinkRecovered,
    /// From RADIO_STATUS (SiK/RFD telemetry radios): signal-to-noise margin too low or sudden RSSI drop.
    RadioInterference {
        rssi: u8,
        remrssi: u8,
        noise: u8,
        remnoise: u8,
        reason: RadioReason,
    },
    /// Possible GNSS jamming or spoofing indicators (informational only).
    GnssAnomaly {
        level: GnssSuspicion,
        reasons: Vec<GnssReason>,
    },
    /// GNSS integrity suspicion returned to Normal.
    GnssRecovered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RadioReason {
    LowMargin,
    RssiDrop,
}

struct CommandInfo {
    message_id: u32,
    target_system: u8,
    command: Option<u32>,
}

// SET_MODE is deprecated in MAVLink but attackers and old GCSs still send it, so we must detect it.
#[allow(deprecated)]
fn extract_command_info(msg: &MavMessage) -> Option<CommandInfo> {
    match msg {
        MavMessage::SET_MODE(d) => Some(CommandInfo {
            message_id: MSG_ID_SET_MODE,
            target_system: d.target_system,
            command: None,
        }),
        MavMessage::PARAM_SET(d) => Some(CommandInfo {
            message_id: MSG_ID_PARAM_SET,
            target_system: d.target_system,
            command: None,
        }),
        MavMessage::MISSION_COUNT(d) => Some(CommandInfo {
            message_id: MSG_ID_MISSION_COUNT,
            target_system: d.target_system,
            command: None,
        }),
        MavMessage::MISSION_CLEAR_ALL(d) => Some(CommandInfo {
            message_id: MSG_ID_MISSION_CLEAR_ALL,
            target_system: d.target_system,
            command: None,
        }),
        MavMessage::MANUAL_CONTROL(d) => Some(CommandInfo {
            message_id: MSG_ID_MANUAL_CONTROL,
            target_system: d.target,
            command: None,
        }),
        MavMessage::RC_CHANNELS_OVERRIDE(d) => Some(CommandInfo {
            message_id: MSG_ID_RC_CHANNELS_OVERRIDE,
            target_system: d.target_system,
            command: None,
        }),
        MavMessage::MISSION_ITEM_INT(d) => Some(CommandInfo {
            message_id: MSG_ID_MISSION_ITEM_INT,
            target_system: d.target_system,
            command: None,
        }),
        MavMessage::COMMAND_INT(d) => Some(CommandInfo {
            message_id: MSG_ID_COMMAND_INT,
            target_system: d.target_system,
            command: Some(d.command as u32),
        }),
        MavMessage::COMMAND_LONG(d) => Some(CommandInfo {
            message_id: MSG_ID_COMMAND_LONG,
            target_system: d.target_system,
            command: Some(d.command as u32),
        }),
        MavMessage::SET_POSITION_TARGET_LOCAL_NED(d) => Some(CommandInfo {
            message_id: MSG_ID_SET_POSITION_TARGET_LOCAL_NED,
            target_system: d.target_system,
            command: None,
        }),
        MavMessage::SET_POSITION_TARGET_GLOBAL_INT(d) => Some(CommandInfo {
            message_id: MSG_ID_SET_POSITION_TARGET_GLOBAL_INT,
            target_system: d.target_system,
            command: None,
        }),
        MavMessage::SETUP_SIGNING(d) => Some(CommandInfo {
            message_id: MSG_ID_SETUP_SIGNING,
            target_system: d.target_system,
            command: None,
        }),
        _ => None,
    }
}

/// (source sysid, source compid, message id, MAV_CMD).
type CommandKey = (u32, u8, u32, Option<u32>);

/// Throttle tables are cleared when they exceed this many sources, so a flood of spoofed
/// sysids cannot grow memory without bound (the flood itself keeps raising events).
const MAX_TRACKED_SOURCES: usize = 256;

#[derive(Debug)]
pub struct SecurityMonitor {
    config: MonitorConfig,
    vehicle_system_id: Option<u8>,
    last_custom_mode: Option<u32>,
    own_mode_requests: Vec<(u32, Instant)>,
    last_foreign_gcs: HashMap<(u32, u8), Instant>,
    foreign_commands: HashMap<CommandKey, (Option<Instant>, u64)>,
    last_radio_alert: HashMap<RadioReason, Instant>,
    radio_history: VecDeque<(Instant, u8, u8)>,
    loss_samples: VecDeque<(Instant, u64, u64)>,
    link_degraded: bool,
    last_degraded_emit: Option<Instant>,
    gnss: GnssIntegrityMonitor,
    last_gnss_emit: Option<Instant>,
    last_gnss_reasons: Vec<GnssReason>,
}

impl Default for SecurityMonitor {
    fn default() -> Self {
        Self::new(MonitorConfig::default())
    }
}

impl SecurityMonitor {
    pub fn new(config: MonitorConfig) -> Self {
        Self {
            config,
            vehicle_system_id: None,
            last_custom_mode: None,
            own_mode_requests: Vec::new(),
            last_foreign_gcs: HashMap::new(),
            foreign_commands: HashMap::new(),
            last_radio_alert: HashMap::new(),
            radio_history: VecDeque::new(),
            loss_samples: VecDeque::new(),
            link_degraded: false,
            last_degraded_emit: None,
            gnss: GnssIntegrityMonitor::new(GnssIntegrityConfig::default()),
            last_gnss_emit: None,
            last_gnss_reasons: Vec::new(),
        }
    }

    /// Set once the vehicle is identified (needed to decide "addressed to our vehicle").
    pub fn set_vehicle(&mut self, system_id: u8) {
        if self.vehicle_system_id != Some(system_id) {
            self.vehicle_system_id = Some(system_id);
            self.last_custom_mode = None;
            self.own_mode_requests.clear();
            self.gnss.reset();
            self.last_gnss_emit = None;
            self.last_gnss_reasons.clear();
        }
    }

    fn is_trusted(&self, system_id: u32, component_id: u8) -> bool {
        self.config.trusted_gcs.contains(&(system_id, component_id))
    }

    /// Feed every accepted frame. Returns events to emit (already throttled).
    pub fn on_frame(&mut self, frame: &Frame, now: Instant) -> Vec<SecurityEvent> {
        let mut events = Vec::new();
        let src_sysid = frame.header.system_id;
        let src_compid = frame.header.component_id;

        if let Some(change) = self.gnss.tick(now) {
            self.push_gnss_change(change, now, &mut events);
        }

        if let Some(veh_sysid) = self.vehicle_system_id
            && src_sysid == u32::from(veh_sysid)
            && src_compid == 1
        {
            if let Some(change) = self.gnss.on_message(&frame.message, now) {
                self.push_gnss_change(change, now, &mut events);
            } else {
                let level = self.gnss.level();
                if level != GnssSuspicion::Normal {
                    let reasons = self.gnss.reasons();
                    if reasons != self.last_gnss_reasons {
                        let should_emit = match self.last_gnss_emit {
                            None => true,
                            Some(t) => now.saturating_duration_since(t) >= self.config.repeat,
                        };
                        if should_emit {
                            self.last_gnss_emit = Some(now);
                            self.last_gnss_reasons = reasons.clone();
                            events.push(SecurityEvent::GnssAnomaly { level, reasons });
                        }
                    }
                }
            }
        }

        match &frame.message {
            MavMessage::HEARTBEAT(hb) => {
                if hb.mavtype == MavType::MAV_TYPE_GCS {
                    if !self.is_trusted(src_sysid, src_compid) {
                        let should_emit = match self.last_foreign_gcs.get(&(src_sysid, src_compid))
                        {
                            None => true,
                            Some(t) => now.saturating_duration_since(*t) >= self.config.repeat,
                        };
                        if self.last_foreign_gcs.len() > MAX_TRACKED_SOURCES {
                            self.last_foreign_gcs.clear();
                        }
                        if should_emit {
                            self.last_foreign_gcs.insert((src_sysid, src_compid), now);
                            events.push(SecurityEvent::ForeignGcs {
                                system_id: src_sysid,
                                component_id: src_compid,
                            });
                        }
                    }
                } else if hb.autopilot != MavAutopilot::MAV_AUTOPILOT_INVALID
                    && let Some(veh_sysid) = self.vehicle_system_id
                {
                    // Only the autopilot's heartbeat carries the flight mode; gimbals/cameras on the
                    // same sysid send custom_mode 0 and must not look like a mode change.
                    let frame_sysid = u8::try_from(src_sysid).ok();
                    if frame_sysid == Some(veh_sysid) {
                        match self.last_custom_mode {
                            None => {
                                self.last_custom_mode = Some(hb.custom_mode);
                            }
                            Some(prev) if prev != hb.custom_mode => {
                                let to = hb.custom_mode;
                                self.last_custom_mode = Some(to);
                                let expected = self.own_mode_requests.iter().any(|&(req, t)| {
                                    req == to
                                        && now.saturating_duration_since(t)
                                            <= self.config.mode_request_grace
                                });
                                events.push(SecurityEvent::ModeChanged {
                                    from: prev,
                                    to,
                                    expected,
                                });
                            }
                            _ => {}
                        }
                    }
                }
            }

            MavMessage::RADIO_STATUS(radio) => {
                let local_margin = radio.rssi.saturating_sub(radio.noise);
                let remote_margin = radio.remrssi.saturating_sub(radio.remnoise);
                if local_margin < self.config.radio_margin
                    || remote_margin < self.config.radio_margin
                {
                    let should_emit = match self.last_radio_alert.get(&RadioReason::LowMargin) {
                        None => true,
                        Some(t) => now.saturating_duration_since(*t) >= self.config.repeat,
                    };
                    if should_emit {
                        self.last_radio_alert.insert(RadioReason::LowMargin, now);
                        events.push(SecurityEvent::RadioInterference {
                            rssi: radio.rssi,
                            remrssi: radio.remrssi,
                            noise: radio.noise,
                            remnoise: radio.remnoise,
                            reason: RadioReason::LowMargin,
                        });
                    }
                }

                while let Some(&(t, _, _)) = self.radio_history.front() {
                    if now.saturating_duration_since(t) > self.config.loss_window {
                        self.radio_history.pop_front();
                    } else {
                        break;
                    }
                }

                if !self.radio_history.is_empty() {
                    let max_rssi = self
                        .radio_history
                        .iter()
                        .map(|(_, r, _)| *r)
                        .max()
                        .unwrap_or(0);
                    let max_remrssi = self
                        .radio_history
                        .iter()
                        .map(|(_, _, r)| *r)
                        .max()
                        .unwrap_or(0);
                    let local_drop = max_rssi.saturating_sub(radio.rssi);
                    let remote_drop = max_remrssi.saturating_sub(radio.remrssi);

                    if local_drop >= self.config.radio_drop || remote_drop >= self.config.radio_drop
                    {
                        let should_emit = match self.last_radio_alert.get(&RadioReason::RssiDrop) {
                            None => true,
                            Some(t) => now.saturating_duration_since(*t) >= self.config.repeat,
                        };
                        if should_emit {
                            self.last_radio_alert.insert(RadioReason::RssiDrop, now);
                            events.push(SecurityEvent::RadioInterference {
                                rssi: radio.rssi,
                                remrssi: radio.remrssi,
                                noise: radio.noise,
                                remnoise: radio.remnoise,
                                reason: RadioReason::RssiDrop,
                            });
                        }
                    }
                }

                self.radio_history
                    .push_back((now, radio.rssi, radio.remrssi));
            }

            _ => {}
        }

        if let Some(cmd_info) = extract_command_info(&frame.message) {
            let is_addressed = match self.vehicle_system_id {
                Some(veh_sysid) => {
                    cmd_info.target_system == 0 || cmd_info.target_system == veh_sysid
                }
                None => cmd_info.target_system == 0,
            };

            // The autopilot itself also sends COMMAND_LONGs to the GCS (e.g.
            // ACCELCAL_VEHICLE_POS during accel calibration: "place vehicle ..." / result).
            // Those come from the vehicle, not from another ground station.
            let from_own_autopilot = self
                .vehicle_system_id
                .is_some_and(|v| u32::from(v) == src_sysid)
                && src_compid == 1;

            if is_addressed && !from_own_autopilot && !self.is_trusted(src_sysid, src_compid) {
                if self.foreign_commands.len() > MAX_TRACKED_SOURCES {
                    self.foreign_commands.clear();
                }
                let key = (src_sysid, src_compid, cmd_info.message_id, cmd_info.command);
                let entry = self.foreign_commands.entry(key).or_insert((None, 0));
                entry.1 += 1;

                let should_emit = match entry.0 {
                    None => true,
                    Some(t) => now.saturating_duration_since(t) >= self.config.repeat,
                };

                if should_emit {
                    entry.0 = Some(now);
                    let count = entry.1;
                    entry.1 = 0;
                    events.push(SecurityEvent::ForeignCommand {
                        system_id: src_sysid,
                        component_id: src_compid,
                        message_id: cmd_info.message_id,
                        command: cmd_info.command,
                        count,
                    });
                }
            }
        }

        events
    }

    /// Feed a cumulative LinkStats snapshot (called ~1 Hz).
    pub fn on_stats(&mut self, stats: &LinkStats, now: Instant) -> Vec<SecurityEvent> {
        let mut events = Vec::new();

        self.loss_samples
            .push_back((now, stats.rx_packets, stats.lost_packets));

        while let Some(&(t, _, _)) = self.loss_samples.front() {
            if now.saturating_duration_since(t) > self.config.loss_window {
                self.loss_samples.pop_front();
            } else {
                break;
            }
        }

        if let (Some(oldest), Some(newest)) = (self.loss_samples.front(), self.loss_samples.back())
        {
            let delta_rx = newest.1.saturating_sub(oldest.1);
            let delta_lost = newest.2.saturating_sub(oldest.2);
            let total = delta_rx + delta_lost;

            if total >= self.config.loss_min_packets && total > 0 {
                let loss_pct = (delta_lost as f32 / total as f32) * 100.0;
                if loss_pct >= self.config.loss_threshold_pct {
                    self.link_degraded = true;
                    let should_emit = match self.last_degraded_emit {
                        None => true,
                        Some(t) => now.saturating_duration_since(t) >= self.config.repeat,
                    };
                    if should_emit {
                        self.last_degraded_emit = Some(now);
                        events.push(SecurityEvent::LinkDegraded {
                            loss_percent: loss_pct,
                        });
                    }
                } else if loss_pct < (self.config.loss_threshold_pct / 2.0) && self.link_degraded {
                    self.link_degraded = false;
                    self.last_degraded_emit = None;
                    events.push(SecurityEvent::LinkRecovered);
                }
            }
        }

        events
    }

    /// Record that WE asked for `mode` (used by stage 4 commands; tests call it directly).
    pub fn note_own_mode_request(&mut self, mode: u32, now: Instant) {
        self.own_mode_requests.push((mode, now));
        let grace_limit = self.config.mode_request_grace.saturating_mul(2);
        self.own_mode_requests
            .retain(|&(_, t)| now.saturating_duration_since(t) <= grace_limit);
    }

    fn push_gnss_change(
        &mut self,
        change: crate::security::gnss::GnssChange,
        now: Instant,
        events: &mut Vec<SecurityEvent>,
    ) {
        if change.level == GnssSuspicion::Normal {
            self.last_gnss_emit = None;
            self.last_gnss_reasons.clear();
            events.push(SecurityEvent::GnssRecovered);
        } else {
            self.last_gnss_emit = Some(now);
            self.last_gnss_reasons = change.reasons.clone();
            events.push(SecurityEvent::GnssAnomaly {
                level: change.level,
                reasons: change.reasons,
            });
        }
    }
}

#[cfg(test)]
#[allow(deprecated)] // tests build SET_MODE packets on purpose
mod tests {
    use super::*;
    use crate::link::{MavHeader, MavlinkVersion, Signature};
    use mavlink::dialects::ardupilotmega::{
        COMMAND_LONG_DATA, HEARTBEAT_DATA, MavAutopilot, MavCmd, MavModeFlag, MavState,
        RADIO_STATUS_DATA, SET_MODE_DATA,
    };

    fn make_frame(system_id: u32, component_id: u8, message: MavMessage) -> Frame {
        Frame {
            header: MavHeader {
                system_id,
                component_id,
                sequence: 0,
            },
            message,
            version: MavlinkVersion::V2,
            signature: Signature::None,
            received_at: std::time::Instant::now(),
        }
    }

    fn gcs_hb() -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_GCS,
            autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
            base_mode: MavModeFlag::empty(),
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    fn vehicle_hb(custom_mode: u32) -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    #[test]
    fn foreign_gcs_heartbeat_detected_and_throttled() {
        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        let t0 = Instant::now();

        let frame = make_frame(255, 190, gcs_hb());
        let evs = mon.on_frame(&frame, t0);
        assert_eq!(
            evs,
            vec![SecurityEvent::ForeignGcs {
                system_id: 255,
                component_id: 190,
            }]
        );

        // Within repeat window: throttled
        let evs = mon.on_frame(&frame, t0 + Duration::from_secs(2));
        assert!(evs.is_empty());

        // After repeat window: emitted again
        let evs = mon.on_frame(&frame, t0 + Duration::from_secs(5));
        assert_eq!(
            evs,
            vec![SecurityEvent::ForeignGcs {
                system_id: 255,
                component_id: 190,
            }]
        );
    }

    #[test]
    fn trusted_gcs_heartbeat_ignored() {
        let mut cfg = MonitorConfig::default();
        cfg.trusted_gcs.push((255, 190));
        let mut mon = SecurityMonitor::new(cfg);
        let t0 = Instant::now();

        let frame = make_frame(255, 190, gcs_hb());
        let evs = mon.on_frame(&frame, t0);
        assert!(evs.is_empty());
    }

    #[test]
    fn foreign_command_detected_and_throttled_with_count() {
        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        mon.set_vehicle(1);
        let t0 = Instant::now();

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
        let frame = make_frame(255, 190, cmd);

        // First event
        let evs = mon.on_frame(&frame, t0);
        assert_eq!(
            evs,
            vec![SecurityEvent::ForeignCommand {
                system_id: 255,
                component_id: 190,
                message_id: MSG_ID_COMMAND_LONG,
                command: Some(176),
                count: 1,
            }]
        );

        // Next two within repeat window: throttled, count accumulates
        assert!(mon.on_frame(&frame, t0 + Duration::from_secs(1)).is_empty());
        assert!(mon.on_frame(&frame, t0 + Duration::from_secs(2)).is_empty());

        // Fourth after repeat window: emits with count 3
        let evs = mon.on_frame(&frame, t0 + Duration::from_secs(5));
        assert_eq!(
            evs,
            vec![SecurityEvent::ForeignCommand {
                system_id: 255,
                component_id: 190,
                message_id: MSG_ID_COMMAND_LONG,
                command: Some(176),
                count: 3,
            }]
        );
    }

    #[test]
    fn accelcal_pos_from_own_autopilot_is_not_foreign() {
        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        mon.set_vehicle(1);
        let t0 = Instant::now();
        // Seen on a real Cube Orange+: the autopilot asks the GCS for the next accel-cal
        // position with a broadcast COMMAND_LONG 42429.
        let accelcal = || {
            MavMessage::COMMAND_LONG(mavlink::dialects::ardupilotmega::COMMAND_LONG_DATA {
                target_system: 0,
                target_component: 0,
                command: mavlink::dialects::ardupilotmega::MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS,
                confirmation: 0,
                param1: 2.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                param5: 0.0,
                param6: 0.0,
                param7: 0.0,
            })
        };
        assert!(mon.on_frame(&make_frame(1, 1, accelcal()), t0).is_empty());
        // The same command from another source is still reported.
        assert_eq!(mon.on_frame(&make_frame(255, 190, accelcal()), t0).len(), 1);
    }

    #[test]
    fn foreign_command_target_system_rules() {
        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        let t0 = Instant::now();

        let cmd_to_1 = MavMessage::SET_MODE(SET_MODE_DATA {
            custom_mode: 4,
            target_system: 1,
            base_mode: MavModeFlag::empty(),
        });
        let cmd_broadcast = MavMessage::SET_MODE(SET_MODE_DATA {
            custom_mode: 4,
            target_system: 0,
            base_mode: MavModeFlag::empty(),
        });

        // Before set_vehicle, targeted command is ignored
        assert!(
            mon.on_frame(&make_frame(255, 190, cmd_to_1.clone()), t0)
                .is_empty()
        );
        // Broadcast command is detected
        let evs = mon.on_frame(&make_frame(255, 190, cmd_broadcast), t0);
        assert_eq!(
            evs,
            vec![SecurityEvent::ForeignCommand {
                system_id: 255,
                component_id: 190,
                message_id: MSG_ID_SET_MODE,
                command: None,
                count: 1,
            }]
        );

        // After set_vehicle(1), target 1 is detected
        mon.set_vehicle(1);
        let evs = mon.on_frame(&make_frame(255, 190, cmd_to_1), t0 + Duration::from_secs(6));
        assert_eq!(
            evs,
            vec![SecurityEvent::ForeignCommand {
                system_id: 255,
                component_id: 190,
                message_id: MSG_ID_SET_MODE,
                command: None,
                count: 1,
            }]
        );

        // Addressed to vehicle 2: ignored
        let cmd_to_2 = MavMessage::SET_MODE(SET_MODE_DATA {
            custom_mode: 4,
            target_system: 2,
            base_mode: MavModeFlag::empty(),
        });
        assert!(
            mon.on_frame(
                &make_frame(255, 190, cmd_to_2),
                t0 + Duration::from_secs(12)
            )
            .is_empty()
        );
    }

    #[test]
    fn mode_changed_unexpected_and_expected() {
        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        mon.set_vehicle(1);
        let t0 = Instant::now();

        // First heartbeat only initializes
        let evs = mon.on_frame(&make_frame(1, 1, vehicle_hb(0)), t0);
        assert!(evs.is_empty());

        // Same mode: no event
        let evs = mon.on_frame(
            &make_frame(1, 1, vehicle_hb(0)),
            t0 + Duration::from_secs(1),
        );
        assert!(evs.is_empty());

        // Unexpected mode change: 0 -> 4
        let evs = mon.on_frame(
            &make_frame(1, 1, vehicle_hb(4)),
            t0 + Duration::from_secs(2),
        );
        assert_eq!(
            evs,
            vec![SecurityEvent::ModeChanged {
                from: 0,
                to: 4,
                expected: false,
            }]
        );

        // We request mode 5
        mon.note_own_mode_request(5, t0 + Duration::from_secs(3));
        // Mode changes to 5 within grace: expected true
        let evs = mon.on_frame(
            &make_frame(1, 1, vehicle_hb(5)),
            t0 + Duration::from_millis(3500),
        );
        assert_eq!(
            evs,
            vec![SecurityEvent::ModeChanged {
                from: 4,
                to: 5,
                expected: true,
            }]
        );

        // Mode changes after grace period expires: expected false
        mon.note_own_mode_request(6, t0 + Duration::from_secs(4));
        let evs = mon.on_frame(
            &make_frame(1, 1, vehicle_hb(6)),
            t0 + Duration::from_secs(8),
        );
        assert_eq!(
            evs,
            vec![SecurityEvent::ModeChanged {
                from: 5,
                to: 6,
                expected: false,
            }]
        );
    }

    #[test]
    fn link_degradation_and_recovery_hysteresis() {
        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        let t0 = Instant::now();

        let s0 = LinkStats {
            rx_packets: 100,
            lost_packets: 0,
            ..Default::default()
        };
        assert!(mon.on_stats(&s0, t0).is_empty());

        // Sample with 20 packets total, 5 lost = 25% loss (>= 20%)
        let s1 = LinkStats {
            rx_packets: 115,
            lost_packets: 5,
            ..Default::default()
        };
        let evs = mon.on_stats(&s1, t0 + Duration::from_secs(1));
        assert_eq!(
            evs,
            vec![SecurityEvent::LinkDegraded { loss_percent: 25.0 }]
        );

        // High loss continues, but within repeat window: throttled
        let s2 = LinkStats {
            rx_packets: 130,
            lost_packets: 10,
            ..Default::default()
        };
        assert!(mon.on_stats(&s2, t0 + Duration::from_secs(2)).is_empty());

        // Hysteresis: loss falls to 12% (between 10% and 20%) -> still degraded, no recovery yet
        // 5s window from t0+7: oldest sample inside window is s2 (130, 10).
        // Let's create s3 at t0+7: rx: 200, lost: 19 -> delta rx: 70, delta lost: 9 -> total: 79, loss%: 9/79 = ~11.4%
        let s3 = LinkStats {
            rx_packets: 200,
            lost_packets: 19,
            ..Default::default()
        };
        assert!(mon.on_stats(&s3, t0 + Duration::from_secs(7)).is_empty());

        // Loss falls below threshold / 2 (20 / 2 = 10%):
        // delta rx: 100, delta lost: 1 -> loss%: ~1% < 10% -> LinkRecovered
        let s4 = LinkStats {
            rx_packets: 300,
            lost_packets: 20,
            ..Default::default()
        };
        let evs = mon.on_stats(&s4, t0 + Duration::from_secs(8));
        assert_eq!(evs, vec![SecurityEvent::LinkRecovered]);

        // Stays good: no duplicate LinkRecovered
        let s5 = LinkStats {
            rx_packets: 350,
            lost_packets: 20,
            ..Default::default()
        };
        assert!(mon.on_stats(&s5, t0 + Duration::from_secs(9)).is_empty());
    }

    #[test]
    fn radio_status_low_margin_and_drop() {
        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        let t0 = Instant::now();

        // Low margin: rssi 50, noise 45 -> margin 5 < 10
        let r1 = MavMessage::RADIO_STATUS(RADIO_STATUS_DATA {
            rxerrors: 0,
            fixed: 0,
            rssi: 50,
            remrssi: 100,
            txbuf: 100,
            noise: 45,
            remnoise: 40,
        });
        let evs = mon.on_frame(&make_frame(1, 1, r1), t0);
        assert_eq!(
            evs,
            vec![SecurityEvent::RadioInterference {
                rssi: 50,
                remrssi: 100,
                noise: 45,
                remnoise: 40,
                reason: RadioReason::LowMargin,
            }]
        );

        // Good baseline radio status at t0 + 1s
        let r2 = MavMessage::RADIO_STATUS(RADIO_STATUS_DATA {
            rxerrors: 0,
            fixed: 0,
            rssi: 200,
            remrssi: 200,
            txbuf: 100,
            noise: 40,
            remnoise: 40,
        });
        let _ = mon.on_frame(&make_frame(1, 1, r2), t0 + Duration::from_secs(1));

        // Sudden drop at t0 + 2s: rssi drops from 200 to 160 (drop 40 >= 30)
        let r3 = MavMessage::RADIO_STATUS(RADIO_STATUS_DATA {
            rxerrors: 0,
            fixed: 0,
            rssi: 160,
            remrssi: 200,
            txbuf: 100,
            noise: 40,
            remnoise: 40,
        });
        let evs = mon.on_frame(&make_frame(1, 1, r3), t0 + Duration::from_secs(2));
        assert_eq!(
            evs,
            vec![SecurityEvent::RadioInterference {
                rssi: 160,
                remrssi: 200,
                noise: 40,
                remnoise: 40,
                reason: RadioReason::RssiDrop,
            }]
        );
    }

    #[test]
    fn gimbal_heartbeat_on_vehicle_sysid_is_not_a_mode_change() {
        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        mon.set_vehicle(1);
        let t0 = Instant::now();
        assert!(
            mon.on_frame(&make_frame(1, 1, vehicle_hb(4)), t0)
                .is_empty()
        );
        let gimbal = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_GIMBAL,
            autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
            base_mode: MavModeFlag::empty(),
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        });
        assert!(mon.on_frame(&make_frame(1, 154, gimbal), t0).is_empty());
        // Autopilot still in mode 4: no event either.
        assert!(
            mon.on_frame(&make_frame(1, 1, vehicle_hb(4)), t0)
                .is_empty()
        );
    }

    #[test]
    fn other_autopilot_heartbeat_is_not_foreign_gcs_or_mode_change() {
        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        mon.set_vehicle(1);
        let t0 = Instant::now();
        assert!(
            mon.on_frame(&make_frame(1, 1, vehicle_hb(4)), t0)
                .is_empty()
        );
        // Second autopilot on sysid 2 in different mode must not emit ForeignGcs or ModeChanged.
        assert!(
            mon.on_frame(&make_frame(2, 1, vehicle_hb(6)), t0)
                .is_empty()
        );
        assert!(
            mon.on_frame(&make_frame(2, 1, vehicle_hb(9)), t0)
                .is_empty()
        );

        // Switching active vehicle resets mode baseline and ignores mode changes from #1.
        mon.set_vehicle(2);
        assert!(
            mon.on_frame(&make_frame(2, 1, vehicle_hb(9)), t0)
                .is_empty()
        );
        assert!(
            mon.on_frame(&make_frame(1, 1, vehicle_hb(12)), t0)
                .is_empty()
        );
    }

    #[test]
    fn gnss_jump_from_vehicle_emits_anomaly_other_sysid_ignored() {
        use mavlink::dialects::ardupilotmega::{GPS_RAW_INT_DATA, GpsFixType};

        let make_gps = |lat_deg: f64| {
            MavMessage::GPS_RAW_INT(GPS_RAW_INT_DATA {
                time_usec: 0,
                lat: (lat_deg * 1e7) as i32,
                lon: (29.0 * 1e7) as i32,
                alt: 100_000,
                eph: 90,
                epv: 100,
                vel: 0,
                cog: 0,
                fix_type: GpsFixType::GPS_FIX_TYPE_3D_FIX,
                satellites_visible: 12,
                alt_ellipsoid: 100_000,
                h_acc: 0,
                v_acc: 0,
                vel_acc: 0,
                hdg_acc: 0,
                yaw: 0,
            })
        };

        let mut mon = SecurityMonitor::new(MonitorConfig::default());
        mon.set_vehicle(1);
        let t0 = Instant::now();

        // Baseline fix from vehicle 1
        assert!(
            mon.on_frame(&make_frame(1, 1, make_gps(41.0)), t0)
                .is_empty()
        );

        // Jump from another sysid (2) must be ignored
        assert!(
            mon.on_frame(
                &make_frame(2, 1, make_gps(41.005)),
                t0 + Duration::from_secs(1)
            )
            .is_empty()
        );

        // Jump from our vehicle (1, compid 1) must emit GnssAnomaly
        let evs = mon.on_frame(
            &make_frame(1, 1, make_gps(41.002)),
            t0 + Duration::from_secs(1),
        );
        assert!(evs.iter().any(|e| matches!(
            e,
            SecurityEvent::GnssAnomaly {
                level: GnssSuspicion::Suspicious,
                ..
            }
        )));
    }
}
