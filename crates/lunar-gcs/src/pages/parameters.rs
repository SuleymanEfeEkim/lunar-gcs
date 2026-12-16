//! Parametreler (Parameters) page with left group sidebar, virtualised table,
//! inline editing, sticky pending-changes bar, failsafe callout, and .param diffing.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Order, Pos2,
    ProgressBar, Rect, RichText, Sense, Stroke, Ui, vec2,
};
use egui_extras::{Column, TableBuilder};
use lunar_app::params::{
    FailsafeSeverity, ParamDiff, ParamPullStatus, ParamWriteStatus, UiParam, diff_params,
    format_param_file, parse_param_file,
};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};

use crate::i18n::{self, Key};
use crate::icons;
use crate::pages::tuning::TuningPageState;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, BadgeTone, ModalResult, ModalSpec, ModalTone, non_neg};

const ROW_HEIGHT: f32 = 34.0;
const SIDEBAR_WIDTH: f32 = 200.0;

/// Active sub-view on the Parameters page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParametersView {
    #[default]
    List,
    Tuning,
}

/// Sidebar selection for the Parameters page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ParamSidebarSelection {
    #[default]
    All,
    Changed,
    Favorites,
    Protected,
    Group(String),
}

/// State for the `.param` diff comparison dialog.
pub struct DiffDialogState {
    pub title: String,
    pub diffs: Vec<ParamDiff>,
    pub selected_names: HashSet<String>,
    pub confirm_critical: bool,
}

/// Persistent state of the Parameters page across frames.
pub struct ParametersPageState {
    pub view: ParametersView,
    pub tuning: TuningPageState,
    pub search_query: String,
    pub selection: ParamSidebarSelection,
    pub favorites: HashSet<String>,
    pub draft_values: HashMap<String, f64>,
    pub draft_text: HashMap<String, String>,
    pub write_results: HashMap<String, ParamWriteStatus>,
    pub is_writing: bool,
    pub show_confirm_critical: bool,
    pub show_review_dialog: bool,
    pub diff_dialog: Option<DiffDialogState>,
    pub status_toast: Option<(String, bool, Instant)>,
    pub failsafe_collapsed: bool,
    pub failsafe_seen_this_session: bool,
    pub last_render_time: Option<f64>,
    pub scroll_to_param: Option<String>,
    pub highlighted_param: Option<(String, Instant)>,
}

impl Default for ParametersPageState {
    fn default() -> Self {
        Self {
            view: ParametersView::List,
            tuning: TuningPageState::default(),
            search_query: String::new(),
            selection: ParamSidebarSelection::All,
            favorites: HashSet::new(),
            draft_values: HashMap::new(),
            draft_text: HashMap::new(),
            write_results: HashMap::new(),
            is_writing: false,
            show_confirm_critical: false,
            show_review_dialog: false,
            diff_dialog: None,
            status_toast: None,
            failsafe_collapsed: true,
            failsafe_seen_this_session: false,
            last_render_time: None,
            scroll_to_param: None,
            highlighted_param: None,
        }
    }
}

impl ParametersPageState {
    pub fn set_toast(&mut self, text: impl Into<String>, is_error: bool) {
        self.status_toast = Some((text.into(), is_error, Instant::now()));
    }
}

/// Formats a parameter `f32` value cleanly:
/// integers as integers, floats with up to 6 significant digits and trailing zeros trimmed.
pub fn format_param_value(val: f32) -> String {
    if !val.is_finite() {
        return format!("{val}");
    }
    if val == 0.0 {
        return "0".to_string();
    }
    if val.fract() == 0.0 && val.abs() <= 1.0e15 {
        return format!("{}", val as i64);
    }

    let val64 = val as f64;
    let abs = val64.abs();
    let exp = abs.log10().floor() as i32;
    let decimals = (5 - exp).clamp(0, 12) as usize;

    let mut s = format!("{:.*}", decimals, val64);
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" { "0".to_string() } else { s }
}

/// Extracts the group prefix before the first `_` in a parameter name.
pub fn param_group_prefix(name: &str) -> &str {
    match name.split_once('_') {
        Some((prefix, _)) if !prefix.is_empty() => prefix,
        _ => name,
    }
}

/// Groups parameters by prefix before the first `_`, returning alphabetically sorted `(prefix, count)` pairs.
pub fn compute_param_groups(params: &[UiParam]) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for p in params {
        let prefix = param_group_prefix(&p.name).to_string();
        *counts.entry(prefix).or_insert(0) += 1;
    }
    counts.into_iter().collect()
}

/// Filters parameters according to sidebar selection and search query.
/// When `search_query` is non-empty, searches name + description across all groups.
pub fn filter_params<'a>(
    params: &'a [UiParam],
    selection: &ParamSidebarSelection,
    search_query: &str,
    draft_values: &HashMap<String, f64>,
    favorites: &HashSet<String>,
) -> Vec<&'a UiParam> {
    let search = search_query.trim().to_ascii_uppercase();
    params
        .iter()
        .filter(|p| {
            if !search.is_empty() {
                let name_match = p.name.to_ascii_uppercase().contains(&search);
                let desc_match = p.description_str().to_ascii_uppercase().contains(&search);
                return name_match || desc_match;
            }
            match selection {
                ParamSidebarSelection::All => true,
                ParamSidebarSelection::Changed => draft_values.contains_key(&p.name),
                ParamSidebarSelection::Favorites => favorites.contains(&p.name),
                ParamSidebarSelection::Protected => p.is_protected,
                ParamSidebarSelection::Group(prefix) => param_group_prefix(&p.name) == prefix,
            }
        })
        .collect()
}

fn format_param_range(param: &UiParam) -> String {
    if let Some(m) = &param.metadata
        && let Some((min, max)) = m.range
    {
        return format!(
            "{} .. {}",
            format_param_value(min as f32),
            format_param_value(max as f32)
        );
    }
    String::new()
}

fn description_layout_job(text: &str, max_width: f32, font: FontId, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: max_width.max(40.0),
        max_rows: 2,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    job
}

pub fn render_parameters_page(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let now_time = ui.ctx().input(|i| i.time);
    if let Some(prev) = state.last_render_time {
        if now_time - prev > 0.5 && state.failsafe_seen_this_session {
            // Returning to the page after leaving: keep failsafe collapsed by default.
            state.failsafe_collapsed = true;
        }
    } else {
        // First view of the session: collapsed by default so it stays a 1-line callout.
        state.failsafe_collapsed = true;
        state.failsafe_seen_this_session = true;
    }
    state.last_render_time = Some(now_time);

    // Dismiss status toast after 5 seconds
    if let Some((_, _, at)) = state.status_toast
        && at.elapsed().as_secs_f32() > 5.0
    {
        state.status_toast = None;
    }

    // Expire row highlight after 4 seconds
    if let Some((_, at)) = &state.highlighted_param
        && at.elapsed().as_secs_f32() > 4.0
    {
        state.highlighted_param = None;
    }

    // 1. Top Header + View Switcher
    render_header_row(ui, state, colors);
    ui.add_space(6.0);

    if state.view == ParametersView::Tuning {
        crate::pages::tuning::render_tuning_page(ui, &mut state.tuning, session, snapshot, colors);
        return;
    }

    // List view: Failsafe Callout + Ghost Toolbar
    render_top_section(ui, state, session, snapshot, colors);
    ui.add_space(6.0);

    // 2. Sticky Bottom Pending-Changes Bar (when >= 1 draft change)
    if !state.draft_values.is_empty() {
        egui::TopBottomPanel::bottom("params_pending_changes_bar")
            .show_separator_line(false)
            .frame(Frame::NONE.fill(colors.bg).inner_margin(Margin {
                left: 0,
                right: 0,
                top: 8,
                bottom: 0,
            }))
            .show_inside(ui, |ui| {
                render_pending_changes_bar(ui, state, session, snapshot, colors);
            });
    }

    // 3. Left Group List (width 200, scrolls)
    egui::SidePanel::left("params_group_sidebar")
        .resizable(false)
        .exact_width(SIDEBAR_WIDTH)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(colors.bg).inner_margin(Margin {
            left: 0,
            right: 10,
            top: 0,
            bottom: 0,
        }))
        .show_inside(ui, |ui| {
            render_group_sidebar(ui, state, snapshot, colors);
        });

    // 4. Main Parameter Table Area
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(colors.bg))
        .show_inside(ui, |ui| {
            render_table_area(ui, state, snapshot, colors);
        });

    // 5. Modals
    if state.show_review_dialog {
        render_review_dialog(ui.ctx(), state, session, snapshot, colors);
    }

    if state.show_confirm_critical {
        render_confirm_critical_dialog(ui.ctx(), state, session, snapshot, colors);
    }

    if state.diff_dialog.is_some() {
        render_diff_dialog(ui.ctx(), state, colors);
    }
}

fn render_header_row(ui: &mut Ui, state: &mut ParametersPageState, colors: &ThemeColors) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(i18n::t(Key::ParamsTitle))
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.label(
                RichText::new(i18n::t(Key::ParamsSubtitle))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            shared::segmented_control(
                ui,
                colors,
                &mut state.view,
                // Right-to-left layout reverses the order: Tuning listed first shows as "List | Tuning".
                &[
                    (ParametersView::Tuning, i18n::t(Key::ParamsTabTuning)),
                    (ParametersView::List, i18n::t(Key::ParamsTabList)),
                ],
            );

            if state.view == ParametersView::List
                && let Some((msg, is_err, _)) = &state.status_toast
            {
                let tone = if *is_err {
                    BadgeTone::Danger
                } else {
                    BadgeTone::Ok
                };
                shared::status_badge(ui, colors, tone, msg);
            }
        });
    });
}

fn render_top_section(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

        // Failsafe Compact Callout
        render_failsafe_panel(ui, state, snapshot, colors);

        // Toolbar row: icon+text ghost buttons on the left; nothing floating far right
        render_toolbar(ui, state, session, snapshot, colors);
    });
}

fn render_failsafe_panel(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    if snapshot.status != SessionStatus::Connected {
        shared::callout(
            ui,
            colors,
            BadgeTone::Muted,
            icons::INFO,
            i18n::t(Key::ParamsFailsafeDisconnected),
        );
        return;
    }

    let pull_incomplete = snapshot.params.is_empty()
        || matches!(
            snapshot.param_pull_status,
            ParamPullStatus::Pulling { .. }
                | ParamPullStatus::Incomplete { .. }
                | ParamPullStatus::Idle
        );

    if pull_incomplete {
        shared::callout(
            ui,
            colors,
            BadgeTone::Info,
            icons::INFO,
            i18n::t(Key::ParamsFailsafeIncomplete),
        );
        return;
    }

    if snapshot.failsafe_issues.is_empty() {
        shared::callout(
            ui,
            colors,
            BadgeTone::Ok,
            icons::CHECK,
            i18n::t(Key::ParamsFailsafeOk),
        );
        return;
    }

    let danger_count = snapshot
        .failsafe_issues
        .iter()
        .filter(|i| i.severity == FailsafeSeverity::Danger)
        .count();
    let warn_count = snapshot
        .failsafe_issues
        .iter()
        .filter(|i| i.severity == FailsafeSeverity::Warn)
        .count();

    let tone = if danger_count > 0 {
        BadgeTone::Danger
    } else {
        BadgeTone::Warn
    };
    let (tone_col, bg) = tone.colors(colors);

    let summary =
        i18n::params_failsafe_summary(danger_count, warn_count, snapshot.failsafe_issues.len());

    Frame::NONE
        .fill(bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    ui.label(
                        RichText::new(icons::WARNING)
                            .font(theme::font_body())
                            .color(tone_col),
                    );
                    ui.label(
                        RichText::new(&summary)
                            .font(theme::font_body_semibold())
                            .color(colors.fg),
                    );
                    ui.label(
                        RichText::new("—")
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );

                    let toggle_label = if state.failsafe_collapsed {
                        i18n::t(Key::ParamsFailsafeShow)
                    } else {
                        i18n::t(Key::ParamsFailsafeHide)
                    };
                    let toggle_btn = egui::Button::new(
                        RichText::new(toggle_label)
                            .font(theme::font_body_semibold())
                            .color(colors.info),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .min_size(vec2(0.0, 22.0));

                    if ui
                        .add(toggle_btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        state.failsafe_collapsed = !state.failsafe_collapsed;
                    }
                });

                if !state.failsafe_collapsed {
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("failsafe_issues_scroll")
                        .max_height(110.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                            for issue in &snapshot.failsafe_issues {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
                                    let (badge, b_col) = match issue.severity {
                                        FailsafeSeverity::Danger => {
                                            (i18n::t(Key::InstStatusCrit), colors.danger)
                                        }
                                        FailsafeSeverity::Warn => {
                                            (i18n::t(Key::InstStatusWarn), colors.warn)
                                        }
                                        FailsafeSeverity::Info => {
                                            (i18n::t(Key::MessagesFilterInfo), colors.info)
                                        }
                                    };
                                    ui.label(
                                        RichText::new(badge)
                                            .font(FontId::new(11.5, theme::semibold()))
                                            .color(b_col),
                                    );
                                    ui.label(
                                        RichText::new(&issue.param)
                                            .font(FontId::new(12.0, theme::mono()))
                                            .color(colors.fg),
                                    );
                                    ui.label(
                                        RichText::new(&issue.message_tr)
                                            .font(theme::font_meta())
                                            .color(colors.fg_muted),
                                    );
                                    let goto_btn = egui::Button::new(
                                        RichText::new(i18n::t(Key::ParamsGotoParam))
                                            .font(FontId::new(11.5, theme::semibold()))
                                            .color(colors.info),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(vec2(0.0, 20.0));
                                    if ui
                                        .add(goto_btn)
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        let prefix = param_group_prefix(&issue.param).to_string();
                                        state.selection = ParamSidebarSelection::Group(prefix);
                                        state.search_query.clear();
                                        state.scroll_to_param = Some(issue.param.clone());
                                        state.highlighted_param =
                                            Some((issue.param.clone(), Instant::now()));
                                    }
                                });
                            }
                        });
                }
            });
        });
}

fn render_toolbar(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);

        let is_pulling = matches!(snapshot.param_pull_status, ParamPullStatus::Pulling { .. });
        if shared::ghost_button_enabled(
            ui,
            colors,
            icons::DOWNLOAD,
            i18n::t(Key::ParamsRefreshBtn),
            !is_pulling,
        )
        .on_hover_text(i18n::t(Key::ParamsRefreshTooltip))
        .clicked()
        {
            session.pull_params();
        }

        if shared::ghost_button(ui, colors, icons::FOLDER_OPEN, i18n::t(Key::ParamsLoadBtn))
            .on_hover_text(i18n::t(Key::ParamsLoadTooltip))
            .clicked()
        {
            if snapshot.params.is_empty() {
                state.set_toast(i18n::t(Key::ParamsDownloadFirstToast), true);
            } else if let Some(path) = crate::widgets::file_dialog::pick_file(
                i18n::t(Key::ParamsLoadBtn),
                &[(i18n::t(Key::ParamsFileFilter), &["param"])],
            ) {
                match std::fs::read_to_string(&path) {
                    Ok(content) => match parse_param_file(&content) {
                        Ok(file_params) => {
                            let mut loaded = 0usize;
                            for p in &snapshot.params {
                                if let Some(&file_val) = file_params.get(&p.name) {
                                    if (file_val - p.value).abs() >= 1e-6 {
                                        state.draft_values.insert(p.name.clone(), file_val);
                                        state.draft_text.insert(
                                            p.name.clone(),
                                            format_param_value(file_val as f32),
                                        );
                                        loaded += 1;
                                    } else {
                                        state.draft_values.remove(&p.name);
                                        state.draft_text.remove(&p.name);
                                    }
                                }
                            }
                            if loaded == 0 {
                                state.set_toast(i18n::t(Key::ParamsFileNoDiffToast), false);
                            } else {
                                state.set_toast(i18n::params_loaded_drafts_toast(loaded), false);
                            }
                        }
                        Err(e) => {
                            state.set_toast(i18n::params_parse_err(&e.to_string()), true);
                        }
                    },
                    Err(e) => {
                        state.set_toast(i18n::editor_file_read_error(&e.to_string()), true);
                    }
                }
            }
        }

        if shared::ghost_button(ui, colors, icons::SAVE, i18n::t(Key::ParamsSaveBtn))
            .on_hover_text(i18n::t(Key::ParamsSaveTooltip))
            .clicked()
        {
            let floats: HashMap<String, f64> = snapshot
                .params
                .iter()
                .map(|p| (p.name.clone(), p.value))
                .collect();
            if floats.is_empty() {
                state.set_toast(i18n::t(Key::ParamsNoneToExportToast), true);
            } else if let Some(path) = crate::widgets::file_dialog::save_file(
                i18n::t(Key::ParamsSaveBtn),
                "parameters.param",
                &[(i18n::t(Key::ParamsFileFilter), &["param"])],
            ) {
                let content = format_param_file(&floats);
                match std::fs::write(&path, content) {
                    Ok(()) => {
                        state.set_toast(
                            i18n::params_saved_toast(&path.display().to_string()),
                            false,
                        );
                    }
                    Err(e) => {
                        state.set_toast(i18n::params_save_err(&e.to_string()), true);
                    }
                }
            }
        }

        if shared::ghost_button(ui, colors, icons::COMPARE, i18n::t(Key::ParamsCompareBtn))
            .on_hover_text(i18n::t(Key::ParamsCompareTooltip))
            .clicked()
            && let Some(path) = crate::widgets::file_dialog::pick_file(
                i18n::t(Key::ParamsCompareBtn),
                &[(i18n::t(Key::ParamsFileFilter), &["param"])],
            )
        {
            match std::fs::read_to_string(&path) {
                Ok(content) => match parse_param_file(&content) {
                    Ok(file_params) => {
                        let current_floats: HashMap<String, f64> = snapshot
                            .params
                            .iter()
                            .map(|p| (p.name.clone(), p.value))
                            .collect();
                        let diffs = diff_params(&current_floats, &file_params);
                        let selected_names: HashSet<String> =
                            diffs.iter().map(|d| d.name.clone()).collect();
                        state.diff_dialog = Some(DiffDialogState {
                            title: i18n::params_compare_title(&path.display().to_string()),
                            diffs,
                            selected_names,
                            confirm_critical: false,
                        });
                    }
                    Err(e) => {
                        state.set_toast(i18n::params_parse_err(&e.to_string()), true);
                    }
                },
                Err(e) => {
                    state.set_toast(i18n::editor_file_read_error(&e.to_string()), true);
                }
            }
        }

        if let Some(info) = &snapshot.param_pull_info {
            let (label, tone) = match info.method {
                lunar_core::params::ParamPullMethod::Ftp => (
                    i18n::params_downloaded_via_ftp(info.duration_secs),
                    BadgeTone::Ok,
                ),
                lunar_core::params::ParamPullMethod::Mavlink => (
                    i18n::t(Key::ParamsDownloadedViaMavlink).to_string(),
                    BadgeTone::Info,
                ),
            };
            ui.add_space(6.0);
            shared::status_badge(ui, colors, tone, &label);
        }
    });
}

fn render_group_sidebar(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.set_height(non_neg(ui.available_height()));

        // Search box on top of this column (searches name + description across all groups)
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
                    let search_w = non_neg(ui.available_width() - 22.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut state.search_query)
                            .frame(false)
                            .desired_width(search_w)
                            .hint_text(
                                RichText::new(i18n::t(Key::ParamsSearchHint))
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            )
                            .vertical_align(Align::Center),
                    );
                    if resp.changed()
                        && !state.search_query.trim().is_empty()
                        && matches!(state.selection, ParamSidebarSelection::Group(_))
                    {
                        state.selection = ParamSidebarSelection::All;
                    }
                    if !state.search_query.is_empty() {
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
                            state.search_query.clear();
                        }
                    }
                });
            });

        ui.add_space(6.0);

        let total_count = snapshot.params.len();
        let changed_count = state.draft_values.len();
        let fav_count = snapshot
            .params
            .iter()
            .filter(|p| state.favorites.contains(&p.name))
            .count();
        let prot_count = snapshot.params.iter().filter(|p| p.is_protected).count();
        let groups = compute_param_groups(&snapshot.params);

        egui::ScrollArea::vertical()
            .id_salt("params_group_sidebar_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);

                let top_entries = [
                    (
                        ParamSidebarSelection::All,
                        i18n::t(Key::MessagesFilterAll),
                        total_count,
                    ),
                    (
                        ParamSidebarSelection::Changed,
                        i18n::t(Key::ParamsGroupChanged),
                        changed_count,
                    ),
                    (
                        ParamSidebarSelection::Favorites,
                        i18n::t(Key::ParamsGroupFavorites),
                        fav_count,
                    ),
                    (
                        ParamSidebarSelection::Protected,
                        i18n::t(Key::ParamsGroupProtected),
                        prot_count,
                    ),
                ];

                for (sel, label, count) in top_entries {
                    let active = state.selection == sel && state.search_query.trim().is_empty();
                    if sidebar_group_row(ui, colors, label, count, active).clicked() {
                        state.selection = sel;
                        state.search_query.clear();
                    }
                }

                if !groups.is_empty() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);

                    for (prefix, count) in groups {
                        let target = ParamSidebarSelection::Group(prefix.clone());
                        let active =
                            state.selection == target && state.search_query.trim().is_empty();
                        if sidebar_group_row(ui, colors, &prefix, count, active).clicked() {
                            state.selection = target;
                            state.search_query.clear();
                        }
                    }
                }
            });
    });
}

fn sidebar_group_row(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    count: usize,
    active: bool,
) -> egui::Response {
    let w = non_neg(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if active {
            ui.painter().rect(
                rect,
                CornerRadius::same(6),
                colors.surface2,
                Stroke::new(1.0_f32, colors.border),
                egui::StrokeKind::Inside,
            );
            let bar = Rect::from_min_size(
                Pos2::new(rect.min.x + 1.0, rect.min.y + 5.0),
                vec2(3.0, rect.height() - 10.0),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(1), colors.accent);
        } else if hovered {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), colors.surface_hover);
        }

        let label_col = if active { colors.fg } else { colors.fg_muted };
        let label_font = if active {
            theme::font_body_semibold()
        } else {
            theme::font_body()
        };
        let count_galley = ui.painter().layout_no_wrap(
            count.to_string(),
            FontId::new(11.5, theme::mono()),
            colors.fg_muted,
        );
        let max_label_w = non_neg(rect.width() - count_galley.size().x - 24.0);
        let label_galley =
            ui.painter()
                .layout(label.to_string(), label_font, label_col, max_label_w);

        let label_pos = Pos2::new(
            rect.min.x + 10.0,
            rect.center().y - label_galley.size().y * 0.5,
        );
        ui.painter()
            .with_clip_rect(Rect::from_min_size(
                Pos2::new(rect.min.x + 8.0, rect.min.y),
                vec2(max_label_w + 4.0, rect.height()),
            ))
            .galley(label_pos, label_galley, label_col);

        let count_pos = Pos2::new(
            rect.max.x - 10.0 - count_galley.size().x,
            rect.center().y - count_galley.size().y * 0.5,
        );
        ui.painter()
            .galley(count_pos, count_galley, colors.fg_muted);
    }

    response
}

fn render_pending_changes_bar(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let dirty_count = state.draft_values.len();
    let has_protected_dirty = state.draft_values.keys().any(|name| {
        snapshot
            .params
            .iter()
            .find(|p| &p.name == name)
            .is_some_and(|p| p.is_protected)
    });

    shared::card_frame(colors)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                let (dot_rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 4.0, colors.accent);

                ui.label(
                    RichText::new(i18n::params_dirty_count(dirty_count))
                        .font(theme::font_body_semibold())
                        .color(colors.fg),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                    if !state.is_writing {
                        if shared::primary_button(ui, colors, i18n::t(Key::ParamsWriteBtn))
                            .clicked()
                        {
                            if has_protected_dirty {
                                state.show_confirm_critical = true;
                            } else {
                                write_drafts_to_vehicle(state, session, false);
                            }
                        }
                    } else {
                        let disabled_btn = egui::Button::new(
                            RichText::new(i18n::t(Key::ParamsWritingBtn))
                                .color(colors.fg_muted.gamma_multiply(0.55))
                                .font(theme::font_body_semibold()),
                        )
                        .fill(colors.surface2.gamma_multiply(0.60))
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(0.0, 32.0));
                        ui.add_enabled(false, disabled_btn);
                    }

                    if shared::secondary_button(ui, colors, i18n::t(Key::ConfirmCancel)).clicked() {
                        state.draft_values.clear();
                        state.draft_text.clear();
                        state.show_review_dialog = false;
                        state.show_confirm_critical = false;
                    }

                    if shared::ghost_button(ui, colors, icons::EYE, i18n::t(Key::ParamsReviewBtn))
                        .clicked()
                    {
                        state.show_review_dialog = true;
                    }
                });
            });
        });
}

fn render_table_area(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.set_height(non_neg(ui.available_height()));

        if let ParamPullStatus::Pulling { received, total } = snapshot.param_pull_status {
            let progress = if total > 0 {
                received as f32 / total as f32
            } else {
                0.1
            };
            let prog_text = i18n::params_pulling_progress(received, total);
            ui.add_space(4.0);
            ui.add(ProgressBar::new(progress).text(prog_text).animate(true));
            ui.add_space(6.0);
        }

        if snapshot.status != SessionStatus::Connected {
            shared::empty_state(
                ui,
                colors,
                Some(icons::DISCONNECT),
                i18n::t(Key::ParamsEmptyDisconnected),
                None,
                None,
            );
            return;
        }

        if snapshot.params.is_empty() {
            shared::empty_state(
                ui,
                colors,
                Some(icons::PARAMS),
                i18n::t(Key::ParamsEmptyNoParams),
                None,
                None,
            );
            return;
        }

        let filtered_params = filter_params(
            &snapshot.params,
            &state.selection,
            &state.search_query,
            &state.draft_values,
            &state.favorites,
        );

        if filtered_params.is_empty() {
            shared::empty_state(
                ui,
                colors,
                Some(icons::SEARCH),
                i18n::t(Key::ParamsEmptyNoMatch),
                None,
                None,
            );
            return;
        }

        let scroll_target_idx = state
            .scroll_to_param
            .take()
            .and_then(|target| filtered_params.iter().position(|p| p.name == target));

        let total_rows = filtered_params.len();
        let table_rect = ui.available_rect_before_wrap();
        let pointer_pos = ui.ctx().input(|i| i.pointer.hover_pos());
        let header_font = FontId::new(11.5, theme::semibold());

        let mut builder = TableBuilder::new(ui)
            .id_salt("params_virtual_table")
            .striped(false)
            .resizable(true)
            .auto_shrink([false, false])
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::initial(175.0).at_least(130.0).resizable(true)) // Ad
            .column(Column::initial(195.0).at_least(145.0).resizable(true)) // Değer
            .column(Column::initial(60.0).at_least(45.0).resizable(true)) // Birim
            .column(Column::initial(100.0).at_least(75.0).resizable(true)) // Aralık
            .column(Column::remainder().at_least(160.0)); // Açıklama

        if let Some(row_idx) = scroll_target_idx {
            builder = builder.scroll_to_row(row_idx, Some(Align::Center));
        }

        builder
            .header(30.0, |mut header| {
                let draw_header_border = |ui: &mut Ui| {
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
                    draw_header_border(ui);
                    ui.label(
                        RichText::new(i18n::t(Key::AnalysisSortName))
                            .font(header_font.clone())
                            .color(colors.fg_muted),
                    );
                });
                header.col(|ui| {
                    draw_header_border(ui);
                    ui.label(
                        RichText::new(i18n::t(Key::ParamsColValue))
                            .font(header_font.clone())
                            .color(colors.fg_muted),
                    );
                });
                header.col(|ui| {
                    draw_header_border(ui);
                    ui.label(
                        RichText::new(i18n::t(Key::ParamsColUnits))
                            .font(header_font.clone())
                            .color(colors.fg_muted),
                    );
                });
                header.col(|ui| {
                    draw_header_border(ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(i18n::t(Key::ParamsColRange))
                                .font(header_font.clone())
                                .color(colors.fg_muted),
                        );
                    });
                });
                header.col(|ui| {
                    draw_header_border(ui);
                    ui.label(
                        RichText::new(i18n::t(Key::ParamsColDesc))
                            .font(header_font.clone())
                            .color(colors.fg_muted),
                    );
                });
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, total_rows, |mut row| {
                    let row_idx = row.index();
                    let Some(&param) = filtered_params.get(row_idx) else {
                        return;
                    };
                    let param_name = param.name.clone();
                    let is_dirty = state.draft_values.contains_key(&param_name);
                    let current_draft = state.draft_values.get(&param_name).copied();
                    let effective_val = current_draft.unwrap_or(param.value);
                    let is_fav = state.favorites.contains(&param_name);
                    let is_highlighted = state
                        .highlighted_param
                        .as_ref()
                        .is_some_and(|(n, _)| n == &param_name);

                    let paint_cell_bg = |ui: &mut Ui| {
                        let cell_rect = ui.max_rect();
                        let row_hovered = pointer_pos.is_some_and(|p| {
                            p.x >= table_rect.min.x
                                && p.x <= table_rect.max.x
                                && p.y >= cell_rect.min.y
                                && p.y <= cell_rect.max.y
                        });
                        if row_hovered {
                            ui.painter().rect_filled(
                                cell_rect,
                                CornerRadius::ZERO,
                                colors.surface_hover,
                            );
                        } else if is_highlighted {
                            ui.painter()
                                .rect_filled(cell_rect, CornerRadius::ZERO, colors.info_bg);
                        }
                    };

                    // Col 0: Ad (Favorite star + Lock if protected + Name)
                    row.col(|ui| {
                        paint_cell_bg(ui);

                        if is_dirty {
                            let (rect, _) = ui.allocate_exact_size(vec2(3.0, 24.0), Sense::hover());
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(1), colors.accent);
                        }

                        // Favorite star toggle
                        let (star_rect, star_resp) =
                            ui.allocate_exact_size(vec2(18.0, 22.0), Sense::click());
                        let star_resp = star_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let star_col = if is_fav {
                            colors.accent
                        } else if star_resp.hovered() {
                            colors.fg
                        } else {
                            colors.fg_muted
                        };
                        shared::paint_star(ui.painter(), star_rect.center(), 5.5, is_fav, star_col);
                        if star_resp
                            .on_hover_text(if is_fav {
                                i18n::t(Key::ParamsUnfavTooltip)
                            } else {
                                i18n::t(Key::ParamsFavTooltip)
                            })
                            .clicked()
                        {
                            if is_fav {
                                state.favorites.remove(&param_name);
                            } else {
                                state.favorites.insert(param_name.clone());
                            }
                        }

                        if param.is_protected {
                            ui.label(RichText::new(icons::LOCK).size(12.0).color(colors.warn))
                                .on_hover_text(i18n::t(Key::ParamsProtectedTooltip));
                        }

                        let label_col = if is_dirty { colors.accent } else { colors.fg };
                        ui.add(
                            egui::Label::new(
                                RichText::new(&param.name)
                                    .font(theme::font_body_semibold())
                                    .color(label_col),
                            )
                            .truncate(),
                        );
                    });

                    // Col 1: Değer (Inline editor + old value struck in fg_muted when changed)
                    row.col(|ui| {
                        paint_cell_bg(ui);

                        let enum_opts = param.enum_values();
                        let val_color = if is_dirty { colors.accent } else { colors.fg };

                        if !enum_opts.is_empty() {
                            let unknown_label;
                            let current_label = match enum_opts
                                .iter()
                                .find(|(code, _)| (*code - effective_val).abs() < 1e-6)
                            {
                                Some((_, desc)) => desc.as_str(),
                                None => {
                                    unknown_label = i18n::params_unknown_enum(&format_param_value(
                                        effective_val as f32,
                                    ));
                                    unknown_label.as_str()
                                }
                            };

                            let combo_id = Id::new(format!("enum_combo_{}", param.name));
                            let combo_w = if is_dirty { 96.0 } else { 140.0 };
                            egui::ComboBox::from_id_salt(combo_id)
                                .width(combo_w)
                                .selected_text(
                                    RichText::new(current_label)
                                        .font(theme::font_body())
                                        .color(val_color),
                                )
                                .show_ui(ui, |ui| {
                                    for (code, desc) in enum_opts {
                                        let selected = (*code - effective_val).abs() < 1e-6;
                                        let item_label = format!(
                                            "{}: {}",
                                            format_param_value(*code as f32),
                                            desc
                                        );
                                        if ui
                                            .selectable_label(
                                                selected,
                                                RichText::new(item_label).font(theme::font_body()),
                                            )
                                            .clicked()
                                        {
                                            if (*code - param.value).abs() < 1e-6 {
                                                state.draft_values.remove(&param_name);
                                                state.draft_text.remove(&param_name);
                                            } else {
                                                state
                                                    .draft_values
                                                    .insert(param_name.clone(), *code);
                                                state.draft_text.insert(
                                                    param_name.clone(),
                                                    format_param_value(*code as f32),
                                                );
                                            }
                                        }
                                    }
                                });
                        } else {
                            let mut text = state
                                .draft_text
                                .get(&param_name)
                                .cloned()
                                .unwrap_or_else(|| format_param_value(effective_val as f32));

                            let edit_w = if is_dirty { 84.0 } else { 120.0 };
                            let resp = ui
                                .scope(|ui| {
                                    if is_dirty {
                                        ui.visuals_mut().override_text_color = Some(colors.accent);
                                    }
                                    ui.add(
                                        egui::TextEdit::singleline(&mut text)
                                            .font(theme::font_value_small())
                                            .text_color(val_color)
                                            .desired_width(edit_w)
                                            .horizontal_align(Align::RIGHT),
                                    )
                                })
                                .inner;

                            if resp.changed() {
                                state.draft_text.insert(param_name.clone(), text.clone());
                                if let Ok(num) = text.trim().parse::<f64>() {
                                    if (num - param.value).abs() < 1e-6 {
                                        state.draft_values.remove(&param_name);
                                    } else {
                                        state.draft_values.insert(param_name.clone(), num);
                                    }
                                }
                            }
                        }

                        if is_dirty {
                            let old_str = format_param_value(param.value as f32);
                            ui.label(
                                RichText::new(old_str)
                                    .font(FontId::new(11.5, theme::mono()))
                                    .color(colors.fg_muted)
                                    .strikethrough(),
                            );

                            let undo_btn = egui::Button::new(
                                RichText::new(icons::UNDO).size(12.0).color(colors.fg_muted),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .min_size(vec2(20.0, 20.0));
                            if ui
                                .add(undo_btn)
                                .on_hover_text(i18n::t(Key::ParamsRevertTooltip))
                                .clicked()
                            {
                                state.draft_values.remove(&param_name);
                                state.draft_text.remove(&param_name);
                            }
                        }

                        if let Some(res) = state.write_results.get(&param_name) {
                            match res {
                                ParamWriteStatus::Ok => {
                                    ui.label(
                                        RichText::new(icons::CHECK).size(12.0).color(colors.ok),
                                    )
                                    .on_hover_text(i18n::t(Key::ParamsWriteOkTooltip));
                                }
                                ParamWriteStatus::Mismatch { requested, actual } => {
                                    let tip = i18n::params_write_mismatch_tip(
                                        &format_param_value(*requested as f32),
                                        &format_param_value(*actual as f32),
                                    );
                                    ui.label(
                                        RichText::new(icons::WARNING)
                                            .size(12.0)
                                            .color(colors.danger),
                                    )
                                    .on_hover_text(tip);
                                }
                                ParamWriteStatus::Timeout => {
                                    ui.label(
                                        RichText::new(icons::CLOCK).size(12.0).color(colors.danger),
                                    )
                                    .on_hover_text(i18n::t(Key::ParamsWriteTimeoutTooltip));
                                }
                                ParamWriteStatus::Error(e) => {
                                    ui.label(
                                        RichText::new(icons::CLOSE).size(12.0).color(colors.danger),
                                    )
                                    .on_hover_text(e);
                                }
                            }
                        }
                    });

                    // Col 2: Birim
                    row.col(|ui| {
                        paint_cell_bg(ui);
                        ui.label(
                            RichText::new(param.units_str())
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        );
                    });

                    // Col 3: Aralık (mono right-aligned)
                    row.col(|ui| {
                        paint_cell_bg(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format_param_range(param))
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg_muted),
                            );
                        });
                    });

                    // Col 4: Açıklama (wraps, 2 lines max, full text on hover)
                    row.col(|ui| {
                        paint_cell_bg(ui);
                        let desc = param.description_str();
                        let avail_w = ui.available_width();
                        let job = description_layout_job(
                            desc,
                            avail_w,
                            theme::font_meta(),
                            colors.fg_muted,
                        );
                        let resp = ui.add(egui::Label::new(job));
                        let full_doc = param.full_doc_str();
                        let hover_text = if !full_doc.is_empty() { full_doc } else { desc };
                        if !hover_text.is_empty() {
                            resp.on_hover_text(hover_text);
                        }
                    });
                });
            });
    });
}

fn write_drafts_to_vehicle(
    state: &mut ParametersPageState,
    session: &Session,
    confirm_critical: bool,
) {
    let client = session.param_client();
    let Some(pc) = client else {
        if session.snapshot().status == SessionStatus::Connected {
            state.set_toast(i18n::t(Key::FlyPermissionDenied), true);
        } else {
            state.set_toast(i18n::t(Key::FlyNoVehicleConnected), true);
        }
        return;
    };

    let drafts: Vec<(String, f64)> = state
        .draft_values
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();

    if drafts.is_empty() {
        return;
    }

    state.is_writing = true;

    for (name, val) in drafts {
        let pc_clone = pc.clone();
        let name_clone = name.clone();
        tokio::spawn(async move {
            let res = pc_clone.set(&name_clone, val, confirm_critical).await;
            match res {
                Ok(_) => {
                    tracing::info!("Parameter {name_clone} set successfully to {val}");
                }
                Err(e) => {
                    tracing::warn!("Failed to set {name_clone}: {e}");
                }
            }
        });
    }

    state.draft_values.clear();
    state.draft_text.clear();
    state.is_writing = false;
    state.set_toast(i18n::t(Key::ParamsSentToast), false);
}

fn render_review_dialog(
    ctx: &egui::Context,
    state: &mut ParametersPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let mut items: Vec<(String, f64, f64, bool)> = state
        .draft_values
        .iter()
        .map(|(name, &new_val)| {
            let p = snapshot.params.iter().find(|p| &p.name == name);
            let old_val = p.map(|x| x.value).unwrap_or(new_val);
            let is_prot = p.is_some_and(|x| x.is_protected);
            (name.clone(), old_val, new_val, is_prot)
        })
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));

    let has_protected = items.iter().any(|(_, _, _, p)| *p);
    let mut remove_name: Option<String> = None;

    let res = shared::modal_with(
        ctx,
        colors,
        &ModalSpec {
            id: Id::new("params_review_changes_modal"),
            title: i18n::t(Key::ParamsReviewModalTitle),
            width: 500.0,
            tone: ModalTone::Neutral,
            action_label: Some(i18n::t(Key::ParamsWriteBtn)),
            action_enabled: !items.is_empty() && !state.is_writing,
            allow_enter_confirm: false,
        },
        |ui| {
            ui.label(
                RichText::new(i18n::params_review_count(items.len()))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            ui.add_space(8.0);

            egui::ScrollArea::vertical()
                .id_salt("params_review_scroll")
                .max_height(240.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                    for (name, old_val, new_val, is_prot) in &items {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                            if *is_prot {
                                ui.label(RichText::new(icons::LOCK).size(12.0).color(colors.warn));
                            }
                            ui.label(
                                RichText::new(name)
                                    .font(theme::font_body_semibold())
                                    .color(colors.fg),
                            );

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                let undo_btn = egui::Button::new(
                                    RichText::new(icons::UNDO).size(12.0).color(colors.fg_muted),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .min_size(vec2(20.0, 20.0));
                                if ui
                                    .add(undo_btn)
                                    .on_hover_text(i18n::t(Key::ParamsRevertDraftTooltip))
                                    .clicked()
                                {
                                    remove_name = Some(name.clone());
                                }

                                ui.label(
                                    RichText::new(format_param_value(*new_val as f32))
                                        .font(theme::font_value_small())
                                        .color(colors.accent),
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
                        ui.separator();
                    }
                });
        },
    );

    if let Some(name) = remove_name {
        state.draft_values.remove(&name);
        state.draft_text.remove(&name);
        if state.draft_values.is_empty() {
            state.show_review_dialog = false;
        }
    }

    match res {
        ModalResult::Confirmed => {
            state.show_review_dialog = false;
            if has_protected {
                state.show_confirm_critical = true;
            } else {
                write_drafts_to_vehicle(state, session, false);
            }
        }
        ModalResult::Cancelled => {
            state.show_review_dialog = false;
        }
        ModalResult::Open => {}
    }
}

fn render_confirm_critical_dialog(
    ctx: &egui::Context,
    state: &mut ParametersPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let mut close = false;
    let mut confirmed = false;

    egui::Window::new(i18n::t(Key::ParamsCritWindowTitle))
        .id(Id::new("confirm_critical_params_modal"))
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .resizable(false)
        .collapsible(false)
        .order(Order::Foreground)
        .fixed_size(vec2(440.0, 260.0))
        .show(ctx, |ui| {
            Frame::NONE
                .fill(colors.surface)
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icons::LOCK).size(18.0).color(colors.danger));
                            ui.label(
                                RichText::new(i18n::t(Key::ParamsCritHeading))
                                    .font(FontId::new(16.0, theme::semibold()))
                                    .color(colors.danger),
                            );
                        });

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(i18n::t(Key::ParamsCritDesc))
                                .font(theme::font_body())
                                .color(colors.fg),
                        );

                        ui.add_space(6.0);
                        for (name, val) in &state.draft_values {
                            let is_prot = snapshot
                                .params
                                .iter()
                                .find(|p| &p.name == name)
                                .is_some_and(|p| p.is_protected);
                            if is_prot {
                                ui.label(
                                    RichText::new(format!(
                                        "- {name}: {}",
                                        format_param_value(*val as f32)
                                    ))
                                    .font(theme::font_value_small())
                                    .color(colors.warn),
                                );
                            }
                        }

                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if shared::danger_button(
                                ui,
                                colors,
                                i18n::t(Key::ParamsCritConfirmWrite),
                            )
                            .clicked()
                            {
                                confirmed = true;
                                close = true;
                            }

                            if shared::secondary_button(ui, colors, i18n::t(Key::Cancel)).clicked()
                            {
                                close = true;
                            }
                        });
                    });
                });
        });

    if close {
        state.show_confirm_critical = false;
    }
    if confirmed {
        write_drafts_to_vehicle(state, session, true);
    }
}

fn render_diff_dialog(ctx: &egui::Context, state: &mut ParametersPageState, colors: &ThemeColors) {
    let mut close = false;
    let mut apply = false;

    if let Some(diff_state) = &mut state.diff_dialog {
        egui::Window::new(&diff_state.title)
            .id(Id::new("param_diff_dialog_modal"))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .resizable(true)
            .collapsible(false)
            .order(Order::Foreground)
            .default_size(vec2(520.0, 380.0))
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(colors.surface)
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(i18n::params_diff_count(diff_state.diffs.len()))
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            );

                            ui.add_space(6.0);

                            ui.horizontal(|ui| {
                                if shared::secondary_button(
                                    ui,
                                    colors,
                                    i18n::t(Key::ParamsDiffSelectAll),
                                )
                                .clicked()
                                {
                                    diff_state.selected_names =
                                        diff_state.diffs.iter().map(|d| d.name.clone()).collect();
                                }
                                if shared::secondary_button(
                                    ui,
                                    colors,
                                    i18n::t(Key::ParamsDiffClearSel),
                                )
                                .clicked()
                                {
                                    diff_state.selected_names.clear();
                                }
                            });

                            ui.add_space(6.0);

                            egui::ScrollArea::vertical()
                                .max_height(220.0)
                                .show(ui, |ui| {
                                    for diff in &diff_state.diffs {
                                        let mut checked =
                                            diff_state.selected_names.contains(&diff.name);
                                        ui.horizontal(|ui| {
                                            if ui.checkbox(&mut checked, "").changed() {
                                                if checked {
                                                    diff_state
                                                        .selected_names
                                                        .insert(diff.name.clone());
                                                } else {
                                                    diff_state.selected_names.remove(&diff.name);
                                                }
                                            }

                                            if diff.is_protected {
                                                ui.label(
                                                    RichText::new(icons::LOCK)
                                                        .size(11.0)
                                                        .color(colors.warn),
                                                );
                                            }

                                            ui.label(
                                                RichText::new(&diff.name)
                                                    .font(theme::font_body_semibold())
                                                    .color(colors.fg),
                                            );
                                            let cur_str = diff
                                                .current_value
                                                .map(|v| format_param_value(v as f32))
                                                .unwrap_or_else(|| {
                                                    i18n::t(Key::ParamsDiffMissingValue).to_string()
                                                });
                                            let file_str =
                                                format_param_value(diff.file_value as f32);
                                            ui.label(
                                                RichText::new(cur_str)
                                                    .font(theme::font_value_small())
                                                    .color(colors.fg_muted),
                                            );
                                            ui.label(
                                                RichText::new(icons::ARROW_RIGHT)
                                                    .size(12.0)
                                                    .color(colors.fg_muted),
                                            );
                                            ui.label(
                                                RichText::new(file_str)
                                                    .font(theme::font_value_small())
                                                    .color(colors.info),
                                            );
                                        });
                                    }
                                });

                            ui.add_space(10.0);

                            let has_protected = diff_state.diffs.iter().any(|d| {
                                diff_state.selected_names.contains(&d.name) && d.is_protected
                            });

                            if has_protected {
                                ui.checkbox(
                                    &mut diff_state.confirm_critical,
                                    RichText::new(i18n::t(Key::ParamsDiffConfirmCritical))
                                        .font(theme::font_meta())
                                        .color(colors.warn),
                                );
                            }

                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                let n = diff_state.selected_names.len();
                                let btn_label = i18n::params_diff_apply_btn(n);
                                let can_apply =
                                    n > 0 && (!has_protected || diff_state.confirm_critical);

                                if can_apply {
                                    if shared::primary_button(ui, colors, &btn_label).clicked() {
                                        apply = true;
                                    }
                                } else {
                                    let disabled_btn = egui::Button::new(
                                        RichText::new(&btn_label)
                                            .color(colors.fg_muted)
                                            .font(theme::font_body_semibold()),
                                    )
                                    .fill(colors.surface2)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(vec2(0.0, 32.0));
                                    ui.add_enabled(false, disabled_btn);
                                }

                                if shared::secondary_button(ui, colors, i18n::t(Key::Close))
                                    .clicked()
                                {
                                    close = true;
                                }
                            });
                        });
                    });
            });
    }

    if apply {
        if let Some(diff_state) = state.diff_dialog.take() {
            for diff in diff_state.diffs {
                if diff_state.selected_names.contains(&diff.name) {
                    state
                        .draft_values
                        .insert(diff.name.clone(), diff.file_value);
                    state.draft_text.insert(
                        diff.name.clone(),
                        format_param_value(diff.file_value as f32),
                    );
                }
            }
            state.set_toast(i18n::t(Key::ParamsDiffAppliedToast), false);
        }
    } else if close {
        state.diff_dialog = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunar_app::params::ParamValue;

    fn make_param(name: &str, value: f32) -> UiParam {
        UiParam::from_param_value(&ParamValue {
            name: name.to_string(),
            value: value as f64,
            raw_f32: value,
            param_type: 9,
            index: 0,
        })
    }

    #[test]
    fn test_format_param_value_integers_and_floats() {
        assert_eq!(format_param_value(0.0), "0");
        assert_eq!(format_param_value(-0.0), "0");
        assert_eq!(format_param_value(1.0), "1");
        assert_eq!(format_param_value(-1.0), "-1");
        assert_eq!(format_param_value(1500.0), "1500");
        assert_eq!(format_param_value(0.1_f32), "0.1");
        assert_eq!(format_param_value(202.5_f32), "202.5");
        assert_eq!(format_param_value(0.000125_f32), "0.000125");
        assert_eq!(format_param_value(-0.25_f32), "-0.25");
        assert_eq!(format_param_value(0.1234567_f32), "0.123457");
        assert_eq!(format_param_value(1234.567_f32), "1234.57");
        assert_eq!(format_param_value(1000000.0_f32), "1000000");
    }

    #[test]
    fn test_param_group_prefix_and_grouping() {
        assert_eq!(param_group_prefix("ACRO_BAL_PITCH"), "ACRO");
        assert_eq!(param_group_prefix("FS_THR_ENABLE"), "FS");
        assert_eq!(param_group_prefix("SINGLE"), "SINGLE");

        let params = vec![
            make_param("BATT_CAPACITY", 5000.0),
            make_param("ACRO_BAL_PITCH", 1.0),
            make_param("BATT_LOW_VOLT", 10.5),
            make_param("FS_THR_ENABLE", 1.0),
        ];
        let groups = compute_param_groups(&params);
        assert_eq!(
            groups,
            vec![
                ("ACRO".to_string(), 1),
                ("BATT".to_string(), 2),
                ("FS".to_string(), 1),
            ]
        );
    }

    #[test]
    fn test_filter_params_groups_and_search_across_all() {
        let params = vec![
            make_param("ACRO_BAL_PITCH", 1.0),
            make_param("BATT_LOW_VOLT", 10.5),
            make_param("FS_THR_ENABLE", 1.0),
        ];
        let mut drafts = HashMap::new();
        drafts.insert("ACRO_BAL_PITCH".to_string(), 1.5);
        let mut favs = HashSet::new();
        favs.insert("BATT_LOW_VOLT".to_string());

        let by_group = filter_params(
            &params,
            &ParamSidebarSelection::Group("BATT".to_string()),
            "",
            &drafts,
            &favs,
        );
        assert_eq!(by_group.len(), 1);
        assert_eq!(by_group[0].name, "BATT_LOW_VOLT");

        let by_changed =
            filter_params(&params, &ParamSidebarSelection::Changed, "", &drafts, &favs);
        assert_eq!(by_changed.len(), 1);
        assert_eq!(by_changed[0].name, "ACRO_BAL_PITCH");

        let by_fav = filter_params(
            &params,
            &ParamSidebarSelection::Favorites,
            "",
            &drafts,
            &favs,
        );
        assert_eq!(by_fav.len(), 1);
        assert_eq!(by_fav[0].name, "BATT_LOW_VOLT");

        // Search ignores group filter and matches across all groups
        let searched = filter_params(
            &params,
            &ParamSidebarSelection::Group("ACRO".to_string()),
            "FS_THR",
            &drafts,
            &favs,
        );
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].name, "FS_THR_ENABLE");
    }
}
