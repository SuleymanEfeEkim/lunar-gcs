//! Parametreler (Parameters) page with virtualised table, inline editing,
//! toolbar filters, failsafe pre-arm verification, and file diffing.

use std::collections::{HashMap, HashSet};

use egui::{
    Align, Align2, CornerRadius, Frame, Id, Layout, Margin, Order, Pos2, ProgressBar, RichText,
    Sense, Stroke, Ui, vec2,
};
use egui_extras::{Column, TableBuilder};
use lunar_app::params::{
    ParamDiff, ParamFilter, ParamPullStatus, ParamWriteStatus, UiParam, diff_params,
    format_param_file, parse_param_file,
};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};

use crate::icons;
use crate::theme::ThemeColors;

/// State for the diff comparison dialog.
pub struct DiffDialogState {
    pub title: String,
    pub diffs: Vec<ParamDiff>,
    pub selected_names: HashSet<String>,
    pub confirm_critical: bool,
}

/// Persistent state of the Parameters page across frames.
pub struct ParametersPageState {
    pub search_query: String,
    pub active_filter: ParamFilter,
    pub draft_values: HashMap<String, f64>,
    pub draft_text: HashMap<String, String>,
    pub write_results: HashMap<String, ParamWriteStatus>,
    pub is_writing: bool,
    pub show_confirm_critical: bool,
    pub diff_dialog: Option<DiffDialogState>,
    pub status_toast: Option<(String, bool, std::time::Instant)>,
    pub failsafe_collapsed: bool,
    pub failsafe_collapse_initialized: bool,
}

impl Default for ParametersPageState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            active_filter: ParamFilter::All,
            draft_values: HashMap::new(),
            draft_text: HashMap::new(),
            write_results: HashMap::new(),
            is_writing: false,
            show_confirm_critical: false,
            diff_dialog: None,
            status_toast: None,
            failsafe_collapsed: false,
            failsafe_collapse_initialized: false,
        }
    }
}

impl ParametersPageState {
    pub fn set_toast(&mut self, text: impl Into<String>, is_error: bool) {
        self.status_toast = Some((text.into(), is_error, std::time::Instant::now()));
    }
}

pub fn render_parameters_page(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    if !state.failsafe_collapse_initialized {
        #[allow(deprecated)]
        {
            state.failsafe_collapsed = ui.ctx().screen_rect().height() < 800.0;
        }
        state.failsafe_collapse_initialized = true;
    }

    // Dismiss toast after 5 seconds
    if let Some((_, _, at)) = state.status_toast
        && at.elapsed().as_secs_f32() > 5.0
    {
        state.status_toast = None;
    }

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

        // 1. Page Header with Title and Subtitle
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Parametreler")
                        .size(20.0)
                        .strong()
                        .color(colors.fg),
                );
                ui.label(
                    RichText::new("Araç yapılandırma parametrelerini görüntüleyin ve düzenleyin")
                        .size(13.0)
                        .color(colors.fg_muted),
                );
            });

            // Status toast notification banner in top right
            if let Some((msg, is_err, _)) = &state.status_toast {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let bg = if *is_err {
                        colors.danger_bg
                    } else {
                        colors.ok_bg
                    };
                    let stroke = if *is_err { colors.danger } else { colors.ok };
                    let text_color = if *is_err { colors.danger } else { colors.ok };
                    Frame::NONE
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, stroke))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).size(12.0).strong().color(text_color));
                        });
                });
            }
        });

        // 2. Failsafe Pre-Arm Verification Panel
        render_failsafe_panel(ui, state, snapshot, colors);

        // 3. Toolbar: actions, search box, filter chips, write button
        render_toolbar(ui, state, session, snapshot, colors);

        // 4. Main Body: Virtualised Table or Empty/Loading State
        render_table_area(ui, state, session, snapshot, colors);
    });

    // 5. In-App Critical Parameter Confirmation Dialog
    if state.show_confirm_critical {
        render_confirm_critical_dialog(ui.ctx(), state, session, snapshot, colors);
    }

    // 6. Diff Comparison Dialog
    if state.diff_dialog.is_some() {
        render_diff_dialog(ui.ctx(), state, colors);
    }
}

fn render_failsafe_panel(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    if snapshot.status != SessionStatus::Connected {
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::INFO).size(14.0).color(colors.fg_muted));
                    ui.label(
                        RichText::new("Failsafe durumu bilinmiyor — araç bağlı değil.")
                            .size(13.0)
                            .color(colors.fg_muted),
                    );
                });
            });
        return;
    }

    // "Failsafe durumu bilinmiyor" until a complete pull — never "all safe" without data
    let pull_incomplete = snapshot.params.is_empty()
        || matches!(
            snapshot.param_pull_status,
            ParamPullStatus::Pulling { .. }
                | ParamPullStatus::Incomplete { .. }
                | ParamPullStatus::Idle
        );

    if pull_incomplete {
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::INFO).size(14.0).color(colors.info));
                    ui.label(
                        RichText::new(
                            "Failsafe durumu bilinmiyor — parametreler araçtan tam indirilince kontrol edilir.",
                        )
                        .size(13.0)
                        .color(colors.fg_muted),
                    );
                });
            });
        return;
    }

    if snapshot.failsafe_issues.is_empty() {
        Frame::NONE
            .fill(colors.ok_bg)
            .stroke(Stroke::new(1.0_f32, colors.ok))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(icons::CHECK)
                            .size(14.0)
                            .strong()
                            .color(colors.ok),
                    );
                    ui.label(
                        RichText::new("Tüm kritik failsafe parametreleri doğru yapılandırılmış.")
                            .size(13.0)
                            .strong()
                            .color(colors.ok),
                    );
                });
            });
        return;
    }

    let danger_count = snapshot
        .failsafe_issues
        .iter()
        .filter(|i| i.severity == lunar_app::params::FailsafeSeverity::Danger)
        .count();
    let warn_count = snapshot
        .failsafe_issues
        .iter()
        .filter(|i| i.severity == lunar_app::params::FailsafeSeverity::Warn)
        .count();

    let bg = if danger_count > 0 {
        colors.danger_bg
    } else {
        colors.warn_bg
    };
    let stroke = if danger_count > 0 {
        colors.danger
    } else {
        colors.warn
    };
    let text_col = if danger_count > 0 {
        colors.danger
    } else {
        colors.warn
    };

    Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                let arrow = if state.failsafe_collapsed {
                    icons::CARET_RIGHT
                } else {
                    icons::CARET_DOWN
                };
                let header_text = format!(
                    "Failsafe yapılandırma uyarısı ({} kritik, {} dikkat)",
                    danger_count, warn_count
                );

                let header_resp = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                        ui.label(RichText::new(arrow).size(12.0).color(text_col));
                        ui.label(
                            RichText::new(icons::WARNING)
                                .size(14.0)
                                .strong()
                                .color(text_col),
                        );
                        ui.label(
                            RichText::new(header_text)
                                .size(13.0)
                                .strong()
                                .color(text_col),
                        );
                    })
                    .response;

                if ui
                    .interact(
                        header_resp.rect,
                        ui.id().with("failsafe_bar_toggle"),
                        Sense::click(),
                    )
                    .clicked()
                {
                    state.failsafe_collapsed = !state.failsafe_collapsed;
                }

                if !state.failsafe_collapsed {
                    ui.add_space(4.0);
                    for issue in &snapshot.failsafe_issues {
                        ui.horizontal(|ui| {
                            let (badge, b_col) = match issue.severity {
                                lunar_app::params::FailsafeSeverity::Danger => {
                                    ("Tehlike", colors.danger)
                                }
                                lunar_app::params::FailsafeSeverity::Warn => {
                                    ("Dikkat", colors.warn)
                                }
                                lunar_app::params::FailsafeSeverity::Info => ("Bilgi", colors.info),
                            };
                            ui.label(RichText::new(badge).size(11.0).strong().color(b_col));
                            if ui
                                .button(
                                    RichText::new(&issue.param)
                                        .size(12.0)
                                        .underline()
                                        .color(colors.fg),
                                )
                                .on_hover_text("Parametreyi tabloda bul")
                                .clicked()
                            {
                                state.search_query = issue.param.clone();
                            }
                            ui.label(RichText::new(&issue.message_tr).size(12.0).color(colors.fg));
                        });
                    }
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
    let dirty_count = state.draft_values.len();
    let total_params = snapshot.params.len();

    Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                // "Yeniden indir" button
                let is_pulling =
                    matches!(snapshot.param_pull_status, ParamPullStatus::Pulling { .. });
                if ui
                    .add_enabled(
                        !is_pulling,
                        egui::Button::new(format!("{} Yeniden indir", icons::DOWNLOAD)),
                    )
                    .on_hover_text("Tüm parametreleri araçtan tekrar çek")
                    .clicked()
                {
                    session.pull_params();
                }

                // "Kaydet (.param)" button
                if ui
                    .button(format!("{} Kaydet (.param)", icons::SAVE))
                    .on_hover_text("Mevcut parametreleri .param dosyası olarak dışa aktar")
                    .clicked()
                {
                    let floats: HashMap<String, f64> = snapshot
                        .params
                        .iter()
                        .map(|p| (p.name.clone(), p.value))
                        .collect();
                    if floats.is_empty() {
                        state.set_toast("Dışa aktarılacak parametre bulunamadı", true);
                    } else if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Parametre Dosyası", &["param"])
                        .set_file_name("parameters.param")
                        .save_file()
                    {
                        let content = format_param_file(&floats);
                        match std::fs::write(&path, content) {
                            Ok(()) => {
                                state.set_toast(
                                    format!("Parametreler kaydedildi: {}", path.display()),
                                    false,
                                );
                            }
                            Err(e) => {
                                state.set_toast(format!("Kaydetme hatası: {e}"), true);
                            }
                        }
                    }
                }

                // "Karşılaştır (.param)" button
                if ui
                    .button(format!("{} Karşılaştır (.param)", icons::COMPARE))
                    .on_hover_text("Aracı bir .param dosyası ile karşılaştır")
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Parametre Dosyası", &["param"])
                        .pick_file()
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
                                    title: format!("Karşılaştırma: {}", path.display()),
                                    diffs,
                                    selected_names,
                                    confirm_critical: false,
                                });
                            }
                            Err(e) => {
                                state.set_toast(format!("Ayrıştırma hatası: {e}"), true);
                            }
                        },
                        Err(e) => {
                            state.set_toast(format!("Dosya okunamadı: {e}"), true);
                        }
                    }
                }

                ui.separator();

                // Search box
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    ui.label(RichText::new(icons::SEARCH).color(colors.fg_muted));
                    ui.add_sized(
                        vec2(180.0, 36.0),
                        egui::TextEdit::singleline(&mut state.search_query)
                            .hint_text(RichText::new("Parametre ara…").color(colors.fg_muted))
                            .vertical_align(egui::Align::Center),
                    );
                    if !state.search_query.is_empty()
                        && ui
                            .button(icons::CLOSE)
                            .on_hover_text("Aramayı temizle")
                            .clicked()
                    {
                        state.search_query.clear();
                    }
                });

                // Right aligned primary write button
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let has_protected_dirty = state.draft_values.keys().any(|name| {
                        snapshot
                            .params
                            .iter()
                            .find(|p| &p.name == name)
                            .is_some_and(|p| p.is_protected)
                    });

                    let write_btn_text = format!("Yaz ({dirty_count})");
                    let can_write = dirty_count > 0 && !state.is_writing;
                    let write_btn = egui::Button::new(
                        RichText::new(&write_btn_text)
                            .size(13.0)
                            .strong()
                            .color(if can_write {
                                colors.info
                            } else {
                                colors.fg_muted
                            }),
                    )
                    .min_size(vec2(80.0, 30.0));

                    if ui.add_enabled(can_write, write_btn).clicked() {
                        if has_protected_dirty {
                            state.show_confirm_critical = true;
                        } else {
                            write_drafts_to_vehicle(state, session, false);
                        }
                    }
                });
            });

            ui.add_space(6.0);

            // Row 2: Counter text before chips, chips in horizontal_wrapped
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                let count_info = format!("{total_params} parametre · {dirty_count} değişen");
                ui.label(
                    RichText::new(count_info)
                        .size(12.0)
                        .strong()
                        .color(colors.fg_muted),
                );
                ui.separator();
                render_filter_chips(ui, state, snapshot, dirty_count, colors);
            });
        });
}

fn render_filter_chips(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    snapshot: &SessionSnapshot,
    dirty_count: usize,
    colors: &ThemeColors,
) {
    let std_count = snapshot.params.iter().filter(|p| p.is_standard()).count();
    let adv_count = snapshot.params.iter().filter(|p| p.is_advanced()).count();
    let prot_count = snapshot.params.iter().filter(|p| p.is_protected).count();

    let chips = [
        (ParamFilter::All, "Tümü", snapshot.params.len()),
        (ParamFilter::Changed, "Değişenler", dirty_count),
        (ParamFilter::Standard, "Standart", std_count),
        (ParamFilter::Advanced, "Gelişmiş", adv_count),
        (ParamFilter::Protected, "Korumalı", prot_count),
    ];

    for (filter, label, count) in chips {
        let is_selected = state.active_filter == filter;
        let chip_text = format!("{label} ({count})");

        let bg = if is_selected {
            colors.info_bg
        } else {
            colors.surface2
        };
        let text_col = if is_selected {
            colors.info
        } else {
            colors.fg_muted
        };
        let stroke = if is_selected {
            Stroke::new(1.0_f32, colors.info)
        } else {
            Stroke::new(0.5_f32, colors.border)
        };

        let btn = egui::Button::new(RichText::new(chip_text).size(12.0).color(text_col))
            .fill(bg)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(3));

        if ui.add(btn).clicked() {
            state.active_filter = filter;
        }
    }
}

fn render_table_area(
    ui: &mut Ui,
    state: &mut ParametersPageState,
    _session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    // Check pulling progress
    if let ParamPullStatus::Pulling { received, total } = snapshot.param_pull_status {
        let progress = if total > 0 {
            received as f32 / total as f32
        } else {
            0.1
        };
        let prog_text = format!("Parametreler indiriliyor... {received} / {total}");
        ui.add_space(4.0);
        ui.add(ProgressBar::new(progress).text(prog_text).animate(true));
        ui.add_space(4.0);
    }

    if snapshot.status != SessionStatus::Connected {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(
                RichText::new(
                    "Bağlı araç yok. Parametreleri görüntülemek için lütfen araca bağlanın.",
                )
                .size(14.0)
                .color(colors.fg_muted),
            );
        });
        return;
    }

    if snapshot.params.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(
                RichText::new("Henüz parametre indirilmedi. 'Yeniden indir' butonuna tıklayın.")
                    .size(14.0)
                    .color(colors.fg_muted),
            );
        });
        return;
    }

    // Filter parameters list
    let search = state.search_query.trim().to_ascii_uppercase();
    let filtered_params: Vec<&UiParam> = snapshot
        .params
        .iter()
        .filter(|p| {
            // Search filter
            if !search.is_empty() {
                let name_match = p.name.to_ascii_uppercase().contains(&search);
                let desc_match = p.description_str().to_ascii_uppercase().contains(&search);
                if !name_match && !desc_match {
                    return false;
                }
            }

            // Category filter
            match state.active_filter {
                ParamFilter::All => true,
                ParamFilter::Changed => state.draft_values.contains_key(&p.name),
                ParamFilter::Standard => p.is_standard(),
                ParamFilter::Advanced => p.is_advanced(),
                ParamFilter::Protected => p.is_protected,
            }
        })
        .collect();

    if filtered_params.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(
                RichText::new("Arama veya filtre kriterine uygun parametre bulunamadı.")
                    .size(14.0)
                    .color(colors.fg_muted),
            );
        });
        return;
    }

    // Virtualised table using egui_extras::TableBuilder
    let total_rows = filtered_params.len();

    TableBuilder::new(ui)
        .id_salt("params_virtual_table")
        .striped(false)
        .resizable(true)
        .auto_shrink([false, false])
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::initial(180.0).at_least(140.0).resizable(true)) // Ad
        .column(Column::initial(220.0).at_least(180.0).resizable(true)) // Değer
        .column(Column::initial(70.0).at_least(50.0).resizable(true)) // Birim
        .column(Column::initial(110.0).at_least(80.0).resizable(true)) // Aralık
        .column(Column::remainder().at_least(180.0)) // Açıklama
        .header(32.0, |mut header| {
            header.col(|ui| {
                let rect = ui.max_rect();
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, colors.surface2);
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x, rect.max.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.max.x, rect.min.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.strong(RichText::new("Ad").size(13.0).color(colors.fg));
            });
            header.col(|ui| {
                let rect = ui.max_rect();
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, colors.surface2);
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x, rect.max.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.max.x, rect.min.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.strong(RichText::new("Değer").size(13.0).color(colors.fg));
            });
            header.col(|ui| {
                let rect = ui.max_rect();
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, colors.surface2);
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x, rect.max.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.max.x, rect.min.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.strong(RichText::new("Birim").size(13.0).color(colors.fg));
            });
            header.col(|ui| {
                let rect = ui.max_rect();
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, colors.surface2);
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x, rect.max.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.max.x, rect.min.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.strong(RichText::new("Aralık").size(13.0).color(colors.fg));
            });
            header.col(|ui| {
                let rect = ui.max_rect();
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, colors.surface2);
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x, rect.max.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, colors.border),
                );
                ui.strong(RichText::new("Açıklama").size(13.0).color(colors.fg));
            });
        })
        .body(|body| {
            body.rows(32.0, total_rows, |mut row| {
                let row_idx = row.index();
                let Some(&param) = filtered_params.get(row_idx) else {
                    return;
                };
                let param_name = param.name.clone();
                let is_dirty = state.draft_values.contains_key(&param_name);
                let current_draft = state.draft_values.get(&param_name).copied();
                let effective_val = current_draft.unwrap_or(param.value);

                // Col 0: Ad (Name + lock icon if protected)
                row.col(|ui| {
                    if is_dirty {
                        // Amber bar indicator for changed rows
                        let (rect, _) = ui.allocate_exact_size(vec2(3.0, 24.0), Sense::hover());
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(1), colors.warn);
                    }

                    if param.is_protected {
                        ui.label(RichText::new(icons::LOCK).size(12.0).color(colors.warn))
                            .on_hover_text("Kritik parametre: değiştirmek için onay gereklidir.");
                    }

                    let label_col = if is_dirty { colors.warn } else { colors.fg };
                    ui.label(
                        RichText::new(&param.name)
                            .size(13.0)
                            .strong()
                            .color(label_col),
                    );
                });

                // Col 1: Değer (Inline editable; enum -> combo; right-aligned numbers)
                row.col(|ui| {
                    let enum_opts = param.enum_values();

                    if !enum_opts.is_empty() {
                        // Enum Combo Box
                        let unknown_label;
                        let current_label = match enum_opts
                            .iter()
                            .find(|(code, _)| (*code - effective_val).abs() < 1e-6)
                        {
                            Some((_, desc)) => desc.as_str(),
                            None => {
                                unknown_label = format!(
                                    "{} (listede yok)",
                                    lunar_app::params::format_param_val(effective_val)
                                );
                                unknown_label.as_str()
                            }
                        };

                        let combo_id = Id::new(format!("enum_combo_{}", param.name));
                        egui::ComboBox::from_id_salt(combo_id)
                            .width(170.0)
                            .selected_text(RichText::new(current_label).size(12.0))
                            .show_ui(ui, |ui| {
                                for (code, desc) in enum_opts {
                                    let selected = (*code - effective_val).abs() < 1e-6;
                                    let item_label = format!(
                                        "{}: {}",
                                        lunar_app::params::format_param_val(*code),
                                        desc
                                    );
                                    if ui.selectable_label(selected, item_label).clicked() {
                                        if (*code - param.value).abs() < 1e-6 {
                                            state.draft_values.remove(&param_name);
                                            state.draft_text.remove(&param_name);
                                        } else {
                                            state.draft_values.insert(param_name.clone(), *code);
                                            state.draft_text.insert(
                                                param_name.clone(),
                                                lunar_app::params::format_param_val(*code),
                                            );
                                        }
                                    }
                                }
                            });
                    } else {
                        // Numeric Text Entry
                        let mut text = state
                            .draft_text
                            .get(&param_name)
                            .cloned()
                            .unwrap_or_else(|| lunar_app::params::format_param_val(effective_val));

                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut text)
                                .desired_width(170.0)
                                .horizontal_align(Align::RIGHT),
                        );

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

                    // Revert button if dirty
                    if is_dirty {
                        if ui
                            .button(RichText::new(icons::UNDO).size(12.0).color(colors.fg_muted))
                            .on_hover_text("Değişikliği geri al")
                            .clicked()
                        {
                            state.draft_values.remove(&param_name);
                            state.draft_text.remove(&param_name);
                        }

                        ui.label(RichText::new("değişti").size(12.0).color(colors.warn));
                    }

                    // Per-parameter result badge (ok / uyuşmadı / zaman aşımı)
                    if let Some(res) = state.write_results.get(&param_name) {
                        match res {
                            ParamWriteStatus::Ok => {
                                ui.label(
                                    RichText::new(icons::CHECK)
                                        .size(12.0)
                                        .strong()
                                        .color(colors.ok),
                                )
                                .on_hover_text("Araç tarafından doğrulandı ve kaydedildi.");
                            }
                            ParamWriteStatus::Mismatch { requested, actual } => {
                                let tip = format!(
                                    "Değer uyuşmadı! İstenen: {requested}, Araçtaki: {actual}"
                                );
                                ui.label(
                                    RichText::new(icons::WARNING)
                                        .size(12.0)
                                        .strong()
                                        .color(colors.danger),
                                )
                                .on_hover_text(tip);
                            }
                            ParamWriteStatus::Timeout => {
                                ui.label(
                                    RichText::new(icons::CLOCK)
                                        .size(12.0)
                                        .strong()
                                        .color(colors.danger),
                                )
                                .on_hover_text("Zaman aşımı: araç yanıt vermedi.");
                            }
                            ParamWriteStatus::Error(e) => {
                                ui.label(
                                    RichText::new(icons::CLOSE)
                                        .size(12.0)
                                        .strong()
                                        .color(colors.danger),
                                )
                                .on_hover_text(e);
                            }
                        }
                    }
                });

                // Col 2: Birim (Units)
                row.col(|ui| {
                    ui.label(
                        RichText::new(param.units_str())
                            .size(12.0)
                            .color(colors.fg_muted),
                    );
                });

                // Col 3: Aralık (Range)
                row.col(|ui| {
                    ui.label(
                        RichText::new(param.range_str())
                            .size(12.0)
                            .color(colors.fg_muted),
                    );
                });

                // Col 4: Açıklama (Description)
                row.col(|ui| {
                    let desc = param.description_str();
                    let resp = ui.label(RichText::new(desc).size(12.0).color(colors.fg_muted));
                    let full_doc = param.full_doc_str();
                    if !full_doc.is_empty() {
                        resp.on_hover_text(full_doc);
                    }
                });
            });
        });
}

fn write_drafts_to_vehicle(
    state: &mut ParametersPageState,
    session: &Session,
    confirm_critical: bool,
) {
    use lunar_app::SessionStatus;
    let client = session.param_client();
    let Some(pc) = client else {
        if session.snapshot().status == SessionStatus::Connected {
            state.set_toast("Bu işlem için yetkiniz yok", true);
        } else {
            state.set_toast("Bağlı araç yok", true);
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

    // Execute sequential writes via tokio tasks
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
    state.set_toast("Değişiklikler araca gönderildi.", false);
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

    egui::Window::new("Kritik Parametre Onayı")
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
                                RichText::new("Kritik Parametre Değişikliği")
                                    .size(16.0)
                                    .strong()
                                    .color(colors.danger),
                            );
                        });

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "Değiştirilmek istenen parametreler arasında uçuş güvenliğini doğrudan etkileyen kritik ayarlar bulunmaktadır:",
                            )
                            .size(13.0)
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
                                    RichText::new(format!("- {name} -> {val}"))
                                        .size(13.0)
                                        .strong()
                                        .color(colors.warn),
                                );
                            }
                        }

                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui
                                .button(RichText::new("Onaylıyorum ve Yaz").strong().color(colors.danger))
                                .clicked()
                            {
                                confirmed = true;
                                close = true;
                            }

                            if ui.button("İptal").clicked() {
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
                                RichText::new(format!(
                                    "Toplam {} farklı parametre bulundu",
                                    diff_state.diffs.len()
                                ))
                                .size(13.0)
                                .color(colors.fg_muted),
                            );

                            ui.add_space(6.0);

                            // Select all / Deselect all
                            ui.horizontal(|ui| {
                                if ui.button("Tümünü Seç").clicked() {
                                    diff_state.selected_names =
                                        diff_state.diffs.iter().map(|d| d.name.clone()).collect();
                                }
                                if ui.button("Seçimi Kaldır").clicked() {
                                    diff_state.selected_names.clear();
                                }
                            });

                            ui.add_space(6.0);

                            // Differences table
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
                                                    .size(12.0)
                                                    .strong()
                                                    .color(colors.fg),
                                            );
                                            let cur_str = diff
                                                .current_value
                                                .map(lunar_app::params::format_param_val)
                                                .unwrap_or_else(|| "Yok".to_string());
                                            ui.label(
                                                RichText::new(format!(
                                                    "{cur_str} -> {}",
                                                    lunar_app::params::format_param_val(
                                                        diff.file_value
                                                    )
                                                ))
                                                .size(12.0)
                                                .color(colors.info),
                                            );
                                        });
                                    }
                                });

                            ui.add_space(10.0);

                            // Check if any protected param is selected
                            let has_protected = diff_state.diffs.iter().any(|d| {
                                diff_state.selected_names.contains(&d.name) && d.is_protected
                            });

                            if has_protected {
                                ui.checkbox(
                                    &mut diff_state.confirm_critical,
                                    RichText::new("Kritik parametreleri yazmayı onayla")
                                        .size(12.0)
                                        .color(colors.warn),
                                );
                            }

                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                let n = diff_state.selected_names.len();
                                let btn_label = format!("Seçilenleri Uygula ({n})");
                                let can_apply =
                                    n > 0 && (!has_protected || diff_state.confirm_critical);

                                if ui
                                    .add_enabled(can_apply, egui::Button::new(btn_label))
                                    .clicked()
                                {
                                    apply = true;
                                }

                                if ui.button("Kapat").clicked() {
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
                        lunar_app::params::format_param_val(diff.file_value),
                    );
                }
            }
            state.set_toast("Seçilen parametreler taslak olarak eklendi", false);
        }
    } else if close {
        state.diff_dialog = None;
    }
}
