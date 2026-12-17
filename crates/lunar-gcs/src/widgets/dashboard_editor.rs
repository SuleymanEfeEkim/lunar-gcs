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
    pub hovered_row_widget_id: Option<u32>,
    pub hovered_canvas_widget_id: Option<u32>,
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
        self.hovered_row_widget_id = None;
        self.hovered_canvas_widget_id = None;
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

    state.hovered_canvas_widget_id = None;
    let modal_blocking = state.confirm_dialog.is_open;
    let mut bring_to_front_id: Option<u32> = None;

    Area::new(Id::new("dashboard_edit_canvas_overlay"))
        .order(Order::Foreground)
        .fixed_pos(content_rect.min)
        .show(ui.ctx(), |ui| {
            ui.set_clip_rect(content_rect);
            // Absorb all background pointer events so the map and its controls receive no clicks.
            let bg_resp = ui.allocate_rect(content_rect, Sense::click_and_drag());
            if !modal_blocking && bg_resp.clicked() {
                state.selected_widget_id = None;
            }

            // Faint dotted grid aligned with the 8 px snap grid.
            draw_faint_grid(ui.painter(), content_rect, colors);

            // Compute top hint bar rect early so widget tags never collide with it.
            let hint_text = i18n::t(I18nKey::EditorCanvasHint);
            let hint_galley =
                ui.painter()
                    .layout_no_wrap(hint_text.to_string(), theme::font_meta(), colors.fg);
            let hint_pad = vec2(12.0, 5.0);
            let hint_size = hint_galley.size() + hint_pad * 2.0;
            let hint_center_y =
                (content_rect.min.y + 8.0 + hint_size.y * 0.5).min(content_rect.max.y);
            let hint_rect = Rect::from_center_size(
                Pos2::new(content_rect.center().x, hint_center_y),
                vec2(hint_size.x.min(content_rect.width() - 16.0), hint_size.y),
            );

            let widgets_snapshot: Vec<(u32, WidgetKind, NormRect, bool)> = layout_store
                .active_view()
                .widgets
                .iter()
                .map(|w| (w.id, w.kind, w.rect, w.collapsed))
                .collect();

            for (widget_id, kind, norm_rect, collapsed) in widgets_snapshot {
                let rect = norm_to_pixel_rect(&norm_rect, content_rect);
                if rect.width() < 2.0 || rect.height() < 2.0 {
                    continue;
                }

                let is_selected = state.selected_widget_id == Some(widget_id);
                let is_row_hovered = state.hovered_row_widget_id == Some(widget_id);

                if collapsed && kind != WidgetKind::Map {
                    if is_selected || is_row_hovered {
                        let painter = ui.painter().with_clip_rect(content_rect);
                        let stroke_w = if is_row_hovered { 2.0_f32 } else { 1.5_f32 };
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(10),
                            Stroke::new(stroke_w, colors.accent.gamma_multiply(0.65)),
                            StrokeKind::Inside,
                        );
                        draw_name_chip(
                            &painter,
                            content_rect,
                            rect,
                            hint_rect,
                            i18n::widget_kind_label(kind),
                            colors.surface,
                            colors.fg_muted,
                            Some(colors.accent.gamma_multiply(0.65)),
                            false,
                        );
                    }
                    continue;
                }

                if kind == WidgetKind::Map {
                    let stroke_w = if is_row_hovered { 2.0_f32 } else { 1.0_f32 };
                    let stroke_color = if is_row_hovered {
                        colors.accent
                    } else {
                        colors.accent.gamma_multiply(0.55)
                    };
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(6),
                        Stroke::new(stroke_w, stroke_color),
                        StrokeKind::Inside,
                    );
                    draw_name_chip(
                        ui.painter(),
                        content_rect,
                        rect,
                        hint_rect,
                        i18n::widget_kind_label(kind),
                        colors.surface,
                        colors.fg_muted,
                        Some(colors.accent.gamma_multiply(0.6)),
                        true,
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

                crate::demo::mark(ui.ctx(), &format!("editor.widget.{widget_id}"), body_resp.rect);
                crate::demo::mark(ui.ctx(), &format!("editor.grip.{widget_id}"), grip_resp.rect);
                if kind == WidgetKind::FlightValues {
                    crate::demo::set_preferred_widget_id(ui.ctx(), widget_id);
                }

                if !modal_blocking {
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
                }

                let is_canvas_hovered = !modal_blocking && (body_resp.hovered() || grip_resp.hovered());
                if is_canvas_hovered {
                    state.hovered_canvas_widget_id = Some(widget_id);
                }
                let is_highlighted = is_row_hovered || is_canvas_hovered;
                let painter = ui.painter().with_clip_rect(content_rect);

                // Translucent dim layer over the widget's content so tag & resize grip read clearly.
                let dim_alpha = if colors.bg.r() < 128 { 165 } else { 180 };
                let dim_color = Color32::from_rgba_unmultiplied(
                    colors.bg.r(),
                    colors.bg.g(),
                    colors.bg.b(),
                    dim_alpha,
                );
                painter.rect_filled(rect, CornerRadius::same(10), dim_color);
                // Near-opaque band over the widget's own title row: the orange tag names the
                // widget, so the faded title underneath must not show through (it looked doubled).
                let title_band = Rect::from_min_size(rect.min, vec2(rect.width(), 46.0_f32.min(rect.height())));
                painter.rect_filled(
                    title_band,
                    CornerRadius {
                        nw: 10,
                        ne: 10,
                        sw: 0,
                        se: 0,
                    },
                    colors.bg.gamma_multiply(0.94),
                );

                if is_highlighted || is_selected {
                    let tint_alpha = if is_highlighted { 0.14 } else { 0.08 };
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(10),
                        colors.accent.gamma_multiply(tint_alpha),
                    );
                }

                // Accent outline (thicker when hovered from row or canvas)
                let stroke_w = if is_highlighted {
                    2.5_f32
                } else if is_selected {
                    2.0_f32
                } else {
                    1.25_f32
                };
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(10),
                    Stroke::new(stroke_w, colors.accent),
                    StrokeKind::Inside,
                );

                // Name tag outside top-left corner when there's room, else inside dimmed overlay.
                draw_name_chip(
                    &painter,
                    content_rect,
                    rect,
                    hint_rect,
                    i18n::widget_kind_label(kind),
                    colors.accent,
                    colors.accent_fg,
                    None,
                    false,
                );

                // Bottom-right resize grip on top of dim layer
                draw_resize_grip(&painter, rect, colors.accent);
            }

            // Thin top hint bar drawn last so it stays crisp and unobstructed.
            let hint_painter = ui.painter().with_clip_rect(content_rect);
            hint_painter.rect(
                hint_rect,
                CornerRadius::same(6),
                colors.surface,
                Stroke::new(1.0_f32, colors.border),
                StrokeKind::Inside,
            );
            let text_pos = Pos2::new(
                hint_rect.center().x - hint_galley.size().x * 0.5,
                hint_rect.center().y - hint_galley.size().y * 0.5,
            );
            hint_painter
                .with_clip_rect(hint_rect.shrink2(vec2(6.0, 0.0)))
                .galley(text_pos, hint_galley, colors.fg);
        });

    // Apply ongoing move/resize drag with 8 px grid snapping
    if modal_blocking || !ui.ctx().input(|i| i.pointer.primary_down()) {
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
                    let done_resp =
                        shared::primary_button(ui, colors, i18n::t(I18nKey::EditorDone))
                            .on_hover_cursor(CursorIcon::PointingHand);
                    crate::demo::mark(ui.ctx(), "editor.done", done_resp.rect);
                    if done_resp.clicked() {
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

fn render_section_title_with_help(ui: &mut Ui, title: &str, help: &str, colors: &ThemeColors) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        ui.label(
            RichText::new(title)
                .font(theme::font_body_semibold())
                .color(colors.fg),
        );
        ui.add(
            egui::Label::new(
                RichText::new(help)
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            )
            .wrap(),
        );
    });
}

fn render_views_section(
    ui: &mut Ui,
    inner_w: f32,
    layout_store: &mut LayoutStore,
    state: &mut DashboardEditorState,
    outcome: &mut DashboardEditorOutcome,
    colors: &ThemeColors,
) {
    render_section_title_with_help(
        ui,
        i18n::t(I18nKey::EditorSectionView),
        i18n::t(I18nKey::EditorSectionViewHelp),
        colors,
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

    // View management buttons in a wrapping layout so labels never clip
    ui.allocate_ui(vec2(inner_w, 0.0), |ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.horizontal_wrapped(|ui| {
            if compact_action_btn(
                ui,
                colors,
                icons::PLUS,
                i18n::t(I18nKey::EditorViewNew),
                true,
                i18n::t(I18nKey::EditorViewNewTip),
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
                icons::COPY,
                i18n::t(I18nKey::EditorViewDuplicate),
                true,
                i18n::t(I18nKey::EditorViewDuplicateTip),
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
                icons::PENCIL,
                i18n::t(I18nKey::EditorViewRename),
                true,
                i18n::t(I18nKey::EditorViewRenameTip),
            )
            .clicked()
            {
                let cur = layout_store.active;
                state.renaming_view = Some(cur);
                state.rename_buf = layout_store.active_view().name.clone();
                state.rename_just_started = true;
            }

            let can_delete = layout_store.views.len() > 1;
            let del_tip = if can_delete {
                i18n::t(I18nKey::EditorViewDeleteTip)
            } else {
                i18n::t(I18nKey::EditorMinOneView)
            };
            if compact_action_btn(
                ui,
                colors,
                icons::TRASH,
                i18n::t(I18nKey::Delete),
                can_delete,
                del_tip,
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
                icons::DOWNLOAD,
                i18n::t(I18nKey::EditorExport),
                true,
                i18n::t(I18nKey::EditorViewExportTip),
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
                if let Some(path) = crate::widgets::file_dialog::save_file(
                    i18n::t(I18nKey::EditorExport),
                    &default_file,
                    &[(i18n::t(I18nKey::EditorJsonFilter), &["json"])],
                ) {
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
                icons::UPLOAD,
                i18n::t(I18nKey::EditorImport),
                true,
                i18n::t(I18nKey::EditorViewImportTip),
            )
            .clicked()
                && let Some(path) = crate::widgets::file_dialog::pick_file(
                    i18n::t(I18nKey::EditorImport),
                    &[(i18n::t(I18nKey::EditorJsonFilter), &["json"])],
                )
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
    render_section_title_with_help(
        ui,
        i18n::t(I18nKey::EditorSectionPanels),
        i18n::t(I18nKey::EditorSectionPanelsHelp),
        colors,
    );

    let widgets: Vec<(u32, WidgetKind, bool)> = layout_store
        .active_view()
        .widgets
        .iter()
        .map(|w| (w.id, w.kind, w.collapsed))
        .collect();

    let mut toggle_vis_id: Option<u32> = None;
    let mut remove_id: Option<u32> = None;
    let mut new_hovered_row: Option<u32> = None;

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
        // Display front-to-back so the top-most widget appears first and Map at the bottom.
        for &(id, kind, is_hidden) in widgets.iter().rev() {
            let is_selected = state.selected_widget_id == Some(id);
            let is_canvas_hovered = state.hovered_canvas_widget_id == Some(id);
            let is_prev_row_hovered = state.hovered_row_widget_id == Some(id);
            let is_highlighted = is_canvas_hovered || is_prev_row_hovered;

            let fill = if is_selected {
                Color32::from_rgba_unmultiplied(
                    colors.accent.r(),
                    colors.accent.g(),
                    colors.accent.b(),
                    28,
                )
            } else if is_highlighted {
                colors.surface_hover
            } else {
                colors.surface2
            };
            let stroke = if is_selected || is_highlighted {
                Stroke::new(1.0_f32, colors.accent)
            } else {
                Stroke::NONE
            };

            let row_inner_w = non_neg(inner_w - 18.0);
            let frame_resp = Frame::NONE
                .fill(fill)
                .stroke(stroke)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(row_inner_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                        let icon_color = if is_hidden {
                            colors.fg_muted.gamma_multiply(0.65)
                        } else if is_selected {
                            colors.accent
                        } else {
                            colors.fg_muted
                        };
                        let name_color = if is_hidden {
                            colors.fg_muted
                        } else {
                            colors.fg
                        };

                        let label_w = non_neg(row_inner_w - 52.0);
                        let left_resp = ui.allocate_ui_with_layout(
                            vec2(label_w, 22.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                ui.label(
                                    RichText::new(widget_kind_icon(kind))
                                        .size(13.0)
                                        .color(icon_color),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(i18n::widget_kind_label(kind))
                                            .font(if is_selected {
                                                theme::font_body_semibold()
                                            } else {
                                                theme::font_body()
                                            })
                                            .color(name_color),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        if ui
                            .interact(
                                left_resp.response.rect,
                                Id::new(("editor_widget_row_select", id)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            state.selected_widget_id = Some(id);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                            let can_remove = !kind.is_protected();
                            let del_tip = if can_remove {
                                i18n::t(I18nKey::EditorRemovePanel)
                            } else {
                                i18n::t(I18nKey::EditorPanelRequiredTooltip)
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

                            let can_toggle_vis = kind != WidgetKind::Map;
                            let (eye_icon, eye_tip, eye_color) = if !can_toggle_vis {
                                (
                                    icons::EYE,
                                    i18n::t(I18nKey::EditorPanelRequiredTooltip),
                                    colors.fg_muted,
                                )
                            } else if is_hidden {
                                (
                                    icons::EYE_SLASH,
                                    i18n::t(I18nKey::EditorShowPanel),
                                    colors.fg_muted,
                                )
                            } else {
                                (icons::EYE, i18n::t(I18nKey::EditorHidePanel), colors.fg)
                            };
                            if mini_icon_btn(
                                ui,
                                colors,
                                eye_icon,
                                eye_tip,
                                can_toggle_vis,
                                eye_color,
                            )
                            .clicked()
                                && can_toggle_vis
                            {
                                toggle_vis_id = Some(id);
                            }
                        });
                    });
                });

            if !state.confirm_dialog.is_open && ui.rect_contains_pointer(frame_resp.response.rect) {
                new_hovered_row = Some(id);
            }
        }
    });

    if new_hovered_row != state.hovered_row_widget_id {
        state.hovered_row_widget_id = new_hovered_row;
        ui.ctx().request_repaint();
    }

    if let Some(id) = toggle_vis_id
        && let Some(widget) = layout_store
            .active_view_mut()
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
    {
        widget.collapsed = !widget.collapsed;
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
    render_section_title_with_help(
        ui,
        i18n::t(I18nKey::EditorSectionAddPanel),
        i18n::t(I18nKey::EditorSectionAddPanelHelp),
        colors,
    );

    let tile_w = non_neg((inner_w - 6.0) / 2.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
        for row in WidgetKind::ADDABLE.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                for &kind in row {
                    let tile_resp = catalog_tile(
                        ui,
                        colors,
                        tile_w,
                        widget_kind_icon(kind),
                        i18n::widget_kind_label(kind),
                    );
                    if ui.clip_rect().contains(tile_resp.rect.center()) {
                        crate::demo::mark(
                            ui.ctx(),
                            &format!("editor.add.{}", widget_kind_key(kind)),
                            tile_resp.rect,
                        );
                    }
                    if tile_resp.clicked() {
                        let id = layout_store.add_widget(kind);
                        let (w, h) = kind.default_size();
                        let mut x = (0.5 - w * 0.5).clamp(0.04, (0.96 - w).max(0.04));
                        let mut y = (0.5 - h * 0.5).clamp(0.08, (0.96 - h).max(0.08));
                        for _ in 0..6 {
                            let collides =
                                layout_store.active_view().widgets.iter().any(|existing| {
                                    existing.id != id
                                        && existing.kind != WidgetKind::Map
                                        && (existing.rect.x - x).abs() < 0.025
                                        && (existing.rect.y - y).abs() < 0.025
                                });
                            if !collides {
                                break;
                            }
                            x = (x + 0.03).clamp(0.04, (0.96 - w).max(0.04));
                            y = (y + 0.03).clamp(0.08, (0.96 - h).max(0.08));
                        }
                        layout_store.set_widget_rect(id, NormRect::new(x, y, w, h));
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
    render_section_title_with_help(
        ui,
        i18n::t(I18nKey::EditorSectionKpi),
        i18n::t(I18nKey::EditorSectionKpiHelp),
        colors,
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

#[allow(clippy::too_many_arguments)]
fn draw_name_chip(
    painter: &egui::Painter,
    content_rect: Rect,
    widget_rect: Rect,
    hint_rect: Rect,
    label: &str,
    bg: Color32,
    fg: Color32,
    border: Option<Color32>,
    force_inside: bool,
) {
    let galley =
        painter.layout_no_wrap(label.to_string(), FontId::new(11.5, theme::semibold()), fg);
    let pad = vec2(7.0, 2.5);
    let chip_size = galley.size() + pad * 2.0;

    let outside_pos = Pos2::new(widget_rect.min.x, widget_rect.min.y - chip_size.y - 3.0);
    let outside_rect = Rect::from_min_size(outside_pos, chip_size);
    let can_place_outside = !force_inside
        && outside_rect.min.y >= content_rect.min.y + 2.0
        && !outside_rect.intersects(hint_rect.expand(2.0));

    let chip_pos = if can_place_outside {
        outside_pos
    } else {
        Pos2::new(widget_rect.min.x + 8.0, widget_rect.min.y + 8.0)
    };
    let chip_rect = Rect::from_min_size(chip_pos, chip_size);
    let stroke = border.map_or(Stroke::NONE, |c| Stroke::new(1.0_f32, c));
    let scoped = painter.with_clip_rect(content_rect);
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

fn widget_kind_key(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Map => "map",
        WidgetKind::Vehicle => "vehicle",
        WidgetKind::Attitude => "attitude",
        WidgetKind::Compass => "compass",
        WidgetKind::FlightValues => "flight_values",
        WidgetKind::SystemHealth => "system_health",
        WidgetKind::Messages => "messages",
        WidgetKind::Video => "video",
        WidgetKind::Camera => "camera",
        WidgetKind::TeknofestMission => "teknofest_mission",
        WidgetKind::TestFlightTelemetry => "test_flight_telemetry",
        WidgetKind::TestFlightLog => "test_flight_log",
    }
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
        WidgetKind::Camera => icons::VIDEO_CAMERA,
        WidgetKind::TeknofestMission => icons::PLAN,
        WidgetKind::TestFlightTelemetry => icons::ACTIVITY,
        WidgetKind::TestFlightLog => icons::FILE_TEXT,
    }
}

fn compact_action_btn(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    label: &str,
    enabled: bool,
    tooltip: &str,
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
    .min_size(vec2(0.0, 28.0));

    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tooltip)
    } else {
        resp.on_disabled_hover_text(tooltip)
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
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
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
