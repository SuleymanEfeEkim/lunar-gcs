//! Telemetry `.tlog` flight replay widget for the Analysis page.
//!
//! Reads standard `.tlog` files in a background thread and replays the flight track,
//! attitude, flight mode, telemetry values, and vehicle status messages independently
//! of the live session.

use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, Ui, UiBuilder, vec2,
};
use lunar_app::session::{tlogs_dir, utc_ymdhms_from_unix_secs};
use lunar_app::settings::AppSettings;
use lunar_core::link::MavMessage;
use lunar_core::logs::events::{FlightEvent, FlightEventKind, events_from_tlog};
use lunar_core::logs::tlog::{TlogEntry, read_tlog};
use lunar_core::vehicle::copter_mode_name;
use walkers::{Map, MapMemory, Plugin, Position, Projector, lat_lon};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::instrument_panel::draw_attitude;
use crate::widgets::map_view::{MapState, draw_vehicle_arrow, keep_tiles_flowing};
use crate::widgets::shared::{self, BadgeTone, non_neg};

const DASH: &str = "—";
const SPEEDS: &[f32] = &[1.0, 2.0, 4.0, 10.0];

#[derive(Debug, Clone)]
pub struct TlogFileInfo {
    pub name: String,
    pub path: PathBuf,
    pub date_str: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct TrackPoint {
    pub t_s: f64,
    pub lat: f64,
    pub lon: f64,
    pub heading_deg: Option<f32>,
}

/// Indexed telemetry channels extracted from a `.tlog` recording.
#[derive(Debug, Clone)]
pub struct ReplayData {
    pub duration_s: f64,
    pub track: Vec<TrackPoint>,
    pub home_positions: Vec<(f64, f64, f64)>,
    pub heartbeats: Vec<(f64, u32, bool)>,
    pub mode_changes: Vec<(f64, String)>,
    pub attitude: Vec<(f64, f32, f32)>,
    pub alt_rel: Vec<(f64, f32)>,
    pub groundspeed: Vec<(f64, f32)>,
    pub climb: Vec<(f64, f32)>,
    pub heading: Vec<(f64, f32)>,
    pub battery_v: Vec<(f64, f32)>,
    pub battery_pct: Vec<(f64, i8)>,
    pub gps: Vec<(f64, String, Option<u8>)>,
    pub statustexts: Vec<(f64, u8, String)>,
    pub events: Vec<FlightEvent>,
}

/// Evaluated vehicle values at a single replay timestamp `t_s`.
#[derive(Debug, Clone, Default)]
pub struct ReplaySnapshot {
    pub pos: Option<(f64, f64)>,
    pub home: Option<(f64, f64)>,
    pub mode_name: Option<String>,
    pub armed: Option<bool>,
    pub attitude: Option<(f32, f32)>,
    pub alt_rel_m: Option<f32>,
    pub groundspeed_ms: Option<f32>,
    pub climb_ms: Option<f32>,
    pub heading_deg: Option<f32>,
    pub battery_v: Option<f32>,
    pub battery_pct: Option<i8>,
    pub gps_fix: Option<String>,
    pub satellites: Option<u8>,
}

fn is_autopilot_heartbeat(autopilot_u32: u32, mavtype_u32: u32) -> bool {
    // 8 = MAV_AUTOPILOT_INVALID; 6=GCS, 18=ONBOARD_CONTROLLER, 26=GIMBAL, 27=ADSB, 30=CAMERA
    autopilot_u32 != 8 && !matches!(mavtype_u32, 6 | 18 | 26 | 27 | 30)
}

fn is_valid_lat_lon(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && (lat.abs() > 1e-6 || lon.abs() > 1e-6)
}

fn format_mode_label(custom_mode: u32) -> String {
    copter_mode_name(custom_mode)
        .map(str::to_string)
        .unwrap_or_else(|| format!("#{custom_mode}"))
}

/// Latest value at or before `t_s`. Before the first sample (e.g. at 00:00, when streams have
/// not started yet) it shows the first recorded value instead of a blank panel.
fn latest_before<T: Clone>(series: &[(f64, T)], t_s: f64) -> Option<T> {
    let idx = series.partition_point(|(t, _)| *t <= t_s);
    idx.checked_sub(1)
        .and_then(|i| series.get(i))
        .or_else(|| series.first())
        .map(|x| x.1.clone())
}

impl ReplayData {
    /// Builds indexed replay timelines from decoded `.tlog` records.
    pub fn from_entries(mut entries: Vec<TlogEntry>) -> Self {
        entries.sort_by_key(|e| e.t_us);

        let t0_us = entries.first().map(|e| e.t_us).unwrap_or(0);
        let t_last_us = entries.last().map(|e| e.t_us).unwrap_or(t0_us);
        let duration_s = t_last_us.saturating_sub(t0_us) as f64 / 1_000_000.0;

        // Identify the primary autopilot system_id so GCS / gimbal packets don't pollute state.
        let vehicle_sysid = entries
            .iter()
            .find_map(|e| match &e.msg {
                MavMessage::HEARTBEAT(hb)
                    if is_autopilot_heartbeat(hb.autopilot as u32, hb.mavtype as u32) =>
                {
                    Some(e.header.system_id)
                }
                _ => None,
            })
            .or_else(|| {
                entries.iter().find_map(|e| match &e.msg {
                    MavMessage::GLOBAL_POSITION_INT(_)
                    | MavMessage::ATTITUDE(_)
                    | MavMessage::GPS_RAW_INT(_) => Some(e.header.system_id),
                    _ => None,
                })
            });

        let mut gpi_track = Vec::new();
        let mut gps_track = Vec::new();
        let mut home_positions = Vec::new();
        let mut heartbeats = Vec::new();
        let mut mode_changes = Vec::new();
        let mut last_mode: Option<u32> = None;
        let mut attitude = Vec::new();
        let mut alt_rel = Vec::new();
        let mut groundspeed = Vec::new();
        let mut climb = Vec::new();
        let mut gpi_heading = Vec::new();
        let mut vfr_heading = Vec::new();
        let mut sys_batt_v = Vec::new();
        let mut sys_batt_pct = Vec::new();
        let mut bstat_batt_v = Vec::new();
        let mut bstat_batt_pct = Vec::new();
        let mut gps = Vec::new();
        let mut statustexts = Vec::new();

        for entry in &entries {
            if let Some(sysid) = vehicle_sysid
                && entry.header.system_id != sysid
            {
                continue;
            }
            let t_s = entry.t_us.saturating_sub(t0_us) as f64 / 1_000_000.0;

            match &entry.msg {
                MavMessage::HEARTBEAT(hb)
                    if is_autopilot_heartbeat(hb.autopilot as u32, hb.mavtype as u32) =>
                {
                    let armed = hb.base_mode.bits() & 0x80 != 0;
                    heartbeats.push((t_s, hb.custom_mode, armed));
                    if last_mode != Some(hb.custom_mode) {
                        last_mode = Some(hb.custom_mode);
                        mode_changes.push((t_s, format_mode_label(hb.custom_mode)));
                    }
                }
                MavMessage::ATTITUDE(a) => {
                    if a.roll.is_finite() && a.pitch.is_finite() {
                        attitude.push((t_s, a.roll.to_degrees(), a.pitch.to_degrees()));
                    }
                }
                MavMessage::GLOBAL_POSITION_INT(p) => {
                    let lat = f64::from(p.lat) / 1e7;
                    let lon = f64::from(p.lon) / 1e7;
                    let hdg = (p.hdg != u16::MAX).then(|| f32::from(p.hdg) / 100.0);
                    if is_valid_lat_lon(lat, lon) {
                        gpi_track.push(TrackPoint {
                            t_s,
                            lat,
                            lon,
                            heading_deg: hdg,
                        });
                    }
                    alt_rel.push((t_s, p.relative_alt as f32 / 1000.0));
                    if let Some(h) = hdg {
                        gpi_heading.push((t_s, h));
                    }
                }
                MavMessage::GPS_RAW_INT(g) => {
                    let fix_raw = format!("{:?}", g.fix_type);
                    let fix_str = fix_raw
                        .strip_prefix("GPS_FIX_TYPE_")
                        .unwrap_or(&fix_raw)
                        .to_string();
                    let sats = (g.satellites_visible != u8::MAX).then_some(g.satellites_visible);
                    gps.push((t_s, fix_str, sats));

                    let lat = f64::from(g.lat) / 1e7;
                    let lon = f64::from(g.lon) / 1e7;
                    if is_valid_lat_lon(lat, lon) {
                        let cog = (g.cog != u16::MAX).then(|| f32::from(g.cog) / 100.0);
                        gps_track.push(TrackPoint {
                            t_s,
                            lat,
                            lon,
                            heading_deg: cog,
                        });
                    }
                }
                MavMessage::VFR_HUD(v) => {
                    if v.groundspeed.is_finite() {
                        groundspeed.push((t_s, v.groundspeed));
                    }
                    if v.climb.is_finite() {
                        climb.push((t_s, v.climb));
                    }
                    vfr_heading.push((t_s, f32::from(v.heading.clamp(0, 360))));
                }
                MavMessage::SYS_STATUS(s) => {
                    if s.voltage_battery != u16::MAX {
                        sys_batt_v.push((t_s, f32::from(s.voltage_battery) / 1000.0));
                    }
                    if s.battery_remaining >= 0 {
                        sys_batt_pct.push((t_s, s.battery_remaining));
                    }
                }
                MavMessage::BATTERY_STATUS(b) => {
                    let sum_mv: u32 = b
                        .voltages
                        .iter()
                        .copied()
                        .filter(|&mv| mv != u16::MAX && mv > 0)
                        .map(u32::from)
                        .sum();
                    if sum_mv > 0 {
                        bstat_batt_v.push((t_s, sum_mv as f32 / 1000.0));
                    }
                    if b.battery_remaining >= 0 {
                        bstat_batt_pct.push((t_s, b.battery_remaining));
                    }
                }
                MavMessage::HOME_POSITION(h) => {
                    let lat = f64::from(h.latitude) / 1e7;
                    let lon = f64::from(h.longitude) / 1e7;
                    if is_valid_lat_lon(lat, lon) {
                        home_positions.push((t_s, lat, lon));
                    }
                }
                MavMessage::STATUSTEXT(t) => {
                    let raw: Vec<u8> = t.text.iter().copied().take_while(|&b| b != 0).collect();
                    let text = String::from_utf8_lossy(&raw).trim().to_string();
                    if !text.is_empty() {
                        statustexts.push((t_s, t.severity as u8, text));
                    }
                }
                _ => {}
            }
        }

        let track = if !gpi_track.is_empty() {
            gpi_track
        } else {
            gps_track
        };
        let heading = if !gpi_heading.is_empty() {
            gpi_heading
        } else {
            vfr_heading
        };
        let battery_v = if !sys_batt_v.is_empty() {
            sys_batt_v
        } else {
            bstat_batt_v
        };
        let battery_pct = if !sys_batt_pct.is_empty() {
            sys_batt_pct
        } else {
            bstat_batt_pct
        };

        let events = events_from_tlog(
            &entries,
            vehicle_sysid.and_then(|id| u8::try_from(id).ok()),
            t0_us,
        );

        Self {
            duration_s,
            track,
            home_positions,
            heartbeats,
            mode_changes,
            attitude,
            alt_rel,
            groundspeed,
            climb,
            heading,
            battery_v,
            battery_pct,
            gps,
            statustexts,
            events,
        }
    }

    /// Evaluates the recorded vehicle state at `t_s` seconds from the start of the log.
    pub fn sample_at(&self, t_s: f64) -> ReplaySnapshot {
        let pos = self.position_at(t_s);
        let home = {
            let idx = self.home_positions.partition_point(|(t, _, _)| *t <= t_s);
            idx.checked_sub(1)
                .and_then(|i| self.home_positions.get(i))
                .or_else(|| self.home_positions.first())
                .map(|&(_, lat, lon)| (lat, lon))
        };

        let (mode_name, armed) = {
            let idx = self.heartbeats.partition_point(|(t, _, _)| *t <= t_s);
            match idx
                .checked_sub(1)
                .and_then(|i| self.heartbeats.get(i))
                .or_else(|| self.heartbeats.first())
            {
                Some(&(_, cm, a)) => (Some(format_mode_label(cm)), Some(a)),
                None => (None, None),
            }
        };

        let attitude = {
            let idx = self.attitude.partition_point(|(t, _, _)| *t <= t_s);
            idx.checked_sub(1)
                .and_then(|i| self.attitude.get(i))
                .or_else(|| self.attitude.first())
                .map(|&(_, r, p)| (r, p))
        };

        let (gps_fix, satellites) = {
            let idx = self.gps.partition_point(|(t, _, _)| *t <= t_s);
            match idx
                .checked_sub(1)
                .and_then(|i| self.gps.get(i))
                .or_else(|| self.gps.first())
            {
                Some((_, f, s)) => (Some(f.clone()), *s),
                None => (None, None),
            }
        };

        let heading_deg = latest_before(&self.heading, t_s).or_else(|| {
            pos.and_then(|_| {
                let idx = self.track.partition_point(|p| p.t_s <= t_s);
                idx.checked_sub(1)
                    .and_then(|i| self.track.get(i))
                    .and_then(|p| p.heading_deg)
            })
        });

        ReplaySnapshot {
            pos,
            home,
            mode_name,
            armed,
            attitude,
            alt_rel_m: latest_before(&self.alt_rel, t_s),
            groundspeed_ms: latest_before(&self.groundspeed, t_s),
            climb_ms: latest_before(&self.climb, t_s),
            heading_deg,
            battery_v: latest_before(&self.battery_v, t_s),
            battery_pct: latest_before(&self.battery_pct, t_s),
            gps_fix,
            satellites,
        }
    }

    fn position_at(&self, t_s: f64) -> Option<(f64, f64)> {
        if self.track.is_empty() {
            return None;
        }
        let idx = self.track.partition_point(|p| p.t_s <= t_s);
        let prev = idx
            .checked_sub(1)
            .and_then(|i| self.track.get(i))
            .or_else(|| self.track.first())?;
        if let Some(next) = self.track.get(idx) {
            let dt = next.t_s - prev.t_s;
            if dt > 1e-6 && dt <= 5.0 {
                let alpha = ((t_s - prev.t_s) / dt).clamp(0.0, 1.0);
                let lat = prev.lat + (next.lat - prev.lat) * alpha;
                let lon = prev.lon + (next.lon - prev.lon) * alpha;
                return Some((lat, lon));
            }
        }
        Some((prev.lat, prev.lon))
    }

    /// Returns the bounds `(min_lat, max_lat, min_lon, max_lon)` across track and home points.
    pub fn geo_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let mut min_lat = f64::INFINITY;
        let mut max_lat = f64::NEG_INFINITY;
        let mut min_lon = f64::INFINITY;
        let mut max_lon = f64::NEG_INFINITY;
        let mut any = false;

        for pt in &self.track {
            min_lat = min_lat.min(pt.lat);
            max_lat = max_lat.max(pt.lat);
            min_lon = min_lon.min(pt.lon);
            max_lon = max_lon.max(pt.lon);
            any = true;
        }
        for &(_, lat, lon) in &self.home_positions {
            min_lat = min_lat.min(lat);
            max_lat = max_lat.max(lat);
            min_lon = min_lon.min(lon);
            max_lon = max_lon.max(lon);
            any = true;
        }

        if any {
            Some((min_lat, max_lat, min_lon, max_lon))
        } else {
            None
        }
    }

    /// Returns `STATUSTEXT` entries emitted up to `t_s`, newest first.
    pub fn recent_messages(&self, t_s: f64, limit: usize) -> Vec<(f64, u8, &str)> {
        let end = self.statustexts.partition_point(|(t, _, _)| *t <= t_s);
        self.statustexts[..end]
            .iter()
            .rev()
            .take(limit)
            .map(|(t, sev, txt)| (*t, *sev, txt.as_str()))
            .collect()
    }
}

pub struct ReplayState {
    pub tlog_files: Vec<TlogFileInfo>,
    pub files_scanned: bool,
    pub loaded_path: Option<PathBuf>,
    pub loading_name: Option<String>,
    pub error: Option<String>,
    rx: Option<std::sync::mpsc::Receiver<Result<(PathBuf, ReplayData), String>>>,
    pub data: Option<ReplayData>,
    pub playing: bool,
    pub speed: f32,
    pub current_time_s: f64,
    last_frame: Option<Instant>,
    pub map_memory: MapMemory,
    pub center_pos: Position,
    pub fit_pending: bool,
    pub last_map_size: egui::Vec2,
    pub events_expanded: bool,
}

impl Default for ReplayState {
    fn default() -> Self {
        let mut map_memory = MapMemory::default();
        let center_pos = lat_lon(39.0, 35.0);
        map_memory.center_at(center_pos);
        let _ = map_memory.set_zoom(5.0);
        Self {
            tlog_files: Vec::new(),
            files_scanned: false,
            loaded_path: None,
            loading_name: None,
            error: None,
            rx: None,
            data: None,
            playing: false,
            speed: 1.0,
            current_time_s: 0.0,
            last_frame: None,
            map_memory,
            center_pos,
            fit_pending: false,
            last_map_size: vec2(600.0, 400.0),
            events_expanded: true,
        }
    }
}

/// Returns the semantic color for a detected flight event kind.
pub fn event_color(kind: FlightEventKind, colors: &ThemeColors) -> Color32 {
    match kind {
        FlightEventKind::ModeChange => colors.moon,
        FlightEventKind::Armed | FlightEventKind::Disarmed => colors.fg_muted,
        FlightEventKind::Vibration
        | FlightEventKind::EkfVariance
        | FlightEventKind::EkfLaneSwitch => colors.warn,
        FlightEventKind::VoltageDrop | FlightEventKind::LinkLoss | FlightEventKind::Failsafe => {
            colors.danger
        }
    }
}

/// Returns the localized display label for a flight event kind.
pub fn event_kind_label(kind: FlightEventKind) -> &'static str {
    match kind {
        FlightEventKind::ModeChange => i18n::t(Key::EventModeChange),
        FlightEventKind::Armed => i18n::t(Key::EventArmed),
        FlightEventKind::Disarmed => i18n::t(Key::EventDisarmed),
        FlightEventKind::Vibration => i18n::t(Key::EventVibration),
        FlightEventKind::VoltageDrop => i18n::t(Key::EventVoltageDrop),
        FlightEventKind::EkfLaneSwitch => i18n::t(Key::EventEkfLaneSwitch),
        FlightEventKind::EkfVariance => i18n::t(Key::EventEkfVariance),
        FlightEventKind::LinkLoss => i18n::t(Key::EventLinkLoss),
        FlightEventKind::Failsafe => i18n::t(Key::EventFailsafe),
    }
}

/// Builds a compact count summary string for non-mode/arm events (e.g. `"Titreşim 2 · Voltaj düşüşü 1"`).
pub fn event_count_summary(events: &[FlightEvent]) -> String {
    let order = [
        FlightEventKind::Failsafe,
        FlightEventKind::LinkLoss,
        FlightEventKind::VoltageDrop,
        FlightEventKind::Vibration,
        FlightEventKind::EkfVariance,
        FlightEventKind::EkfLaneSwitch,
        FlightEventKind::ModeChange,
        FlightEventKind::Armed,
        FlightEventKind::Disarmed,
    ];
    let mut parts = Vec::new();
    for kind in order {
        let count = events.iter().filter(|e| e.kind == kind).count();
        if count > 0 {
            parts.push(format!("{} {count}", event_kind_label(kind)));
        }
    }
    parts.join(" · ")
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn format_file_date(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d, hh, mm, _) = utc_ymdhms_from_unix_secs(secs);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}")
}

fn format_mm_ss(secs: f64) -> String {
    let total = if secs.is_finite() && secs >= 0.0 {
        secs.round() as u64
    } else {
        0
    };
    format!("{:02}:{:02}", total / 60, total % 60)
}

fn format_gps_fix_short(fix: Option<&str>) -> &'static str {
    match fix {
        Some(s) => {
            let upper = s.to_ascii_uppercase();
            if upper.contains("RTK_FIXED") || upper == "RTK" {
                "RTK"
            } else if upper.contains("RTK_FLOAT") || upper == "FLOAT" {
                "Float"
            } else if upper.contains("3D") {
                "3D"
            } else if upper.contains("2D") {
                "2D"
            } else if upper.contains("DGPS") {
                "DGPS"
            } else {
                i18n::t(Key::GpsNoFix)
            }
        }
        None => DASH,
    }
}

fn refresh_tlog_files(state: &mut ReplayState) {
    state.files_scanned = true;
    state.tlog_files.clear();

    let dir = tlogs_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };

    let mut found: Vec<(TlogFileInfo, SystemTime)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_tlog = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("tlog"));
        if !is_tlog {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let meta = entry.metadata().ok();
        let modified = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .unwrap_or(UNIX_EPOCH);
        let size_bytes = meta.map(|m| m.len()).unwrap_or(0);
        let date_str = format_file_date(modified);
        found.push((
            TlogFileInfo {
                name,
                path,
                date_str,
                size_bytes,
            },
            modified,
        ));
    }

    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.name.cmp(&a.0.name)));
    state.tlog_files = found.into_iter().map(|(info, _)| info).collect();
}

/// Opens a `.tlog` in the replay view (used by the `--log FILE` startup option).
pub fn open_tlog(state: &mut ReplayState, ctx: &egui::Context, path: PathBuf) {
    start_loading_tlog_file(state, ctx, path);
}

fn start_loading_tlog_file(state: &mut ReplayState, ctx: &egui::Context, path: PathBuf) {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());

    state.loading_name = Some(file_name);
    state.error = None;
    state.playing = false;
    state.last_frame = None;

    let (tx, rx) = std::sync::mpsc::channel();
    state.rx = Some(rx);

    let ctx_clone = ctx.clone();
    let is_en = i18n::current_lang() == i18n::Lang::En;
    let lang = i18n::current_lang();

    std::thread::spawn(move || {
        let res = lunar_core::lang::with_language(is_en, || {
            let bytes = std::fs::read(&path).map_err(|e| {
                let desc = lunar_core::lang::describe_io_error(&e);
                i18n::analysis_replay_file_read_err(&desc, lang)
            })?;
            let entries = read_tlog(&bytes).map_err(|e| e.to_string())?;
            if entries.is_empty() {
                return Err(i18n::t_for(Key::AnalysisReplayNoValidPackets, lang).to_string());
            }
            let data = ReplayData::from_entries(entries);
            Ok((path, data))
        });
        let _ = tx.send(res);
        ctx_clone.request_repaint();
    });
}

fn mercator_y(lat: f64) -> f64 {
    let rad = lat.clamp(-85.0, 85.0).to_radians();
    (1.0 - ((rad.tan() + 1.0 / rad.cos()).ln() / std::f64::consts::PI)) * 0.5
}

fn fit_track_to_bounds(state: &mut ReplayState, map_size: egui::Vec2) {
    let Some(data) = &state.data else {
        return;
    };
    let Some((min_lat, max_lat, min_lon, max_lon)) = data.geo_bounds() else {
        return;
    };

    let center = lat_lon((min_lat + max_lat) * 0.5, (min_lon + max_lon) * 0.5);
    state.center_pos = center;
    state.map_memory.center_at(center);

    let lon_span = (max_lon - min_lon).abs();
    let y_span = (mercator_y(min_lat) - mercator_y(max_lat)).abs();

    let zoom = if lon_span < 1e-5 && y_span < 1e-6 {
        16.0
    } else {
        let w = f64::from(map_size.x.max(200.0)) * 0.80;
        let h = f64::from(map_size.y.max(150.0)) * 0.80;
        let zx = (w / (256.0 * (lon_span / 360.0).max(1e-6))).log2();
        let zy = (h / (256.0 * y_span.max(1e-6))).log2();
        zx.min(zy).clamp(2.0, 17.0)
    };
    let _ = state.map_memory.set_zoom(zoom);
}

fn open_tlog_dialog(state: &mut ReplayState, ctx: &egui::Context) {
    let dir = tlogs_dir();
    if let Some(path) = crate::widgets::file_dialog::pick_file_in(
        i18n::t(Key::AnalysisReplayOpenBtn),
        &[(i18n::t(Key::AnalysisReplayFileFilter), &["tlog", "TLOG"])],
        Some(&dir),
    ) {
        start_loading_tlog_file(state, ctx, path);
    }
}

struct ReplayMapPlugin {
    track: Vec<(f64, f64)>,
    vehicle_pos: Option<Position>,
    heading_deg: Option<f32>,
    home_pos: Option<Position>,
    colors: ThemeColors,
}

impl Plugin for ReplayMapPlugin {
    fn run(
        self: Box<Self>,
        ui: &mut Ui,
        response: &egui::Response,
        projector: &Projector,
        _map_memory: &MapMemory,
    ) {
        // Clip to the map widget: the track can extend far outside the visible map.
        let painter = ui
            .painter()
            .with_clip_rect(response.rect.intersect(ui.clip_rect()));
        let painter = &painter;

        if self.track.len() >= 2 {
            let pts: Vec<Pos2> = self
                .track
                .iter()
                .map(|&(lat, lon)| projector.project(lat_lon(lat, lon)).to_pos2())
                .collect();
            painter.add(egui::Shape::line(
                pts.clone(),
                Stroke::new(5.0_f32, self.colors.map_halo),
            ));
            painter.add(egui::Shape::line(
                pts,
                Stroke::new(3.0_f32, self.colors.info),
            ));
        }

        if let Some(home) = self.home_pos {
            let p = projector.project(home).to_pos2();
            painter.circle_filled(p, 12.0_f32, self.colors.surface);
            painter.circle_stroke(p, 12.0_f32, Stroke::new(2.0_f32, self.colors.info));
            painter.text(
                p,
                Align2::CENTER_CENTER,
                "H",
                FontId::new(12.0, egui::FontFamily::Proportional),
                self.colors.fg,
            );
        }

        if let Some(vpos) = self.vehicle_pos {
            let p = projector.project(vpos).to_pos2();
            draw_vehicle_arrow(
                painter,
                p,
                self.heading_deg,
                self.colors.accent,
                self.colors.fg_on_solid,
            );
        }
    }
}

/// Renders the standalone `.tlog` flight replay tab inside Analysis.
pub fn render_replay_tab(
    ui: &mut Ui,
    state: &mut ReplayState,
    map_state: &mut MapState,
    settings: &AppSettings,
    colors: &ThemeColors,
) {
    if !state.files_scanned {
        refresh_tlog_files(state);
    }

    // Poll background parser thread
    let parse_done = if let Some(rx) = &state.rx {
        match rx.try_recv() {
            Ok(res) => Some(res),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err(
                i18n::analysis_replay_file_read_err("thread closed", i18n::current_lang()),
            )),
        }
    } else {
        None
    };
    if let Some(res) = parse_done {
        state.loading_name = None;
        state.rx = None;
        match res {
            Ok((path, data)) => {
                state.loaded_path = Some(path);
                state.data = Some(data);
                state.error = None;
                state.current_time_s = 0.0;
                state.playing = false;
                state.last_frame = None;
                state.fit_pending = true;
                state.files_scanned = false;
            }
            Err(err) => {
                state.error = Some(err);
            }
        }
    }

    if state.loading_name.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }

    // Advance playback clock
    if state.playing {
        if let Some(data) = &state.data
            && data.duration_s > 0.0
        {
            let now = Instant::now();
            if let Some(prev) = state.last_frame {
                let dt = now.saturating_duration_since(prev).as_secs_f64().min(0.1);
                state.current_time_s += dt * f64::from(state.speed);
                if state.current_time_s >= data.duration_s {
                    state.current_time_s = data.duration_s;
                    state.playing = false;
                }
            }
            state.last_frame = Some(now);
            if state.playing {
                ui.ctx().request_repaint();
            }
        } else {
            state.playing = false;
            state.last_frame = None;
        }
    } else {
        state.last_frame = None;
    }

    // 1. Top Toolbar
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 4.0);

        if shared::primary_button(
            ui,
            colors,
            format!(
                "{} {}",
                icons::FOLDER_OPEN,
                i18n::t(Key::AnalysisReplayOpenBtn)
            ),
        )
        .clicked()
        {
            open_tlog_dialog(state, ui.ctx());
        }

        let current_name = state
            .loaded_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| i18n::t(Key::AnalysisReplayRecentPlaceholder).to_string());

        let combo_w = 230.0_f32.min((ui.available_width() * 0.32).max(150.0));
        let mut picked_path: Option<PathBuf> = None;
        ui.scope(|ui| {
            let style = ui.style_mut();
            style.visuals.widgets.inactive.bg_fill = colors.surface2;
            style.visuals.widgets.inactive.weak_bg_fill = colors.surface2;
            style.visuals.widgets.hovered.bg_fill = colors.surface_hover;
            style.visuals.widgets.hovered.weak_bg_fill = colors.surface_hover;
            style.spacing.button_padding = vec2(10.0, 6.0);

            egui::ComboBox::from_id_salt("replay_tlog_recent_combo")
                .width(combo_w)
                .selected_text(RichText::new(&current_name).font(theme::font_body()).color(
                    if state.loaded_path.is_some() {
                        colors.fg
                    } else {
                        colors.fg_muted
                    },
                ))
                .show_ui(ui, |ui| {
                    ui.set_min_width(300.0);
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    if state.tlog_files.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(i18n::t(Key::AnalysisReplayNoSavedFiles))
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        );
                        ui.add_space(4.0);
                    } else {
                        for info in &state.tlog_files {
                            let is_cur = state.loaded_path.as_ref() == Some(&info.path);
                            let label = format!(
                                "{}  ·  {}  ·  {}",
                                info.name,
                                info.date_str,
                                format_file_size(info.size_bytes)
                            );
                            if shared::popup_menu_item(ui, colors, &label, is_cur).clicked() {
                                picked_path = Some(info.path.clone());
                                ui.close();
                            }
                        }
                    }
                });
        });
        if let Some(path) = picked_path {
            start_loading_tlog_file(state, ui.ctx(), path);
        }

        if shared::icon_button(ui, colors, icons::REFRESH)
            .on_hover_text(i18n::t(Key::AnalysisReplayRefreshTooltip))
            .clicked()
        {
            refresh_tlog_files(state);
        }

        if let Some(loading_name) = &state.loading_name {
            ui.add_space(4.0);
            ui.add(egui::Spinner::new().size(16.0).color(colors.moon));
            ui.label(
                RichText::new(i18n::analysis_replay_parsing(loading_name))
                    .font(theme::font_meta())
                    .color(colors.moon),
            );
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            shared::status_badge_h(
                ui,
                colors,
                BadgeTone::Warn,
                i18n::t(Key::AnalysisReplayBadge),
                26.0,
            );
        });
    });

    if let Some(err) = &state.error {
        ui.add_space(4.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    ui.add_space(4.0);

    let Some(data) = state.data.clone() else {
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.set_height(non_neg(ui.available_height()));

            if let Some(loading_name) = &state.loading_name {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.add(egui::Spinner::new().size(28.0).color(colors.moon));
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(i18n::analysis_replay_parsing(loading_name))
                            .font(theme::font_body_semibold())
                            .color(colors.fg),
                    );
                });
            } else if let Some(resp) = shared::empty_state(
                ui,
                colors,
                Some(icons::ANALYSIS),
                i18n::t(Key::AnalysisReplayEmptyTitle),
                Some(i18n::t(Key::AnalysisReplayEmptyDesc)),
                Some(i18n::t(Key::AnalysisReplayOpenBtn)),
            ) && resp.clicked()
            {
                open_tlog_dialog(state, ui.ctx());
            }
        });
        return;
    };

    if state.fit_pending {
        fit_track_to_bounds(state, state.last_map_size);
        state.fit_pending = false;
    }

    let snap = data.sample_at(state.current_time_s);
    let avail_h = non_neg(ui.available_height());
    let bottom_h = 56.0_f32;
    let mid_h = non_neg(avail_h - bottom_h - 6.0);
    let avail_w = non_neg(ui.available_width());
    let right_w = (avail_w * 0.34).clamp(270.0, 340.0);
    let left_w = non_neg(avail_w - right_w - 8.0);

    // 2. Main Split: Left Map + Right Values
    ui.allocate_ui_with_layout(
        vec2(avail_w, mid_h),
        Layout::left_to_right(Align::Min),
        |ui| {
            ui.set_height(mid_h);
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

            // Left Map Card
            ui.allocate_ui_with_layout(vec2(left_w, mid_h), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left_w);
                ui.set_height(mid_h);

                Frame::NONE
                    .fill(colors.surface)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(1))
                    .show(ui, |ui| {
                        let map_rect = ui.available_rect_before_wrap();
                        state.last_map_size = map_rect.size();
                        keep_tiles_flowing(ui.ctx());

                        let tiles = if map_state.is_satellite {
                            &mut map_state.satellite_tiles
                        } else {
                            &mut map_state.street_tiles
                        };

                        let track_coords: Vec<(f64, f64)> =
                            data.track.iter().map(|p| (p.lat, p.lon)).collect();
                        let plugin = ReplayMapPlugin {
                            track: track_coords,
                            vehicle_pos: snap.pos.map(|(lat, lon)| lat_lon(lat, lon)),
                            heading_deg: snap.heading_deg,
                            home_pos: snap.home.map(|(lat, lon)| lat_lon(lat, lon)),
                            colors: *colors,
                        };

                        let map = Map::new(Some(tiles), &mut state.map_memory, state.center_pos)
                            .with_plugin(plugin);
                        let map = crate::widgets::map_view::with_input_prefs(ui, map);
                        let map_resp = ui.add(map);

                        // Overlay controls inside map_rect (zoom, fit track, satellite/street)
                        let inner_rect = map_resp.rect.shrink(10.0);
                        if inner_rect.is_positive() {
                            render_replay_map_controls(
                                ui, state, map_state, &data, inner_rect, colors,
                            );
                        }
                    });
            });

            // Right Values Panel
            ui.allocate_ui_with_layout(vec2(right_w, mid_h), Layout::top_down(Align::Min), |ui| {
                ui.set_width(right_w);
                ui.set_height(mid_h);

                shared::card_frame(colors).show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    ui.set_height(non_neg(ui.available_height()));

                    ScrollArea::vertical()
                        .id_salt("replay_values_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if let Some(seek_t) = render_replay_values_panel(
                                ui,
                                &data,
                                &snap,
                                state.current_time_s,
                                &mut state.events_expanded,
                                settings,
                                colors,
                            ) {
                                state.current_time_s = (seek_t - 3.0).max(0.0);
                            }
                        });
                });
            });
        },
    );

    ui.add_space(6.0);

    // 3. Bottom Playback Bar
    render_playback_bar(ui, state, &data, bottom_h, colors);
}

fn render_replay_map_controls(
    ui: &mut Ui,
    state: &mut ReplayState,
    map_state: &mut MapState,
    data: &ReplayData,
    inner_rect: Rect,
    colors: &ThemeColors,
) {
    let float_bg = shared::float_fill(colors.surface);
    let max_zoom = if map_state.is_satellite { 17.0 } else { 19.0 };
    let current_zoom = state.map_memory.zoom();
    let has_track = !data.track.is_empty() || !data.home_positions.is_empty();

    if data.track.is_empty() {
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(inner_rect)
                .layout(Layout::top_down(Align::Center)),
            |ui| {
                shared::status_badge(
                    ui,
                    colors,
                    BadgeTone::Muted,
                    i18n::t(Key::AnalysisReplayNoTrack),
                );
            },
        );
    }

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::left_to_right(Align::Max)),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

            // Zoom & Fit Track
            Frame::NONE
                .fill(float_bg)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);

                        let minus_btn = egui::Button::new(
                            RichText::new(icons::MINUS).size(13.0).color(colors.fg),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(26.0, 26.0));
                        if ui
                            .add(minus_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(i18n::t(Key::MapZoomOut))
                            .clicked()
                        {
                            let _ = state
                                .map_memory
                                .set_zoom((current_zoom - 1.0).clamp(2.0, max_zoom));
                        }

                        let plus_btn = egui::Button::new(
                            RichText::new(icons::PLUS).size(13.0).color(colors.fg),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(26.0, 26.0));
                        if ui
                            .add(plus_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(i18n::t(Key::MapZoomIn))
                            .clicked()
                        {
                            let _ = state
                                .map_memory
                                .set_zoom((current_zoom + 1.0).clamp(2.0, max_zoom));
                        }

                        let fit_btn = egui::Button::new(
                            RichText::new(format!(
                                "{} {}",
                                icons::LOCATE,
                                i18n::t(Key::AnalysisReplayFitTrack)
                            ))
                            .font(theme::font_meta())
                            .color(if has_track {
                                colors.fg
                            } else {
                                colors.fg_muted
                            }),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(0.0, 26.0));
                        if ui
                            .add_enabled(has_track, fit_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            fit_track_to_bounds(state, state.last_map_size);
                        }
                    });
                });

            // Satellite / Street switch
            Frame::NONE
                .fill(float_bg)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                        for (label, sat) in [
                            (i18n::t(Key::SettingsMapLayerSatellite), true),
                            (i18n::t(Key::SettingsMapLayerStreet), false),
                        ] {
                            let active = map_state.is_satellite == sat;
                            let btn = egui::Button::new(
                                RichText::new(label)
                                    .font(if active {
                                        theme::font_body_semibold()
                                    } else {
                                        theme::font_meta()
                                    })
                                    .color(if active { colors.fg } else { colors.fg_muted }),
                            )
                            .fill(if active {
                                colors.surface2
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(if active {
                                Stroke::new(1.0_f32, colors.border)
                            } else {
                                Stroke::NONE
                            })
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(0.0, 26.0));
                            if ui
                                .add(btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                map_state.is_satellite = sat;
                            }
                        }
                    });
                });
        },
    );
}

fn render_replay_values_panel(
    ui: &mut Ui,
    data: &ReplayData,
    snap: &ReplaySnapshot,
    current_time_s: f64,
    events_expanded: &mut bool,
    settings: &AppSettings,
    colors: &ThemeColors,
) -> Option<f64> {
    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

    ui.label(
        RichText::new(i18n::t(Key::AnalysisReplayValuesTitle))
            .font(theme::font_card_title())
            .color(colors.fg_muted),
    );

    // Attitude + Mode/Arm
    let inner_w = non_neg(ui.available_width());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);

        let att_w = (inner_w * 0.44).clamp(96.0, 130.0);
        let att_h = 84.0;
        let (att_rect, _) = ui.allocate_exact_size(vec2(att_w, att_h), Sense::hover());
        draw_attitude(ui, att_rect, snap.attitude, colors);

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
            ui.label(
                RichText::new(i18n::t(Key::AnalysisReplayModeLabel))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
            ui.label(
                RichText::new(snap.mode_name.as_deref().unwrap_or(DASH))
                    .font(FontId::new(15.0, theme::semibold()))
                    .color(if snap.mode_name.is_some() {
                        colors.fg
                    } else {
                        colors.fg_muted
                    }),
            );
            ui.add_space(2.0);
            match snap.armed {
                Some(true) => {
                    shared::status_badge(ui, colors, BadgeTone::Danger, i18n::t(Key::KpiArmedText));
                }
                Some(false) => {
                    shared::status_badge(
                        ui,
                        colors,
                        BadgeTone::Muted,
                        i18n::t(Key::KpiDisarmedText),
                    );
                }
                None => {
                    ui.label(
                        RichText::new(DASH)
                            .font(theme::font_value_small())
                            .color(colors.fg_muted),
                    );
                }
            }
        });
    });

    shared::hairline_divider(ui, colors);

    // 2-column telemetry readouts
    let (alt_val, alt_unit) = settings.alt_unit.format_opt(snap.alt_rel_m);
    let alt_str = if snap.alt_rel_m.is_some() {
        format!("{alt_val} {alt_unit}")
    } else {
        DASH.to_string()
    };

    let (spd_val, spd_unit) = settings.speed_unit.format_opt(snap.groundspeed_ms);
    let spd_str = if snap.groundspeed_ms.is_some() {
        format!("{spd_val} {spd_unit}")
    } else {
        DASH.to_string()
    };

    let climb_str = snap
        .climb_ms
        .map(|c| format!("{} m/s", shared::format_signed_1dec(c)))
        .unwrap_or_else(|| DASH.to_string());

    let hdg_str = snap
        .heading_deg
        .map(|h| format!("{:03.0}°", h.rem_euclid(360.0)))
        .unwrap_or_else(|| DASH.to_string());

    let batt_str = match (snap.battery_v, snap.battery_pct) {
        (Some(v), Some(p)) => format!("{v:.1} V · {p}%"),
        (Some(v), None) => format!("{v:.1} V"),
        (None, Some(p)) => format!("{p}%"),
        (None, None) => DASH.to_string(),
    };

    let gps_str = match (snap.satellites, snap.gps_fix.as_deref()) {
        (Some(s), Some(f)) => format!("{s} · {}", format_gps_fix_short(Some(f))),
        (Some(s), None) => i18n::inst_sats_count(s),
        (None, Some(f)) => format_gps_fix_short(Some(f)).to_string(),
        (None, None) => DASH.to_string(),
    };

    let col_gap = 8.0_f32;
    let col_w = non_neg((inner_w - col_gap) * 0.5);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(col_gap, 0.0);
        value_cell(
            ui,
            col_w,
            i18n::t(Key::AnalysisReplayAltLabel),
            &alt_str,
            colors,
        );
        value_cell(
            ui,
            col_w,
            i18n::t(Key::AnalysisReplaySpeedLabel),
            &spd_str,
            colors,
        );
    });

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(col_gap, 0.0);
        value_cell(
            ui,
            col_w,
            i18n::t(Key::AnalysisReplayClimbLabel),
            &climb_str,
            colors,
        );
        value_cell(
            ui,
            col_w,
            i18n::t(Key::AnalysisReplayHeadingLabel),
            &hdg_str,
            colors,
        );
    });

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(col_gap, 0.0);
        value_cell(
            ui,
            col_w,
            i18n::t(Key::AnalysisReplayBatteryLabel),
            &batt_str,
            colors,
        );
        value_cell(
            ui,
            col_w,
            i18n::t(Key::AnalysisReplayGpsLabel),
            &gps_str,
            colors,
        );
    });

    shared::hairline_divider(ui, colors);

    // Recent STATUSTEXT messages up to current_time_s
    ui.label(
        RichText::new(i18n::t(Key::AnalysisReplayMessagesTitle))
            .font(theme::font_card_title())
            .color(colors.fg_muted),
    );

    let msgs = data.recent_messages(current_time_s, 8);
    if msgs.is_empty() {
        ui.label(
            RichText::new(i18n::t(Key::AnalysisReplayNoMessages))
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
    } else {
        for (t, sev, text) in msgs {
            let dot_color = match sev {
                0..=2 => colors.danger,
                3 | 4 => colors.warn,
                5 | 6 => colors.info,
                _ => colors.fg_muted,
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                let (dot_rect, _) = ui.allocate_exact_size(vec2(6.0, 14.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 3.0, dot_color);
                ui.label(
                    RichText::new(format_mm_ss(t))
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(text)
                            .font(theme::font_body())
                            .color(colors.fg),
                    )
                    .truncate(),
                )
                .on_hover_text(text);
            });
        }
    }

    shared::hairline_divider(ui, colors);

    // Collapsible detected events list
    let mut seek_target: Option<f64> = None;
    let caret = if *events_expanded {
        icons::CARET_DOWN
    } else {
        icons::CARET_RIGHT
    };
    let header_resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            ui.label(RichText::new(caret).size(11.0).color(colors.fg_muted));
            ui.label(
                RichText::new(format!(
                    "{} ({})",
                    i18n::t(Key::EventsTitle),
                    data.events.len()
                ))
                .font(theme::font_card_title())
                .color(colors.fg_muted),
            );
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if header_resp.clicked() {
        *events_expanded = !*events_expanded;
    }

    if !data.events.is_empty() {
        let summary = event_count_summary(&data.events);
        if !summary.is_empty() {
            ui.label(
                RichText::new(summary)
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
        }
    }

    if *events_expanded {
        if data.events.is_empty() {
            ui.label(
                RichText::new(i18n::t(Key::EventsEmpty))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
        } else {
            ScrollArea::vertical()
                .id_salt("replay_events_scroll")
                .max_height(176.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    for ev in &data.events {
                        let dot_color = event_color(ev.kind, colors);
                        let name = event_kind_label(ev.kind);
                        let row_w = non_neg(ui.available_width());
                        let (row_rect, row_resp) =
                            ui.allocate_exact_size(vec2(row_w, 22.0), Sense::click());
                        let row_resp = row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if ui.is_rect_visible(row_rect) {
                            if row_resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(4),
                                    colors.surface_hover,
                                );
                            }
                            let mut x = row_rect.min.x + 4.0;
                            let cy = row_rect.center().y;
                            let t_galley = ui.painter().layout_no_wrap(
                                format_mm_ss(ev.t_s),
                                FontId::new(11.0, theme::mono()),
                                colors.fg_muted,
                            );
                            let t_w = t_galley.size().x;
                            ui.painter().galley(
                                Pos2::new(x, cy - t_galley.size().y * 0.5),
                                t_galley,
                                colors.fg_muted,
                            );
                            x += t_w + 6.0;
                            ui.painter()
                                .circle_filled(Pos2::new(x + 3.0, cy), 3.0, dot_color);
                            x += 12.0;
                            let label_txt = if ev.detail.is_empty() {
                                name.to_string()
                            } else {
                                format!("{name}  {}", ev.detail)
                            };
                            let max_text_w = (row_rect.max.x - x - 4.0).max(0.0);
                            let text_clip = Rect::from_min_max(
                                Pos2::new(x, row_rect.min.y),
                                Pos2::new(x + max_text_w, row_rect.max.y),
                            );
                            ui.painter().with_clip_rect(text_clip).text(
                                Pos2::new(x, cy),
                                Align2::LEFT_CENTER,
                                &label_txt,
                                theme::font_meta(),
                                colors.fg,
                            );
                        }
                        if row_resp.clicked() {
                            seek_target = Some(ev.t_s);
                        }
                        let hover_txt = if ev.detail.is_empty() {
                            format!("{} · {name}", format_mm_ss(ev.t_s))
                        } else {
                            format!("{} · {name} — {}", format_mm_ss(ev.t_s), ev.detail)
                        };
                        row_resp.on_hover_text(hover_txt);
                    }
                });
        }
    }

    seek_target
}

fn value_cell(ui: &mut Ui, width: f32, label: &str, value: &str, colors: &ThemeColors) {
    ui.allocate_ui_with_layout(vec2(width, 38.0), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
        ui.label(
            RichText::new(label)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
        let val_color = if value == DASH {
            colors.fg_muted
        } else {
            colors.fg
        };
        ui.add(
            egui::Label::new(
                RichText::new(value)
                    .font(FontId::new(14.0, theme::mono()))
                    .color(val_color),
            )
            .truncate(),
        );
    });
}

fn render_playback_bar(
    ui: &mut Ui,
    state: &mut ReplayState,
    data: &ReplayData,
    height: f32,
    colors: &ThemeColors,
) {
    let avail_w = non_neg(ui.available_width());
    ui.allocate_ui_with_layout(vec2(avail_w, height), Layout::top_down(Align::Min), |ui| {
        ui.set_height(height);
        shared::card_frame(colors)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                    // Play / Pause
                    let play_label = if state.playing {
                        format!("{} {}", icons::PAUSE, i18n::t(Key::AnalysisReplayPause))
                    } else {
                        format!("{} {}", icons::PLAY, i18n::t(Key::AnalysisReplayPlay))
                    };
                    if shared::primary_button(ui, colors, play_label).clicked() {
                        if !state.playing
                            && data.duration_s > 0.0
                            && state.current_time_s >= data.duration_s
                        {
                            state.current_time_s = 0.0;
                        }
                        state.playing = !state.playing;
                        state.last_frame = if state.playing {
                            Some(Instant::now())
                        } else {
                            None
                        };
                    }

                    // Speed buttons 1× / 2× / 4× / 10×
                    for &spd in SPEEDS {
                        let active = (state.speed - spd).abs() < 0.01;
                        let lbl = format!("{}×", spd as u32);
                        let btn = egui::Button::new(
                            RichText::new(lbl)
                                .font(if active {
                                    theme::font_body_semibold()
                                } else {
                                    theme::font_meta()
                                })
                                .color(if active { colors.moon } else { colors.fg_muted }),
                        )
                        .fill(if active {
                            colors.moon_soft
                        } else {
                            colors.surface2
                        })
                        .stroke(if active {
                            Stroke::new(1.0_f32, colors.moon)
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(36.0, 30.0));
                        if ui
                            .add(btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            state.speed = spd;
                        }
                    }

                    // Right-aligned time readout: mm:ss / total
                    let time_text = format!(
                        "{} / {}",
                        format_mm_ss(state.current_time_s),
                        format_mm_ss(data.duration_s)
                    );
                    let time_w = 104.0_f32;
                    let slider_w = non_neg(ui.available_width() - time_w - 8.0);

                    render_timeline_slider(ui, state, data, slider_w, colors);

                    ui.allocate_ui_with_layout(
                        vec2(time_w, 28.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(time_text)
                                    .font(FontId::new(12.5, theme::mono()))
                                    .color(colors.fg),
                            );
                        },
                    );
                });
            });
    });
}

fn render_timeline_slider(
    ui: &mut Ui,
    state: &mut ReplayState,
    data: &ReplayData,
    width: f32,
    colors: &ThemeColors,
) {
    let sense = if data.duration_s > 0.0 {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width.max(40.0), 30.0), sense);
    let resp = if data.duration_s > 0.0 {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };

    let pad_x = 8.0;
    let track_min_x = rect.min.x + pad_x;
    let track_max_x = (rect.max.x - pad_x).max(track_min_x + 1.0);
    let track_w = track_max_x - track_min_x;

    // Handle click/drag seek
    if data.duration_s > 0.0
        && (resp.clicked() || resp.dragged())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let frac = ((pos.x - track_min_x) / track_w).clamp(0.0, 1.0) as f64;
        state.current_time_s = frac * data.duration_s;
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let cy = rect.center().y;
        let track_rect = Rect::from_min_max(
            Pos2::new(track_min_x, cy - 2.5),
            Pos2::new(track_max_x, cy + 2.5),
        );
        painter.rect_filled(track_rect, CornerRadius::same(3), colors.surface2);

        let cur_frac = if data.duration_s > 0.0 {
            (state.current_time_s / data.duration_s).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let thumb_x = track_min_x + track_w * cur_frac;

        let filled_rect = Rect::from_min_max(
            Pos2::new(track_min_x, cy - 2.5),
            Pos2::new(thumb_x, cy + 2.5),
        );
        painter.rect_filled(filled_rect, CornerRadius::same(3), colors.accent);

        // Event ticks along the slider (3 px de-clutter, keeping the higher severity color)
        if data.duration_s > 0.0 {
            let mut last_tick_x = f32::NEG_INFINITY;
            let mut last_tick_sev = 0u8;
            for ev in &data.events {
                let f = (ev.t_s / data.duration_s).clamp(0.0, 1.0) as f32;
                let tx = track_min_x + track_w * f;
                let sev = ev.kind.severity();
                let col = event_color(ev.kind, colors);
                if tx - last_tick_x >= 3.0 {
                    last_tick_x = tx;
                    last_tick_sev = sev;
                    painter.line_segment(
                        [Pos2::new(tx, cy - 7.0), Pos2::new(tx, cy + 7.0)],
                        Stroke::new(2.0_f32, col),
                    );
                } else if sev > last_tick_sev {
                    last_tick_sev = sev;
                    painter.line_segment(
                        [
                            Pos2::new(last_tick_x, cy - 7.0),
                            Pos2::new(last_tick_x, cy + 7.0),
                        ],
                        Stroke::new(2.0_f32, col),
                    );
                }
            }
        }

        // Thumb
        painter.circle_filled(Pos2::new(thumb_x, cy), 6.5, colors.fg_on_solid);
        painter.circle_stroke(
            Pos2::new(thumb_x, cy),
            6.5,
            Stroke::new(2.0_f32, colors.accent),
        );
    }

    // Hover tooltip showing hovered time, active mode, and nearby event (±4 px)
    if data.duration_s > 0.0
        && let Some(hover_pos) = resp.hover_pos()
    {
        let frac = ((hover_pos.x - track_min_x) / track_w).clamp(0.0, 1.0) as f64;
        let hover_t = frac * data.duration_s;
        let mode_at_hover = {
            let idx = data.mode_changes.partition_point(|(t, _)| *t <= hover_t);
            idx.checked_sub(1)
                .and_then(|i| data.mode_changes.get(i))
                .map(|(_, m)| m.as_str())
        };
        let mut tip = match mode_at_hover {
            Some(m) => format!("{} · {m}", format_mm_ss(hover_t)),
            None => format_mm_ss(hover_t),
        };
        let near_event = data
            .events
            .iter()
            .filter_map(|ev| {
                let ex = track_min_x + track_w * (ev.t_s / data.duration_s).clamp(0.0, 1.0) as f32;
                let dist = (ex - hover_pos.x).abs();
                (dist <= 4.0).then_some((ev.kind.severity(), dist, ev))
            })
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.total_cmp(&a.1)));
        if let Some((_, _, ev)) = near_event {
            let name = event_kind_label(ev.kind);
            if ev.detail.is_empty() {
                tip.push_str(&format!("\n{name}"));
            } else {
                tip.push_str(&format!("\n{name} — {}", ev.detail));
            }
        }
        resp.on_hover_text(tip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunar_core::connection::gcs_heartbeat;
    use lunar_core::link::MavHeader;

    #[test]
    fn replay_ignores_gcs_heartbeat_and_computes_duration() {
        let entries = vec![
            TlogEntry {
                t_us: 1_700_000_000_000_000,
                header: MavHeader {
                    system_id: 255,
                    component_id: 190,
                    sequence: 0,
                },
                msg: gcs_heartbeat(),
            },
            TlogEntry {
                t_us: 1_700_000_004_500_000,
                header: MavHeader {
                    system_id: 255,
                    component_id: 190,
                    sequence: 1,
                },
                msg: gcs_heartbeat(),
            },
        ];

        let data = ReplayData::from_entries(entries);
        assert!((data.duration_s - 4.5).abs() < 1e-6);
        assert!(data.heartbeats.is_empty());
        assert!(data.mode_changes.is_empty());
    }

    #[test]
    fn replay_samples_interpolates_and_filters_messages() {
        let data = ReplayData {
            duration_s: 4.0,
            track: vec![
                TrackPoint {
                    t_s: 1.0,
                    lat: 39.0,
                    lon: 35.0,
                    heading_deg: Some(90.0),
                },
                TrackPoint {
                    t_s: 3.0,
                    lat: 39.001,
                    lon: 35.001,
                    heading_deg: Some(180.0),
                },
            ],
            home_positions: vec![(1.0, 39.0, 35.0)],
            heartbeats: vec![(0.0, 0, false), (3.0, 4, true)],
            mode_changes: vec![(0.0, "STABILIZE".to_string()), (3.0, "GUIDED".to_string())],
            attitude: vec![(2.0, 5.0, -2.5)],
            alt_rel: vec![(1.0, 0.0), (3.0, 25.0)],
            groundspeed: vec![(3.0, 5.5)],
            climb: vec![(3.0, 1.8)],
            heading: vec![(1.0, 90.0), (3.0, 180.0)],
            battery_v: vec![(3.0, 15.8)],
            battery_pct: vec![(3.0, 78)],
            gps: vec![(1.5, "3D_FIX".to_string(), Some(12))],
            statustexts: vec![
                (1.0, 6, "EKF OK".to_string()),
                (2.5, 4, "PreArm: Ready".to_string()),
            ],
            events: Vec::new(),
        };

        let s0 = data.sample_at(0.5);
        assert_eq!(s0.mode_name.as_deref(), Some("STABILIZE"));
        assert_eq!(s0.armed, Some(false));
        // Before the first sample the first recorded value is shown (no blank panel at 00:00).
        assert_eq!(s0.pos, Some((39.0, 35.0)));
        assert_eq!(s0.battery_v, data.battery_v.first().map(|x| x.1));
        assert!(data.recent_messages(0.5, 5).is_empty());

        let s2 = data.sample_at(2.0);
        let (lat2, lon2) = s2.pos.expect("interpolated pos at t=2.0");
        assert!((lat2 - 39.0005).abs() < 1e-6);
        assert!((lon2 - 35.0005).abs() < 1e-6);
        assert_eq!(s2.attitude, Some((5.0, -2.5)));
        assert_eq!(s2.gps_fix.as_deref(), Some("3D_FIX"));
        assert_eq!(s2.satellites, Some(12));
        assert_eq!(data.recent_messages(2.0, 5).len(), 1);

        let s_end = data.sample_at(3.5);
        assert_eq!(s_end.mode_name.as_deref(), Some("GUIDED"));
        assert_eq!(s_end.armed, Some(true));
        assert!((s_end.alt_rel_m.unwrap() - 25.0).abs() < 1e-4);
        assert!((s_end.groundspeed_ms.unwrap() - 5.5).abs() < 1e-4);
        assert!((s_end.climb_ms.unwrap() - 1.8).abs() < 1e-4);
        assert!((s_end.heading_deg.unwrap() - 180.0).abs() < 1e-4);
        assert!((s_end.battery_v.unwrap() - 15.8).abs() < 1e-4);
        assert_eq!(s_end.battery_pct, Some(78));
        assert_eq!(data.recent_messages(3.5, 5).len(), 2);
        assert_eq!(data.recent_messages(3.5, 5)[0].2, "PreArm: Ready");

        let bounds = data.geo_bounds().unwrap();
        assert!((bounds.0 - 39.0).abs() < 1e-6);
        assert!((bounds.1 - 39.001).abs() < 1e-6);
        assert!((bounds.2 - 35.0).abs() < 1e-6);
        assert!((bounds.3 - 35.001).abs() < 1e-6);
    }
}
