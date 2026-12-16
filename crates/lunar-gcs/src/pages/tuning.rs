//! ArduCopter PID tuning view inside Parameters ("Ayar / Tuning").
//!
//! Parameter reads/writes only — never sends mode changes or other flight commands.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, RichText, Sense, Stroke, Ui,
    vec2,
};
use lunar_app::params::{UiParam, map_param_error};
use lunar_app::session::{
    EventItem, EventSource, Session, SessionSnapshot, SessionStatus, utc_ymdhms_from_unix_secs,
};
use lunar_core::params::{floats_equal, is_protected, metadata};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use crate::i18n::{self, Key};
use crate::icons;
use crate::pages::parameters::format_param_value;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, BadgeTone, ModalResult, ModalSpec, ModalTone, non_neg};

const RATE_AXES: [(&str, Key); 4] = [
    ("P", Key::TuningGainP),
    ("I", Key::TuningGainI),
    ("D", Key::TuningGainD),
    ("FF", Key::TuningGainFf),
];

const YAW_RATE_PARAMS: [(&str, Key); 3] = [
    ("ATC_RAT_YAW_P", Key::TuningGainP),
    ("ATC_RAT_YAW_I", Key::TuningGainI),
    ("ATC_RAT_YAW_D", Key::TuningGainD),
];

const ANGLE_PARAMS: [(&str, Key); 3] = [
    ("ATC_ANG_RLL_P", Key::TuningRollLabel),
    ("ATC_ANG_PIT_P", Key::TuningPitchLabel),
    ("ATC_ANG_YAW_P", Key::TuningYawLabel),
];

const FEEL_PARAMS: [(&str, Key, Option<Key>); 4] = [
    ("ATC_INPUT_TC", Key::TuningParamInputTc, None),
    (
        "ATC_ACCEL_R_MAX",
        Key::TuningParamAccelR,
        Some(Key::TuningUnitCdegS2),
    ),
    (
        "ATC_ACCEL_P_MAX",
        Key::TuningParamAccelP,
        Some(Key::TuningUnitCdegS2),
    ),
    (
        "ATC_ACCEL_Y_MAX",
        Key::TuningParamAccelY,
        Some(Key::TuningUnitCdegS2),
    ),
];

const READONLY_PARAMS: &[&str] = &[
    "MOT_THST_HOVER",
    "INS_GYRO_FILTER",
    "INS_ACCEL_FILTER",
    "ATC_RAT_RLL_FLTD",
    "ATC_RAT_RLL_FLTE",
    "ATC_RAT_RLL_FLTT",
    "ATC_RAT_PIT_FLTD",
    "ATC_RAT_PIT_FLTE",
    "ATC_RAT_PIT_FLTT",
    "ATC_RAT_YAW_FLTD",
    "ATC_RAT_YAW_FLTE",
    "ATC_RAT_YAW_FLTT",
];

const AUTOTUNE_AXIS_BITS: [(u32, Key); 4] = [
    (0, Key::TuningAutoTuneAxisRoll),
    (1, Key::TuningAutoTuneAxisPitch),
    (2, Key::TuningAutoTuneAxisYaw),
    (3, Key::TuningAutoTuneAxisYawD),
];

/// Per-parameter sequential write progress / echo confirmation status.
#[derive(Debug, Clone, PartialEq)]
pub enum TuningWriteStatus {
    Pending,
    Written(f64),
    Error(String),
}

enum TuningWriteUpdate {
    Row {
        name: String,
        status: TuningWriteStatus,
    },
    Finished {
        ok: usize,
        failed: usize,
    },
}

/// On-disk JSON snapshot saved before the first tuning write in a session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TuningBackup {
    pub created_utc: String,
    pub params: BTreeMap<String, f64>,
}

/// Summary entry for the Restore Backup modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TuningBackupEntry {
    pub file_name: String,
    pub path: PathBuf,
    pub created_utc: String,
    pub param_count: usize,
}

/// Persistent UI state for the PID Tuning view.
pub struct TuningPageState {
    pub link_roll_pitch: bool,
    pub baseline_values: HashMap<String, f64>,
    pub drafts: BTreeMap<String, f64>,
    pub draft_text: HashMap<String, String>,
    pub write_status: HashMap<String, TuningWriteStatus>,
    pub is_writing: bool,
    write_rx: Option<UnboundedReceiver<TuningWriteUpdate>>,
    pub show_confirm_dialog: bool,
    pub show_backup_dialog: bool,
    pub cached_backups: Vec<TuningBackupEntry>,
    pub backup_saved_this_session: bool,
    pub status_toast: Option<(String, bool, Instant)>,
    pub last_render_time: Option<f64>,
}

impl Default for TuningPageState {
    fn default() -> Self {
        Self {
            link_roll_pitch: true,
            baseline_values: HashMap::new(),
            drafts: BTreeMap::new(),
            draft_text: HashMap::new(),
            write_status: HashMap::new(),
            is_writing: false,
            write_rx: None,
            show_confirm_dialog: false,
            show_backup_dialog: false,
            cached_backups: Vec::new(),
            backup_saved_this_session: false,
            status_toast: None,
            last_render_time: None,
        }
    }
}

impl TuningPageState {
    pub fn set_toast(&mut self, text: impl Into<String>, is_error: bool) {
        self.status_toast = Some((text.into(), is_error, Instant::now()));
    }
}

/// Returns both Roll and Pitch rate parameter names for a gain suffix (`P`, `I`, `D`, `FF`).
pub fn linked_rate_targets(suffix: &str, value: f64) -> [(String, f64); 2] {
    [
        (format!("ATC_RAT_RLL_{suffix}"), value),
        (format!("ATC_RAT_PIT_{suffix}"), value),
    ]
}

/// Applies a linked Roll/Pitch rate edit to `drafts` and `draft_text`.
/// Only parameters that exist on the vehicle (have `Some` in `rll_vehicle` / `pit_vehicle`) are updated.
pub fn apply_linked_rate_draft(
    suffix: &str,
    new_value: f64,
    rll_vehicle: Option<f64>,
    pit_vehicle: Option<f64>,
    drafts: &mut BTreeMap<String, f64>,
    draft_text: &mut HashMap<String, String>,
    write_status: &mut HashMap<String, TuningWriteStatus>,
) {
    let targets = linked_rate_targets(suffix, new_value);
    let vehicle_vals = [rll_vehicle, pit_vehicle];
    for ((name, val), veh_opt) in targets.into_iter().zip(vehicle_vals) {
        let Some(veh_val) = veh_opt else {
            continue;
        };
        write_status.remove(&name);
        if floats_equal(val, veh_val) {
            drafts.remove(&name);
            draft_text.remove(&name);
        } else {
            drafts.insert(name.clone(), val);
            draft_text.insert(name, format_param_value(val as f32));
        }
    }
}

/// Computes the slider range (±60% around `baseline_value`), clamped to parameter metadata min/max.
pub fn compute_slider_range(param_name: &str, baseline_value: f64) -> (f64, f64) {
    let meta_range = metadata(param_name).and_then(|m| m.range);
    compute_slider_range_with_meta(baseline_value, meta_range)
}

/// Pure helper to compute slider range (±60% around `baseline_value`), clamped to `meta_range`.
pub fn compute_slider_range_with_meta(
    baseline_value: f64,
    meta_range: Option<(f64, f64)>,
) -> (f64, f64) {
    let (mut low, mut high) = if !baseline_value.is_finite() || baseline_value == 0.0 {
        match meta_range {
            Some((m_min, m_max)) if m_max > m_min => {
                let span = (m_max - m_min).min(0.5);
                if m_min >= 0.0 {
                    (m_min, (m_min + span).min(m_max))
                } else if m_max <= 0.0 {
                    ((m_max - span).max(m_min), m_max)
                } else {
                    ((-span * 0.5).max(m_min), (span * 0.5).min(m_max))
                }
            }
            _ => (0.0, 1.0),
        }
    } else if baseline_value > 0.0 {
        (baseline_value * 0.4, baseline_value * 1.6)
    } else {
        (baseline_value * 1.6, baseline_value * 0.4)
    };

    if let Some((meta_min, meta_max)) = meta_range
        && meta_max >= meta_min
    {
        low = low.clamp(meta_min, meta_max);
        high = high.clamp(meta_min, meta_max);
    }

    if high < low { (low, low) } else { (low, high) }
}

/// Returns `true` when `new_val` is more than 2x or less than 0.5x `old_val`.
pub fn is_large_change(old_val: f64, new_val: f64) -> bool {
    if !old_val.is_finite() || !new_val.is_finite() {
        return true;
    }
    if (old_val - new_val).abs() < 1e-9 {
        return false;
    }
    if old_val > 0.0 {
        new_val > old_val * 2.0 || new_val < old_val * 0.5
    } else if old_val < 0.0 {
        new_val < old_val * 2.0 || new_val > old_val * 0.5
    } else {
        false
    }
}

/// Defensive check refusing protected parameters in the Tuning view.
pub fn validate_writable_tuning_param(name: &str) -> Result<(), &'static str> {
    if is_protected(name) {
        Err(i18n::t(Key::TuningProtectedRefused))
    } else {
        Ok(())
    }
}

/// All editable tuning parameter names managed by this screen.
pub fn editable_tuning_param_names() -> Vec<String> {
    let mut names = Vec::with_capacity(20);
    for (suffix, _) in RATE_AXES {
        names.push(format!("ATC_RAT_RLL_{suffix}"));
        names.push(format!("ATC_RAT_PIT_{suffix}"));
    }
    for (name, _) in YAW_RATE_PARAMS {
        names.push(name.to_string());
    }
    for (name, _) in ANGLE_PARAMS {
        names.push(name.to_string());
    }
    for (name, _, _) in FEEL_PARAMS {
        names.push(name.to_string());
    }
    names.push("AUTOTUNE_AXES".to_string());
    names.push("AUTOTUNE_AGGR".to_string());
    names
}

/// Collects the current vehicle values of all tuning parameters present on the vehicle.
pub fn collect_tuning_backup_params(params: &[UiParam]) -> BTreeMap<String, f64> {
    let mut map = BTreeMap::new();
    let mut wanted = editable_tuning_param_names();
    for &ro in READONLY_PARAMS {
        wanted.push(ro.to_string());
    }
    for p in params {
        if wanted.iter().any(|w| w == &p.name) {
            map.insert(p.name.clone(), p.value);
        }
    }
    map
}

/// Canonical directory for tuning backups (`~/.lunaruav/tuning-backups`).
pub fn default_backup_dir() -> PathBuf {
    let home = directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".lunaruav").join("tuning-backups")
}

/// Formats `<UTC YYYY-MM-DD_HH-MM-SS>.json` from `SystemTime`.
pub fn backup_filename_utc(now: SystemTime) -> String {
    let secs = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (year, month, day, hour, min, sec) = utc_ymdhms_from_unix_secs(secs);
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{min:02}-{sec:02}.json")
}

fn format_utc_display(now: SystemTime) -> String {
    let secs = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (year, month, day, hour, min, sec) = utc_ymdhms_from_unix_secs(secs);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{min:02}:{sec:02} UTC")
}

/// Saves a tuning parameter backup JSON file into `dir`.
pub fn save_tuning_backup_to_dir(
    dir: &Path,
    params: &BTreeMap<String, f64>,
    now: SystemTime,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file_name = backup_filename_utc(now);
    let path = dir.join(file_name);
    let backup = TuningBackup {
        created_utc: format_utc_display(now),
        params: params.clone(),
    };
    let json = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Loads a tuning backup JSON file from disk.
pub fn load_tuning_backup(path: &Path) -> Result<TuningBackup, String> {
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&content).map_err(|e| e.to_string())
}

/// Lists saved tuning backup JSON files in `dir`, newest first.
pub fn list_tuning_backups_in_dir(dir: &Path) -> Vec<TuningBackupEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            && let Some(fname) = path.file_name().and_then(|n| n.to_str())
            && let Ok(backup) = load_tuning_backup(&path)
        {
            list.push(TuningBackupEntry {
                file_name: fname.to_string(),
                path,
                created_utc: backup.created_utc,
                param_count: backup.params.len(),
            });
        }
    }
    list.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    list
}

/// Loads backed-up parameter values into `state` as drafts (only editable non-protected params on vehicle).
pub fn apply_backup_as_drafts(
    state: &mut TuningPageState,
    backup: &TuningBackup,
    vehicle_params: &HashMap<String, &UiParam>,
) {
    let editable: Vec<String> = editable_tuning_param_names();
    for (name, &val) in &backup.params {
        if !editable.iter().any(|e| e == name) || is_protected(name) {
            continue;
        }
        let Some(vp) = vehicle_params.get(name.as_str()) else {
            continue;
        };
        state.write_status.remove(name);
        if floats_equal(val, vp.value) {
            state.drafts.remove(name);
            state.draft_text.remove(name);
        } else {
            state.drafts.insert(name.clone(), val);
            state
                .draft_text
                .insert(name.clone(), format_param_value(val as f32));
        }
    }

    // If restored Roll/Pitch rates differ, unlink so the user sees exact values on both axes.
    for (suffix, _) in RATE_AXES {
        let rll_name = format!("ATC_RAT_RLL_{suffix}");
        let pit_name = format!("ATC_RAT_PIT_{suffix}");
        let rll_eff = state
            .drafts
            .get(&rll_name)
            .copied()
            .or_else(|| vehicle_params.get(rll_name.as_str()).map(|p| p.value));
        let pit_eff = state
            .drafts
            .get(&pit_name)
            .copied()
            .or_else(|| vehicle_params.get(pit_name.as_str()).map(|p| p.value));
        if let (Some(r), Some(p)) = (rll_eff, pit_eff)
            && !floats_equal(r, p)
        {
            state.link_roll_pitch = false;
            break;
        }
    }
}

/// Extracts the most recent vehicle STATUSTEXT lines starting with `"AutoTune"`.
pub fn recent_autotune_messages(
    events: &VecDeque<EventItem>,
    max_lines: usize,
) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = events
        .iter()
        .filter(|e| e.source == EventSource::Vehicle && e.text.starts_with("AutoTune"))
        .map(|e| (format_event_hms(e.time), e.text.clone()))
        .collect();
    if lines.len() > max_lines {
        let start = lines.len() - max_lines;
        lines.drain(..start);
    }
    lines
}

fn format_event_hms(time: SystemTime) -> String {
    let secs = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (_, _, _, hour, min, sec) = utc_ymdhms_from_unix_secs(secs);
    format!("{hour:02}:{min:02}:{sec:02}")
}

fn build_param_lookup(params: &[UiParam]) -> HashMap<String, &UiParam> {
    params.iter().map(|p| (p.name.clone(), p)).collect()
}

fn poll_write_updates(state: &mut TuningPageState, ctx: &egui::Context) {
    let mut finished = None;
    if let Some(rx) = &mut state.write_rx {
        while let Ok(update) = rx.try_recv() {
            match update {
                TuningWriteUpdate::Row { name, status } => {
                    if matches!(status, TuningWriteStatus::Written(_)) {
                        state.drafts.remove(&name);
                        state.draft_text.remove(&name);
                    }
                    state.write_status.insert(name, status);
                    ctx.request_repaint();
                }
                TuningWriteUpdate::Finished { ok, failed } => {
                    finished = Some((ok, failed));
                }
            }
        }
    }

    if let Some((ok, failed)) = finished {
        state.is_writing = false;
        state.write_rx = None;
        if failed == 0 {
            state.set_toast(i18n::t(Key::TuningWriteAllOkToast), false);
        } else {
            state.set_toast(i18n::tuning_write_partial_err(ok, failed), true);
        }
    }
}

/// Renders the PID Tuning view inside Parameters.
pub fn render_tuning_page(
    ui: &mut Ui,
    state: &mut TuningPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    poll_write_updates(state, ui.ctx());

    if let Some((_, _, at)) = state.status_toast
        && at.elapsed().as_secs_f32() > 5.0
    {
        state.status_toast = None;
    }

    let now_time = ui.ctx().input(|i| i.time);
    let page_reopened = state
        .last_render_time
        .is_none_or(|prev| now_time - prev > 0.5);
    state.last_render_time = Some(now_time);

    if snapshot.status != SessionStatus::Connected {
        state.baseline_values.clear();
        state.backup_saved_this_session = false;
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.set_height(non_neg(ui.available_height()));
            shared::empty_state(
                ui,
                colors,
                Some(icons::DISCONNECT),
                i18n::t(Key::ParamsEmptyDisconnected),
                None,
                None,
            );
        });
        return;
    }

    if snapshot.params.is_empty() {
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.set_height(non_neg(ui.available_height()));
            shared::empty_state(
                ui,
                colors,
                Some(icons::PARAMS),
                i18n::t(Key::TuningEmptyNoParams),
                None,
                None,
            );
        });
        return;
    }

    if page_reopened && state.drafts.is_empty() && !state.is_writing {
        state.baseline_values.clear();
    }
    for p in &snapshot.params {
        state
            .baseline_values
            .entry(p.name.clone())
            .or_insert(p.value);
    }

    let param_map = build_param_lookup(&snapshot.params);
    let is_armed = snapshot.telemetry.armed == Some(true);

    // Check if any tuning parameters exist at all on this vehicle
    let has_any_tuning_param = editable_tuning_param_names()
        .iter()
        .any(|n| param_map.contains_key(n.as_str()))
        || READONLY_PARAMS.iter().any(|n| param_map.contains_key(*n));

    if !has_any_tuning_param {
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.set_height(non_neg(ui.available_height()));
            shared::empty_state(
                ui,
                colors,
                Some(icons::SLIDERS),
                i18n::t(Key::TuningNoSupportedParams),
                None,
                None,
            );
        });
        return;
    }

    // Bottom sticky action bar
    egui::TopBottomPanel::bottom("tuning_bottom_bar")
        .show_separator_line(false)
        .frame(Frame::NONE.fill(colors.bg).inner_margin(Margin {
            left: 0,
            right: 0,
            top: 8,
            bottom: 0,
        }))
        .show_inside(ui, |ui| {
            render_bottom_bar(ui, state, is_armed, colors);
        });

    // Main scrollable tuning content
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(colors.bg))
        .show_inside(ui, |ui| {
            if is_armed {
                shared::callout(
                    ui,
                    colors,
                    BadgeTone::Warn,
                    icons::WARNING,
                    i18n::t(Key::TuningArmedWarning),
                );
                ui.add_space(8.0);
            }

            egui::ScrollArea::vertical()
                .id_salt("tuning_main_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail_w = non_neg(ui.available_width());
                    if avail_w >= 880.0 {
                        let gap = 12.0;
                        let left_w = ((avail_w - gap) * 0.58).floor();
                        let right_w = non_neg(avail_w - gap - left_w);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing = vec2(gap, 0.0);
                            ui.allocate_ui_with_layout(
                                vec2(left_w, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(left_w);
                                    render_left_column(ui, state, &param_map, colors);
                                },
                            );
                            ui.allocate_ui_with_layout(
                                vec2(right_w, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(right_w);
                                    render_right_column(ui, state, &param_map, snapshot, colors);
                                },
                            );
                        });
                    } else {
                        render_left_column(ui, state, &param_map, colors);
                        render_right_column(ui, state, &param_map, snapshot, colors);
                    }
                });
        });

    if state.show_confirm_dialog {
        render_write_confirm_dialog(ui.ctx(), state, session, snapshot, &param_map, colors);
    }

    if state.show_backup_dialog {
        render_backup_restore_dialog(ui.ctx(), state, &param_map, colors);
    }
}

fn render_left_column(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param_map: &HashMap<String, &UiParam>,
    colors: &ThemeColors,
) {
    render_roll_pitch_card(ui, state, param_map, colors);
    render_yaw_rate_card(ui, state, param_map, colors);
    render_angle_card(ui, state, param_map, colors);
    render_feel_card(ui, state, param_map, colors);
}

fn render_right_column(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param_map: &HashMap<String, &UiParam>,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    render_readonly_card(ui, param_map, colors);
    render_autotune_card(ui, state, param_map, snapshot, colors);
}

fn render_roll_pitch_card(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param_map: &HashMap<String, &UiParam>,
    colors: &ThemeColors,
) {
    let has_any = RATE_AXES.iter().any(|(suf, _)| {
        param_map.contains_key(format!("ATC_RAT_RLL_{suf}").as_str())
            || param_map.contains_key(format!("ATC_RAT_PIT_{suf}").as_str())
    });
    if !has_any {
        return;
    }

    let frame_resp = shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));

        // Card header with Link Roll & Pitch toggle
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(i18n::t(Key::TuningCardRollPitch))
                    .font(theme::font_card_title())
                    .color(colors.fg_muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                shared::toggle_switch(ui, colors, &mut state.link_roll_pitch);
                ui.label(
                    RichText::new(i18n::t(Key::TuningLinkRollPitch))
                        .font(theme::font_meta())
                        .color(colors.fg),
                );
            });
        });
        ui.add_space(8.0);

        if state.link_roll_pitch {
            for (idx, (suffix, label_key)) in RATE_AXES.iter().enumerate() {
                let rll_name = format!("ATC_RAT_RLL_{suffix}");
                let pit_name = format!("ATC_RAT_PIT_{suffix}");
                let rll_param = param_map.get(rll_name.as_str()).copied();
                let pit_param = param_map.get(pit_name.as_str()).copied();

                if rll_param.is_none() && pit_param.is_none() {
                    continue;
                }

                if idx > 0 {
                    shared::hairline_divider(ui, colors);
                }
                render_linked_rate_row(
                    ui,
                    state,
                    suffix,
                    i18n::t(*label_key),
                    rll_param,
                    pit_param,
                    colors,
                );
            }
        } else {
            let mut first = true;
            for (axis_label, prefix) in [
                (i18n::t(Key::TuningRollLabel), "ATC_RAT_RLL"),
                (i18n::t(Key::TuningPitchLabel), "ATC_RAT_PIT"),
            ] {
                for (suffix, gain_key) in RATE_AXES {
                    let pname = format!("{prefix}_{suffix}");
                    let Some(&param) = param_map.get(pname.as_str()) else {
                        continue;
                    };
                    if !first {
                        shared::hairline_divider(ui, colors);
                    }
                    first = false;
                    let title = format!("{axis_label} · {}", i18n::t(gain_key));
                    render_single_param_row(ui, state, param, &title, None, colors);
                }
            }
        }
    });
    shared::paint_overlay_top_highlight(ui.painter(), frame_resp.response.rect, 10.0, colors);
    ui.add_space(12.0);
}

fn render_linked_rate_row(
    ui: &mut Ui,
    state: &mut TuningPageState,
    suffix: &str,
    label: &str,
    rll_param: Option<&UiParam>,
    pit_param: Option<&UiParam>,
    colors: &ThemeColors,
) {
    let rll_name = format!("ATC_RAT_RLL_{suffix}");
    let pit_name = format!("ATC_RAT_PIT_{suffix}");

    let Some(primary) = rll_param.or(pit_param) else {
        return;
    };

    let rll_veh = rll_param.map(|p| p.value);
    let pit_veh = pit_param.map(|p| p.value);

    let rll_draft = state.drafts.get(&rll_name).copied();
    let pit_draft = state.drafts.get(&pit_name).copied();
    let is_dirty = rll_draft.is_some() || pit_draft.is_some();

    let effective_val = rll_draft.or(pit_draft).unwrap_or(primary.value);

    let baseline = state
        .baseline_values
        .get(&primary.name)
        .copied()
        .unwrap_or(primary.value);
    let (min_v, max_v) = compute_slider_range(&primary.name, baseline);

    let vehicle_text = match (rll_veh, pit_veh) {
        (Some(r), Some(p)) if !floats_equal(r, p) => format!(
            "{} / {}",
            format_param_value(r as f32),
            format_param_value(p as f32)
        ),
        _ => format_param_value(primary.value as f32),
    };

    let names_tag = match (rll_param, pit_param) {
        (Some(_), Some(_)) => format!("{rll_name} + {pit_name}"),
        _ => primary.name.clone(),
    };

    let row_status = combined_linked_status(
        state.write_status.get(&rll_name),
        state.write_status.get(&pit_name),
    );

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        if is_dirty {
            let (bar_rect, _) = ui.allocate_exact_size(vec2(3.0, 16.0), Sense::hover());
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(1), colors.accent);
        }
        let title_resp = ui.label(
            RichText::new(label)
                .font(theme::font_body_semibold())
                .color(if is_dirty { colors.accent } else { colors.fg }),
        );
        let desc = primary.full_doc_str();
        if !desc.is_empty() {
            title_resp.on_hover_text(desc);
        }
        ui.label(
            RichText::new(names_tag)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

            if is_dirty && !state.is_writing {
                let undo_btn =
                    egui::Button::new(RichText::new(icons::UNDO).size(12.0).color(colors.fg_muted))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(vec2(20.0, 20.0));
                if ui
                    .add(undo_btn)
                    .on_hover_text(i18n::t(Key::ParamsRevertTooltip))
                    .clicked()
                {
                    state.drafts.remove(&rll_name);
                    state.drafts.remove(&pit_name);
                    state.draft_text.remove(&rll_name);
                    state.draft_text.remove(&pit_name);
                }
            }

            if let Some(st) = row_status.as_ref() {
                render_row_write_status(ui, st, colors);
            }

            ui.label(
                RichText::new(i18n::tuning_vehicle_value(&vehicle_text))
                    .font(FontId::new(11.5, theme::mono()))
                    .color(colors.fg_muted),
            );
        });
    });

    ui.add_space(4.0);

    let text_key = rll_name.clone();
    let mut text = state
        .draft_text
        .get(&text_key)
        .cloned()
        .unwrap_or_else(|| format_param_value(effective_val as f32));

    let mut slider_val = effective_val;
    let slider_changed = render_slider_and_input_line(
        ui,
        colors,
        &mut slider_val,
        min_v..=max_v,
        &mut text,
        primary.units_str(),
        is_dirty,
        !state.is_writing,
    );

    match slider_changed {
        RowEditEvent::Slider(new_val) => {
            let rounded = (new_val as f32) as f64;
            apply_linked_rate_draft(
                suffix,
                rounded,
                rll_veh,
                pit_veh,
                &mut state.drafts,
                &mut state.draft_text,
                &mut state.write_status,
            );
        }
        RowEditEvent::Text(new_text) => {
            state.draft_text.insert(text_key, new_text.clone());
            if let Ok(parsed) = new_text.trim().parse::<f64>()
                && parsed.is_finite()
            {
                let targets = linked_rate_targets(suffix, parsed);
                for ((name, val), veh_opt) in targets.into_iter().zip([rll_veh, pit_veh]) {
                    if let Some(veh_val) = veh_opt {
                        state.write_status.remove(&name);
                        if floats_equal(val, veh_val) {
                            state.drafts.remove(&name);
                        } else {
                            state.drafts.insert(name, val);
                        }
                    }
                }
            }
        }
        RowEditEvent::None => {}
    }

    ui.add_space(6.0);
}

fn combined_linked_status(
    rll: Option<&TuningWriteStatus>,
    pit: Option<&TuningWriteStatus>,
) -> Option<TuningWriteStatus> {
    match (rll, pit) {
        (Some(TuningWriteStatus::Pending), _) | (_, Some(TuningWriteStatus::Pending)) => {
            Some(TuningWriteStatus::Pending)
        }
        (Some(TuningWriteStatus::Error(e)), _) => Some(TuningWriteStatus::Error(e.clone())),
        (_, Some(TuningWriteStatus::Error(e))) => Some(TuningWriteStatus::Error(e.clone())),
        (Some(TuningWriteStatus::Written(v)), _) => Some(TuningWriteStatus::Written(*v)),
        (_, Some(TuningWriteStatus::Written(v))) => Some(TuningWriteStatus::Written(*v)),
        (None, None) => None,
    }
}

fn render_yaw_rate_card(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param_map: &HashMap<String, &UiParam>,
    colors: &ThemeColors,
) {
    let present: Vec<(&UiParam, Key)> = YAW_RATE_PARAMS
        .iter()
        .filter_map(|(name, key)| param_map.get(*name).copied().map(|p| (p, *key)))
        .collect();
    if present.is_empty() {
        return;
    }

    shared::section_card(ui, colors, Some(i18n::t(Key::TuningCardYaw)), |ui| {
        for (idx, (param, key)) in present.into_iter().enumerate() {
            if idx > 0 {
                shared::hairline_divider(ui, colors);
            }
            render_single_param_row(ui, state, param, i18n::t(key), None, colors);
        }
    });
}

fn render_angle_card(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param_map: &HashMap<String, &UiParam>,
    colors: &ThemeColors,
) {
    let present: Vec<(&UiParam, Key)> = ANGLE_PARAMS
        .iter()
        .filter_map(|(name, key)| param_map.get(*name).copied().map(|p| (p, *key)))
        .collect();
    if present.is_empty() {
        return;
    }

    shared::section_card(ui, colors, Some(i18n::t(Key::TuningCardAngle)), |ui| {
        for (idx, (param, key)) in present.into_iter().enumerate() {
            if idx > 0 {
                shared::hairline_divider(ui, colors);
            }
            render_single_param_row(ui, state, param, i18n::t(key), None, colors);
        }
    });
}

fn render_feel_card(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param_map: &HashMap<String, &UiParam>,
    colors: &ThemeColors,
) {
    let present: Vec<(&UiParam, Key, Option<Key>)> = FEEL_PARAMS
        .iter()
        .filter_map(|(name, key, unit_key)| {
            param_map.get(*name).copied().map(|p| (p, *key, *unit_key))
        })
        .collect();
    if present.is_empty() {
        return;
    }

    shared::section_card(ui, colors, Some(i18n::t(Key::TuningCardFeel)), |ui| {
        for (idx, (param, key, unit_key)) in present.into_iter().enumerate() {
            if idx > 0 {
                shared::hairline_divider(ui, colors);
            }
            let unit_override = unit_key.map(i18n::t);
            render_single_param_row(ui, state, param, i18n::t(key), unit_override, colors);
        }
    });
}

fn render_readonly_card(ui: &mut Ui, param_map: &HashMap<String, &UiParam>, colors: &ThemeColors) {
    let present: Vec<&UiParam> = READONLY_PARAMS
        .iter()
        .filter_map(|name| param_map.get(*name).copied())
        .collect();
    if present.is_empty() {
        return;
    }

    shared::section_card(ui, colors, Some(i18n::t(Key::TuningCardReadOnly)), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            ui.label(RichText::new(icons::LOCK).size(12.0).color(colors.fg_muted));
            ui.label(
                RichText::new(i18n::t(Key::TuningReadOnlyNote))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
        });
        ui.add_space(6.0);

        for (idx, param) in present.into_iter().enumerate() {
            if idx > 0 {
                shared::hairline_divider(ui, colors);
            }
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                let name_resp = ui.label(
                    RichText::new(&param.name)
                        .font(theme::font_body_semibold())
                        .color(colors.fg),
                );
                let desc = param.description_str();
                if !desc.is_empty() {
                    name_resp.on_hover_text(desc);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                    if !param.units_str().is_empty() {
                        ui.label(
                            RichText::new(param.units_str())
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        );
                    }
                    ui.label(
                        RichText::new(format_param_value(param.raw_f32))
                            .font(theme::font_value_small())
                            .color(colors.fg),
                    );
                });
            });
            ui.add_space(5.0);
        }
    });
}

fn render_autotune_card(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param_map: &HashMap<String, &UiParam>,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    shared::section_card(ui, colors, Some(i18n::t(Key::TuningCardAutoTune)), |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
            for step_key in [
                Key::TuningAutoTuneStep1,
                Key::TuningAutoTuneStep2,
                Key::TuningAutoTuneStep3,
                Key::TuningAutoTuneStep4,
                Key::TuningAutoTuneStep5,
            ] {
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n::t(step_key))
                            .font(theme::font_body())
                            .color(colors.fg),
                    )
                    .wrap(),
                );
            }
        });

        // AUTOTUNE_AXES bitmask checkboxes
        if let Some(&axes_param) = param_map.get("AUTOTUNE_AXES") {
            ui.add_space(8.0);
            shared::hairline_divider(ui, colors);
            ui.add_space(8.0);
            render_autotune_axes_row(ui, state, axes_param, colors);
        }

        // AUTOTUNE_AGGR slider (0.05..=0.10)
        if let Some(&aggr_param) = param_map.get("AUTOTUNE_AGGR") {
            ui.add_space(4.0);
            shared::hairline_divider(ui, colors);
            render_autotune_aggr_row(ui, state, aggr_param, colors);
        }

        // Recent AutoTune STATUSTEXT log lines
        ui.add_space(8.0);
        shared::hairline_divider(ui, colors);
        ui.add_space(8.0);

        ui.label(
            RichText::new(i18n::t(Key::TuningAutoTuneLogsTitle))
                .font(theme::font_body_semibold())
                .color(colors.fg_muted),
        );
        ui.add_space(4.0);

        let lines = recent_autotune_messages(&snapshot.events, 6);
        if lines.is_empty() {
            ui.label(
                RichText::new(i18n::t(Key::TuningAutoTuneNoLogs))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
        } else {
            Frame::NONE
                .fill(colors.surface2)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                        for (hms, msg) in lines {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                ui.label(
                                    RichText::new(hms)
                                        .font(FontId::new(11.5, theme::mono()))
                                        .color(colors.fg_muted),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(msg)
                                            .font(theme::font_meta())
                                            .color(colors.fg),
                                    )
                                    .wrap(),
                                );
                            });
                        }
                    });
                });
        }
    });
}

fn render_autotune_axes_row(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param: &UiParam,
    colors: &ThemeColors,
) {
    let draft_val = state.drafts.get(&param.name).copied();
    let is_dirty = draft_val.is_some();
    let effective = draft_val.unwrap_or(param.value);
    let mut mask = (effective.round().max(0.0)) as u32;
    let veh_mask = (param.value.round().max(0.0)) as u32;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        if is_dirty {
            let (bar_rect, _) = ui.allocate_exact_size(vec2(3.0, 16.0), Sense::hover());
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(1), colors.accent);
        }
        let lbl = ui.label(
            RichText::new(i18n::t(Key::TuningAutoTuneAxesLabel))
                .font(theme::font_body_semibold())
                .color(if is_dirty { colors.accent } else { colors.fg }),
        );
        let desc = param.full_doc_str();
        if !desc.is_empty() {
            lbl.on_hover_text(desc);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            if is_dirty && !state.is_writing {
                let undo_btn =
                    egui::Button::new(RichText::new(icons::UNDO).size(12.0).color(colors.fg_muted))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(vec2(20.0, 20.0));
                if ui
                    .add(undo_btn)
                    .on_hover_text(i18n::t(Key::ParamsRevertTooltip))
                    .clicked()
                {
                    state.drafts.remove(&param.name);
                    state.draft_text.remove(&param.name);
                }
            }

            if let Some(st) = state.write_status.get(&param.name) {
                render_row_write_status(ui, st, colors);
            }

            ui.label(
                RichText::new(i18n::tuning_vehicle_value(&veh_mask.to_string()))
                    .font(FontId::new(11.5, theme::mono()))
                    .color(colors.fg_muted),
            );
        });
    });

    ui.add_space(6.0);
    let mut changed = false;
    ui.add_enabled_ui(!state.is_writing, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 4.0);
            for (bit, label_key) in AUTOTUNE_AXIS_BITS {
                let bit_flag = 1u32 << bit;
                let mut checked = (mask & bit_flag) != 0;
                if ui.checkbox(&mut checked, i18n::t(label_key)).changed() {
                    if checked {
                        mask |= bit_flag;
                    } else {
                        mask &= !bit_flag;
                    }
                    changed = true;
                }
            }
        });
    });

    if changed {
        let next_val = f64::from(mask);
        state.write_status.remove(&param.name);
        if floats_equal(next_val, param.value) {
            state.drafts.remove(&param.name);
            state.draft_text.remove(&param.name);
        } else {
            state.drafts.insert(param.name.clone(), next_val);
            state
                .draft_text
                .insert(param.name.clone(), format_param_value(next_val as f32));
        }
    }
}

fn render_autotune_aggr_row(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param: &UiParam,
    colors: &ThemeColors,
) {
    render_param_row_with_range(
        ui,
        state,
        param,
        i18n::t(Key::TuningAutoTuneAggrLabel),
        None,
        (0.05, 0.10),
        colors,
    );
}

fn render_single_param_row(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param: &UiParam,
    label: &str,
    unit_override: Option<&str>,
    colors: &ThemeColors,
) {
    let baseline = state
        .baseline_values
        .get(&param.name)
        .copied()
        .unwrap_or(param.value);
    let range = compute_slider_range(&param.name, baseline);
    render_param_row_with_range(ui, state, param, label, unit_override, range, colors);
}

fn render_param_row_with_range(
    ui: &mut Ui,
    state: &mut TuningPageState,
    param: &UiParam,
    label: &str,
    unit_override: Option<&str>,
    range: (f64, f64),
    colors: &ThemeColors,
) {
    let draft_val = state.drafts.get(&param.name).copied();
    let is_dirty = draft_val.is_some();
    let effective_val = draft_val.unwrap_or(param.value);
    let unit_str = unit_override.unwrap_or_else(|| param.units_str());

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        if is_dirty {
            let (bar_rect, _) = ui.allocate_exact_size(vec2(3.0, 16.0), Sense::hover());
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(1), colors.accent);
        }
        let title_resp = ui.label(
            RichText::new(label)
                .font(theme::font_body_semibold())
                .color(if is_dirty { colors.accent } else { colors.fg }),
        );
        let desc = param.full_doc_str();
        if !desc.is_empty() {
            title_resp.on_hover_text(desc);
        }
        ui.label(
            RichText::new(&param.name)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            if is_dirty && !state.is_writing {
                let undo_btn =
                    egui::Button::new(RichText::new(icons::UNDO).size(12.0).color(colors.fg_muted))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(vec2(20.0, 20.0));
                if ui
                    .add(undo_btn)
                    .on_hover_text(i18n::t(Key::ParamsRevertTooltip))
                    .clicked()
                {
                    state.drafts.remove(&param.name);
                    state.draft_text.remove(&param.name);
                }
            }

            if let Some(st) = state.write_status.get(&param.name) {
                render_row_write_status(ui, st, colors);
            }

            let veh_str = format_param_value(param.raw_f32);
            ui.label(
                RichText::new(i18n::tuning_vehicle_value(&veh_str))
                    .font(FontId::new(11.5, theme::mono()))
                    .color(colors.fg_muted),
            );
        });
    });

    ui.add_space(4.0);

    let mut text = state
        .draft_text
        .get(&param.name)
        .cloned()
        .unwrap_or_else(|| format_param_value(effective_val as f32));

    let mut slider_val = effective_val;
    let edit_event = render_slider_and_input_line(
        ui,
        colors,
        &mut slider_val,
        range.0..=range.1,
        &mut text,
        unit_str,
        is_dirty,
        !state.is_writing,
    );

    match edit_event {
        RowEditEvent::Slider(new_val) => {
            let rounded = (new_val as f32) as f64;
            state.write_status.remove(&param.name);
            if floats_equal(rounded, param.value) {
                state.drafts.remove(&param.name);
                state.draft_text.remove(&param.name);
            } else {
                state.drafts.insert(param.name.clone(), rounded);
                state
                    .draft_text
                    .insert(param.name.clone(), format_param_value(rounded as f32));
            }
        }
        RowEditEvent::Text(new_text) => {
            state
                .draft_text
                .insert(param.name.clone(), new_text.clone());
            if let Ok(parsed) = new_text.trim().parse::<f64>()
                && parsed.is_finite()
            {
                state.write_status.remove(&param.name);
                if floats_equal(parsed, param.value) {
                    state.drafts.remove(&param.name);
                } else {
                    state.drafts.insert(param.name.clone(), parsed);
                }
            }
        }
        RowEditEvent::None => {}
    }

    ui.add_space(6.0);
}

enum RowEditEvent {
    None,
    Slider(f64),
    Text(String),
}

#[allow(clippy::too_many_arguments)]
fn render_slider_and_input_line(
    ui: &mut Ui,
    colors: &ThemeColors,
    slider_val: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    text: &mut String,
    unit_str: &str,
    is_dirty: bool,
    enabled: bool,
) -> RowEditEvent {
    let mut out = RowEditEvent::None;
    let unit_w = if unit_str.is_empty() { 0.0 } else { 78.0 };
    let input_w = 82.0;
    let total_w = non_neg(ui.available_width());
    let slider_w = non_neg(total_w - input_w - unit_w - 16.0).max(80.0);

    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

            ui.scope(|ui| {
                ui.spacing_mut().slider_width = slider_w;
                ui.spacing_mut().interact_size.y = 22.0;
                ui.visuals_mut().slider_trailing_fill = true;
                ui.visuals_mut().selection.bg_fill =
                    if is_dirty { colors.accent } else { colors.moon };

                let slider = egui::Slider::new(slider_val, range)
                    .show_value(false)
                    .trailing_fill(true);
                if ui.add(slider).changed() {
                    out = RowEditEvent::Slider(*slider_val);
                }
            });

            let val_color = if is_dirty { colors.accent } else { colors.fg };
            let resp = ui
                .scope(|ui| {
                    if is_dirty {
                        ui.visuals_mut().override_text_color = Some(colors.accent);
                    }
                    ui.add(
                        egui::TextEdit::singleline(text)
                            .font(theme::font_value_small())
                            .text_color(val_color)
                            .desired_width(input_w)
                            .horizontal_align(Align::RIGHT),
                    )
                })
                .inner;

            if resp.changed() && matches!(out, RowEditEvent::None) {
                out = RowEditEvent::Text(text.clone());
            }

            if !unit_str.is_empty() {
                ui.label(
                    RichText::new(unit_str)
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
            }
        });
    });

    out
}

fn render_row_write_status(ui: &mut Ui, status: &TuningWriteStatus, colors: &ThemeColors) {
    match status {
        TuningWriteStatus::Pending => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                ui.label(RichText::new(icons::CLOCK).size(12.0).color(colors.info));
                ui.label(
                    RichText::new(i18n::t(Key::TuningStatusPending))
                        .font(theme::font_meta())
                        .color(colors.info),
                );
            });
        }
        TuningWriteStatus::Written(echo) => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                ui.label(RichText::new(icons::CHECK).size(12.0).color(colors.ok));
                ui.label(
                    RichText::new(format!(
                        "{} ({})",
                        i18n::t(Key::TuningStatusWritten),
                        format_param_value(*echo as f32)
                    ))
                    .font(theme::font_meta())
                    .color(colors.ok),
                );
            });
        }
        TuningWriteStatus::Error(err) => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                ui.label(RichText::new(icons::CLOSE).size(12.0).color(colors.danger));
                ui.label(
                    RichText::new(err)
                        .font(theme::font_meta())
                        .color(colors.danger),
                );
            });
        }
    }
}

fn render_bottom_bar(
    ui: &mut Ui,
    state: &mut TuningPageState,
    is_armed: bool,
    colors: &ThemeColors,
) {
    let dirty_count = state.drafts.len();

    shared::card_frame(colors)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);

                let dot_color = if dirty_count > 0 {
                    colors.accent
                } else {
                    colors.fg_muted.gamma_multiply(0.45)
                };
                let (dot_rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 4.0, dot_color);

                ui.label(
                    RichText::new(i18n::tuning_changes_count(dirty_count))
                        .font(theme::font_body_semibold())
                        .color(if dirty_count > 0 {
                            colors.fg
                        } else {
                            colors.fg_muted
                        }),
                );

                if let Some((msg, is_err, _)) = &state.status_toast {
                    shared::status_badge(
                        ui,
                        colors,
                        if *is_err {
                            BadgeTone::Danger
                        } else {
                            BadgeTone::Ok
                        },
                        msg,
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                    let write_enabled = dirty_count > 0 && !is_armed && !state.is_writing;
                    let write_label = if state.is_writing {
                        i18n::t(Key::ParamsWritingBtn)
                    } else {
                        i18n::t(Key::ParamsWriteBtn)
                    };
                    let write_resp = ui
                        .add_enabled_ui(write_enabled, |ui| {
                            shared::primary_button(ui, colors, write_label)
                        })
                        .inner;
                    let write_resp = if is_armed {
                        write_resp.on_disabled_hover_text(i18n::t(Key::TuningDisarmFirst))
                    } else {
                        write_resp
                    };
                    if write_resp.clicked() {
                        state.show_confirm_dialog = true;
                    }

                    let revert_enabled = dirty_count > 0 && !state.is_writing;
                    if ui
                        .add_enabled_ui(revert_enabled, |ui| {
                            shared::secondary_button(ui, colors, i18n::t(Key::TuningRevertBtn))
                        })
                        .inner
                        .clicked()
                    {
                        state.drafts.clear();
                        state.draft_text.clear();
                        state.write_status.clear();
                    }

                    if shared::ghost_button_enabled(
                        ui,
                        colors,
                        icons::UNDO,
                        i18n::t(Key::TuningRestoreBackupBtn),
                        !state.is_writing,
                    )
                    .clicked()
                    {
                        state.cached_backups = list_tuning_backups_in_dir(&default_backup_dir());
                        state.show_backup_dialog = true;
                    }
                });
            });
        });
}

fn render_write_confirm_dialog(
    ctx: &egui::Context,
    state: &mut TuningPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    param_map: &HashMap<String, &UiParam>,
    colors: &ThemeColors,
) {
    let is_armed = snapshot.telemetry.armed == Some(true);

    let items: Vec<(String, f64, f64, bool, bool)> = state
        .drafts
        .iter()
        .map(|(name, &new_val)| {
            let old_val = param_map
                .get(name.as_str())
                .map(|p| p.value)
                .unwrap_or(new_val);
            let large = is_large_change(old_val, new_val);
            let protected = validate_writable_tuning_param(name).is_err();
            (name.clone(), old_val, new_val, large, protected)
        })
        .collect();

    let has_large = items.iter().any(|(_, _, _, large, _)| *large);
    let has_writable = items.iter().any(|(_, _, _, _, prot)| !*prot);

    let res = shared::modal_with(
        ctx,
        colors,
        &ModalSpec {
            id: Id::new("tuning_write_confirm_modal"),
            title: i18n::t(Key::TuningConfirmTitle),
            width: 520.0,
            tone: ModalTone::Neutral,
            action_label: Some(i18n::t(Key::ParamsWriteBtn)),
            action_enabled: has_writable && !is_armed && !state.is_writing,
            allow_enter_confirm: false,
        },
        |ui| {
            if is_armed {
                shared::callout(
                    ui,
                    colors,
                    BadgeTone::Danger,
                    icons::WARNING,
                    i18n::t(Key::TuningArmedWarning),
                );
                ui.add_space(8.0);
            }

            if has_large {
                shared::callout(
                    ui,
                    colors,
                    BadgeTone::Warn,
                    icons::WARNING,
                    i18n::t(Key::TuningLargeChangeNote),
                );
                ui.add_space(8.0);
            }

            ui.label(
                RichText::new(i18n::params_review_count(items.len()))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            ui.add_space(8.0);

            egui::ScrollArea::vertical()
                .id_salt("tuning_confirm_scroll")
                .max_height(240.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                    for (name, old_val, new_val, large, protected) in &items {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                            if *protected {
                                ui.label(
                                    RichText::new(icons::LOCK).size(12.0).color(colors.danger),
                                );
                            } else if *large {
                                ui.label(
                                    RichText::new(icons::WARNING).size(12.0).color(colors.warn),
                                );
                            }

                            ui.label(RichText::new(name).font(theme::font_body_semibold()).color(
                                if *protected {
                                    colors.danger
                                } else if *large {
                                    colors.warn
                                } else {
                                    colors.fg
                                },
                            ));

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                if *protected {
                                    ui.label(
                                        RichText::new(i18n::t(Key::TuningProtectedRefused))
                                            .font(theme::font_meta())
                                            .color(colors.danger),
                                    );
                                } else if *large {
                                    ui.label(
                                        RichText::new(i18n::t(Key::TuningLargeChangeBadge))
                                            .font(FontId::new(11.5, theme::semibold()))
                                            .color(colors.warn),
                                    );
                                }

                                ui.label(
                                    RichText::new(format_param_value(*new_val as f32))
                                        .font(theme::font_value_small())
                                        .color(if *large { colors.warn } else { colors.accent }),
                                );
                                ui.label(
                                    RichText::new(icons::ARROW_RIGHT)
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(format_param_value(*old_val as f32))
                                        .font(theme::font_value_small())
                                        .color(colors.fg_muted),
                                );
                            });
                        });
                        shared::hairline_divider(ui, colors);
                    }
                });
        },
    );

    match res {
        ModalResult::Confirmed => {
            state.show_confirm_dialog = false;
            if !is_armed {
                start_tuning_write(state, session, snapshot, ctx);
            }
        }
        ModalResult::Cancelled => {
            state.show_confirm_dialog = false;
        }
        ModalResult::Open => {}
    }
}

fn start_tuning_write(
    state: &mut TuningPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    ctx: &egui::Context,
) {
    let Some(pc) = session.param_client() else {
        if snapshot.status == SessionStatus::Connected {
            state.set_toast(i18n::t(Key::FlyPermissionDenied), true);
        } else {
            state.set_toast(i18n::t(Key::FlyNoVehicleConnected), true);
        }
        return;
    };

    let Some(rt) = session.rt_handle() else {
        state.set_toast(i18n::t(Key::AnalysisRuntimeUnavailable), true);
        return;
    };

    if !state.backup_saved_this_session {
        let backup_params = collect_tuning_backup_params(&snapshot.params);
        match save_tuning_backup_to_dir(&default_backup_dir(), &backup_params, SystemTime::now()) {
            Ok(_) => {
                state.backup_saved_this_session = true;
            }
            Err(err) => {
                state.set_toast(i18n::tuning_backup_save_err(&err), true);
                return;
            }
        }
    }

    let mut to_write: Vec<(String, f64)> = Vec::new();
    for (name, &val) in &state.drafts {
        if let Err(reason) = validate_writable_tuning_param(name) {
            state
                .write_status
                .insert(name.clone(), TuningWriteStatus::Error(reason.to_string()));
        } else {
            state
                .write_status
                .insert(name.clone(), TuningWriteStatus::Pending);
            to_write.push((name.clone(), val));
        }
    }

    if to_write.is_empty() {
        return;
    }

    let (tx, rx) = unbounded_channel();
    state.write_rx = Some(rx);
    state.is_writing = true;
    state.set_toast(i18n::t(Key::TuningWriteStartedToast), false);

    let egui_ctx = ctx.clone();
    rt.spawn(async move {
        let mut ok = 0usize;
        let mut failed = 0usize;
        for (name, val) in to_write {
            if is_protected(&name) {
                failed += 1;
                let _ = tx.send(TuningWriteUpdate::Row {
                    name,
                    status: TuningWriteStatus::Error(
                        i18n::t(Key::TuningProtectedRefused).to_string(),
                    ),
                });
                egui_ctx.request_repaint();
                continue;
            }

            // ParamEngine holds one in_flight_set at a time, so write sequentially and await echo.
            match pc.set(&name, val, false).await {
                Ok(pv) => {
                    ok += 1;
                    let _ = tx.send(TuningWriteUpdate::Row {
                        name,
                        status: TuningWriteStatus::Written(pv.value),
                    });
                }
                Err(err) => {
                    failed += 1;
                    let _ = tx.send(TuningWriteUpdate::Row {
                        name,
                        status: TuningWriteStatus::Error(map_param_error(&err)),
                    });
                }
            }
            egui_ctx.request_repaint();
        }
        let _ = tx.send(TuningWriteUpdate::Finished { ok, failed });
        egui_ctx.request_repaint();
    });
}

fn render_backup_restore_dialog(
    ctx: &egui::Context,
    state: &mut TuningPageState,
    param_map: &HashMap<String, &UiParam>,
    colors: &ThemeColors,
) {
    let mut selected_path: Option<PathBuf> = None;

    let res = shared::modal_with(
        ctx,
        colors,
        &ModalSpec {
            id: Id::new("tuning_backup_restore_modal"),
            title: i18n::t(Key::TuningBackupModalTitle),
            width: 480.0,
            tone: ModalTone::Neutral,
            action_label: None,
            action_enabled: false,
            allow_enter_confirm: false,
        },
        |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(i18n::t(Key::TuningBackupHint))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                )
                .wrap(),
            );
            ui.add_space(10.0);

            if state.cached_backups.is_empty() {
                ui.label(
                    RichText::new(i18n::t(Key::TuningBackupEmpty))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("tuning_backups_scroll")
                    .max_height(240.0)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                        for entry in &state.cached_backups {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(&entry.created_utc)
                                            .font(theme::font_body_semibold())
                                            .color(colors.fg),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}",
                                            entry.file_name,
                                            i18n::tuning_backup_param_count(entry.param_count)
                                        ))
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                    );
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if shared::secondary_button(
                                        ui,
                                        colors,
                                        i18n::t(Key::TuningBackupLoadBtn),
                                    )
                                    .clicked()
                                    {
                                        selected_path = Some(entry.path.clone());
                                    }
                                });
                            });
                            shared::hairline_divider(ui, colors);
                        }
                    });
            }

            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if shared::secondary_button(ui, colors, i18n::t(Key::Close)).clicked() {
                    state.show_backup_dialog = false;
                }
            });
        },
    );

    if let Some(path) = selected_path {
        state.show_backup_dialog = false;
        match load_tuning_backup(&path) {
            Ok(backup) => {
                apply_backup_as_drafts(state, &backup, param_map);
                state.set_toast(i18n::t(Key::TuningBackupLoadedToast), false);
            }
            Err(err) => {
                state.set_toast(i18n::tuning_backup_load_err(&err), true);
            }
        }
    } else if matches!(res, ModalResult::Cancelled) {
        state.show_backup_dialog = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunar_app::params::ParamValue;
    use lunar_app::session::EventSeverity;

    fn make_ui_param(name: &str, value: f64) -> UiParam {
        UiParam::from_param_value(&ParamValue {
            name: name.to_string(),
            value,
            raw_f32: value as f32,
            param_type: 9,
            index: 0,
        })
    }

    #[test]
    fn test_linked_roll_pitch_produces_both_names() {
        let targets = linked_rate_targets("P", 0.145);
        assert_eq!(targets[0], ("ATC_RAT_RLL_P".to_string(), 0.145));
        assert_eq!(targets[1], ("ATC_RAT_PIT_P".to_string(), 0.145));

        let mut drafts = BTreeMap::new();
        let mut draft_text = HashMap::new();
        let mut write_status = HashMap::new();

        apply_linked_rate_draft(
            "D",
            0.0045,
            Some(0.0036),
            Some(0.0036),
            &mut drafts,
            &mut draft_text,
            &mut write_status,
        );
        assert_eq!(drafts.get("ATC_RAT_RLL_D"), Some(&0.0045));
        assert_eq!(drafts.get("ATC_RAT_PIT_D"), Some(&0.0045));
        assert_eq!(drafts.len(), 2);
    }

    #[test]
    fn test_slider_range_clamps_to_metadata_min_max() {
        // Basic +/- 60% within metadata
        let (low, high) = compute_slider_range_with_meta(0.2, Some((0.05, 0.5)));
        assert!((low - 0.08).abs() < 1e-9);
        assert!((high - 0.32).abs() < 1e-9);

        // Clamped at both ends by metadata min/max
        let (low, high) = compute_slider_range_with_meta(0.4, Some((0.25, 0.5)));
        assert!((low - 0.25).abs() < 1e-9);
        assert!((high - 0.5).abs() < 1e-9);

        // Real metadata lookup from apm.pdef.xml for ATC_RAT_RLL_P
        let meta = metadata("ATC_RAT_RLL_P").expect("ATC_RAT_RLL_P metadata must exist");
        let (meta_min, meta_max) = meta.range.expect("ATC_RAT_RLL_P must have range");
        let (low, high) = compute_slider_range("ATC_RAT_RLL_P", meta_max);
        assert!(low >= meta_min);
        assert!((high - meta_max).abs() < 1e-9);
    }

    #[test]
    fn test_protected_names_are_refused() {
        assert!(validate_writable_tuning_param("MOT_THST_HOVER").is_err());
        assert!(validate_writable_tuning_param("INS_GYRO_FILTER").is_err());
        assert!(validate_writable_tuning_param("FS_THR_ENABLE").is_err());
        assert!(validate_writable_tuning_param("ARMING_CHECK").is_err());

        assert!(validate_writable_tuning_param("ATC_RAT_RLL_P").is_ok());
        assert!(validate_writable_tuning_param("ATC_INPUT_TC").is_ok());
        assert!(validate_writable_tuning_param("AUTOTUNE_AXES").is_ok());
        assert!(validate_writable_tuning_param("AUTOTUNE_AGGR").is_ok());
    }

    #[test]
    fn test_large_change_rule() {
        // More than 2x or less than 0.5x triggers warning
        assert!(is_large_change(0.15, 0.31));
        assert!(is_large_change(0.15, 0.07));
        assert!(is_large_change(0.15, 0.0));

        // Exactly 2x / 0.5x or within bounds does not trigger
        assert!(!is_large_change(0.15, 0.30));
        assert!(!is_large_change(0.15, 0.075));
        assert!(!is_large_change(0.15, 0.20));
        assert!(!is_large_change(0.15, 0.15));

        // Zero baseline does not spuriously mark small non-zero change
        assert!(!is_large_change(0.0, 0.02));
    }

    #[test]
    fn test_backup_json_roundtrip_in_temp_dir() {
        let unique = format!(
            "lunar_tuning_test_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(unique);

        let params = vec![
            make_ui_param("ATC_RAT_RLL_P", 0.135),
            make_ui_param("ATC_RAT_PIT_P", 0.135),
            make_ui_param("ATC_INPUT_TC", 0.15),
            make_ui_param("AUTOTUNE_AGGR", 0.1),
            make_ui_param("UNRELATED_PARAM", 42.0),
        ];
        let collected = collect_tuning_backup_params(&params);
        assert!(!collected.contains_key("UNRELATED_PARAM"));
        assert_eq!(collected.get("ATC_RAT_RLL_P"), Some(&0.135));

        // 2026-12-16 15:04:05 UTC = 1797433445
        let ts = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_797_433_445);
        let saved_path = save_tuning_backup_to_dir(&dir, &collected, ts).expect("save backup");
        assert!(saved_path.exists());
        assert_eq!(
            saved_path.file_name().and_then(|n| n.to_str()),
            Some("2026-12-16_15-04-05.json")
        );

        let entries = list_tuning_backups_in_dir(&dir);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].param_count, 4);

        let loaded = load_tuning_backup(&entries[0].path).expect("load backup");
        assert_eq!(loaded.params, collected);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_recent_autotune_messages_filter() {
        let mut events = VecDeque::new();
        events.push_back(EventItem {
            time: SystemTime::UNIX_EPOCH,
            severity: EventSeverity::Info,
            text: "AutoTune: Started".to_string(),
            source: EventSource::Vehicle,
        });
        events.push_back(EventItem {
            time: SystemTime::UNIX_EPOCH,
            severity: EventSeverity::Info,
            text: "EKF3 IMU0 initialised".to_string(),
            source: EventSource::Vehicle,
        });
        events.push_back(EventItem {
            time: SystemTime::UNIX_EPOCH,
            severity: EventSeverity::Info,
            text: "AutoTune: Success".to_string(),
            source: EventSource::Gcs, // not from vehicle
        });
        events.push_back(EventItem {
            time: SystemTime::UNIX_EPOCH,
            severity: EventSeverity::Info,
            text: "AutoTune: Roll P=0.14".to_string(),
            source: EventSource::Vehicle,
        });

        let filtered = recent_autotune_messages(&events, 5);
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].1, "AutoTune: Started");
        assert_eq!(filtered[1].1, "AutoTune: Roll P=0.14");
    }
}
