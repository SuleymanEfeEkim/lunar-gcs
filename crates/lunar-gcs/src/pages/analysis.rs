//! Analiz (Analysis) page: MAVLink master/detail inspector with rate sparklines,
//! real-time live plot, and DataFlash log download.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Ui, vec2,
};
use egui_extras::{Column, TableBuilder};
use egui_plot::{
    HLine, Legend, Line, LineStyle, Plot, PlotPoint, PlotPoints, Text as PlotText, VLine,
};
use lunar_app::ftp::FtpCancelToken;
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::AppSettings;
use lunar_app::{LogFtpError, LogFtpOutcome};
use lunar_core::connection::MessageRateStat;
use lunar_core::logs::LogEntry;
use lunar_core::logs::dataflash::DfLog;
use lunar_core::logs::events::{FlightEvent, FlightEventKind, events_from_dataflash};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::map_view::MapState;
use crate::widgets::replay_view::{
    ReplayState, event_color, event_count_summary, event_kind_label, render_replay_tab,
};
use crate::widgets::shared::{self, BadgeTone, non_neg};

const INSPECTOR_LIST_WIDTH: f32 = 340.0;
const INSPECTOR_ROW_HEIGHT: f32 = 32.0;
const SPARKLINE_MAX_SAMPLES: usize = 20;
const STALE_THRESHOLD_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnalysisTab {
    #[default]
    Inspector,
    Plot,
    LogCharts,
    Replay,
    Logs,
    Files,
    Logbook,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InspectorSort {
    Name,
    #[default]
    Hz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotField {
    Alt,
    Speed,
    Climb,
    Roll,
    Pitch,
    Battery,
    Loss,
}

impl PlotField {
    pub const ALL: [PlotField; 7] = [
        PlotField::Alt,
        PlotField::Speed,
        PlotField::Climb,
        PlotField::Roll,
        PlotField::Pitch,
        PlotField::Battery,
        PlotField::Loss,
    ];

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Alt => i18n::t(Key::AnalysisPlotAltShort),
            Self::Speed => i18n::t(Key::AnalysisPlotSpeedShort),
            Self::Climb => i18n::t(Key::AnalysisPlotClimbShort),
            Self::Roll => i18n::t(Key::AnalysisPlotRollShort),
            Self::Pitch => i18n::t(Key::AnalysisPlotPitchShort),
            Self::Battery => i18n::t(Key::AnalysisPlotBatteryShort),
            Self::Loss => i18n::t(Key::AnalysisPlotLossShort),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Alt => i18n::t(Key::AnalysisPlotAltLabel),
            Self::Speed => i18n::t(Key::AnalysisPlotSpeedLabel),
            Self::Climb => i18n::t(Key::AnalysisPlotClimbLabel),
            Self::Roll => i18n::t(Key::AnalysisPlotRollLabel),
            Self::Pitch => i18n::t(Key::AnalysisPlotPitchLabel),
            Self::Battery => i18n::t(Key::AnalysisPlotBatteryLabel),
            Self::Loss => i18n::t(Key::AnalysisPlotLossLabel),
        }
    }

    /// Categorical colors that deliberately avoid semantic confusion.
    pub fn color(&self, colors: &ThemeColors) -> Color32 {
        match self {
            Self::Alt => colors.plot_alt,
            Self::Speed => colors.plot_speed,
            Self::Climb => colors.plot_climb,
            Self::Roll => colors.plot_roll,
            Self::Pitch => colors.plot_pitch,
            Self::Battery => colors.plot_battery,
            Self::Loss => colors.plot_loss,
        }
    }

    pub fn extract_value(&self, snapshot: &SessionSnapshot) -> Option<f64> {
        match self {
            Self::Alt => snapshot.telemetry.alt_rel_m.map(|v| v as f64),
            Self::Speed => snapshot.telemetry.groundspeed_ms.map(|v| v as f64),
            Self::Climb => snapshot.telemetry.climb_ms.map(|v| v as f64),
            Self::Roll => snapshot.telemetry.roll_deg.map(|v| v as f64),
            Self::Pitch => snapshot.telemetry.pitch_deg.map(|v| v as f64),
            Self::Battery => snapshot.telemetry.battery_voltage_v.map(|v| v as f64),
            Self::Loss => snapshot.link_stats.as_ref().map(|s| s.loss_percent as f64),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlotSample {
    pub time: Instant,
    pub alt: Option<f64>,
    pub speed: Option<f64>,
    pub climb: Option<f64>,
    pub roll: Option<f64>,
    pub pitch: Option<f64>,
    pub battery: Option<f64>,
    pub loss: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinSeriesSelection {
    pub msg: String,
    pub field: String,
    pub instance: Option<u8>,
    pub color_slot: usize,
}

#[derive(Debug, Clone)]
struct CachedBinSeries {
    label: String,
    color_slot: usize,
    points: Vec<[f64; 2]>,
    is_vibe: bool,
}

#[derive(Debug, Clone, Default)]
struct DfLogSummary {
    duration_s: f64,
    total_messages: usize,
    max_vibe: Option<f64>,
    min_batt_volt: Option<f64>,
    err_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinPreset {
    Vibration,
    Battery,
    Gps,
    Ekf,
    Altitude,
    Attitude,
}

impl BinPreset {
    const ALL: [BinPreset; 6] = [
        BinPreset::Vibration,
        BinPreset::Battery,
        BinPreset::Gps,
        BinPreset::Ekf,
        BinPreset::Altitude,
        BinPreset::Attitude,
    ];

    fn label(&self) -> &'static str {
        match self {
            Self::Vibration => i18n::t(Key::AnalysisBinPresetVibration),
            Self::Battery => i18n::t(Key::AnalysisBinPresetBattery),
            Self::Gps => i18n::t(Key::AnalysisBinPresetGps),
            Self::Ekf => i18n::t(Key::AnalysisBinPresetEkf),
            Self::Altitude => i18n::t(Key::AnalysisBinPresetAltitude),
            Self::Attitude => i18n::t(Key::AnalysisBinPresetAttitude),
        }
    }
}

pub struct AnalysisPageState {
    pub active_tab: AnalysisTab,
    /// A `.bin` log to open in the Log charts tab on the next frame (`--log FILE`).
    pub pending_open: Option<PathBuf>,

    // Inspector
    pub inspector_filter: String,
    pub inspector_sort: InspectorSort,
    pub inspector_sort_asc: bool,
    pub selected_msg_id: Option<u32>,
    pub rate_history: HashMap<u32, VecDeque<f32>>,
    pub last_rate_sample: Instant,
    pub copy_toast: Option<(String, Instant)>,

    // Live Plot
    pub plot_fields: Vec<PlotField>,
    pub plot_paused: bool,
    pub plot_samples: VecDeque<PlotSample>,
    pub last_plot_sample: Instant,

    // DataFlash (.bin) Log Charts
    pub bin_files: Vec<(String, PathBuf)>,
    pub bin_files_scanned: bool,
    pub bin_loaded_path: Option<PathBuf>,
    pub bin_loading_name: Option<String>,
    pub bin_error: Option<String>,
    bin_rx: Option<std::sync::mpsc::Receiver<Result<(PathBuf, DfLog), String>>>,
    pub bin_log: Option<DfLog>,
    bin_summary: DfLogSummary,
    bin_msg_names: Vec<String>,
    pub bin_search: String,
    pub bin_expanded: HashSet<String>,
    pub bin_msg_instance: HashMap<String, u8>,
    pub bin_selected: Vec<BinSeriesSelection>,
    bin_cached_series: Vec<CachedBinSeries>,
    bin_cached_modes: Vec<(f64, String)>,
    bin_cached_texts: Vec<(f64, String)>,
    bin_cached_events: Vec<FlightEvent>,
    pub bin_show_messages: bool,
    pub bin_show_events: bool,
    pub bin_events_expanded: bool,
    bin_pending_x_center: Option<f64>,
    bin_reset_bounds: bool,
    pub bin_hover_x: Option<f64>,

    // Logs
    pub logs: Vec<LogEntry>,
    pub logs_fetching: bool,
    pub logs_error: Option<String>,
    pub dest_folder: PathBuf,
    pub active_download_id: Option<u16>,
    pub active_download_expected_size: u32,
    pub active_download_dest: Option<PathBuf>,
    pub active_ftp_cancel: Option<FtpCancelToken>,
    pub download_error: Option<String>,
    pub download_fallback_note: Option<String>,
    pub download_done_banner: Option<String>,
    pub logs_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<Vec<LogEntry>, String>>>,
    pub download_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<(), String>>>,
    pub ftp_download_rx:
        Option<tokio::sync::mpsc::UnboundedReceiver<Result<LogFtpOutcome, LogFtpError>>>,

    // Telemetry (.tlog) Replay
    pub replay: ReplayState,

    // Vehicle Files & Lua scripts (MAVFTP)
    pub files: super::files::FilesPageState,

    // Flight Logbook (`ucus-defteri`)
    pub logbook: super::logbook::LogbookPageState,
}

impl Default for AnalysisPageState {
    fn default() -> Self {
        let dest_folder = lunar_core::paths::lunaruav_home().join("logs");

        Self {
            active_tab: AnalysisTab::Inspector,
            pending_open: None,
            inspector_filter: String::new(),
            inspector_sort: InspectorSort::Hz,
            inspector_sort_asc: false,
            selected_msg_id: None,
            rate_history: HashMap::new(),
            last_rate_sample: Instant::now(),
            copy_toast: None,
            plot_fields: vec![PlotField::Alt, PlotField::Speed],
            plot_paused: false,
            plot_samples: VecDeque::new(),
            last_plot_sample: Instant::now(),
            bin_files: Vec::new(),
            bin_files_scanned: false,
            bin_loaded_path: None,
            bin_loading_name: None,
            bin_error: None,
            bin_rx: None,
            bin_log: None,
            bin_summary: DfLogSummary::default(),
            bin_msg_names: Vec::new(),
            bin_search: String::new(),
            bin_expanded: HashSet::new(),
            bin_msg_instance: HashMap::new(),
            bin_selected: Vec::new(),
            bin_cached_series: Vec::new(),
            bin_cached_modes: Vec::new(),
            bin_cached_texts: Vec::new(),
            bin_cached_events: Vec::new(),
            bin_show_messages: false,
            bin_show_events: true,
            bin_events_expanded: false,
            bin_pending_x_center: None,
            bin_reset_bounds: false,
            bin_hover_x: None,
            logs: Vec::new(),
            logs_fetching: false,
            logs_error: None,
            dest_folder,
            active_download_id: None,
            active_download_expected_size: 0,
            active_download_dest: None,
            active_ftp_cancel: None,
            download_error: None,
            download_fallback_note: None,
            download_done_banner: None,
            logs_rx: None,
            download_rx: None,
            ftp_download_rx: None,
            replay: ReplayState::default(),
            files: super::files::FilesPageState::default(),
            logbook: super::logbook::LogbookPageState::default(),
        }
    }
}

/// Filters and sorts inspector message statistics by name or Hz.
pub fn sort_and_filter_inspector<'a>(
    stats: &'a [MessageRateStat],
    filter: &str,
    sort: InspectorSort,
    ascending: bool,
) -> Vec<&'a MessageRateStat> {
    let q = filter.trim().to_ascii_lowercase();
    let mut out: Vec<&'a MessageRateStat> = stats
        .iter()
        .filter(|s| {
            if q.is_empty() {
                true
            } else {
                s.name.to_ascii_lowercase().contains(&q) || s.message_id.to_string().contains(&q)
            }
        })
        .collect();

    out.sort_by(|a, b| {
        let ord = match sort {
            InspectorSort::Name => {
                let an = if a.name.is_empty() {
                    format!("MSG_{}", a.message_id)
                } else {
                    a.name.clone()
                };
                let bn = if b.name.is_empty() {
                    format!("MSG_{}", b.message_id)
                } else {
                    b.name.clone()
                };
                an.cmp(&bn).then_with(|| a.message_id.cmp(&b.message_id))
            }
            InspectorSort::Hz => a
                .rate_hz
                .total_cmp(&b.rate_hz)
                .then_with(|| a.message_id.cmp(&b.message_id)),
        };
        if ascending { ord } else { ord.reverse() }
    });
    out
}

/// Extracts decoded `(field, value)` pairs from an inspector `last_json` payload.
/// Returns an empty list if no structured fields exist (never fabricates fields).
pub fn parse_inspector_fields(last_json: &str) -> Vec<(String, String)> {
    let trimmed = last_json.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let raw_owned: String;
    let raw = if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(r) = v.get("raw").and_then(|x| x.as_str()) {
            raw_owned = r.to_string();
            raw_owned.as_str()
        } else if let Some(obj) = v.as_object() {
            return obj
                .iter()
                .map(|(k, val)| (k.clone(), val.to_string()))
                .collect();
        } else {
            return Vec::new();
        }
    } else {
        trimmed
    };

    let Some(body) = extract_outer_braces(raw) else {
        return Vec::new();
    };

    split_top_level_fields(body)
        .into_iter()
        .filter_map(|entry| {
            let (k, v) = entry.split_once(':')?;
            let key = k.trim();
            if key.is_empty() {
                return None;
            }
            let val = collapse_debug_whitespace(v.trim());
            Some((key.to_string(), val))
        })
        .collect()
}

fn extract_outer_braces(input: &str) -> Option<&str> {
    let bytes = input.as_bytes();
    let mut start = None;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;

    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if start.is_none() {
                    start = Some(i + 1);
                }
                depth += 1;
            }
            b'}' if depth > 0 => {
                depth -= 1;
                if depth == 0
                    && let Some(s) = start
                {
                    return Some(&input[s..i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level_fields(body: &str) -> Vec<&str> {
    let mut fields = Vec::new();
    let bytes = body.as_bytes();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;

    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                let slice = body[start..i].trim();
                if !slice.is_empty() {
                    fields.push(slice);
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = body[start..].trim();
    if !tail.is_empty() {
        fields.push(tail);
    }
    fields
}

fn collapse_debug_whitespace(input: &str) -> String {
    let collapsed: Vec<&str> = input.split_whitespace().collect();
    let joined = collapsed.join(" ");
    joined
        .replace("( ", "(")
        .replace(", )", ")")
        .replace(" )", ")")
        .replace("[ ", "[")
        .replace(", ]", "]")
        .replace(" ]", "]")
}

#[allow(clippy::too_many_arguments)]
pub fn render_analysis_page(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    map_state: &mut MapState,
    plugin_manager: &lunar_app::plugins::PluginManager,
    colors: &ThemeColors,
) {
    if let Some(path) = state.pending_open.take() {
        let is_tlog = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("tlog"));
        if is_tlog {
            crate::widgets::replay_view::open_tlog(&mut state.replay, ui.ctx(), path);
            state.active_tab = AnalysisTab::Replay;
        } else {
            start_loading_bin_file(state, ui.ctx(), path);
            state.active_tab = AnalysisTab::LogCharts;
        }
    }
    // Process background log responses
    if let Some(rx) = &mut state.logs_rx {
        while let Ok(res) = rx.try_recv() {
            state.logs_fetching = false;
            match res {
                Ok(entries) => {
                    state.logs = entries;
                    state.logs_error = None;
                }
                Err(err) => {
                    state.logs_error = Some(err);
                }
            }
        }
    }

    if let Some(rx) = &mut state.download_rx {
        while let Ok(res) = rx.try_recv() {
            state.active_download_id = None;
            state.active_download_dest = None;
            state.download_fallback_note = None;
            if let Err(err) = res {
                state.download_error = Some(err);
            } else {
                state.download_error = None;
                state.bin_files_scanned = false;
            }
        }
    }

    let ftp_done = if let Some(rx) = &mut state.ftp_download_rx {
        match rx.try_recv() {
            Ok(res) => Some(res),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => None,
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => Some(Err(
                LogFtpError::Transfer(i18n::t(Key::AnalysisRuntimeUnavailable).to_string()),
            )),
        }
    } else {
        None
    };
    if let Some(res) = ftp_done {
        state.ftp_download_rx = None;
        state.active_ftp_cancel = None;
        let lang = i18n::current_lang();
        match res {
            Ok(outcome) => {
                let file_name = state
                    .active_download_dest
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| {
                        format!("log_{}.bin", state.active_download_id.unwrap_or(0))
                    });
                state.active_download_id = None;
                state.active_download_dest = None;
                state.download_error = None;
                state.download_fallback_note = None;
                state.bin_files_scanned = false;
                let size_str = format_bytes_u64(outcome.bytes);
                state.download_done_banner = Some(i18n::analysis_logs_ftp_done(
                    &file_name,
                    &size_str,
                    outcome.elapsed.as_secs_f32(),
                ));
            }
            Err(LogFtpError::Cancelled) => {
                state.active_download_id = None;
                state.active_download_dest = None;
                state.download_fallback_note = None;
                state.download_error = None;
            }
            Err(err @ LogFtpError::SizeMismatch { .. }) => {
                state.active_download_id = None;
                state.active_download_dest = None;
                state.download_fallback_note = None;
                state.download_done_banner = None;
                state.download_error = Some(i18n::analysis_download_error(
                    &i18n::analysis_log_ftp_error(&err, lang),
                    lang,
                ));
            }
            Err(err) if err.should_fallback() => {
                let log_id = state.active_download_id;
                let log_size = state.active_download_expected_size;
                let dest_file = state.active_download_dest.clone();
                state.download_done_banner = None;
                state.download_error = None;
                state.download_fallback_note =
                    Some(i18n::t(Key::AnalysisLogsFtpFallbackNote).to_string());
                if let (Some(id), Some(dest)) = (log_id, dest_file) {
                    start_classic_log_download(state, session, id, log_size, dest);
                } else {
                    state.active_download_id = None;
                    state.download_fallback_note = None;
                    state.download_error = Some(i18n::analysis_download_error(
                        &i18n::analysis_log_ftp_error(&err, lang),
                        lang,
                    ));
                }
            }
            Err(err) => {
                state.active_download_id = None;
                state.active_download_dest = None;
                state.download_fallback_note = None;
                state.download_error = Some(i18n::analysis_download_error(
                    &i18n::analysis_log_ftp_error(&err, lang),
                    lang,
                ));
            }
        }
    }

    // Process background DataFlash (.bin) parse responses
    let bin_done = if let Some(rx) = &state.bin_rx {
        match rx.try_recv() {
            Ok(res) => Some(res),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err(
                i18n::analysis_bin_file_read_err("thread closed", i18n::current_lang()),
            )),
        }
    } else {
        None
    };
    if let Some(res) = bin_done {
        state.bin_loading_name = None;
        state.bin_rx = None;
        match res {
            Ok((path, log)) => {
                apply_parsed_df_log(state, path, log);
            }
            Err(err) => {
                state.bin_error = Some(err);
            }
        }
    }

    // Record plot samples every ~200 ms if connected and not paused
    if !state.plot_paused
        && snapshot.status == SessionStatus::Connected
        && state.last_plot_sample.elapsed().as_millis() >= 200
    {
        state.last_plot_sample = Instant::now();
        let sample = PlotSample {
            time: Instant::now(),
            alt: PlotField::Alt.extract_value(snapshot),
            speed: PlotField::Speed.extract_value(snapshot),
            climb: PlotField::Climb.extract_value(snapshot),
            roll: PlotField::Roll.extract_value(snapshot),
            pitch: PlotField::Pitch.extract_value(snapshot),
            battery: PlotField::Battery.extract_value(snapshot),
            loss: PlotField::Loss.extract_value(snapshot),
        };
        state.plot_samples.push_back(sample);

        // Keep last 60 seconds of samples (max ~300 entries at 5 Hz)
        let cutoff = Instant::now() - std::time::Duration::from_secs(60);
        while let Some(front) = state.plot_samples.front() {
            if front.time < cutoff {
                state.plot_samples.pop_front();
            } else {
                break;
            }
        }
    }

    // Dismiss copy toast after 2.5 seconds
    if let Some((_, at)) = state.copy_toast
        && at.elapsed().as_secs_f32() > 2.5
    {
        state.copy_toast = None;
    }

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

        // 1. Page Header & Tab Bar
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(i18n::t(Key::AnalysisTitle))
                        .font(theme::font_page_title())
                        .color(colors.fg),
                );
                ui.label(
                    RichText::new(i18n::t(Key::AnalysisSubtitle))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            });

            if let Some((msg, _)) = &state.copy_toast {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    shared::status_badge(ui, colors, BadgeTone::Ok, msg);
                });
            }
        });

        let tabs = [
            (AnalysisTab::Inspector, i18n::t(Key::AnalysisTabInspector)),
            (AnalysisTab::Plot, i18n::t(Key::AnalysisTabPlot)),
            (AnalysisTab::LogCharts, i18n::t(Key::AnalysisTabLogCharts)),
            (AnalysisTab::Replay, i18n::t(Key::AnalysisTabReplay)),
            (AnalysisTab::Logs, i18n::t(Key::AnalysisTabLogs)),
            (AnalysisTab::Files, i18n::t(Key::AnalysisTabFiles)),
            (AnalysisTab::Logbook, i18n::t(Key::AnalysisTabLogbook)),
        ];
        shared::tab_bar(ui, colors, &mut state.active_tab, &tabs);

        ui.add_space(2.0);

        // 2. Tab Contents
        match state.active_tab {
            AnalysisTab::Inspector => {
                render_inspector_tab(ui, state, session, snapshot, colors);
            }
            AnalysisTab::Plot => {
                render_plot_tab(ui, state, snapshot, settings, colors);
            }
            AnalysisTab::LogCharts => {
                render_log_charts_tab(ui, state, colors);
            }
            AnalysisTab::Replay => {
                render_replay_tab(ui, &mut state.replay, map_state, settings, colors);
            }
            AnalysisTab::Logs => {
                render_logs_tab(ui, state, session, snapshot, colors);
            }
            AnalysisTab::Files => {
                super::files::render_files_tab(ui, &mut state.files, session, snapshot, colors);
            }
            AnalysisTab::Logbook => {
                super::logbook::render_logbook_tab(
                    ui,
                    &mut state.logbook,
                    plugin_manager,
                    settings,
                    colors,
                );
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Tab 1: MAVLink Inspector (Master / Detail)
// ---------------------------------------------------------------------------

fn sample_inspector_rates(state: &mut AnalysisPageState, stats: &[MessageRateStat]) {
    let should_tick = state.last_rate_sample.elapsed().as_millis() >= 250;
    if should_tick {
        state.last_rate_sample = Instant::now();
    }
    for s in stats {
        let hist = state.rate_history.entry(s.message_id).or_default();
        if hist.is_empty() || should_tick {
            if hist.len() >= SPARKLINE_MAX_SAMPLES {
                hist.pop_front();
            }
            hist.push_back(s.rate_hz);
        }
    }
}

fn render_inspector_tab(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let stats = session.inspector_stats();
    sample_inspector_rates(state, &stats);

    let filtered_stats = sort_and_filter_inspector(
        &stats,
        &state.inspector_filter,
        state.inspector_sort,
        state.inspector_sort_asc,
    );

    let avail_h = non_neg(ui.available_height());
    let avail_w = non_neg(ui.available_width());
    let left_w = INSPECTOR_LIST_WIDTH.min((avail_w - 300.0).max(260.0));

    ui.horizontal(|ui| {
        ui.set_height(avail_h);
        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);

        // Left master list (~340 px)
        ui.allocate_ui_with_layout(vec2(left_w, avail_h), Layout::top_down(Align::Min), |ui| {
            ui.set_width(left_w);
            ui.set_height(avail_h);

            shared::card_frame(colors).show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.set_height(non_neg(ui.available_height()));

                // Search box on top
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 0))
                    .show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.set_height(30.0);
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                            ui.label(
                                RichText::new(icons::SEARCH)
                                    .size(13.0)
                                    .color(colors.fg_muted),
                            );
                            let sw = non_neg(ui.available_width() - 22.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut state.inspector_filter)
                                    .frame(false)
                                    .desired_width(sw)
                                    .hint_text(
                                        RichText::new(i18n::t(Key::AnalysisSearchPlaceholder))
                                            .font(theme::font_body())
                                            .color(colors.fg_muted),
                                    )
                                    .vertical_align(Align::Center),
                            );
                            if !state.inspector_filter.is_empty() {
                                let clear_btn = egui::Button::new(
                                    RichText::new(icons::CLOSE)
                                        .size(11.0)
                                        .color(colors.fg_muted),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .min_size(vec2(18.0, 18.0));
                                if ui
                                    .add(clear_btn)
                                    .on_hover_text(i18n::t(Key::AnalysisClearSearch))
                                    .clicked()
                                {
                                    state.inspector_filter.clear();
                                }
                            }
                        });
                    });

                ui.add_space(6.0);

                // Count + sort by Name / Hz
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::analysis_msg_count(filtered_stats.len(), stats.len()))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                        render_sort_chip(
                            ui,
                            colors,
                            "Hz",
                            InspectorSort::Hz,
                            &mut state.inspector_sort,
                            &mut state.inspector_sort_asc,
                        );
                        render_sort_chip(
                            ui,
                            colors,
                            i18n::t(Key::AnalysisSortName),
                            InspectorSort::Name,
                            &mut state.inspector_sort,
                            &mut state.inspector_sort_asc,
                        );
                    });
                });

                ui.add_space(4.0);
                ui.separator();

                if stats.is_empty() {
                    let msg = if snapshot.status != SessionStatus::Connected {
                        i18n::t(Key::AnalysisInspectorDisconnected)
                    } else {
                        i18n::t(Key::AnalysisInspectorEmpty)
                    };
                    shared::empty_state(ui, colors, Some(icons::ANALYSIS), msg, None, None);
                    return;
                }

                if filtered_stats.is_empty() {
                    shared::empty_state(
                        ui,
                        colors,
                        Some(icons::SEARCH),
                        i18n::t(Key::AnalysisInspectorNoMatch),
                        None,
                        None,
                    );
                    return;
                }

                egui::ScrollArea::vertical()
                    .id_salt("inspector_master_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                        for s in &filtered_stats {
                            let is_selected = state.selected_msg_id == Some(s.message_id);
                            let samples: Vec<f32> = state
                                .rate_history
                                .get(&s.message_id)
                                .map(|q| q.iter().copied().collect())
                                .unwrap_or_default();

                            if inspector_list_row(ui, colors, s, &samples, is_selected).clicked() {
                                state.selected_msg_id = Some(s.message_id);
                            }
                        }
                    });
            });
        });

        // Right detail pane
        let right_w = non_neg(ui.available_width());
        ui.allocate_ui_with_layout(vec2(right_w, avail_h), Layout::top_down(Align::Min), |ui| {
            ui.set_width(right_w);
            ui.set_height(avail_h);

            shared::card_frame(colors).show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.set_height(non_neg(ui.available_height()));

                let selected_msg = state
                    .selected_msg_id
                    .and_then(|id| stats.iter().find(|s| s.message_id == id));

                let Some(msg) = selected_msg else {
                    shared::empty_state(
                        ui,
                        colors,
                        Some(icons::ANALYSIS),
                        i18n::t(Key::AnalysisInspectorSelectPrompt),
                        None,
                        None,
                    );
                    return;
                };

                render_inspector_detail(ui, state, msg, colors);
            });
        });
    });
}

fn render_sort_chip(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    target: InspectorSort,
    current_sort: &mut InspectorSort,
    ascending: &mut bool,
) {
    let active = *current_sort == target;
    let arrow = if active {
        if *ascending {
            icons::CARET_UP
        } else {
            icons::CARET_DOWN
        }
    } else {
        ""
    };
    let text = if arrow.is_empty() {
        label.to_string()
    } else {
        format!("{label} {arrow}")
    };
    let btn = egui::Button::new(
        RichText::new(text)
            .font(FontId::new(
                11.5,
                if active {
                    theme::semibold()
                } else {
                    egui::FontFamily::Proportional
                },
            ))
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
    .corner_radius(CornerRadius::same(4))
    .min_size(vec2(0.0, 22.0));

    if ui
        .add(btn)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        if active {
            *ascending = !*ascending;
        } else {
            *current_sort = target;
            *ascending = matches!(target, InspectorSort::Name);
        }
    }
}

fn inspector_list_row(
    ui: &mut Ui,
    colors: &ThemeColors,
    stat: &MessageRateStat,
    samples: &[f32],
    selected: bool,
) -> egui::Response {
    let w = non_neg(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(vec2(w, INSPECTOR_ROW_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        if selected {
            ui.painter().rect(
                rect,
                CornerRadius::same(6),
                colors.surface2,
                Stroke::new(1.0_f32, colors.border),
                egui::StrokeKind::Inside,
            );
            let bar = Rect::from_min_size(
                Pos2::new(rect.min.x + 1.0, rect.min.y + 6.0),
                vec2(3.0, rect.height() - 12.0),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(1), colors.accent);
        } else if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), colors.surface_hover);
        }

        let is_stale = stat.last_received_ms_ago > STALE_THRESHOLD_MS;
        let name_col = if is_stale { colors.fg_muted } else { colors.fg };
        let hz_col = if is_stale || stat.rate_hz <= 0.0 {
            colors.fg_muted
        } else {
            colors.fg
        };
        let spark_col = if is_stale {
            colors.fg_muted.gamma_multiply(0.55)
        } else if selected {
            colors.accent
        } else {
            colors.info
        };

        let spark_w = 46.0_f32;
        let spark_h = 18.0_f32;
        let spark_rect = Rect::from_min_size(
            Pos2::new(rect.max.x - 8.0 - spark_w, rect.center().y - spark_h * 0.5),
            vec2(spark_w, spark_h),
        );
        shared::paint_sparkline(ui.painter(), spark_rect, samples, spark_col);

        let hz_text = format!("{:.1} Hz", stat.rate_hz);
        let hz_galley =
            ui.painter()
                .layout_no_wrap(hz_text, FontId::new(11.5, theme::mono()), hz_col);
        let hz_x = spark_rect.min.x - 8.0 - hz_galley.size().x;
        let hz_pos = Pos2::new(hz_x, rect.center().y - hz_galley.size().y * 0.5);
        ui.painter().galley(hz_pos, hz_galley, hz_col);

        let name_text = if stat.name.is_empty() {
            format!("MSG_{}", stat.message_id)
        } else {
            stat.name.clone()
        };
        let id_text = format!("#{}", stat.message_id);
        let id_galley =
            ui.painter()
                .layout_no_wrap(id_text, FontId::new(11.5, theme::mono()), colors.fg_muted);

        let left_start = rect.min.x + 10.0;
        let max_left_w = non_neg(hz_x - left_start - 8.0);
        let max_name_w = non_neg(max_left_w - id_galley.size().x - 6.0);
        let name_galley =
            ui.painter()
                .layout(name_text, theme::font_body_semibold(), name_col, max_name_w);

        let name_pos = Pos2::new(left_start, rect.center().y - name_galley.size().y * 0.5);
        let id_x = (left_start + name_galley.size().x + 6.0).min(hz_x - id_galley.size().x - 6.0);
        let id_pos = Pos2::new(id_x, rect.center().y - id_galley.size().y * 0.5);

        let clip = Rect::from_min_size(
            Pos2::new(left_start, rect.min.y),
            vec2(max_left_w, rect.height()),
        );
        ui.painter()
            .with_clip_rect(clip)
            .galley(name_pos, name_galley, name_col);
        if id_x >= left_start + 20.0 {
            ui.painter()
                .with_clip_rect(clip)
                .galley(id_pos, id_galley, colors.fg_muted);
        }
    }

    response
}

fn render_inspector_detail(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    msg: &MessageRateStat,
    colors: &ThemeColors,
) {
    let is_stale = msg.last_received_ms_ago > STALE_THRESHOLD_MS;
    let display_name = if msg.name.is_empty() {
        format!("MSG_{}", msg.message_id)
    } else {
        msg.name.clone()
    };

    // Header row
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        ui.label(
            RichText::new(&display_name)
                .font(FontId::new(16.0, theme::semibold()))
                .color(if is_stale { colors.fg_muted } else { colors.fg }),
        );
        ui.label(
            RichText::new(format!("ID {}", msg.message_id))
                .font(FontId::new(11.5, theme::mono()))
                .color(colors.fg_muted),
        );
        if is_stale {
            shared::status_badge(
                ui,
                colors,
                BadgeTone::Muted,
                i18n::t(Key::AnalysisSilentBadge),
            );
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            if shared::ghost_close_button(ui, colors).clicked() {
                state.selected_msg_id = None;
            }
            if !msg.last_json.trim().is_empty()
                && shared::secondary_button(
                    ui,
                    colors,
                    format!("{} {}", icons::COPY, i18n::t(Key::MessagesCopy)),
                )
                .clicked()
            {
                let copy_text = match serde_json::from_str::<serde_json::Value>(&msg.last_json) {
                    Ok(v) => {
                        serde_json::to_string_pretty(&v).unwrap_or_else(|_| msg.last_json.clone())
                    }
                    Err(_) => msg.last_json.clone(),
                };
                ui.ctx().copy_text(copy_text);
                state.copy_toast = Some((
                    i18n::analysis_copied_to_clipboard(&display_name),
                    Instant::now(),
                ));
            }
        });
    });

    ui.add_space(6.0);

    // Counters strip
    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(24.0, 0.0);
                detail_counter(
                    ui,
                    colors,
                    i18n::t(Key::AnalysisRateLabel),
                    &format!("{:.1} Hz", msg.rate_hz),
                    if is_stale { colors.fg_muted } else { colors.fg },
                );
                detail_counter(
                    ui,
                    colors,
                    i18n::t(Key::AnalysisTotalLabel),
                    &msg.count.to_string(),
                    colors.fg,
                );
                detail_counter(
                    ui,
                    colors,
                    i18n::t(Key::AnalysisLastReceivedLabel),
                    &format_age(msg.last_received_ms_ago),
                    if is_stale { colors.fg_muted } else { colors.fg },
                );
            });
        });

    ui.add_space(8.0);

    let fields = parse_inspector_fields(&msg.last_json);
    let samples: Vec<f32> = state
        .rate_history
        .get(&msg.message_id)
        .map(|q| q.iter().copied().collect())
        .unwrap_or_default();

    // Rate sparkline (large when no decoded fields exist, compact when field table follows)
    let spark_height = if fields.is_empty() { 96.0 } else { 44.0 };
    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::t(Key::AnalysisRateHistoryTitle))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let peak = samples
                        .iter()
                        .copied()
                        .filter(|v| v.is_finite())
                        .fold(0.0_f32, f32::max);
                    ui.label(
                        RichText::new(i18n::analysis_peak_hz(peak))
                            .font(FontId::new(11.5, theme::mono()))
                            .color(colors.fg_muted),
                    );
                });
            });
            ui.add_space(4.0);
            let w = non_neg(ui.available_width());
            let (spark_rect, _) = ui.allocate_exact_size(vec2(w, spark_height), Sense::hover());
            let spark_col = if is_stale {
                colors.fg_muted.gamma_multiply(0.6)
            } else {
                colors.info
            };
            shared::paint_sparkline(ui.painter(), spark_rect, &samples, spark_col);
        });

    ui.add_space(8.0);

    if fields.is_empty() {
        shared::empty_state(
            ui,
            colors,
            None,
            i18n::t(Key::AnalysisNoDecodedFields),
            None,
            None,
        );
        return;
    }

    ui.label(
        RichText::new(i18n::t(Key::AnalysisLatestFieldsTitle))
            .font(theme::font_meta())
            .color(colors.fg_muted),
    );
    ui.add_space(4.0);

    egui::ScrollArea::vertical()
        .id_salt("inspector_fields_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let avail_w = non_neg(ui.available_width());
            let key_w = (avail_w * 0.36).clamp(120.0, 220.0);
            let val_w = non_neg(avail_w - key_w - 12.0);

            for (idx, (field_name, field_val)) in fields.iter().enumerate() {
                let row_res = ui.allocate_ui_with_layout(
                    vec2(avail_w, 28.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let row_rect = ui.max_rect();
                        if idx % 2 == 1 {
                            ui.painter().rect_filled(
                                row_rect,
                                CornerRadius::same(4),
                                colors.surface2.gamma_multiply(0.45),
                            );
                        }
                        ui.add_space(6.0);
                        ui.allocate_ui_with_layout(
                            vec2(key_w, 28.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(field_name)
                                            .font(theme::font_body())
                                            .color(colors.fg_muted),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            vec2(val_w, 28.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(field_val)
                                            .font(theme::font_value_small())
                                            .color(colors.fg),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(field_val);
                            },
                        );
                    },
                );
                let _ = row_res;
            }
        });
}

fn detail_counter(ui: &mut Ui, colors: &ThemeColors, label: &str, value: &str, val_color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        ui.label(
            RichText::new(label)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
        ui.label(
            RichText::new(value)
                .font(FontId::new(14.0, theme::mono()))
                .color(val_color),
        );
    });
}

fn format_age(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        format!("{:.1} s", ms as f64 / 1_000.0)
    } else {
        i18n::analysis_age_min(ms / 60_000)
    }
}

// ---------------------------------------------------------------------------
// Tab 2: Live Plot
// ---------------------------------------------------------------------------

fn render_plot_tab(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    colors: &ThemeColors,
) {
    // Controls in one toolbar row
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

        for &field in &PlotField::ALL {
            let is_selected = state.plot_fields.contains(&field);
            let btn_color = if is_selected {
                field.color(colors)
            } else {
                colors.fg_muted
            };
            let btn_stroke = if is_selected {
                Stroke::new(1.5_f32, field.color(colors))
            } else {
                Stroke::new(1.0_f32, colors.border)
            };

            let tip = match field {
                PlotField::Alt => i18n::analysis_alt_with_unit(settings.alt_unit.as_str()),
                PlotField::Speed => {
                    i18n::analysis_groundspeed_with_unit(settings.speed_unit.as_str())
                }
                _ => field.label().to_string(),
            };

            let btn = egui::Button::new(
                RichText::new(field.short_label())
                    .font(if is_selected {
                        theme::font_body_semibold()
                    } else {
                        theme::font_meta()
                    })
                    .color(btn_color),
            )
            .fill(if is_selected {
                colors.surface2
            } else {
                Color32::TRANSPARENT
            })
            .stroke(btn_stroke)
            .corner_radius(CornerRadius::same(255))
            .min_size(vec2(0.0, 28.0));

            if ui
                .add(btn)
                .on_hover_text(i18n::analysis_plot_series_tip(&tip))
                .clicked()
            {
                if is_selected {
                    if state.plot_fields.len() > 1 {
                        state.plot_fields.retain(|&f| f != field);
                    }
                } else if state.plot_fields.len() < 4 {
                    state.plot_fields.push(field);
                }
            }
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

            if shared::secondary_button(ui, colors, i18n::t(Key::AnalysisPlotClear)).clicked() {
                state.plot_samples.clear();
            }

            let pause_label = if state.plot_paused {
                format!("{} {}", icons::PLAY, i18n::t(Key::AnalysisPlotResume))
            } else {
                format!("{} {}", icons::PAUSE, i18n::t(Key::AnalysisPlotPause))
            };
            if shared::secondary_button(ui, colors, pause_label).clicked() {
                state.plot_paused = !state.plot_paused;
            }
        });
    });

    ui.add_space(6.0);

    // Content inside card_frame
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.set_height(non_neg(ui.available_height()));

        if state.plot_samples.is_empty() {
            if state.plot_paused {
                if let Some(resp) = shared::empty_state(
                    ui,
                    colors,
                    Some(icons::ANALYSIS),
                    i18n::t(Key::AnalysisPlotPausedEmpty),
                    None,
                    Some(i18n::t(Key::AnalysisPlotResume)),
                ) && resp.clicked()
                {
                    state.plot_paused = false;
                }
            } else if snapshot.status != SessionStatus::Connected {
                shared::empty_state(
                    ui,
                    colors,
                    Some(icons::DISCONNECT),
                    i18n::t(Key::AnalysisPlotDisconnectedEmpty),
                    None,
                    None,
                );
            } else {
                shared::empty_state(
                    ui,
                    colors,
                    Some(icons::ANALYSIS),
                    i18n::t(Key::AnalysisPlotWaitingEmpty),
                    None,
                    None,
                );
            }
            return;
        }

        let now = Instant::now();
        let plot = Plot::new("analysis_live_plot")
            .legend(Legend::default())
            .x_axis_label(i18n::t(Key::AnalysisPlotXAxis))
            .show_x(true)
            .show_y(true)
            .include_y(0.0)
            .auto_bounds([true, true]);

        plot.show(ui, |plot_ui| {
            for &field in &state.plot_fields {
                let mut pts = Vec::with_capacity(state.plot_samples.len());
                for sample in &state.plot_samples {
                    let t_offset = -(now.saturating_duration_since(sample.time).as_secs_f64());
                    let val_opt = match field {
                        PlotField::Alt => sample.alt.map(|v| match settings.alt_unit {
                            lunar_app::settings::AltUnit::Meters => v,
                            lunar_app::settings::AltUnit::Feet => v * 3.28084,
                        }),
                        PlotField::Speed => sample.speed.map(|v| match settings.speed_unit {
                            lunar_app::settings::SpeedUnit::MetersPerSecond => v,
                            lunar_app::settings::SpeedUnit::KilometersPerHour => v * 3.6,
                        }),
                        PlotField::Climb => sample.climb,
                        PlotField::Roll => sample.roll,
                        PlotField::Pitch => sample.pitch,
                        PlotField::Battery => sample.battery,
                        PlotField::Loss => sample.loss,
                    };

                    if let Some(v) = val_opt {
                        pts.push([t_offset, v]);
                    }
                }

                let label = match field {
                    PlotField::Alt => i18n::analysis_alt_with_unit(settings.alt_unit.as_str()),
                    PlotField::Speed => {
                        i18n::analysis_speed_with_unit(settings.speed_unit.as_str())
                    }
                    _ => field.label().to_string(),
                };

                let line = Line::new(label, PlotPoints::new(pts))
                    .color(field.color(colors))
                    .width(2.0_f32);
                plot_ui.line(line);
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Tab 3: DataFlash (.bin) Log Charts
// ---------------------------------------------------------------------------

fn refresh_bin_files(state: &mut AnalysisPageState) {
    state.bin_files_scanned = true;
    state.bin_files.clear();

    let Ok(entries) = std::fs::read_dir(&state.dest_folder) else {
        return;
    };

    let mut found: Vec<(String, PathBuf, SystemTime)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_bin = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("bin"));
        if !is_bin {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        found.push((name, path, modified));
    }

    found.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.0.cmp(&a.0)));
    state.bin_files = found.into_iter().map(|(n, p, _)| (n, p)).collect();
}

fn start_loading_bin_file(state: &mut AnalysisPageState, ctx: &egui::Context, path: PathBuf) {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());

    state.bin_loading_name = Some(file_name);
    state.bin_error = None;

    let (tx, rx) = std::sync::mpsc::channel();
    state.bin_rx = Some(rx);

    let ctx_clone = ctx.clone();
    let is_en = i18n::current_lang() == i18n::Lang::En;
    let lang = i18n::current_lang();

    std::thread::spawn(move || {
        let res = lunar_core::lang::with_language(is_en, || {
            let bytes = std::fs::read(&path).map_err(|e| {
                let desc = lunar_core::lang::describe_io_error(&e);
                i18n::analysis_bin_file_read_err(&desc, lang)
            })?;
            let log = DfLog::parse(&bytes).map_err(|e| e.to_string())?;
            Ok((path, log))
        });
        let _ = tx.send(res);
        ctx_clone.request_repaint();
    });
}

fn compute_df_summary(log: &DfLog) -> DfLogSummary {
    let mut max_vibe: Option<f64> = None;
    for field in ["VibeX", "VibeY", "VibeZ"] {
        if let Some(s) = log.series("VIBE", field, None) {
            for v in s.v {
                if v.is_finite() {
                    max_vibe = Some(match max_vibe {
                        Some(cur) => cur.max(v),
                        None => v,
                    });
                }
            }
        }
    }

    let mut min_batt_volt: Option<f64> = None;
    if let Some(s) = log.series("BAT", "Volt", None) {
        for v in s.v {
            if v.is_finite() {
                min_batt_volt = Some(match min_batt_volt {
                    Some(cur) => cur.min(v),
                    None => v,
                });
            }
        }
    }

    DfLogSummary {
        duration_s: log.duration_s(),
        total_messages: log.total_messages(),
        max_vibe,
        min_batt_volt,
        err_count: log.message_count("ERR"),
    }
}

fn apply_parsed_df_log(state: &mut AnalysisPageState, path: PathBuf, log: DfLog) {
    state.bin_summary = compute_df_summary(&log);
    state.bin_msg_names = log
        .message_names()
        .into_iter()
        .filter(|name| log.has_time(name) && !log.fields(name).is_empty())
        .collect();
    state.bin_cached_modes = log
        .mode_changes()
        .into_iter()
        .map(|(t, num, name)| {
            let label = if name.is_empty() {
                format!("#{num}")
            } else {
                name
            };
            (t, label)
        })
        .collect();
    state.bin_cached_texts = log.messages_text();
    state.bin_cached_events = events_from_dataflash(&log);
    state.bin_pending_x_center = None;

    state.bin_selected.clear();
    state.bin_cached_series.clear();
    state.bin_expanded.clear();
    state.bin_msg_instance.clear();
    state.bin_loaded_path = Some(path);
    state.bin_log = Some(log);
    state.bin_error = None;
    state.bin_reset_bounds = true;
    state.bin_files_scanned = false;

    // Start with a useful chart instead of an empty plot: the first preset the log supports.
    if let Some(log) = &state.bin_log {
        let first = [
            BinPreset::Altitude,
            BinPreset::Vibration,
            BinPreset::Battery,
            BinPreset::Attitude,
        ]
        .into_iter()
        .map(|p| resolve_preset_selections(log, &state.bin_msg_instance, p))
        .find(|sel| !sel.is_empty());
        if let Some(sel) = first {
            state.bin_selected = sel;
            rebuild_bin_series_cache(state);
        }
    }
}

fn plot_slot_color(colors: &ThemeColors, slot: usize) -> Color32 {
    match slot % 6 {
        0 => colors.plot_alt,
        1 => colors.plot_speed,
        2 => colors.plot_climb,
        3 => colors.plot_pitch,
        4 => colors.plot_battery,
        _ => colors.plot_loss,
    }
}

fn next_free_color_slot(selected: &[BinSeriesSelection]) -> usize {
    for slot in 0..6 {
        if !selected.iter().any(|s| s.color_slot == slot) {
            return slot;
        }
    }
    selected.len() % 6
}

fn rebuild_bin_series_cache(state: &mut AnalysisPageState) {
    state.bin_cached_series.clear();
    let Some(log) = &state.bin_log else {
        return;
    };

    for sel in &state.bin_selected {
        let Some(series) = log.series(&sel.msg, &sel.field, sel.instance) else {
            continue;
        };
        let multi_inst = log.instances(&sel.msg).len() > 1;
        let label = match sel.instance {
            Some(i) if multi_inst => format!("{}[{}].{}", sel.msg, i, sel.field),
            _ => format!("{}.{}", sel.msg, sel.field),
        };
        let points: Vec<[f64; 2]> = series
            .t_s
            .into_iter()
            .zip(series.v)
            .filter(|(t, v)| t.is_finite() && v.is_finite())
            .map(|(t, v)| [t, v])
            .collect();
        let is_vibe =
            sel.msg == "VIBE" && matches!(sel.field.as_str(), "VibeX" | "VibeY" | "VibeZ");
        state.bin_cached_series.push(CachedBinSeries {
            label,
            color_slot: sel.color_slot,
            points,
            is_vibe,
        });
    }
}

fn preset_pairs(log: &DfLog, preset: BinPreset) -> Vec<(&'static str, &'static str)> {
    match preset {
        BinPreset::Vibration => vec![("VIBE", "VibeX"), ("VIBE", "VibeY"), ("VIBE", "VibeZ")],
        BinPreset::Battery => vec![("BAT", "Volt"), ("BAT", "Curr")],
        BinPreset::Gps => vec![("GPS", "NSats"), ("GPS", "HDop")],
        BinPreset::Ekf => {
            let msg = if log.message_count("XKF4") > 0 {
                "XKF4"
            } else {
                "NKF4"
            };
            vec![(msg, "SV"), (msg, "SP"), (msg, "SH"), (msg, "SM")]
        }
        BinPreset::Altitude => vec![("CTUN", "Alt"), ("CTUN", "DAlt"), ("BARO", "Alt")],
        BinPreset::Attitude => vec![
            ("ATT", "Roll"),
            ("ATT", "DesRoll"),
            ("ATT", "Pitch"),
            ("ATT", "DesPitch"),
        ],
    }
}

fn resolve_preset_selections(
    log: &DfLog,
    msg_instances: &HashMap<String, u8>,
    preset: BinPreset,
) -> Vec<BinSeriesSelection> {
    let mut out = Vec::new();
    for (msg, field) in preset_pairs(log, preset) {
        if out.len() >= 6 {
            break;
        }
        if !log.has_time(msg) || !log.fields(msg).iter().any(|f| f == field) {
            continue;
        }
        let insts = log.instances(msg);
        let instance = if insts.is_empty() {
            None
        } else {
            Some(
                msg_instances
                    .get(msg)
                    .copied()
                    .filter(|i| insts.contains(i))
                    .unwrap_or(insts[0]),
            )
        };
        let color_slot = out.len();
        out.push(BinSeriesSelection {
            msg: msg.to_string(),
            field: field.to_string(),
            instance,
            color_slot,
        });
    }
    out
}

fn is_preset_active(state: &AnalysisPageState, preset: BinPreset) -> bool {
    let Some(log) = &state.bin_log else {
        return false;
    };
    let resolved = resolve_preset_selections(log, &state.bin_msg_instance, preset);
    if resolved.is_empty() || resolved.len() != state.bin_selected.len() {
        return false;
    }
    resolved.iter().all(|r| {
        state
            .bin_selected
            .iter()
            .any(|s| s.msg == r.msg && s.field == r.field && s.instance == r.instance)
    })
}

fn format_duration_mm_ss(secs: f64) -> String {
    let total = if secs.is_finite() && secs >= 0.0 {
        secs.round() as u64
    } else {
        0
    };
    let m = total / 60;
    let s = total % 60;
    format!("{m:02}:{s:02}")
}

fn format_msg_time(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "00:00.0".to_string();
    }
    let m = (secs / 60.0).floor() as u64;
    let s = secs - (m as f64) * 60.0;
    format!("{m:02}:{s:04.1}")
}

fn nearest_point_y(points: &[[f64; 2]], target_x: f64) -> Option<f64> {
    if points.is_empty() {
        return None;
    }
    let idx = points.partition_point(|p| p[0] < target_x);
    let best = match (
        idx.checked_sub(1).and_then(|i| points.get(i)),
        points.get(idx),
    ) {
        (Some(a), Some(b)) => {
            if (target_x - a[0]).abs() <= (b[0] - target_x).abs() {
                a
            } else {
                b
            }
        }
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    Some(best[1])
}

fn active_mode_at(modes: &[(f64, String)], t: f64) -> Option<&str> {
    let idx = modes.partition_point(|(mt, _)| *mt <= t);
    idx.checked_sub(1)
        .and_then(|i| modes.get(i))
        .map(|(_, name)| name.as_str())
}

fn render_log_charts_tab(ui: &mut Ui, state: &mut AnalysisPageState, colors: &ThemeColors) {
    if !state.bin_files_scanned {
        refresh_bin_files(state);
    }

    if state.bin_loading_name.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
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
                i18n::t(Key::AnalysisBinOpenBtn)
            ),
        )
        .clicked()
            && let Some(path) = crate::widgets::file_dialog::pick_file_in(
                i18n::t(Key::AnalysisBinOpenBtn),
                &[(i18n::t(Key::AnalysisBinFileFilter), &["bin", "BIN"])],
                Some(&state.dest_folder),
            )
        {
            start_loading_bin_file(state, ui.ctx(), path);
        }

        let current_name = state
            .bin_loaded_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| i18n::t(Key::AnalysisBinRecentPlaceholder).to_string());

        let combo_w = 210.0_f32.min((ui.available_width() * 0.30).max(140.0));
        let mut pick_from_dropdown: Option<PathBuf> = None;
        ui.scope(|ui| {
            let style = ui.style_mut();
            style.visuals.widgets.inactive.bg_fill = colors.surface2;
            style.visuals.widgets.inactive.weak_bg_fill = colors.surface2;
            style.visuals.widgets.hovered.bg_fill = colors.surface_hover;
            style.visuals.widgets.hovered.weak_bg_fill = colors.surface_hover;
            style.spacing.button_padding = vec2(10.0, 6.0);

            egui::ComboBox::from_id_salt("df_bin_recent_combo")
                .width(combo_w)
                .selected_text(RichText::new(&current_name).font(theme::font_body()).color(
                    if state.bin_loaded_path.is_some() {
                        colors.fg
                    } else {
                        colors.fg_muted
                    },
                ))
                .show_ui(ui, |ui| {
                    ui.set_min_width(220.0);
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    if state.bin_files.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(i18n::t(Key::AnalysisBinNoSavedFiles))
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        );
                        ui.add_space(4.0);
                    } else {
                        for (name, path) in &state.bin_files {
                            let is_cur = state.bin_loaded_path.as_ref() == Some(path);
                            if shared::popup_menu_item(ui, colors, name, is_cur).clicked() {
                                pick_from_dropdown = Some(path.clone());
                                ui.close();
                            }
                        }
                    }
                });
        });
        if let Some(path) = pick_from_dropdown {
            start_loading_bin_file(state, ui.ctx(), path);
        }

        if shared::icon_button(ui, colors, icons::REFRESH)
            .on_hover_text(i18n::t(Key::AnalysisBinRefreshTooltip))
            .clicked()
        {
            refresh_bin_files(state);
        }

        if let Some(loading_name) = &state.bin_loading_name {
            ui.add_space(4.0);
            ui.add(egui::Spinner::new().size(16.0).color(colors.moon));
            ui.label(
                RichText::new(i18n::analysis_bin_parsing(loading_name))
                    .font(theme::font_meta())
                    .color(colors.moon),
            );
        } else if let Some(path) = &state.bin_loaded_path {
            let fname = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string_lossy().to_string());
            ui.label(
                RichText::new(fname)
                    .font(FontId::new(11.5, theme::mono()))
                    .color(colors.fg_muted),
            );
        }
    });

    if let Some(err) = &state.bin_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    ui.add_space(6.0);

    if state.bin_log.is_none() {
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.set_height(non_neg(ui.available_height()));

            if let Some(loading_name) = &state.bin_loading_name {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.add(egui::Spinner::new().size(28.0).color(colors.moon));
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(i18n::analysis_bin_parsing(loading_name))
                            .font(theme::font_body_semibold())
                            .color(colors.fg),
                    );
                });
            } else if let Some(resp) = shared::empty_state(
                ui,
                colors,
                Some(icons::ANALYSIS),
                i18n::t(Key::AnalysisBinEmptyTitle),
                Some(i18n::t(Key::AnalysisBinEmptyDesc)),
                Some(i18n::t(Key::AnalysisBinOpenBtn)),
            ) && resp.clicked()
                && let Some(path) = crate::widgets::file_dialog::pick_file_in(
                    i18n::t(Key::AnalysisBinOpenBtn),
                    &[(i18n::t(Key::AnalysisBinFileFilter), &["bin", "BIN"])],
                    Some(&state.dest_folder),
                )
            {
                start_loading_bin_file(state, ui.ctx(), path);
            }
        });
        return;
    }

    // 2. Main Split: Left sidebar (~260 px) + Right Plot & Summary
    let avail_h = non_neg(ui.available_height());
    let avail_w = non_neg(ui.available_width());
    let left_w = 260.0_f32.min((avail_w - 320.0).max(210.0));

    ui.horizontal(|ui| {
        ui.set_height(avail_h);
        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);

        // Left column: Presets + Search + Expandable Message/Field List
        ui.allocate_ui_with_layout(vec2(left_w, avail_h), Layout::top_down(Align::Min), |ui| {
            ui.set_width(left_w);
            ui.set_height(avail_h);
            render_bin_sidebar(ui, state, colors);
        });

        // Right column: Summary Strip + Plot + optional Messages panel
        let right_w = non_neg(ui.available_width());
        ui.allocate_ui_with_layout(vec2(right_w, avail_h), Layout::top_down(Align::Min), |ui| {
            ui.set_width(right_w);
            ui.set_height(avail_h);
            render_bin_chart_area(ui, state, colors);
        });
    });
}

fn render_bin_sidebar(ui: &mut Ui, state: &mut AnalysisPageState, colors: &ThemeColors) {
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.set_height(non_neg(ui.available_height()));

        // Presets (chips above the list)
        let mut clicked_preset: Option<BinPreset> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for preset in BinPreset::ALL {
                let active = is_preset_active(state, preset);
                let fg = if active { colors.moon } else { colors.fg };
                let fill = if active {
                    colors.moon_soft
                } else {
                    colors.surface2
                };
                let stroke = if active {
                    Stroke::new(1.0_f32, colors.moon)
                } else {
                    Stroke::NONE
                };
                let chip = egui::Button::new(
                    RichText::new(preset.label())
                        .font(if active {
                            theme::font_body_semibold()
                        } else {
                            theme::font_meta()
                        })
                        .color(fg),
                )
                .fill(fill)
                .stroke(stroke)
                .corner_radius(CornerRadius::same(4))
                .min_size(vec2(0.0, 24.0));

                if ui
                    .add(chip)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    clicked_preset = Some(preset);
                }
            }
        });

        if let Some(preset) = clicked_preset
            && let Some(log) = &state.bin_log
        {
            state.bin_selected = resolve_preset_selections(log, &state.bin_msg_instance, preset);
            for sel in &state.bin_selected {
                state.bin_expanded.insert(sel.msg.clone());
            }
            rebuild_bin_series_cache(state);
            state.bin_reset_bounds = true;
        }

        ui.add_space(6.0);

        // Search box
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.set_height(28.0);
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    ui.label(
                        RichText::new(icons::SEARCH)
                            .size(13.0)
                            .color(colors.fg_muted),
                    );
                    let sw = non_neg(ui.available_width() - 22.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut state.bin_search)
                            .frame(false)
                            .desired_width(sw)
                            .hint_text(
                                RichText::new(i18n::t(Key::AnalysisBinSearchPlaceholder))
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            )
                            .vertical_align(Align::Center),
                    );
                    if !state.bin_search.is_empty() {
                        let clear_btn = egui::Button::new(
                            RichText::new(icons::CLOSE)
                                .size(11.0)
                                .color(colors.fg_muted),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(vec2(18.0, 18.0));
                        if ui
                            .add(clear_btn)
                            .on_hover_text(i18n::t(Key::AnalysisClearSearch))
                            .clicked()
                        {
                            state.bin_search.clear();
                        }
                    }
                });
            });

        ui.add_space(4.0);

        // Active series count + clear
        let mut clear_all = false;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(i18n::analysis_bin_selected_count(state.bin_selected.len()))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
            if !state.bin_selected.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let clr = egui::Button::new(
                        RichText::new(i18n::t(Key::AnalysisBinClearSeries))
                            .font(theme::font_meta())
                            .color(colors.info),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .min_size(vec2(0.0, 20.0));
                    if ui
                        .add(clr)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        clear_all = true;
                    }
                });
            }
        });
        if clear_all {
            state.bin_selected.clear();
            rebuild_bin_series_cache(state);
        }

        ui.add_space(2.0);
        ui.separator();

        // Scrollable message + field tree
        let q = state.bin_search.trim().to_ascii_lowercase();
        let Some(log) = &state.bin_log else {
            return;
        };

        let matching_msgs: Vec<String> = state
            .bin_msg_names
            .iter()
            .filter(|name| {
                if q.is_empty() {
                    return true;
                }
                if name.to_ascii_lowercase().contains(&q) {
                    return true;
                }
                log.fields(name)
                    .iter()
                    .any(|f| f.to_ascii_lowercase().contains(&q))
            })
            .cloned()
            .collect();

        if matching_msgs.is_empty() {
            shared::empty_state(
                ui,
                colors,
                Some(icons::SEARCH),
                i18n::t(Key::AnalysisBinNoMatchingMsgs),
                None,
                None,
            );
            return;
        }

        let mut selection_dirty = false;
        let mut pending_toggle: Option<(String, String, Option<u8>, bool)> = None;
        let mut pending_instance_change: Option<(String, u8)> = None;
        let events_reserve_h = if state.bin_events_expanded {
            190.0_f32.min(non_neg(ui.available_height() * 0.48))
        } else {
            34.0
        };
        let tree_max_h = non_neg(ui.available_height() - events_reserve_h - 6.0);

        egui::ScrollArea::vertical()
            .id_salt("df_bin_msg_list_scroll")
            .max_height(tree_max_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);

                for msg_name in &matching_msgs {
                    let is_expanded = state.bin_expanded.contains(msg_name) || !q.is_empty();
                    let selected_in_msg = state
                        .bin_selected
                        .iter()
                        .filter(|s| &s.msg == msg_name)
                        .count();

                    let row_w = non_neg(ui.available_width());
                    let (row_rect, row_resp) =
                        ui.allocate_exact_size(vec2(row_w, 26.0), Sense::click());
                    let row_resp = row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);

                    if ui.is_rect_visible(row_rect) {
                        if row_resp.hovered() || selected_in_msg > 0 {
                            ui.painter().rect_filled(
                                row_rect,
                                CornerRadius::same(4),
                                if row_resp.hovered() {
                                    colors.surface_hover
                                } else {
                                    colors.surface2.gamma_multiply(0.5)
                                },
                            );
                        }
                        let caret = if is_expanded {
                            icons::CARET_DOWN
                        } else {
                            icons::CARET_RIGHT
                        };
                        ui.painter().text(
                            Pos2::new(row_rect.min.x + 8.0, row_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            caret,
                            FontId::new(11.0, egui::FontFamily::Proportional),
                            colors.fg_muted,
                        );
                        ui.painter().text(
                            Pos2::new(row_rect.min.x + 24.0, row_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            msg_name,
                            theme::font_body_semibold(),
                            colors.fg,
                        );
                        let count_txt = if selected_in_msg > 0 {
                            format!("{selected_in_msg} · {}", log.message_count(msg_name))
                        } else {
                            format!("{}", log.message_count(msg_name))
                        };
                        ui.painter().text(
                            Pos2::new(row_rect.max.x - 8.0, row_rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            count_txt,
                            FontId::new(11.0, theme::mono()),
                            if selected_in_msg > 0 {
                                colors.moon
                            } else {
                                colors.fg_muted
                            },
                        );
                    }

                    if row_resp.clicked() {
                        if state.bin_expanded.contains(msg_name) {
                            state.bin_expanded.remove(msg_name);
                        } else {
                            state.bin_expanded.insert(msg_name.clone());
                        }
                    }

                    if is_expanded {
                        let instances = log.instances(msg_name);
                        let active_inst = if instances.is_empty() {
                            None
                        } else {
                            Some(
                                state
                                    .bin_msg_instance
                                    .get(msg_name)
                                    .copied()
                                    .filter(|i| instances.contains(i))
                                    .unwrap_or(instances[0]),
                            )
                        };

                        ui.indent(format!("df_msg_indent_{msg_name}"), |ui| {
                            if instances.len() > 1 {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                                    ui.label(
                                        RichText::new(i18n::t(Key::AnalysisBinInstanceLabel))
                                            .font(theme::font_meta())
                                            .color(colors.fg_muted),
                                    );
                                    for &inst in &instances {
                                        let is_cur = active_inst == Some(inst);
                                        let chip = egui::Button::new(
                                            RichText::new(format!("{inst}"))
                                                .font(FontId::new(11.0, theme::mono()))
                                                .color(if is_cur {
                                                    colors.moon
                                                } else {
                                                    colors.fg_muted
                                                }),
                                        )
                                        .fill(if is_cur {
                                            colors.moon_soft
                                        } else {
                                            colors.surface2
                                        })
                                        .stroke(if is_cur {
                                            Stroke::new(1.0_f32, colors.moon)
                                        } else {
                                            Stroke::NONE
                                        })
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(24.0, 20.0));
                                        if ui
                                            .add(chip)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            pending_instance_change =
                                                Some((msg_name.clone(), inst));
                                        }
                                    }
                                });
                            }

                            let fields = log.fields(msg_name);
                            let name_matches =
                                q.is_empty() || msg_name.to_ascii_lowercase().contains(&q);
                            for field in fields {
                                if !name_matches && !field.to_ascii_lowercase().contains(&q) {
                                    continue;
                                }
                                let existing_slot = state
                                    .bin_selected
                                    .iter()
                                    .find(|s| {
                                        &s.msg == msg_name
                                            && s.field == field
                                            && s.instance == active_inst
                                    })
                                    .map(|s| s.color_slot);

                                let mut checked = existing_slot.is_some();
                                let can_add = checked || state.bin_selected.len() < 6;

                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                    let cb_resp = ui.add_enabled(
                                        can_add,
                                        egui::Checkbox::new(
                                            &mut checked,
                                            RichText::new(&field).font(theme::font_body()).color(
                                                if can_add { colors.fg } else { colors.fg_muted },
                                            ),
                                        ),
                                    );
                                    if !can_add {
                                        cb_resp.on_disabled_hover_text(i18n::t(
                                            Key::AnalysisBinMaxSeriesTooltip,
                                        ));
                                    } else if cb_resp.changed() {
                                        pending_toggle = Some((
                                            msg_name.clone(),
                                            field.clone(),
                                            active_inst,
                                            checked,
                                        ));
                                    }
                                    if let Some(slot) = existing_slot {
                                        let (dot_rect, _) =
                                            ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                        if ui.is_rect_visible(dot_rect) {
                                            ui.painter().circle_filled(
                                                dot_rect.center(),
                                                4.0,
                                                plot_slot_color(colors, slot),
                                            );
                                        }
                                    }
                                });
                            }
                        });
                    }
                }
            });

        if let Some((msg, inst)) = pending_instance_change {
            state.bin_msg_instance.insert(msg.clone(), inst);
            for sel in &mut state.bin_selected {
                if sel.msg == msg {
                    sel.instance = Some(inst);
                    selection_dirty = true;
                }
            }
        }

        if let Some((msg, field, inst, add)) = pending_toggle {
            if add {
                if state.bin_selected.len() < 6
                    && !state
                        .bin_selected
                        .iter()
                        .any(|s| s.msg == msg && s.field == field && s.instance == inst)
                {
                    let slot = next_free_color_slot(&state.bin_selected);
                    state.bin_selected.push(BinSeriesSelection {
                        msg,
                        field,
                        instance: inst,
                        color_slot: slot,
                    });
                    selection_dirty = true;
                }
            } else {
                let before = state.bin_selected.len();
                state
                    .bin_selected
                    .retain(|s| !(s.msg == msg && s.field == field && s.instance == inst));
                if state.bin_selected.len() != before {
                    selection_dirty = true;
                }
            }
        }

        if selection_dirty {
            rebuild_bin_series_cache(state);
        }

        // Collapsible detected events section at the bottom of the sidebar
        ui.add_space(4.0);
        ui.separator();
        let caret = if state.bin_events_expanded {
            icons::CARET_DOWN
        } else {
            icons::CARET_RIGHT
        };
        let ev_header_resp = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.label(RichText::new(caret).size(11.0).color(colors.fg_muted));
                ui.label(
                    RichText::new(format!(
                        "{} ({})",
                        i18n::t(Key::EventsTitle),
                        state.bin_cached_events.len()
                    ))
                    .font(theme::font_card_title())
                    .color(colors.fg_muted),
                );
            })
            .response
            .interact(Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if ev_header_resp.clicked() {
            state.bin_events_expanded = !state.bin_events_expanded;
        }

        if state.bin_events_expanded {
            if state.bin_cached_events.is_empty() {
                ui.label(
                    RichText::new(i18n::t(Key::EventsEmpty))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
            } else {
                let summary = event_count_summary(&state.bin_cached_events);
                if !summary.is_empty() {
                    ui.label(
                        RichText::new(summary)
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                }
                let ev_scroll_h = non_neg(ui.available_height());
                egui::ScrollArea::vertical()
                    .id_salt("df_bin_events_scroll")
                    .max_height(ev_scroll_h.max(60.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                        for ev in &state.bin_cached_events {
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
                                    format_duration_mm_ss(ev.t_s),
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
                                state.bin_pending_x_center = Some(ev.t_s);
                            }
                            let hover_txt = if ev.detail.is_empty() {
                                format!("{} · {name}", format_duration_mm_ss(ev.t_s))
                            } else {
                                format!(
                                    "{} · {name} — {}",
                                    format_duration_mm_ss(ev.t_s),
                                    ev.detail
                                )
                            };
                            row_resp.on_hover_text(hover_txt);
                        }
                    });
            }
        }
    });
}

fn summary_item(ui: &mut Ui, colors: &ThemeColors, label: &str, value: &str, val_col: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        ui.label(
            RichText::new(format!("{label}:"))
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
        ui.label(
            RichText::new(value)
                .font(FontId::new(12.5, theme::mono()))
                .color(val_col),
        );
    });
}

fn render_bin_chart_area(ui: &mut Ui, state: &mut AnalysisPageState, colors: &ThemeColors) {
    // 1. Summary Strip + Messages Toggle
    Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.horizontal(|ui| {
                let right_toggle_w = 240.0_f32;
                let left_max_w = non_neg(ui.available_width() - right_toggle_w);

                ui.allocate_ui_with_layout(
                    vec2(left_max_w, 24.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(12.0, 2.0);

                            summary_item(
                                ui,
                                colors,
                                i18n::t(Key::AnalysisBinSummaryDuration),
                                &format_duration_mm_ss(state.bin_summary.duration_s),
                                colors.fg,
                            );
                            summary_item(
                                ui,
                                colors,
                                i18n::t(Key::AnalysisBinSummaryMessages),
                                &state.bin_summary.total_messages.to_string(),
                                colors.fg,
                            );
                            if let Some(mv) = state.bin_summary.max_vibe {
                                let col = if mv >= 60.0 {
                                    colors.danger
                                } else if mv >= 30.0 {
                                    colors.warn
                                } else {
                                    colors.ok
                                };
                                summary_item(
                                    ui,
                                    colors,
                                    i18n::t(Key::AnalysisBinSummaryMaxVibe),
                                    &format!("{mv:.1} m/s²"),
                                    col,
                                );
                            }
                            if let Some(vb) = state.bin_summary.min_batt_volt {
                                summary_item(
                                    ui,
                                    colors,
                                    i18n::t(Key::AnalysisBinSummaryMinVolt),
                                    &format!("{vb:.2} V"),
                                    colors.fg,
                                );
                            }
                            summary_item(
                                ui,
                                colors,
                                i18n::t(Key::AnalysisBinSummaryErrs),
                                &state.bin_summary.err_count.to_string(),
                                if state.bin_summary.err_count > 0 {
                                    colors.danger
                                } else {
                                    colors.fg
                                },
                            );
                        });
                    },
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let msg_count = state.bin_cached_texts.len();
                    let active = state.bin_show_messages;
                    let toggle_label = format!(
                        "{} {} ({msg_count})",
                        icons::FILE_TEXT,
                        i18n::t(Key::AnalysisBinMessagesToggle)
                    );
                    let btn = egui::Button::new(
                        RichText::new(toggle_label)
                            .font(if active {
                                theme::font_body_semibold()
                            } else {
                                theme::font_meta()
                            })
                            .color(if active { colors.moon } else { colors.fg }),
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
                    .min_size(vec2(0.0, 24.0));

                    if ui
                        .add(btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        state.bin_show_messages = !state.bin_show_messages;
                    }

                    ui.add_space(6.0);

                    let ev_count = state
                        .bin_cached_events
                        .iter()
                        .filter(|e| e.kind != FlightEventKind::ModeChange)
                        .count();
                    let ev_active = state.bin_show_events;
                    let ev_label = format!("{} ({ev_count})", i18n::t(Key::EventsTitle));
                    let ev_btn = egui::Button::new(
                        RichText::new(ev_label)
                            .font(if ev_active {
                                theme::font_body_semibold()
                            } else {
                                theme::font_meta()
                            })
                            .color(if ev_active { colors.moon } else { colors.fg }),
                    )
                    .fill(if ev_active {
                        colors.moon_soft
                    } else {
                        colors.surface2
                    })
                    .stroke(if ev_active {
                        Stroke::new(1.0_f32, colors.moon)
                    } else {
                        Stroke::NONE
                    })
                    .corner_radius(CornerRadius::same(6))
                    .min_size(vec2(0.0, 24.0));
                    if ui
                        .add(ev_btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        state.bin_show_events = !state.bin_show_events;
                    }
                });
            });
        });

    ui.add_space(6.0);

    let total_rem_h = non_neg(ui.available_height());
    let messages_h = if state.bin_show_messages {
        (total_rem_h * 0.34).clamp(110.0, 180.0)
    } else {
        0.0
    };
    let plot_h = if state.bin_show_messages {
        non_neg(total_rem_h - messages_h - 6.0)
    } else {
        total_rem_h
    };

    // 2. Plot Card
    ui.allocate_ui_with_layout(
        vec2(non_neg(ui.available_width()), plot_h),
        Layout::top_down(Align::Min),
        |ui| {
            ui.set_height(plot_h);
            shared::card_frame(colors).show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.set_height(non_neg(ui.available_height()));

                if state.bin_cached_series.is_empty() {
                    shared::empty_state(
                        ui,
                        colors,
                        Some(icons::ANALYSIS),
                        i18n::t(Key::AnalysisBinSelectSeriesHint),
                        None,
                        None,
                    );
                    return;
                }

                // Fixed-height hover readout strip above the plot (never shifts plot height)
                if let Some(tx) = state.bin_hover_x
                    && tx.is_finite()
                {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(10.0, 2.0);
                        let time_txt = format_msg_time(tx);
                        let mode_suffix = active_mode_at(&state.bin_cached_modes, tx)
                            .map(|m| format!(" · {m}"))
                            .unwrap_or_default();
                        ui.label(
                            RichText::new(format!("t = {time_txt} ({tx:.2} s){mode_suffix}"))
                                .font(FontId::new(11.5, theme::mono()))
                                .color(colors.moon),
                        );

                        for series in &state.bin_cached_series {
                            if let Some(y) = nearest_point_y(&series.points, tx) {
                                ui.label(
                                    RichText::new(format!("{}: {y:.3}", series.label))
                                        .font(FontId::new(11.5, theme::mono()))
                                        .color(plot_slot_color(colors, series.color_slot)),
                                );
                            }
                        }
                    });
                    ui.add_space(2.0);
                }

                let mut plot = Plot::new("analysis_bin_plot")
                    .legend(Legend::default())
                    .x_axis_label(i18n::t(Key::AnalysisBinXAxis))
                    .show_x(true)
                    .show_y(true)
                    .auto_bounds([true, true]);

                if state.bin_reset_bounds {
                    plot = plot.reset();
                    state.bin_reset_bounds = false;
                }

                let show_vibe_guides = state.bin_cached_series.iter().any(|s| s.is_vibe);
                let pending_center = state.bin_pending_x_center.take();
                let mut next_hover_x: Option<f64> = None;

                plot.show(ui, |plot_ui| {
                    if let Some(cx) = pending_center
                        && cx.is_finite()
                    {
                        plot_ui.set_plot_bounds_x((cx - 15.0)..=(cx + 15.0));
                    }
                    if plot_ui.response().hovered() {
                        next_hover_x = plot_ui.pointer_coordinate().map(|p| p.x);
                    }

                    for series in &state.bin_cached_series {
                        let line = Line::new(&series.label, PlotPoints::new(series.points.clone()))
                            .color(plot_slot_color(colors, series.color_slot))
                            .width(1.8_f32);
                        plot_ui.line(line);
                    }

                    if show_vibe_guides {
                        plot_ui.hline(
                            HLine::new(i18n::analysis_bin_vibe_limit(30.0), 30.0)
                                .color(colors.warn)
                                .style(LineStyle::dashed_dense())
                                .width(1.2_f32),
                        );
                        plot_ui.hline(
                            HLine::new(i18n::analysis_bin_vibe_limit(60.0), 60.0)
                                .color(colors.danger)
                                .style(LineStyle::dashed_dense())
                                .width(1.2_f32),
                        );
                    }

                    // Label height comes from the data, not from `plot_bounds()`: auto-bounds
                    // include the text items, so placing them relative to the current bounds
                    // made the y-range grow every frame (it ran away to ~1e11).
                    let (data_min, data_max) = state
                        .bin_cached_series
                        .iter()
                        .flat_map(|s| s.points.iter().map(|p| p[1]))
                        .filter(|y| y.is_finite())
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| {
                            (lo.min(y), hi.max(y))
                        });
                    let data_max = if show_vibe_guides {
                        data_max.max(60.0)
                    } else {
                        data_max
                    };
                    let span_y = (data_max - data_min).abs().max(1.0);
                    let label_y = data_max + span_y * 0.06;

                    // Skip labels that would overlap the previous one (or repeat its mode).
                    let x_max = state
                        .bin_cached_series
                        .iter()
                        .filter_map(|s| s.points.last().map(|p| p[0]))
                        .fold(0.0_f64, f64::max);
                    let min_gap = (x_max * 0.025).max(1.0);
                    let mut last_label: Option<(f64, &str)> = None;

                    for (t, mode_name) in &state.bin_cached_modes {
                        plot_ui.vline(
                            VLine::new("", *t)
                                .color(colors.moon.gamma_multiply(0.55))
                                .style(LineStyle::dashed_dense())
                                .width(1.1_f32),
                        );
                        let crowded = last_label
                            .is_some_and(|(lt, ln)| *t - lt < min_gap || ln == mode_name.as_str());
                        if label_y.is_finite() && !crowded {
                            last_label = Some((*t, mode_name.as_str()));
                            plot_ui.text(
                                PlotText::new(
                                    "",
                                    PlotPoint::new(*t, label_y),
                                    RichText::new(mode_name)
                                        .font(FontId::new(11.0, theme::semibold()))
                                        .color(colors.moon),
                                )
                                .anchor(Align2::LEFT_TOP),
                            );
                        }
                    }

                    // Non-mode event vertical markers (mode changes already have labelled lines above)
                    if state.bin_show_events {
                        for ev in &state.bin_cached_events {
                            if ev.kind == FlightEventKind::ModeChange {
                                continue;
                            }
                            plot_ui.vline(
                                VLine::new("", ev.t_s)
                                    .color(event_color(ev.kind, colors).gamma_multiply(0.65))
                                    .style(LineStyle::dashed_dense())
                                    .width(1.0_f32),
                            );
                        }
                    }
                });

                state.bin_hover_x = next_hover_x;
            });
        },
    );

    // 3. Messages panel under the plot
    if state.bin_show_messages {
        ui.add_space(6.0);
        ui.allocate_ui_with_layout(
            vec2(non_neg(ui.available_width()), messages_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_height(messages_h);
                shared::card_frame(colors).show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    ui.set_height(non_neg(ui.available_height()));

                    ui.label(
                        RichText::new(i18n::analysis_bin_messages_header(
                            state.bin_cached_texts.len(),
                        ))
                        .font(theme::font_card_title())
                        .color(colors.fg_muted),
                    );
                    ui.add_space(4.0);

                    if state.bin_cached_texts.is_empty() {
                        ui.label(
                            RichText::new(i18n::t(Key::AnalysisBinNoMessagesText))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        return;
                    }

                    egui::ScrollArea::vertical()
                        .id_salt("df_bin_messages_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                            for (t_s, text) in &state.bin_cached_texts {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                    ui.label(
                                        RichText::new(format_msg_time(*t_s))
                                            .font(FontId::new(11.5, theme::mono()))
                                            .color(colors.fg_muted),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(text)
                                                .font(theme::font_body())
                                                .color(colors.fg),
                                        )
                                        .wrap(),
                                    );
                                });
                            }
                        });
                });
            },
        );
    }
}

// ---------------------------------------------------------------------------
// Tab 4: DataFlash Log Download
// ---------------------------------------------------------------------------

fn start_classic_log_download(
    state: &mut AnalysisPageState,
    session: &Session,
    log_id: u16,
    log_size: u32,
    dest_file: PathBuf,
) {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    state.download_rx = Some(rx);
    let lang = i18n::current_lang();

    if let Some(rt) = session.rt_handle() {
        let log_client = session.log_client();
        rt.spawn(async move {
            let res = if let Some(c) = log_client {
                c.start_download(log_id, log_size, dest_file)
                    .await
                    .map_err(|e| i18n::analysis_download_error(&e.to_string(), lang))
            } else {
                Err(i18n::t_for(Key::FlyNoVehicleConnected, lang).to_string())
            };
            let _ = tx.send(res);
        });
    } else {
        state.active_download_id = None;
        state.active_download_dest = None;
        state.download_fallback_note = None;
        state.download_rx = None;
        state.download_error = Some(i18n::t(Key::AnalysisRuntimeUnavailable).to_string());
    }
}

fn trigger_logs_fetch(state: &mut AnalysisPageState, session: &Session) {
    state.logs_fetching = true;
    state.logs_error = None;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    state.logs_rx = Some(rx);
    let lang = i18n::current_lang();

    if let Some(rt) = session.rt_handle() {
        let log_client = session.log_client();
        rt.spawn(async move {
            let res = if let Some(c) = log_client {
                c.list_logs()
                    .await
                    .map_err(|e| i18n::analysis_log_list_error(&e.to_string(), lang))
            } else {
                Err(i18n::t_for(Key::FlyNoVehicleConnected, lang).to_string())
            };
            let _ = tx.send(res);
        });
    } else {
        state.logs_fetching = false;
        state.logs_error = Some(i18n::t(Key::AnalysisRuntimeUnavailable).to_string());
    }
}

fn render_logs_tab(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let is_connected = snapshot.status == SessionStatus::Connected;

    // Controls in one toolbar row
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

        let btn_label = if state.logs_fetching {
            i18n::t(Key::AnalysisLogsListing)
        } else {
            i18n::t(Key::AnalysisLogsFetchBtn)
        };
        let fetch_clicked = if is_connected && !state.logs_fetching {
            shared::primary_button(ui, colors, btn_label).clicked()
        } else {
            ui.add_enabled(
                false,
                egui::Button::new(
                    RichText::new(btn_label)
                        .font(theme::font_body_semibold())
                        .color(colors.fg_muted.gamma_multiply(0.55)),
                )
                .fill(colors.surface2.gamma_multiply(0.60))
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(6))
                .min_size(vec2(0.0, 32.0)),
            )
            .clicked()
        };

        if fetch_clicked {
            trigger_logs_fetch(state, session);
        }

        ui.label(
            RichText::new(i18n::t(Key::AnalysisLogsSaveFolder))
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
        let folder_str = state.dest_folder.to_string_lossy().to_string();
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 0))
            .show(ui, |ui| {
                ui.set_height(32.0);
                ui.horizontal_centered(|ui| {
                    let mut display_path = folder_str;
                    ui.add(
                        egui::TextEdit::singleline(&mut display_path)
                            .frame(false)
                            .desired_width(210.0)
                            .interactive(false)
                            .vertical_align(Align::Center),
                    );
                });
            });

        if shared::secondary_button(ui, colors, i18n::t(Key::AnalysisLogsPickFolder)).clicked()
            && let Some(folder) = crate::widgets::file_dialog::pick_folder_in(
                i18n::t(Key::AnalysisLogsPickFolder),
                Some(&state.dest_folder),
            )
        {
            state.dest_folder = folder;
            state.bin_files_scanned = false;
        }
    });

    if let Some(err) = &state.logs_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    if state.ftp_download_rx.is_some() {
        ui.add_space(6.0);
        let ftp_prog = session.ftp_progress();
        let log_id = state.active_download_id.unwrap_or(0);
        let pct = ftp_prog.as_ref().and_then(|p| p.pct()).unwrap_or(0.0);
        let recv_kb = ftp_prog.as_ref().map(|p| p.done_bytes / 1024).unwrap_or(0);
        let total_bytes = ftp_prog.as_ref().and_then(|p| p.total_bytes).or_else(|| {
            (state.active_download_expected_size > 0)
                .then(|| u64::from(state.active_download_expected_size))
        });

        shared::card_frame(colors).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::analysis_log_downloading(log_id, pct))
                        .font(theme::font_body_semibold())
                        .color(colors.accent),
                );

                let size_text = match total_bytes {
                    Some(total) => format!("({recv_kb} KB / {} KB)", total / 1024),
                    None => format!("({recv_kb} KB)"),
                };
                ui.label(
                    RichText::new(size_text)
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if shared::danger_button(ui, colors, i18n::t(Key::AnalysisLogsCancelDownload))
                        .clicked()
                        && let Some(cancel) = &state.active_ftp_cancel
                    {
                        cancel.cancel();
                    }
                });
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    shared::status_badge(
                        ui,
                        colors,
                        BadgeTone::Info,
                        i18n::t(Key::AnalysisLogsMethodFtp),
                    );
                    let bar_w = non_neg(ui.available_width() - 8.0);
                    ui.add(
                        egui::ProgressBar::new((pct / 100.0).clamp(0.0, 1.0))
                            .desired_width(bar_w)
                            .show_percentage(),
                    );
                });
            });
        });
    } else if let Some(prog) = session.logs_progress() {
        ui.add_space(6.0);
        shared::card_frame(colors).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::analysis_log_downloading(prog.id, prog.pct))
                        .font(theme::font_body_semibold())
                        .color(colors.accent),
                );

                let recv_kb = prog.received_bytes / 1024;
                let total_kb = prog.total_bytes / 1024;
                ui.label(
                    RichText::new(format!("({recv_kb} KB / {total_kb} KB)"))
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if shared::danger_button(ui, colors, i18n::t(Key::AnalysisLogsCancelDownload))
                        .clicked()
                        && let Some(rt) = session.rt_handle()
                    {
                        let log_client = session.log_client();
                        rt.spawn(async move {
                            if let Some(c) = log_client {
                                c.cancel_download().await;
                            }
                        });
                    }
                });
            });

            if let Some(note) = &state.download_fallback_note {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(note)
                        .font(theme::font_meta())
                        .color(colors.warn),
                );
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    shared::status_badge(
                        ui,
                        colors,
                        BadgeTone::Muted,
                        i18n::t(Key::AnalysisLogsMethodClassic),
                    );
                    let bar_w = non_neg(ui.available_width() - 8.0);
                    ui.add(
                        egui::ProgressBar::new((prog.pct / 100.0).clamp(0.0, 1.0))
                            .desired_width(bar_w)
                            .show_percentage(),
                    );
                });
            });
        });
    } else if let Some(note) = &state.download_fallback_note {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Info, icons::INFO, note);
    }

    if let Some(done) = &state.download_done_banner {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Ok, icons::CHECK, done);
    }

    if let Some(err) = &state.download_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    ui.add_space(6.0);

    // Content inside card_frame
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.set_height(non_neg(ui.available_height()));

        if state.logs.is_empty() {
            if !is_connected {
                shared::empty_state(
                    ui,
                    colors,
                    Some(icons::DISCONNECT),
                    i18n::t(Key::AnalysisLogsDisconnected),
                    None,
                    None,
                );
            } else if state.logs_fetching {
                shared::empty_state(
                    ui,
                    colors,
                    Some(icons::FOLDER),
                    i18n::t(Key::AnalysisLogsFetching),
                    None,
                    None,
                );
            } else if let Some(resp) = shared::empty_state(
                ui,
                colors,
                Some(icons::FOLDER),
                i18n::t(Key::AnalysisLogsEmptyPrompt),
                None,
                Some(i18n::t(Key::AnalysisLogsFetchBtn)),
            ) && resp.clicked()
            {
                trigger_logs_fetch(state, session);
            }
            return;
        }

        let header_font = FontId::new(11.5, theme::semibold());
        let total_rows = state.logs.len();
        let table_rect = ui.available_rect_before_wrap();
        let pointer_pos = ui.ctx().input(|i| i.pointer.hover_pos());

        TableBuilder::new(ui)
            .id_salt("analysis_logs_table")
            .striped(false)
            .auto_shrink([false, false])
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(90.0))
            .column(Column::exact(120.0))
            .column(Column::remainder().at_least(140.0))
            .column(Column::exact(220.0))
            .header(30.0, |mut header| {
                let draw_border = |ui: &mut Ui| {
                    let rect = ui.max_rect();
                    ui.painter().line_segment(
                        [
                            Pos2::new(rect.min.x, rect.max.y),
                            Pos2::new(rect.max.x, rect.max.y),
                        ],
                        Stroke::new(1.0_f32, colors.border),
                    );
                };

                header.col(|ui| {
                    draw_border(ui);
                    ui.label(
                        RichText::new(i18n::t(Key::AnalysisLogsColId))
                            .font(header_font.clone())
                            .color(colors.fg_muted),
                    );
                });
                header.col(|ui| {
                    draw_border(ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(i18n::t(Key::AnalysisLogsColSize))
                                .font(header_font.clone())
                                .color(colors.fg_muted),
                        );
                    });
                });
                header.col(|ui| {
                    draw_border(ui);
                    ui.label(
                        RichText::new(i18n::t(Key::AnalysisLogsColTimestamp))
                            .font(header_font.clone())
                            .color(colors.fg_muted),
                    );
                });
                header.col(|ui| {
                    draw_border(ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::AnalysisLogsColAction))
                                .font(header_font.clone())
                                .color(colors.fg_muted),
                        );
                    });
                });
            })
            .body(|body| {
                body.rows(34.0, total_rows, |mut row| {
                    let Some(log) = state.logs.get(row.index()).cloned() else {
                        return;
                    };
                    let is_downloading = state.active_download_id == Some(log.id);
                    let any_downloading = state.active_download_id.is_some();

                    let paint_hover = |ui: &mut Ui| {
                        let cell_rect = ui.max_rect();
                        if pointer_pos.is_some_and(|p| {
                            p.x >= table_rect.min.x
                                && p.x <= table_rect.max.x
                                && p.y >= cell_rect.min.y
                                && p.y <= cell_rect.max.y
                        }) {
                            ui.painter().rect_filled(
                                cell_rect,
                                CornerRadius::ZERO,
                                colors.surface_hover,
                            );
                        }
                    };

                    row.col(|ui| {
                        paint_hover(ui);
                        ui.label(
                            RichText::new(format!("#{}", log.id))
                                .font(theme::font_value_small())
                                .color(colors.fg),
                        );
                    });

                    row.col(|ui| {
                        paint_hover(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(format_bytes(log.size))
                                    .font(theme::font_value_small())
                                    .color(colors.fg),
                            );
                        });
                    });

                    row.col(|ui| {
                        paint_hover(ui);
                        let time_str = if log.time_utc > 0 {
                            format!("UTC: {}", log.time_utc)
                        } else {
                            "—".to_string()
                        };
                        ui.label(
                            RichText::new(time_str)
                                .font(theme::font_value_small())
                                .color(colors.fg_muted),
                        );
                    });

                    row.col(|ui| {
                        paint_hover(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                            let btn_text = if is_downloading {
                                i18n::t(Key::AnalysisLogsDownloading)
                            } else {
                                i18n::t(Key::AnalysisLogsDownload)
                            };
                            let btn_clicked = if any_downloading {
                                ui.add_enabled(
                                    false,
                                    egui::Button::new(
                                        RichText::new(btn_text)
                                            .font(theme::font_body())
                                            .color(colors.fg_muted.gamma_multiply(0.55)),
                                    )
                                    .fill(colors.surface2.gamma_multiply(0.60))
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(vec2(0.0, 28.0)),
                                )
                                .clicked()
                            } else {
                                shared::secondary_button(ui, colors, btn_text).clicked()
                            };

                            if btn_clicked {
                                state.active_download_id = Some(log.id);
                                state.active_download_expected_size = log.size;
                                let dest_file =
                                    state.dest_folder.join(format!("log_{}.bin", log.id));
                                state.active_download_dest = Some(dest_file.clone());
                                state.download_error = None;
                                state.download_fallback_note = None;
                                state.download_done_banner = None;

                                if session.ftp_available() {
                                    let cancel = FtpCancelToken::new();
                                    state.active_ftp_cancel = Some(cancel.clone());
                                    state.ftp_download_rx = Some(session.spawn_log_download_ftp(
                                        log.id, log.size, dest_file, cancel,
                                    ));
                                } else {
                                    start_classic_log_download(
                                        state, session, log.id, log.size, dest_file,
                                    );
                                }
                            }

                            let downloaded_file =
                                state.dest_folder.join(format!("log_{}.bin", log.id));
                            if !is_downloading
                                && downloaded_file.is_file()
                                && shared::primary_button(
                                    ui,
                                    colors,
                                    format!(
                                        "{} {}",
                                        icons::ANALYSIS,
                                        i18n::t(Key::AnalysisBinOpenInCharts)
                                    ),
                                )
                                .clicked()
                            {
                                start_loading_bin_file(state, ui.ctx(), downloaded_file);
                                state.active_tab = AnalysisTab::LogCharts;
                            }
                        });
                    });
                });
            });
    });
}

fn format_bytes(bytes: u32) -> String {
    format_bytes_u64(u64::from(bytes))
}

fn format_bytes_u64(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stat(id: u32, name: &str, rate_hz: f32) -> MessageRateStat {
        MessageRateStat {
            message_id: id,
            name: name.to_string(),
            count: 10,
            rate_hz,
            last_received_ms_ago: 100,
            last_json: String::new(),
        }
    }

    #[test]
    fn test_parse_inspector_fields_heartbeat() {
        let json = serde_json::json!({
            "message": "HEARTBEAT",
            "id": 0,
            "raw": "HEARTBEAT(\n    HEARTBEAT_DATA {\n        custom_mode: 0,\n        mavtype: MAV_TYPE_QUADROTOR,\n        base_mode: MavModeFlag(\n            SAFETY_ARMED | CUSTOM_MODE_ENABLED,\n        ),\n        mavlink_version: 3,\n    },\n)"
        })
        .to_string();

        let fields = parse_inspector_fields(&json);
        assert_eq!(fields.len(), 4);
        assert_eq!(fields[0], ("custom_mode".to_string(), "0".to_string()));
        assert_eq!(
            fields[1],
            ("mavtype".to_string(), "MAV_TYPE_QUADROTOR".to_string())
        );
        assert_eq!(
            fields[2],
            (
                "base_mode".to_string(),
                "MavModeFlag(SAFETY_ARMED | CUSTOM_MODE_ENABLED)".to_string()
            )
        );
        assert_eq!(fields[3], ("mavlink_version".to_string(), "3".to_string()));
    }

    #[test]
    fn test_parse_inspector_fields_array_and_empty() {
        assert!(parse_inspector_fields("").is_empty());
        assert!(parse_inspector_fields("   ").is_empty());

        let json = serde_json::json!({
            "message": "STATUSTEXT",
            "id": 253,
            "raw": "STATUSTEXT(\n    STATUSTEXT_DATA {\n        severity: MAV_SEVERITY_INFO,\n        text: [\n            65,\n            66,\n        ],\n        id: 0,\n    },\n)"
        })
        .to_string();
        let fields = parse_inspector_fields(&json);
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0].0, "severity");
        assert_eq!(fields[1], ("text".to_string(), "[65, 66]".to_string()));
        assert_eq!(fields[2], ("id".to_string(), "0".to_string()));
    }

    #[test]
    fn test_sort_and_filter_inspector() {
        let stats = vec![
            stat(30, "ATTITUDE", 20.0),
            stat(0, "HEARTBEAT", 1.0),
            stat(74, "VFR_HUD", 10.0),
        ];

        let by_hz = sort_and_filter_inspector(&stats, "", InspectorSort::Hz, false);
        assert_eq!(
            by_hz.iter().map(|s| s.message_id).collect::<Vec<_>>(),
            vec![30, 74, 0]
        );

        let by_name = sort_and_filter_inspector(&stats, "", InspectorSort::Name, true);
        assert_eq!(
            by_name.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            vec!["ATTITUDE", "HEARTBEAT", "VFR_HUD"]
        );

        let filtered = sort_and_filter_inspector(&stats, "74", InspectorSort::Hz, false);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "VFR_HUD");
    }

    #[test]
    fn test_bin_preset_and_summary_helpers() {
        let mut buf = Vec::new();
        let mut fmt = |t: u8, len: u8, name: &str, fstr: &str, cols: &str| {
            let mut m = vec![0u8; 89];
            m[0] = 0xA3;
            m[1] = 0x95;
            m[2] = 128;
            m[3] = t;
            m[4] = len;
            let nb = name.as_bytes();
            m[5..5 + nb.len().min(4)].copy_from_slice(&nb[..nb.len().min(4)]);
            let fb = fstr.as_bytes();
            m[9..9 + fb.len().min(16)].copy_from_slice(&fb[..fb.len().min(16)]);
            let cb = cols.as_bytes();
            m[25..25 + cb.len().min(64)].copy_from_slice(&cb[..cb.len().min(64)]);
            buf.extend_from_slice(&m);
        };
        fmt(129, 24, "VIBE", "QBfff", "TimeUS,IMU,VibeX,VibeY,VibeZ");
        fmt(130, 20, "BAT", "QBff", "TimeUS,Instance,Volt,Curr");
        fmt(131, 20, "NKF4", "QBff", "TimeUS,C,SV,SP");

        // VIBE sample: VibeX=35.0
        buf.extend_from_slice(&[0xA3, 0x95, 129]);
        buf.extend_from_slice(&1_000_000u64.to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(&35.0f32.to_le_bytes());
        buf.extend_from_slice(&5.0f32.to_le_bytes());
        buf.extend_from_slice(&10.0f32.to_le_bytes());

        // BAT sample: Volt=14.5
        buf.extend_from_slice(&[0xA3, 0x95, 130]);
        buf.extend_from_slice(&2_000_000u64.to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(&14.5f32.to_le_bytes());
        buf.extend_from_slice(&12.0f32.to_le_bytes());

        // NKF4 sample (fallback when XKF4 is absent)
        buf.extend_from_slice(&[0xA3, 0x95, 131]);
        buf.extend_from_slice(&3_000_000u64.to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(&0.2f32.to_le_bytes());
        buf.extend_from_slice(&0.1f32.to_le_bytes());

        let log = DfLog::parse(&buf).expect("parse synthetic bin");
        let summary = compute_df_summary(&log);
        assert!((summary.duration_s - 2.0).abs() < 1e-6);
        assert_eq!(summary.total_messages, 3);
        assert_eq!(summary.max_vibe, Some(35.0));
        assert_eq!(summary.min_batt_volt, Some(14.5));
        assert_eq!(summary.err_count, 0);

        let ekf = resolve_preset_selections(&log, &HashMap::new(), BinPreset::Ekf);
        assert_eq!(ekf.len(), 2);
        assert_eq!(ekf[0].msg, "NKF4");
        assert_eq!(ekf[0].field, "SV");
        assert_eq!(ekf[1].field, "SP");

        let att = resolve_preset_selections(&log, &HashMap::new(), BinPreset::Attitude);
        assert!(att.is_empty());
    }
}
