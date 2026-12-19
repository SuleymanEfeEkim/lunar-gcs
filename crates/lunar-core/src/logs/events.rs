//! Automatic flight event detection for `.tlog` telemetry and DataFlash `.bin` logs.
//!
//! Pure, unit-tested detection rules shared by the replay timeline and the log charts UI.
//! Every emitted event comes strictly from recorded log data.

use std::collections::{HashMap, VecDeque};

use mavlink::dialects::ardupilotmega::MavMessage;

use crate::logs::dataflash::DfLog;
use crate::logs::tlog::TlogEntry;
use crate::vehicle::copter_mode_name;

/// Vibration acceleration threshold (m/s²) on any axis that triggers [`FlightEventKind::Vibration`].
pub const VIBE_THRESHOLD_MS2: f64 = 30.0;

/// Relative battery voltage drop fraction (0.08 = 8%) below the recent peak that triggers
/// [`FlightEventKind::VoltageDrop`].
pub const VOLTAGE_DROP_FRAC: f64 = 0.08;

/// Ignore battery readings below this (V): no battery / USB-powered bench noise.
pub const VOLTAGE_MIN_V: f64 = 3.0;

/// A voltage drop must also be at least this many volts to count (filters sensor noise).
pub const VOLTAGE_MIN_DROP_V: f64 = 0.3;

/// Sliding lookback window (seconds) used to track the peak battery voltage.
pub const VOLTAGE_WINDOW_S: f64 = 3.0;

/// EKF variance threshold (velocity, horizontal/vertical position, or compass) that triggers
/// [`FlightEventKind::EkfVariance`].
pub const EKF_VARIANCE_THRESHOLD: f64 = 0.8;

/// Consecutive vehicle packet gap (seconds) that triggers [`FlightEventKind::LinkLoss`] (`.tlog`).
pub const LINK_LOSS_GAP_S: f64 = 2.0;

/// Minimum time (seconds) between repeated events of the same kind (mode/arm/disarm are exempt).
pub const DEBOUNCE_S: f64 = 5.0;

/// Maximum MAVLink `STATUSTEXT` severity (0=EMERGENCY..3=ERROR) treated as a failsafe/error.
const FAILSAFE_MAX_SEVERITY: u8 = 3;

/// `MAV_MODE_FLAG_SAFETY_ARMED` bit in `HEARTBEAT.base_mode`.
const MAV_MODE_FLAG_SAFETY_ARMED: u8 = 0x80;

/// ArduPilot DataFlash `EV.Id` value for arming.
const DF_EV_ARMED: u8 = 10;

/// ArduPilot DataFlash `EV.Id` value for disarming.
const DF_EV_DISARMED: u8 = 11;

/// Categories of notable events detected in a flight log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlightEventKind {
    ModeChange,
    Armed,
    Disarmed,
    Vibration,
    VoltageDrop,
    EkfLaneSwitch,
    EkfVariance,
    LinkLoss,
    Failsafe,
}

impl FlightEventKind {
    /// Returns whether this event kind is exempt from the 5-second debounce window.
    const fn debounce_exempt(self) -> bool {
        matches!(self, Self::ModeChange | Self::Armed | Self::Disarmed)
    }

    /// Relative display severity used when de-cluttering overlapping timeline ticks.
    pub const fn severity(self) -> u8 {
        match self {
            Self::Armed | Self::Disarmed => 0,
            Self::ModeChange => 1,
            Self::Vibration | Self::EkfVariance | Self::EkfLaneSwitch => 2,
            Self::VoltageDrop | Self::LinkLoss | Self::Failsafe => 3,
        }
    }
}

/// One detected event on the log's relative time base (seconds).
#[derive(Debug, Clone, PartialEq)]
pub struct FlightEvent {
    pub t_s: f64,
    pub kind: FlightEventKind,
    pub detail: String,
}

struct EventRecorder {
    events: Vec<FlightEvent>,
    last_time: HashMap<FlightEventKind, f64>,
}

impl EventRecorder {
    fn new() -> Self {
        Self {
            events: Vec::new(),
            last_time: HashMap::new(),
        }
    }

    fn emit(&mut self, t_s: f64, kind: FlightEventKind, detail: String) {
        if !t_s.is_finite() {
            return;
        }
        if !kind.debounce_exempt()
            && let Some(&prev_t) = self.last_time.get(&kind)
            && t_s - prev_t < DEBOUNCE_S
        {
            return;
        }
        self.last_time.insert(kind, t_s);
        self.events.push(FlightEvent { t_s, kind, detail });
    }

    fn finish(mut self) -> Vec<FlightEvent> {
        self.events.sort_by(|a, b| a.t_s.total_cmp(&b.t_s));
        self.events
    }
}

fn is_autopilot_heartbeat(autopilot_u32: u32, mavtype_u32: u32) -> bool {
    // 8 = MAV_AUTOPILOT_INVALID; 6=GCS, 18=ONBOARD_CONTROLLER, 26=GIMBAL, 27=ADSB, 30=CAMERA
    autopilot_u32 != 8 && !matches!(mavtype_u32, 6 | 18 | 26 | 27 | 30)
}

fn format_mode_label(custom_mode: u32) -> String {
    copter_mode_name(custom_mode)
        .map(str::to_string)
        .unwrap_or_else(|| format!("#{custom_mode}"))
}

fn max_axis<'a>(candidates: &[(&'a str, f64)]) -> Option<(&'a str, f64)> {
    let mut best: Option<(&'a str, f64)> = None;
    for &(label, val) in candidates {
        if !val.is_finite() {
            continue;
        }
        match best {
            Some((_, bv)) if val <= bv => {}
            _ => best = Some((label, val)),
        }
    }
    best
}

struct VoltageTracker {
    window: VecDeque<(f64, f64)>,
    was_dropping: bool,
}

impl VoltageTracker {
    fn new() -> Self {
        Self {
            window: VecDeque::new(),
            was_dropping: false,
        }
    }

    /// Feeds `(t_s, voltage_v)` and returns `Some((peak_v, current_v))` when crossing the drop threshold.
    fn update(&mut self, t_s: f64, volt: f64) -> Option<(f64, f64)> {
        if !t_s.is_finite() || !volt.is_finite() || volt < VOLTAGE_MIN_V {
            return None;
        }
        while let Some(&(front_t, _)) = self.window.front() {
            if t_s - front_t > VOLTAGE_WINDOW_S {
                self.window.pop_front();
            } else {
                break;
            }
        }
        let peak = self
            .window
            .iter()
            .map(|&(_, v)| v)
            .fold(f64::NEG_INFINITY, f64::max);

        let triggered = if peak.is_finite() && peak > 0.0 {
            let is_dropping =
                (peak - volt) / peak >= VOLTAGE_DROP_FRAC && peak - volt >= VOLTAGE_MIN_DROP_V;
            let fire = is_dropping && !self.was_dropping;
            self.was_dropping = is_dropping;
            fire
        } else {
            self.was_dropping = false;
            false
        };

        self.window.push_back((t_s, volt));
        triggered.then_some((peak, volt))
    }
}

/// Detects notable flight events from decoded MAVLink `.tlog` entries.
///
/// Timestamps are computed relative to `t0_us` (`(entry.t_us - t0_us) / 1e6`).
/// If `vehicle_sysid` is `Some(id)`, only packets from that system ID are inspected.
pub fn events_from_tlog(
    entries: &[TlogEntry],
    vehicle_sysid: Option<u8>,
    t0_us: u64,
) -> Vec<FlightEvent> {
    if entries.is_empty() {
        return Vec::new();
    }

    let mut rec = EventRecorder::new();
    let mut last_mode: Option<u32> = None;
    let mut last_armed: Option<bool> = None;
    let mut last_vehicle_t_s: Option<f64> = None;
    let mut vibe_above = false;
    let mut prev_clips: Option<[u32; 3]> = None;
    let mut volt_tracker = VoltageTracker::new();
    let mut ekf_var_above = false;

    for entry in entries {
        if let Some(sysid) = vehicle_sysid
            && entry.header.system_id != u32::from(sysid)
        {
            continue;
        }

        let t_s = entry.t_us.saturating_sub(t0_us) as f64 / 1_000_000.0;

        // LinkLoss: gap >= 2.0 s between consecutive vehicle packets (reported at start of gap).
        if let Some(prev_t_s) = last_vehicle_t_s {
            let gap = t_s - prev_t_s;
            if gap.is_finite() && gap >= LINK_LOSS_GAP_S {
                rec.emit(prev_t_s, FlightEventKind::LinkLoss, format!("{gap:.1} s"));
            }
        }
        last_vehicle_t_s = Some(t_s);

        match &entry.msg {
            MavMessage::HEARTBEAT(hb)
                if is_autopilot_heartbeat(hb.autopilot as u32, hb.mavtype as u32) =>
            {
                if last_mode != Some(hb.custom_mode) {
                    last_mode = Some(hb.custom_mode);
                    rec.emit(
                        t_s,
                        FlightEventKind::ModeChange,
                        format_mode_label(hb.custom_mode),
                    );
                }

                let armed = (hb.base_mode.bits() & MAV_MODE_FLAG_SAFETY_ARMED) != 0;
                if let Some(prev_armed) = last_armed {
                    if armed && !prev_armed {
                        rec.emit(t_s, FlightEventKind::Armed, String::new());
                    } else if !armed && prev_armed {
                        rec.emit(t_s, FlightEventKind::Disarmed, String::new());
                    }
                }
                last_armed = Some(armed);
            }
            MavMessage::VIBRATION(v) => {
                let axes = [
                    ("X", f64::from(v.vibration_x)),
                    ("Y", f64::from(v.vibration_y)),
                    ("Z", f64::from(v.vibration_z)),
                ];
                if let Some((axis, max_val)) = max_axis(&axes) {
                    let is_above = max_val >= VIBE_THRESHOLD_MS2;
                    if is_above && !vibe_above {
                        rec.emit(
                            t_s,
                            FlightEventKind::Vibration,
                            format!("{axis} {max_val:.0} m/s²"),
                        );
                    }
                    vibe_above = is_above;
                }

                let clips = [v.clipping_0, v.clipping_1, v.clipping_2];
                if let Some(prev) = prev_clips {
                    let delta: u32 = clips
                        .iter()
                        .zip(prev.iter())
                        .map(|(&c, &p)| c.saturating_sub(p))
                        .sum();
                    if delta > 0 {
                        rec.emit(t_s, FlightEventKind::Vibration, format!("clip +{delta}"));
                    }
                }
                prev_clips = Some(clips);
            }
            MavMessage::SYS_STATUS(s) => {
                if s.voltage_battery != u16::MAX && s.voltage_battery > 0 {
                    let volt = f64::from(s.voltage_battery) / 1000.0;
                    if let Some((peak, cur)) = volt_tracker.update(t_s, volt) {
                        rec.emit(
                            t_s,
                            FlightEventKind::VoltageDrop,
                            format!("{peak:.1} V → {cur:.1} V"),
                        );
                    }
                }
            }
            MavMessage::EKF_STATUS_REPORT(e) => {
                let vars = [
                    ("vel", f64::from(e.velocity_variance)),
                    ("pos", f64::from(e.pos_horiz_variance)),
                    ("alt", f64::from(e.pos_vert_variance)),
                    ("comp", f64::from(e.compass_variance)),
                ];
                if let Some((label, max_var)) = max_axis(&vars) {
                    let is_above = max_var >= EKF_VARIANCE_THRESHOLD;
                    if is_above && !ekf_var_above {
                        rec.emit(
                            t_s,
                            FlightEventKind::EkfVariance,
                            format!("{label} {max_var:.2}"),
                        );
                    }
                    ekf_var_above = is_above;
                }
            }
            MavMessage::STATUSTEXT(st) => {
                let raw: Vec<u8> = st.text.iter().copied().take_while(|&b| b != 0).collect();
                let text = String::from_utf8_lossy(&raw).trim().to_string();
                if text.is_empty() {
                    continue;
                }
                let lower = text.to_ascii_lowercase();
                if lower.contains("lane switch") {
                    rec.emit(t_s, FlightEventKind::EkfLaneSwitch, text.clone());
                }
                let severity = st.severity as u8;
                // ArduPilot sends pre-arm check results as CRITICAL; they are not in-flight errors.
                let is_prearm = lower.starts_with("prearm");
                if !is_prearm && (severity <= FAILSAFE_MAX_SEVERITY || lower.contains("failsafe")) {
                    rec.emit(t_s, FlightEventKind::Failsafe, text);
                }
            }
            _ => {}
        }
    }

    rec.finish()
}

/// Detects notable flight events from a parsed ArduPilot DataFlash `.bin` log.
pub fn events_from_dataflash(log: &DfLog) -> Vec<FlightEvent> {
    let mut rec = EventRecorder::new();

    // Mode changes
    for (t_s, num, name) in log.mode_changes() {
        let detail = if name.is_empty() {
            format!("#{num}")
        } else {
            name
        };
        rec.emit(t_s, FlightEventKind::ModeChange, detail);
    }

    // Armed / Disarmed: ArduPilot 4.5+ logs an ARM record (ArmState 1/0); older logs use EV 10/11.
    if let Some(arm) = log.series("ARM", "ArmState", None) {
        for (t_s, state) in arm.t_s.into_iter().zip(arm.v) {
            if !state.is_finite() {
                continue;
            }
            if state.round() >= 1.0 {
                rec.emit(t_s, FlightEventKind::Armed, String::new());
            } else {
                rec.emit(t_s, FlightEventKind::Disarmed, String::new());
            }
        }
    } else if let Some(ev_ids) = log.series("EV", "Id", None) {
        for (t_s, id_f) in ev_ids.t_s.into_iter().zip(ev_ids.v) {
            if !id_f.is_finite() || !(0.0..=255.0).contains(&id_f) {
                continue;
            }
            match id_f.round() as u8 {
                DF_EV_ARMED => rec.emit(t_s, FlightEventKind::Armed, String::new()),
                DF_EV_DISARMED => rec.emit(t_s, FlightEventKind::Disarmed, String::new()),
                _ => {}
            }
        }
    }

    // Vibration from VIBE
    detect_df_vibration(log, &mut rec);

    // Voltage drop from BAT (instance 0 if present)
    let bat_insts = log.instances("BAT");
    let bat_inst = if bat_insts.is_empty() {
        None
    } else if bat_insts.contains(&0) {
        Some(0)
    } else {
        bat_insts.first().copied()
    };
    if let Some(volts) = log.series("BAT", "Volt", bat_inst) {
        let mut tracker = VoltageTracker::new();
        for (t_s, v) in volts.t_s.into_iter().zip(volts.v) {
            if let Some((peak, cur)) = tracker.update(t_s, v) {
                rec.emit(
                    t_s,
                    FlightEventKind::VoltageDrop,
                    format!("{peak:.1} V → {cur:.1} V"),
                );
            }
        }
    }

    // EKF lane switch from XKF4.PI, else MSG text containing "lane switch"
    let lane_from_xkf4 = detect_df_ekf_lane_switch(log, &mut rec);

    // EKF variance from XKF4 (SV, SP, SH, SM)
    detect_df_ekf_variance(log, &mut rec);

    // ERR messages
    let err_fields = log.fields("ERR");
    if let Some(subsys_s) = log.series("ERR", "Subsys", None) {
        let code_field = if err_fields.iter().any(|f| f == "ECode") {
            Some("ECode")
        } else if err_fields.iter().any(|f| f == "Code") {
            Some("Code")
        } else {
            None
        };
        let code_s = code_field.and_then(|f| log.series("ERR", f, None));
        for (i, (&t_s, &subsys)) in subsys_s.t_s.iter().zip(subsys_s.v.iter()).enumerate() {
            let code_val = code_s.as_ref().and_then(|s| s.v.get(i)).copied();
            // ECode 0 means "error resolved" for ArduPilot subsystems: not an incident.
            if code_val.is_some_and(|c| c.is_finite() && c.round() == 0.0) {
                continue;
            }
            let sub_txt = if subsys.is_finite() {
                format!("{:.0}", subsys)
            } else {
                "?".to_string()
            };
            let code_txt = code_s
                .as_ref()
                .and_then(|s| s.v.get(i))
                .copied()
                .filter(|c| c.is_finite())
                .map(|c| format!("{c:.0}"))
                .unwrap_or_else(|| "?".to_string());
            rec.emit(
                t_s,
                FlightEventKind::Failsafe,
                format!("ERR Subsys {sub_txt} Code {code_txt}"),
            );
        }
    }

    // MSG / STATUSTEXT text scanning
    for (t_s, text) in log.messages_text() {
        let lower = text.to_ascii_lowercase();
        if !lane_from_xkf4 && lower.contains("lane switch") {
            rec.emit(t_s, FlightEventKind::EkfLaneSwitch, text.clone());
        }
        if lower.contains("failsafe") && !lower.starts_with("prearm") {
            rec.emit(t_s, FlightEventKind::Failsafe, text);
        }
    }

    rec.finish()
}

fn detect_df_vibration(log: &DfLog, rec: &mut EventRecorder) {
    let fields = log.fields("VIBE");
    if fields.is_empty() {
        return;
    }

    let insts = log.instances("VIBE");
    let targets: Vec<Option<u8>> = if insts.is_empty() {
        vec![None]
    } else {
        insts.into_iter().map(Some).collect()
    };

    let clip_names: Vec<&str> = ["Clip0", "Clip1", "Clip2", "Clip"]
        .into_iter()
        .filter(|name| fields.iter().any(|f| f == name))
        .collect();

    for inst in targets {
        let sx = log.series("VIBE", "VibeX", inst);
        let sy = log.series("VIBE", "VibeY", inst);
        let sz = log.series("VIBE", "VibeZ", inst);
        let time_src = sx
            .as_ref()
            .or(sy.as_ref())
            .or(sz.as_ref())
            .map(|s| s.t_s.as_slice());

        let clip_series: Vec<_> = clip_names
            .iter()
            .filter_map(|&name| log.series("VIBE", name, inst))
            .collect();

        let n_rows = time_src
            .map(|t| t.len())
            .or_else(|| clip_series.first().map(|s| s.t_s.len()))
            .unwrap_or(0);

        let mut vibe_above = false;
        let mut prev_clips: Vec<Option<f64>> = vec![None; clip_series.len()];

        for i in 0..n_rows {
            let Some(&t_s) = time_src
                .and_then(|t| t.get(i))
                .or_else(|| clip_series.first().and_then(|s| s.t_s.get(i)))
            else {
                continue;
            };

            let mut axes = Vec::with_capacity(3);
            if let Some(v) = sx.as_ref().and_then(|s| s.v.get(i)).copied() {
                axes.push(("X", v));
            }
            if let Some(v) = sy.as_ref().and_then(|s| s.v.get(i)).copied() {
                axes.push(("Y", v));
            }
            if let Some(v) = sz.as_ref().and_then(|s| s.v.get(i)).copied() {
                axes.push(("Z", v));
            }

            if let Some((axis, max_val)) = max_axis(&axes) {
                let is_above = max_val >= VIBE_THRESHOLD_MS2;
                if is_above && !vibe_above {
                    rec.emit(
                        t_s,
                        FlightEventKind::Vibration,
                        format!("{axis} {max_val:.0} m/s²"),
                    );
                }
                vibe_above = is_above;
            }

            let mut clip_delta = 0.0_f64;
            for (ci, cs) in clip_series.iter().enumerate() {
                let Some(val) = cs.v.get(i).copied() else {
                    continue;
                };
                if !val.is_finite() {
                    continue;
                }
                if let Some(prev_slot) = prev_clips.get_mut(ci) {
                    if let Some(prev_val) = *prev_slot
                        && val > prev_val
                    {
                        clip_delta += val - prev_val;
                    }
                    *prev_slot = Some(val);
                }
            }
            if clip_delta > 0.0 {
                rec.emit(
                    t_s,
                    FlightEventKind::Vibration,
                    format!("clip +{clip_delta:.0}"),
                );
            }
        }
    }
}

fn detect_df_ekf_lane_switch(log: &DfLog, rec: &mut EventRecorder) -> bool {
    let inst = log.instances("XKF4").first().copied();
    let Some(pi) = log.series("XKF4", "PI", inst) else {
        return false;
    };
    let mut prev: Option<i64> = None;
    for (t_s, val) in pi.t_s.into_iter().zip(pi.v) {
        if !val.is_finite() {
            continue;
        }
        let cur = val.round() as i64;
        if let Some(p) = prev
            && cur != p
        {
            rec.emit(
                t_s,
                FlightEventKind::EkfLaneSwitch,
                format!("lane {p} → {cur}"),
            );
        }
        prev = Some(cur);
    }
    true
}

fn detect_df_ekf_variance(log: &DfLog, rec: &mut EventRecorder) {
    let inst = log.instances("XKF4").first().copied();
    let mapping = [("SV", "vel"), ("SP", "pos"), ("SH", "alt"), ("SM", "comp")];
    let present: Vec<(&'static str, _)> = mapping
        .into_iter()
        .filter_map(|(field, label)| log.series("XKF4", field, inst).map(|s| (label, s)))
        .collect();

    let Some((_, first)) = present.first() else {
        return;
    };

    let mut var_above = false;
    for (i, &t_s) in first.t_s.iter().enumerate() {
        let mut best: Option<(&str, f64)> = None;
        for &(label, ref s) in &present {
            if let Some(&val) = s.v.get(i)
                && val.is_finite()
                && best.is_none_or(|(_, bv)| val > bv)
            {
                best = Some((label, val));
            }
        }
        if let Some((label, max_var)) = best {
            let is_above = max_var >= EKF_VARIANCE_THRESHOLD;
            if is_above && !var_above {
                rec.emit(
                    t_s,
                    FlightEventKind::EkfVariance,
                    format!("{label} {max_var:.2}"),
                );
            }
            var_above = is_above;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::MavHeader;
    use mavlink::dialects::ardupilotmega::{
        EKF_STATUS_REPORT_DATA, HEARTBEAT_DATA, MavAutopilot, MavModeFlag, MavSeverity, MavState,
        MavType, STATUSTEXT_DATA, SYS_STATUS_DATA, VIBRATION_DATA,
    };

    const T0: u64 = 1_700_000_000_000_000;

    fn veh_hdr() -> MavHeader {
        MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 0,
        }
    }

    fn tlog_entry(t_s: f64, msg: MavMessage) -> TlogEntry {
        TlogEntry {
            t_us: T0 + (t_s * 1_000_000.0).round() as u64,
            header: veh_hdr(),
            msg,
        }
    }

    fn hb(mode: u32, armed: bool) -> MavMessage {
        let mut base_mode = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
        if armed {
            base_mode |= MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED;
        }
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: mode,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    fn vibe(x: f32, y: f32, z: f32, c0: u32, c1: u32, c2: u32) -> MavMessage {
        MavMessage::VIBRATION(VIBRATION_DATA {
            time_usec: 0,
            vibration_x: x,
            vibration_y: y,
            vibration_z: z,
            clipping_0: c0,
            clipping_1: c1,
            clipping_2: c2,
        })
    }

    fn sys_volt(mv: u16) -> MavMessage {
        let mut s = SYS_STATUS_DATA::DEFAULT;
        s.voltage_battery = mv;
        MavMessage::SYS_STATUS(s)
    }

    fn ekf_var(vel: f32, pos_h: f32, pos_v: f32, comp: f32) -> MavMessage {
        let mut e = EKF_STATUS_REPORT_DATA::DEFAULT;
        e.velocity_variance = vel;
        e.pos_horiz_variance = pos_h;
        e.pos_vert_variance = pos_v;
        e.compass_variance = comp;
        MavMessage::EKF_STATUS_REPORT(e)
    }

    fn status_text(severity: MavSeverity, msg: &str) -> MavMessage {
        let mut buf = [0u8; 50];
        let b = msg.as_bytes();
        let n = b.len().min(buf.len());
        buf[..n].copy_from_slice(&b[..n]);
        MavMessage::STATUSTEXT(STATUSTEXT_DATA {
            severity,
            text: buf.into(),
            id: 0,
            chunk_seq: 0,
        })
    }

    #[test]
    fn bench_voltage_noise_and_prearm_failsafe_text_are_ignored() {
        // USB-powered board: no battery, readings jitter around 0.2-0.3 V.
        let mut entries = Vec::new();
        for i in 0..100u16 {
            let mv = if i % 2 == 0 { 300 } else { 200 };
            entries.push(tlog_entry(f64::from(i) * 0.5, sys_volt(mv)));
        }
        // A real pack sagging only 0.2 V (1.3 %) is not a drop either.
        entries.push(tlog_entry(60.0, sys_volt(15_000)));
        entries.push(tlog_entry(60.5, sys_volt(14_800)));
        entries.push(tlog_entry(
            70.0,
            status_text(
                MavSeverity::MAV_SEVERITY_CRITICAL,
                "PreArm: Battery 1 low voltage failsafe",
            ),
        ));
        let evs = events_from_tlog(&entries, None, 0);
        assert!(
            evs.iter().all(|e| !matches!(
                e.kind,
                FlightEventKind::VoltageDrop | FlightEventKind::Failsafe
            )),
            "{evs:?}"
        );
    }

    #[test]
    fn prearm_critical_text_is_not_a_failsafe() {
        let entries = vec![
            tlog_entry(
                0.0,
                status_text(
                    MavSeverity::MAV_SEVERITY_CRITICAL,
                    "PreArm: Gyros inconsistent",
                ),
            ),
            tlog_entry(
                10.0,
                status_text(MavSeverity::MAV_SEVERITY_CRITICAL, "Crash: Disarming"),
            ),
        ];
        let evs = events_from_tlog(&entries, None, 0);
        let fs: Vec<_> = evs
            .iter()
            .filter(|e| e.kind == FlightEventKind::Failsafe)
            .collect();
        assert_eq!(fs.len(), 1);
        assert_eq!(fs[0].detail, "Crash: Disarming");
    }

    #[test]
    fn empty_input_returns_empty() {
        assert!(events_from_tlog(&[], Some(1), T0).is_empty());
    }

    #[test]
    fn tlog_all_detection_rules_fire_at_expected_times() {
        let entries = vec![
            tlog_entry(0.0, hb(0, false)),
            tlog_entry(1.0, hb(4, true)),
            tlog_entry(1.5, hb(4, false)),
            tlog_entry(2.0, vibe(5.0, 6.0, 10.0, 0, 0, 0)),
            tlog_entry(2.5, vibe(5.0, 6.0, 42.0, 0, 0, 0)),
            // Clipping increase after debounce window
            tlog_entry(8.0, vibe(5.0, 6.0, 10.0, 0, 0, 3)),
            // Voltage drop: 16.0 -> 14.5 (9.375% drop)
            tlog_entry(9.0, sys_volt(16_000)),
            tlog_entry(10.0, sys_volt(14_500)),
            // EKF lane switch text
            tlog_entry(
                11.0,
                status_text(MavSeverity::MAV_SEVERITY_INFO, "EKF3 lane switch 1"),
            ),
            // EKF variance crossing
            tlog_entry(12.0, ekf_var(0.1, 0.2, 0.1, 0.1)),
            tlog_entry(12.5, ekf_var(0.1, 0.92, 0.1, 0.1)),
            // 2.5 s gap -> LinkLoss at 12.5 s
            tlog_entry(
                15.0,
                status_text(MavSeverity::MAV_SEVERITY_CRITICAL, "Battery Failsafe"),
            ),
        ];

        let evs = events_from_tlog(&entries, Some(1), T0);
        let kinds_and_t: Vec<(FlightEventKind, f64)> =
            evs.iter().map(|e| (e.kind, e.t_s)).collect();

        assert!(kinds_and_t.contains(&(FlightEventKind::ModeChange, 0.0)));
        assert!(kinds_and_t.contains(&(FlightEventKind::ModeChange, 1.0)));
        assert!(kinds_and_t.contains(&(FlightEventKind::Armed, 1.0)));
        assert!(kinds_and_t.contains(&(FlightEventKind::Disarmed, 1.5)));

        let vib = evs
            .iter()
            .find(|e| e.kind == FlightEventKind::Vibration && (e.t_s - 2.5).abs() < 1e-6)
            .expect("vibration crossing");
        assert!(vib.detail.contains("Z 42"));

        let clip = evs
            .iter()
            .find(|e| e.kind == FlightEventKind::Vibration && (e.t_s - 8.0).abs() < 1e-6)
            .expect("clip increase");
        assert_eq!(clip.detail, "clip +3");

        let vdrop = evs
            .iter()
            .find(|e| e.kind == FlightEventKind::VoltageDrop)
            .expect("voltage drop");
        assert!((vdrop.t_s - 10.0).abs() < 1e-6);
        assert!(vdrop.detail.contains("16.0 V"));
        assert!(vdrop.detail.contains("14.5 V"));

        let lane = evs
            .iter()
            .find(|e| e.kind == FlightEventKind::EkfLaneSwitch)
            .expect("lane switch");
        assert_eq!(lane.detail, "EKF3 lane switch 1");

        let var = evs
            .iter()
            .find(|e| e.kind == FlightEventKind::EkfVariance)
            .expect("ekf variance");
        assert!((var.t_s - 12.5).abs() < 1e-6);
        assert_eq!(var.detail, "pos 0.92");

        let loss = evs
            .iter()
            .find(|e| e.kind == FlightEventKind::LinkLoss && (e.t_s - 12.5).abs() < 1e-6)
            .expect("link loss at 12.5 s");
        assert_eq!(loss.detail, "2.5 s");

        let fs = evs
            .iter()
            .find(|e| e.kind == FlightEventKind::Failsafe)
            .expect("failsafe");
        assert!((fs.t_s - 15.0).abs() < 1e-6);
    }

    #[test]
    fn tlog_debounce_and_nan_handling() {
        let entries = vec![
            tlog_entry(0.0, vibe(f32::NAN, 5.0, 5.0, 0, 0, 0)),
            tlog_entry(1.0, vibe(35.0, 5.0, 5.0, 0, 0, 0)),
            // Drops below threshold then crosses again 3 s later -> suppressed by debounce
            tlog_entry(2.0, vibe(10.0, 5.0, 5.0, 0, 0, 0)),
            tlog_entry(4.0, vibe(40.0, 5.0, 5.0, 0, 0, 0)),
            // Drops below threshold then crosses again 6 s after first -> reported
            tlog_entry(5.0, vibe(10.0, 5.0, 5.0, 0, 0, 0)),
            tlog_entry(7.0, vibe(45.0, 5.0, 5.0, 0, 0, 0)),
            // NaN variance ignored
            tlog_entry(7.5, ekf_var(f32::NAN, f32::INFINITY, 0.1, 0.1)),
        ];

        let evs = events_from_tlog(&entries, Some(1), T0);
        let vibs: Vec<&FlightEvent> = evs
            .iter()
            .filter(|e| e.kind == FlightEventKind::Vibration)
            .collect();
        assert_eq!(vibs.len(), 2);
        assert!((vibs[0].t_s - 1.0).abs() < 1e-6);
        assert!((vibs[1].t_s - 7.0).abs() < 1e-6);
        assert!(!evs.iter().any(|e| e.kind == FlightEventKind::EkfVariance));
    }

    fn write_padded_str(dst: &mut [u8], s: &str) {
        dst.fill(0);
        let b = s.as_bytes();
        let n = b.len().min(dst.len());
        dst[..n].copy_from_slice(&b[..n]);
    }

    fn build_fmt_msg(msg_type: u8, length: u8, name: &str, format: &str, cols: &str) -> Vec<u8> {
        let mut out = vec![0u8; 89];
        out[0] = 0xA3;
        out[1] = 0x95;
        out[2] = 128;
        out[3] = msg_type;
        out[4] = length;
        write_padded_str(&mut out[5..9], name);
        write_padded_str(&mut out[9..25], format);
        write_padded_str(&mut out[25..89], cols);
        out
    }

    #[test]
    fn dataflash_detects_mode_vibe_and_voltage_drop() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&build_fmt_msg(
            128,
            89,
            "FMT",
            "BBnNZ",
            "Type,Length,Name,Format,Columns",
        ));
        buf.extend_from_slice(&build_fmt_msg(
            130,
            14,
            "MODE",
            "QMBB",
            "TimeUS,Mode,ModeNum,Rsn",
        ));
        buf.extend_from_slice(&build_fmt_msg(
            132,
            28,
            "VIBE",
            "QBfffI",
            "TimeUS,IMU,VibeX,VibeY,VibeZ,Clip",
        ));
        buf.extend_from_slice(&build_fmt_msg(
            133,
            16,
            "BAT",
            "QBf",
            "TimeUS,Instance,Volt",
        ));

        // MODE at 0 s (t0 = 1_000_000) -> STABILIZE
        buf.extend_from_slice(&[0xA3, 0x95, 130]);
        buf.extend_from_slice(&1_000_000u64.to_le_bytes());
        buf.extend_from_slice(&[0, 0, 1]);

        // VIBE low at 1 s, high at 2 s
        for (tu, vz, clip) in [(2_000_000u64, 8.0f32, 0u32), (3_000_000, 38.0, 0)] {
            buf.extend_from_slice(&[0xA3, 0x95, 132]);
            buf.extend_from_slice(&tu.to_le_bytes());
            buf.push(0);
            buf.extend_from_slice(&2.0f32.to_le_bytes());
            buf.extend_from_slice(&2.0f32.to_le_bytes());
            buf.extend_from_slice(&vz.to_le_bytes());
            buf.extend_from_slice(&clip.to_le_bytes());
        }

        // BAT volt 16.0 V at 3 s -> 14.0 V at 4 s (12.5% drop)
        for (tu, volt) in [(4_000_000u64, 16.0f32), (5_000_000, 14.0)] {
            buf.extend_from_slice(&[0xA3, 0x95, 133]);
            buf.extend_from_slice(&tu.to_le_bytes());
            buf.push(0);
            buf.extend_from_slice(&volt.to_le_bytes());
        }

        let log = DfLog::parse(&buf).expect("valid synthetic df log");
        let evs = events_from_dataflash(&log);

        assert!(
            evs.iter()
                .any(|e| e.kind == FlightEventKind::ModeChange && (e.t_s - 0.0).abs() < 1e-6)
        );
        assert!(
            evs.iter()
                .any(|e| e.kind == FlightEventKind::Vibration && (e.t_s - 2.0).abs() < 1e-6)
        );
        assert!(
            evs.iter()
                .any(|e| e.kind == FlightEventKind::VoltageDrop && (e.t_s - 4.0).abs() < 1e-6)
        );
    }
}
