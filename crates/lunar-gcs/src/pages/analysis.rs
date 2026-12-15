//! Analiz (Analysis) page: MAVLink master/detail inspector with rate sparklines,
//! real-time live plot, and DataFlash log download.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Instant;

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, Ui, vec2,
};
use egui_extras::{Column, TableBuilder};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::AppSettings;
use lunar_core::connection::MessageRateStat;
use lunar_core::logs::LogEntry;

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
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
    Logs,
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

pub struct AnalysisPageState {
    pub active_tab: AnalysisTab,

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

    // Logs
    pub logs: Vec<LogEntry>,
    pub logs_fetching: bool,
    pub logs_error: Option<String>,
    pub dest_folder: PathBuf,
    pub active_download_id: Option<u16>,
    pub download_error: Option<String>,
    pub logs_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<Vec<LogEntry>, String>>>,
    pub download_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<(), String>>>,
}

impl Default for AnalysisPageState {
    fn default() -> Self {
        let dest_folder = directories::UserDirs::new()
            .map(|u| u.home_dir().join(".lunaruav").join("logs"))
            .unwrap_or_else(|| PathBuf::from("./logs"));

        Self {
            active_tab: AnalysisTab::Inspector,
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
            logs: Vec::new(),
            logs_fetching: false,
            logs_error: None,
            dest_folder,
            active_download_id: None,
            download_error: None,
            logs_rx: None,
            download_rx: None,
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

pub fn render_analysis_page(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    colors: &ThemeColors,
) {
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
            if let Err(err) = res {
                state.download_error = Some(err);
            } else {
                state.download_error = None;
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
            (AnalysisTab::Logs, i18n::t(Key::AnalysisTabLogs)),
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
            AnalysisTab::Logs => {
                render_logs_tab(ui, state, session, snapshot, colors);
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
// Tab 3: DataFlash Log Download
// ---------------------------------------------------------------------------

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
            && let Some(folder) = rfd::FileDialog::new()
                .set_directory(&state.dest_folder)
                .pick_folder()
        {
            state.dest_folder = folder;
        }
    });

    if let Some(err) = &state.logs_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    if let Some(prog) = session.logs_progress() {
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

            ui.add_space(6.0);
            ui.add(egui::ProgressBar::new(prog.pct / 100.0).show_percentage());
        });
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
            .column(Column::exact(110.0))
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
                            let btn_text = if is_downloading {
                                i18n::t(Key::AnalysisLogsDownloading)
                            } else {
                                i18n::t(Key::AnalysisLogsDownload)
                            };
                            let btn_clicked = if is_downloading {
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
                                state.download_error = None;
                                let log_id = log.id;
                                let log_size = log.size;
                                let dest_file = state.dest_folder.join(format!("log_{log_id}.bin"));

                                let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                                state.download_rx = Some(rx);
                                let lang = i18n::current_lang();

                                if let Some(rt) = session.rt_handle() {
                                    let log_client = session.log_client();
                                    rt.spawn(async move {
                                        let res = if let Some(c) = log_client {
                                            c.start_download(log_id, log_size, dest_file)
                                                .await
                                                .map_err(|e| {
                                                    i18n::analysis_download_error(
                                                        &e.to_string(),
                                                        lang,
                                                    )
                                                })
                                        } else {
                                            Err(i18n::t_for(Key::FlyNoVehicleConnected, lang)
                                                .to_string())
                                        };
                                        let _ = tx.send(res);
                                    });
                                }
                            }
                        });
                    });
                });
            });
    });
}

fn format_bytes(bytes: u32) -> String {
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
}
