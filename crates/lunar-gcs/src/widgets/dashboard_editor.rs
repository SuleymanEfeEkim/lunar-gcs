//! Edit mode overlay and left side panel for customizing the Fly dashboard layout,
//! views, widgets, and top KPI strip cards.

use egui::{
    Align, Area, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Key, Layout, Margin, Order,
    Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2,
};
use lunar_app::layout::{KpiKind, LayoutStore, NormRect, WidgetKind};

use crate::i18n::{self, Key as I18nKey};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::dashboard::norm_to_pixel_rect;
use crate::widgets::shared::{self, BadgeTone, non_neg};

const SNAP_GRID_PX: f32 = 8.0;
const VISUAL_DOT_STEP_PX: f32 = 16.0;
const RESIZE_GRIP_PX: f32 = 18.0;

#[derive(Debug, Clone, Copy)]
pub enum DragAction {
    Move {
        widget_id: u32,
        start_rect: Rect,
        start_pointer: Pos2,
    },
    Resize {
        widget_id: u32,
        start_rect: Rect,
        start_pointer: Pos2,
    },
}

#[derive(Default)]
pub struct DashboardEditorState {
    pub selected_widget_id: Option<u32>,
    pub active_drag: Option<DragAction>,
    pub renaming_view: Option<usize>,
    pub rename_buf: String,
    pub rename_just_started: bool,
    pub import_error: Option<String>,
    pub confirm_dialog: ConfirmDialogState,
    pub pending_delete_view: Option<usize>,
}

impl DashboardEditorState {
    pub fn reset_transient(&mut self) {
        self.active_drag = None;
        self.renaming_view = None;
        self.rename_buf.clear();
        self.rename_just_started = false;
        self.import_error = None;
        self.pending_delete_view = None;
        self.confirm_dialog.close();
    }
}

pub struct DashboardEditorOutcome {
    pub exit_and_save: bool,
    pub toast: Option<(bool, String)>,
}

/// Renders the edit-mode grid, widget outlines, name chips, drag handles, and resize grips
/// over `content_rect`, intercepting all pointer interactions so live widgets receive no clicks.
pub fn render_edit_canvas_overlay(
    ui: &mut Ui,
    content_rect: Rect,
    layout_store: &mut LayoutStore,
    state: &mut DashboardEditorState,
    colors: &ThemeColors,
) {
    if content_rect.width() <= 1.0 || content_rect.height() <= 1.0 {
        return;
    }

    let mut bring_to_front_id: Option<u32> = None;

    Area::new(Id::new("dashboard_edit_canvas_overlay"))
        .order(Order::Foreground)
        .fixed_pos(content_rect.min)
        .show(ui.ctx(), |ui| {
            ui.set_clip_rect(content_rect);
            // Absorb all background pointer events so the map and its controls receive no clicks.
            let bg_resp = ui.allocate_rect(content_rect, Sense::click_and_drag());
            if bg_resp.clicked() {
                state.selected_widget_id = None;
            }

            // Faint dotted grid aligned with the 8 px snap grid.
            draw_faint_grid(ui.painter(), content_rect, colors);

            let widgets_snapshot: Vec<(u32, WidgetKind, NormRect)> = layout_store
                .active_view()
                .widgets
                .iter()
                .map(|w| (w.id, w.kind, w.rect))
                .collect();

            for (widget_id, kind, norm_rect) in widgets_snapshot {
                let rect = norm_to_pixel_rect(&norm_rect, content_rect);
                if rect.width() < 2.0 || rect.height() < 2.0 {
                    continue;
                }

                if kind == WidgetKind::Map {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(6),
                        Stroke::new(1.0_f32, colors.accent.gamma_multiply(0.55)),
                        StrokeKind::Inside,
                    );
                    draw_name_chip(
                        ui.painter(),
                        rect,
                        i18n::widget_kind_label(kind),
                        colors.surface,
                        colors.fg_muted,
                        Some(colors.accent.gamma_multiply(0.6)),
                    );
                    continue;
                }

                let body_resp = ui
                    .interact(
                        rect,
                        Id::new(("edit_widget_body", widget_id)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(if matches!(state.active_drag, Some(DragAction::Move { widget_id: id, .. }) if id == widget_id) {
                        CursorIcon::Grabbing
                    } else {
                        CursorIcon::Grab
                    });

                let grip_min = Pos2::new(
                    (rect.max.x - RESIZE_GRIP_PX).max(rect.min.x),
                    (rect.max.y - RESIZE_GRIP_PX).max(rect.min.y),
                );
                let grip_rect = Rect::from_min_max(grip_min, rect.max);
                let grip_resp = ui
                    .interact(
                        grip_rect,
                        Id::new(("edit_widget_resize", widget_id)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(CursorIcon::ResizeNwSe);

                if body_resp.clicked() || grip_resp.clicked() {
                    state.selected_widget_id = Some(widget_id);
                }
                if body_resp.double_clicked() {
                    state.selected_widget_id = Some(widget_id);
                    bring_to_front_id = Some(widget_id);
                }

                if grip_resp.drag_started() {
                    if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                        state.selected_widget_id = Some(widget_id);
                        state.active_drag = Some(DragAction::Resize {
                            widget_id,
                            start_rect: rect,
                            start_pointer: ptr,
                        });
                    }
                } else if body_resp.drag_started()
                    && let Some(ptr) = ui.ctx().pointer_latest_pos()
                {
                    state.selected_widget_id = Some(widget_id);
                    state.active_drag = Some(DragAction::Move {
                        widget_id,
                        start_rect: rect,
                        start_pointer: ptr,
                    });
                }

                let is_selected = state.selected_widget_id == Some(widget_id);
                let is_hovered = body_resp.hovered() || grip_resp.hovered();
                let painter = ui.painter().with_clip_rect(content_rect);

                if is_selected || is_hovered {
                    let tint_alpha = if is_selected { 0.08 } else { 0.04 };
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(10),
                        colors.accent.gamma_multiply(tint_alpha),
                    );
                }

                // 1 px accent outline
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(10),
                    Stroke::new(1.0_f32, colors.accent),
                    StrokeKind::Inside,
                );

                // Top-left name chip
                draw_name_chip(
                    &painter,
                    rect,
                    i18n::widget_kind_label(kind),
                    colors.accent,
                    colors.accent_fg,
                    None,
                );

                // Bottom-right resize grip
                draw_resize_grip(&painter, rect, colors.accent);
            }
        });

    // Apply ongoing move/resize drag with 8 px grid snapping
    if !ui.ctx().input(|i| i.pointer.primary_down()) {
        state.active_drag = None;
    } else if let Some(drag) = state.active_drag
        && let Some(ptr) = ui.ctx().pointer_latest_pos()
    {
        let cw = content_rect.width().max(1.0);
        let ch = content_rect.height().max(1.0);
        match drag {
            DragAction::Move {
                widget_id,
                start_rect,
                start_pointer,
            } => {
                let delta = ptr - start_pointer;
                let raw_x = start_rect.min.x + delta.x;
                let raw_y = start_rect.min.y + delta.y;
                let snap_x = content_rect.min.x
                    + ((raw_x - content_rect.min.x) / SNAP_GRID_PX).round() * SNAP_GRID_PX;
                let snap_y = content_rect.min.y
                    + ((raw_y - content_rect.min.y) / SNAP_GRID_PX).round() * SNAP_GRID_PX;
                let max_x = (content_rect.max.x - start_rect.width()).max(content_rect.min.x);
                let max_y = (content_rect.max.y - start_rect.height()).max(content_rect.min.y);
                let new_x = snap_x.clamp(content_rect.min.x, max_x);
                let new_y = snap_y.clamp(content_rect.min.y, max_y);

                let current_size = layout_store
                    .active_view()
                    .widgets
                    .iter()
                    .find(|w| w.id == widget_id)
                    .map(|w| (w.rect.w, w.rect.h))
                    .unwrap_or((start_rect.width() / cw, start_rect.height() / ch));
                let norm = NormRect::new(
                    (new_x - content_rect.min.x) / cw,
                    (new_y - content_rect.min.y) / ch,
                    current_size.0,
                    current_size.1,
                );
                layout_store.set_widget_rect(widget_id, norm);
            }
            DragAction::Resize {
                widget_id,
                start_rect,
                start_pointer,
            } => {
                let delta = ptr - start_pointer;
                let min_px_w = (NormRect::MIN_SIZE * cw).ceil();
                let min_px_h = (NormRect::MIN_SIZE * ch).ceil();
                let raw_max_x = (start_rect.max.x + delta.x)
                    .clamp(start_rect.min.x + min_px_w, content_rect.max.x);
                let raw_max_y = (start_rect.max.y + delta.y)
                    .clamp(start_rect.min.y + min_px_h, content_rect.max.y);
                let snap_max_x = (content_rect.min.x
                    + ((raw_max_x - content_rect.min.x) / SNAP_GRID_PX).round() * SNAP_GRID_PX)
                    .clamp(start_rect.min.x + min_px_w, content_rect.max.x);
                let snap_max_y = (content_rect.min.y
                    + ((raw_max_y - content_rect.min.y) / SNAP_GRID_PX).round() * SNAP_GRID_PX)
                    .clamp(start_rect.min.y + min_px_h, content_rect.max.y);

                let norm = NormRect::new(
                    (start_rect.min.x - content_rect.min.x) / cw,
                    (start_rect.min.y - content_rect.min.y) / ch,
                    (snap_max_x - start_rect.min.x) / cw,
                    (snap_max_y - start_rect.min.y) / ch,
                );
                layout_store.set_widget_rect(widget_id, norm);
            }
        }
    }

    if let Some(id) = bring_to_front_id {
        layout_store.bring_to_front(id);
    }
}

/// Renders the left 260 px editor side panel with views, widget list, catalog, KPI choices,
/// reset button, and primary "Bitti" save/exit button.
pub fn render_editor_panel(
    ui: &mut Ui,
    panel_rect: Rect,
    layout_store: &mut LayoutStore,
    state: &mut DashboardEditorState,
    colors: &ThemeColors,
) -> DashboardEditorOutcome {
    let mut outcome = DashboardEditorOutcome {
        exit_and_save: false,
        toast: None,
    };

    ui.scope_builder(UiBuilder::new().max_rect(panel_rect), |ui| {
        ui.set_clip_rect(panel_rect);
        let inner_w = non_neg(panel_rect.width() - 26.0);
        let inner_h = non_neg(panel_rect.height() - 26.0);

        shared::card_frame(colors).show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // Header
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.label(RichText::new(icons::PENCIL).size(14.0).color(colors.accent));
                ui.label(
                    RichText::new(i18n::t(I18nKey::EditorTitle))
                        .font(FontId::new(14.0, theme::semibold()))
                        .color(colors.fg),
                );
            });
            ui.add_space(10.0);

            // Middle scrollable region (reserving ~44 px for bottom pinned footer)
            let scroll_h = non_neg(ui.available_height() - 44.0);
            egui::ScrollArea::vertical()
                .id_salt("dashboard_editor_panel_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                    render_views_section(ui, inner_w, layout_store, state, &mut outcome, colors);
                    render_divider(ui, colors);
                    render_active_widgets_section(ui, inner_w, layout_store, state, colors);
                    render_divider(ui, colors);
                    render_catalog_section(ui, inner_w, layout_store, state, colors);
                    render_divider(ui, colors);
                    render_kpi_section(ui, inner_w, layout_store, colors);
                });

            ui.add_space(8.0);

            // Pinned bottom footer: "Varsayılana dön" and primary "Bitti"
            ui.horizontal(|ui| {
                ui.set_width(inner_w);
                if shared::secondary_button(ui, colors, i18n::t(I18nKey::ActionResetLayout))
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    state.pending_delete_view = None;
                    state.confirm_dialog.open(
                        "reset_layout",
                        i18n::t(I18nKey::EditorResetTitle),
                        i18n::t(I18nKey::EditorResetConsequence),
                        false,
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if shared::primary_button(ui, colors, i18n::t(I18nKey::EditorDone))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        outcome.exit_and_save = true;
                    }
                });
            });
        });
    });

    // Modal confirm dialog for view deletion or factory reset
    match render_confirm_dialog(ui.ctx(), &mut state.confirm_dialog, colors) {
        DialogResult::Confirmed { action_id, .. } => match action_id {
            "delete_view" => {
                if let Some(idx) = state.pending_delete_view.take() {
                    match layout_store.remove_view(idx) {
                        Ok(()) => {
                            state.renaming_view = None;
                            state.selected_widget_id = None;
                        }
                        Err(err) => {
                            outcome.toast = Some((true, err.to_string()));
                        }
                    }
                }
            }
            "reset_layout" => {
                layout_store.reset_to_default();
                state.selected_widget_id = None;
                state.renaming_view = None;
                state.import_error = None;
                outcome.toast = Some((false, i18n::t(I18nKey::EditorDefaultRestored).to_string()));
            }
            _ => {}
        },
        DialogResult::Closed => {
            state.pending_delete_view = None;
        }
        DialogResult::None => {}
    }

    outcome
}

fn render_views_section(
    ui: &mut Ui,
    inner_w: f32,
    layout_store: &mut LayoutStore,
    state: &mut DashboardEditorState,
    outcome: &mut DashboardEditorOutcome,
    colors: &ThemeColors,
) {
    ui.label(
        RichText::new(i18n::t(I18nKey::EditorViewsHeader))
            .font(theme::font_body_semibold())
            .color(colors.fg),
    );

    let active_idx = layout_store.active;
    let view_names: Vec<String> = layout_store.views.iter().map(|v| v.name.clone()).collect();
    let mut switch_to: Option<usize> = None;
    let mut commit_rename: Option<(usize, String)> = None;
    let mut cancel_rename = false;

    let soft_accent = Color32::from_rgba_unmultiplied(
        colors.accent.r(),
        colors.accent.g(),
        colors.accent.b(),
        36,
    );

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
        for (idx, name) in view_names.iter().enumerate() {
            if state.renaming_view == Some(idx) {
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::new(1.0_f32, colors.accent))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.set_width(non_neg(inner_w - 14.0));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                            let edit_w = non_neg(inner_w - 68.0);
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut state.rename_buf)
                                    .desired_width(edit_w)
                                    .font(theme::font_body()),
                            );
                            if state.rename_just_started {
                                resp.request_focus();
                                state.rename_just_started = false;
                            }
                            if (resp.has_focus() || resp.lost_focus())
                                && ui.input(|i| i.key_pressed(Key::Enter))
                            {
                                commit_rename = Some((idx, state.rename_buf.clone()));
                            } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                                cancel_rename = true;
                            }
                            if mini_icon_btn(
                                ui,
                                colors,
                                icons::CHECK,
                                i18n::t(I18nKey::Save),
                                true,
                                colors.ok,
                            )
                            .clicked()
                            {
                                commit_rename = Some((idx, state.rename_buf.clone()));
                            }
                            if mini_icon_btn(
                                ui,
                                colors,
                                icons::CLOSE,
                                i18n::t(I18nKey::Cancel),
                                true,
                                colors.fg_muted,
                            )
                            .clicked()
                            {
                                cancel_rename = true;
                            }
                        });
                    });
            } else {
                let is_active = idx == active_idx;
                let fill = if is_active {
                    soft_accent
                } else {
                    colors.surface2
                };
                let stroke = if is_active {
                    Stroke::new(1.0_f32, colors.accent)
                } else {
                    Stroke::NONE
                };
                let frame_resp = Frame::NONE
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.set_width(non_neg(inner_w - 18.0));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(name)
                                        .font(if is_active {
                                            theme::font_body_semibold()
                                        } else {
                                            theme::font_body()
                                        })
                                        .color(colors.fg),
                                )
                                .truncate(),
                            );
                        });
                    });
                if ui
                    .interact(
                        frame_resp.response.rect,
                        Id::new(("editor_view_row", idx)),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    switch_to = Some(idx);
                }
            }
        }
    });

    if let Some((idx, new_name)) = commit_rename {
        let _ = layout_store.rename_view(idx, new_name);
        state.renaming_view = None;
    } else if cancel_rename {
        state.renaming_view = None;
    }
    if let Some(idx) = switch_to {
        layout_store.active = idx;
        state.selected_widget_id = None;
        state.renaming_view = None;
    }

    // View management buttons (2 clean rows of 3)
    let btn_w = non_neg((inner_w - 8.0) / 3.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
            if compact_action_btn(
                ui,
                colors,
                btn_w,
                icons::PLUS,
                i18n::t(I18nKey::EditorViewNew),
                true,
                None,
            )
            .clicked()
            {
                let name = i18n::editor_new_view_name(layout_store.views.len() + 1);
                layout_store.add_view(name);
                state.selected_widget_id = None;
                state.import_error = None;
            }
            if compact_action_btn(
                ui,
                colors,
                btn_w,
                icons::COPY,
                i18n::t(I18nKey::EditorViewDuplicate),
                true,
                None,
            )
            .clicked()
            {
                let _ = layout_store.duplicate_view(layout_store.active);
                state.selected_widget_id = None;
                state.import_error = None;
            }
            if compact_action_btn(
                ui,
                colors,
                btn_w,
                icons::PENCIL,
                i18n::t(I18nKey::EditorViewRename),
                true,
                None,
            )
            .clicked()
            {
                let cur = layout_store.active;
                state.renaming_view = Some(cur);
                state.rename_buf = layout_store.active_view().name.clone();
                state.rename_just_started = true;
            }
        });

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
            let can_delete = layout_store.views.len() > 1;
            let del_hint = if can_delete {
                None
            } else {
                Some(i18n::t(I18nKey::EditorMinOneView))
            };
            if compact_action_btn(
                ui,
                colors,
                btn_w,
                icons::TRASH,
                i18n::t(I18nKey::Delete),
                can_delete,
                del_hint,
            )
            .clicked()
                && can_delete
            {
                let cur = layout_store.active;
                let vname = layout_store.active_view().name.clone();
                state.pending_delete_view = Some(cur);
                state.confirm_dialog.open(
                    "delete_view",
                    i18n::t(I18nKey::EditorDeleteViewTitle),
                    i18n::editor_delete_view_consequence(&vname),
                    false,
                );
            }

            if compact_action_btn(
                ui,
                colors,
                btn_w,
                icons::DOWNLOAD,
                i18n::t(I18nKey::EditorExport),
                true,
                None,
            )
            .clicked()
            {
                let active_name = layout_store.active_view().name.clone();
                let safe_stem: String = active_name
                    .chars()
                    .map(|c| {
                        if c.is_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                let default_file = if safe_stem.is_empty() {
                    i18n::t(I18nKey::EditorDefaultExportFile).to_string()
                } else {
                    format!("{safe_stem}.json")
                };
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(i18n::t(I18nKey::EditorJsonFilter), &["json"])
                    .set_file_name(default_file)
                    .save_file()
                {
                    let json = layout_store.export_view(layout_store.active);
                    match std::fs::write(&path, json) {
                        Ok(()) => {
                            outcome.toast = Some((
                                false,
                                i18n::editor_view_exported(&path.display().to_string()),
                            ));
                        }
                        Err(err) => {
                            outcome.toast =
                                Some((true, i18n::editor_export_error(&err.to_string())));
                        }
                    }
                }
            }

            if compact_action_btn(
                ui,
                colors,
                btn_w,
                icons::UPLOAD,
                i18n::t(I18nKey::EditorImport),
                true,
                None,
            )
            .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter(i18n::t(I18nKey::EditorJsonFilter), &["json"])
                    .pick_file()
            {
                match std::fs::read_to_string(&path) {
                    Ok(content) => match layout_store.import_view(&content) {
                        Ok(_) => {
                            state.import_error = None;
                            state.selected_widget_id = None;
                            outcome.toast =
                                Some((false, i18n::t(I18nKey::EditorViewImported).to_string()));
                        }
                        Err(err) => {
                            state.import_error = Some(err.to_string());
                        }
                    },
                    Err(err) => {
                        state.import_error = Some(i18n::editor_file_read_error(&err.to_string()));
                    }
                }
            }
        });
    });

    if let Some(err) = &state.import_error {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }
}

fn render_active_widgets_section(
    ui: &mut Ui,
    inner_w: f32,
    layout_store: &mut LayoutStore,
    state: &mut DashboardEditorState,
    colors: &ThemeColors,
) {
    ui.label(
        RichText::new(i18n::t(I18nKey::EditorActiveWidgets))
            .font(theme::font_body_semibold())
            .color(colors.fg),
    );

    let widgets: Vec<(u32, WidgetKind)> = layout_store
        .active_view()
        .widgets
        .iter()
        .map(|w| (w.id, w.kind))
        .collect();
    let front_id = widgets.last().map(|(id, _)| *id);

    let mut bring_front_id: Option<u32> = None;
    let mut remove_id: Option<u32> = None;

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
        // Display front-to-back so the top-most widget appears first and Map at the bottom.
        for &(id, kind) in widgets.iter().rev() {
            let is_selected = state.selected_widget_id == Some(id);
            let fill = if is_selected {
                Color32::from_rgba_unmultiplied(
                    colors.accent.r(),
                    colors.accent.g(),
                    colors.accent.b(),
                    28,
                )
            } else {
                colors.surface2
            };
            Frame::NONE
                .fill(fill)
                .stroke(if is_selected {
                    Stroke::new(1.0_f32, colors.accent)
                } else {
                    Stroke::NONE
                })
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(non_neg(inner_w - 18.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                        let label_w = non_neg(inner_w - 78.0);
                        let lbl = ui.add_sized(
                            vec2(label_w, 22.0),
                            egui::Label::new(
                                RichText::new(i18n::widget_kind_label(kind))
                                    .font(theme::font_body())
                                    .color(colors.fg),
                            )
                            .truncate()
                            .sense(Sense::click()),
                        );
                        if lbl.clicked() {
                            state.selected_widget_id = Some(id);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                            let can_remove = !kind.is_protected();
                            let del_tip = if can_remove {
                                i18n::t(I18nKey::Delete)
                            } else {
                                i18n::t(I18nKey::EditorProtectedTooltip)
                            };
                            if mini_icon_btn(
                                ui,
                                colors,
                                icons::TRASH,
                                del_tip,
                                can_remove,
                                colors.danger,
                            )
                            .clicked()
                                && can_remove
                            {
                                remove_id = Some(id);
                            }

                            let can_bring_front = kind != WidgetKind::Map && front_id != Some(id);
                            let front_tip = if kind == WidgetKind::Map {
                                i18n::t(I18nKey::EditorMapBgTooltip)
                            } else if front_id == Some(id) {
                                i18n::t(I18nKey::EditorAlreadyFrontTooltip)
                            } else {
                                i18n::t(I18nKey::EditorBringFrontTooltip)
                            };
                            if mini_icon_btn(
                                ui,
                                colors,
                                icons::STACK,
                                front_tip,
                                can_bring_front,
                                colors.fg,
                            )
                            .clicked()
                                && can_bring_front
                            {
                                bring_front_id = Some(id);
                            }
                        });
                    });
                });
        }
    });

    if let Some(id) = bring_front_id {
        layout_store.bring_to_front(id);
        state.selected_widget_id = Some(id);
    }
    if let Some(id) = remove_id {
        let _ = layout_store.remove_widget(id);
        if state.selected_widget_id == Some(id) {
            state.selected_widget_id = None;
        }
    }
}

fn render_catalog_section(
    ui: &mut Ui,
    inner_w: f32,
    layout_store: &mut LayoutStore,
    state: &mut DashboardEditorState,
    colors: &ThemeColors,
) {
    ui.label(
        RichText::new(i18n::t(I18nKey::EditorAddHeader))
            .font(theme::font_body_semibold())
            .color(colors.fg),
    );

    let tile_w = non_neg((inner_w - 6.0) / 2.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
        for row in WidgetKind::ADDABLE.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                for &kind in row {
                    if catalog_tile(
                        ui,
                        colors,
                        tile_w,
                        widget_kind_icon(kind),
                        i18n::widget_kind_label(kind),
                    )
                    .clicked()
                    {
                        let id = layout_store.add_widget(kind);
                        state.selected_widget_id = Some(id);
                    }
                }
            });
        }
    });
}

fn render_kpi_section(
    ui: &mut Ui,
    inner_w: f32,
    layout_store: &mut LayoutStore,
    colors: &ThemeColors,
) {
    ui.label(
        RichText::new(i18n::t(I18nKey::EditorKpiCardsHeader))
            .font(theme::font_body_semibold())
            .color(colors.fg),
    );

    let enabled: Vec<KpiKind> = layout_store.kpi_cards.clone();
    let disabled: Vec<KpiKind> = KpiKind::ALL
        .iter()
        .copied()
        .filter(|k| !enabled.contains(k))
        .collect();

    let mut toggle_kind: Option<KpiKind> = None;
    let mut move_action: Option<(KpiKind, isize)> = None;

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);

        for (idx, &kind) in enabled.iter().enumerate() {
            let can_uncheck = enabled.len() > 1;
            Frame::NONE
                .fill(colors.surface2)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(non_neg(inner_w - 18.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                        let mut checked = true;
                        let chk_resp = ui
                            .add_enabled_ui(can_uncheck, |ui| ui.checkbox(&mut checked, ""))
                            .inner;
                        let chk_resp = if can_uncheck {
                            chk_resp.on_hover_cursor(CursorIcon::PointingHand)
                        } else {
                            chk_resp.on_disabled_hover_text(i18n::t(I18nKey::EditorMinOneKpi))
                        };
                        if chk_resp.changed() && can_uncheck {
                            toggle_kind = Some(kind);
                        }

                        ui.label(
                            RichText::new(i18n::kpi_kind_label(kind))
                                .font(theme::font_body())
                                .color(colors.fg),
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                            let can_down = idx + 1 < enabled.len();
                            if mini_icon_btn(
                                ui,
                                colors,
                                icons::ARROW_DOWN,
                                i18n::t(I18nKey::EditorMoveDown),
                                can_down,
                                colors.fg,
                            )
                            .clicked()
                                && can_down
                            {
                                move_action = Some((kind, 1));
                            }

                            let can_up = idx > 0;
                            if mini_icon_btn(
                                ui,
                                colors,
                                icons::ARROW_UP,
                                i18n::t(I18nKey::EditorMoveUp),
                                can_up,
                                colors.fg,
                            )
                            .clicked()
                                && can_up
                            {
                                move_action = Some((kind, -1));
                            }
                        });
                    });
                });
        }

        for &kind in &disabled {
            Frame::NONE
                .fill(colors.surface2.gamma_multiply(0.6))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(non_neg(inner_w - 18.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                        let mut checked = false;
                        if ui
                            .checkbox(&mut checked, "")
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .changed()
                        {
                            toggle_kind = Some(kind);
                        }
                        ui.label(
                            RichText::new(i18n::kpi_kind_label(kind))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                    });
                });
        }
    });

    if let Some(k) = toggle_kind {
        layout_store.toggle_kpi_card(k);
    }
    if let Some((k, delta)) = move_action {
        layout_store.move_kpi_card(k, delta);
    }
}

fn render_divider(ui: &mut Ui, colors: &ThemeColors) {
    ui.add_space(2.0);
    let avail_w = non_neg(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(vec2(avail_w, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, colors.border);
    ui.add_space(2.0);
}

fn draw_faint_grid(painter: &egui::Painter, rect: Rect, colors: &ThemeColors) {
    let dot_color = colors.fg_muted.gamma_multiply(0.22);
    let mut x = rect.min.x + VISUAL_DOT_STEP_PX;
    while x < rect.max.x {
        let mut y = rect.min.y + VISUAL_DOT_STEP_PX;
        while y < rect.max.y {
            let dot = Rect::from_center_size(Pos2::new(x, y), vec2(1.5, 1.5));
            painter.rect_filled(dot, CornerRadius::ZERO, dot_color);
            y += VISUAL_DOT_STEP_PX;
        }
        x += VISUAL_DOT_STEP_PX;
    }
}

fn draw_name_chip(
    painter: &egui::Painter,
    widget_rect: Rect,
    label: &str,
    bg: Color32,
    fg: Color32,
    border: Option<Color32>,
) {
    let galley =
        painter.layout_no_wrap(label.to_string(), FontId::new(11.5, theme::semibold()), fg);
    let pad = vec2(6.0, 2.0);
    let chip_size = galley.size() + pad * 2.0;
    let chip_pos = Pos2::new(widget_rect.min.x + 6.0, widget_rect.min.y + 6.0);
    let chip_rect = Rect::from_min_size(chip_pos, chip_size);
    let stroke = border.map_or(Stroke::NONE, |c| Stroke::new(1.0_f32, c));
    let scoped = painter.with_clip_rect(widget_rect);
    scoped.rect(
        chip_rect,
        CornerRadius::same(6),
        bg,
        stroke,
        StrokeKind::Inside,
    );
    scoped.galley(chip_pos + pad, galley, fg);
}

fn draw_resize_grip(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    let br = rect.max - vec2(4.0, 4.0);
    painter.line_segment([br - vec2(10.0, 0.0), br - vec2(0.0, 10.0)], stroke);
    painter.line_segment([br - vec2(5.0, 0.0), br - vec2(0.0, 5.0)], stroke);
}

fn widget_kind_icon(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Map => icons::PLAN,
        WidgetKind::Vehicle => icons::AIRCRAFT,
        WidgetKind::Attitude => icons::GAUGE,
        WidgetKind::Compass => icons::COMPASS,
        WidgetKind::FlightValues => icons::SLIDERS,
        WidgetKind::SystemHealth => icons::SHIELD_CHECK,
        WidgetKind::Messages => icons::BELL,
        WidgetKind::Video => icons::VIDEO_CAMERA,
        WidgetKind::TeknofestMission => icons::PLAN,
        WidgetKind::TestFlightTelemetry => icons::ACTIVITY,
        WidgetKind::TestFlightLog => icons::FILE_TEXT,
    }
}

fn compact_action_btn(
    ui: &mut Ui,
    colors: &ThemeColors,
    width: f32,
    icon: &str,
    label: &str,
    enabled: bool,
    disabled_hint: Option<&str>,
) -> egui::Response {
    let text_color = if enabled {
        colors.fg
    } else {
        colors.fg_muted.gamma_multiply(0.5)
    };
    let fill = if enabled {
        colors.surface2
    } else {
        colors.surface2.gamma_multiply(0.55)
    };
    let btn = egui::Button::new(
        RichText::new(format!("{icon} {label}"))
            .font(theme::font_meta())
            .color(text_color),
    )
    .fill(fill)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(6))
    .min_size(vec2(width, 28.0));

    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else if let Some(hint) = disabled_hint {
        resp.on_disabled_hover_text(hint)
    } else {
        resp
    }
}

fn mini_icon_btn(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    tooltip: &str,
    enabled: bool,
    fg: Color32,
) -> egui::Response {
    let icon_color = if enabled {
        fg
    } else {
        colors.fg_muted.gamma_multiply(0.4)
    };
    let btn = egui::Button::new(RichText::new(icon).size(12.0).color(icon_color))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(vec2(22.0, 22.0));

    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tooltip)
    } else {
        resp.on_disabled_hover_text(tooltip)
    }
}

fn catalog_tile(
    ui: &mut Ui,
    colors: &ThemeColors,
    width: f32,
    icon: &str,
    label: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 50.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let fill = if hovered {
            colors.surface_hover
        } else {
            colors.surface2
        };
        let stroke = if hovered {
            Stroke::new(1.0_f32, colors.accent)
        } else {
            Stroke::NONE
        };
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect(
            rect,
            CornerRadius::same(6),
            fill,
            stroke,
            StrokeKind::Inside,
        );

        let icon_pos = Pos2::new(rect.min.x + 8.0, rect.min.y + 8.0);
        painter.text(
            icon_pos,
            egui::Align2::LEFT_TOP,
            icon,
            FontId::new(13.0, egui::FontFamily::Proportional),
            colors.accent,
        );

        let text_max_w = non_neg(width - 28.0);
        let galley = painter.layout(
            label.to_string(),
            FontId::new(11.5, theme::semibold()),
            colors.fg,
            text_max_w,
        );
        let text_pos = Pos2::new(rect.min.x + 26.0, rect.min.y + 8.0);
        painter.galley(text_pos, galley, colors.fg);
    }
    resp
}
