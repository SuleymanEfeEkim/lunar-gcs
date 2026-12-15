//! Uçuş (Fly) page: full-screen map, floating tools strip, instrument panel, modals, and toasts.

use std::time::Instant;

use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Id, Margin, Order, Pos2, Rect, RichText, Stroke,
    Ui, vec2,
};
use lunar_app::layout::{LayoutStore, WidgetKind};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::AppSettings;

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::video::VideoView;
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::dashboard::{DashboardContext, norm_to_pixel_rect, render_dashboard};
use crate::widgets::dashboard_editor::{
    DashboardEditorState, render_edit_canvas_overlay, render_editor_panel,
};
use crate::widgets::fly_tools::FlyToolAction;
use crate::widgets::map_view::MapState;
use crate::widgets::messages_window::{MessagesWindowState, render_messages_window};
use crate::widgets::mode_menu::render_mode_menu_popup;
use crate::widgets::shared::{self, non_neg_vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EventLogFilter {
    #[default]
    All,
    Critical,
    Warning,
    Info,
}

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub is_error: bool,
    pub message: String,
    pub created_at: Instant,
    pub duration_s: f32,
}

#[derive(Debug)]
pub enum MissionGuardOutcome {
    Refused(String),
    Ready {
        vehicle_count: usize,
        items: Vec<lunar_core::mission::MissionItem>,
    },
    Different {
        draft_count: usize,
        vehicle_count: usize,
        items: Vec<lunar_core::mission::MissionItem>,
    },
}

pub struct FlyPageState {
    pub confirm_dialog: ConfirmDialogState,
    pub mode_menu_open: bool,
    pub mode_menu_btn_rect: Rect,
    pub goto_menu: Option<(Pos2, f64, f64, f32)>,
    pub pending_goto_target: Option<(f64, f64)>,
    pub active_command: Option<String>,
    pub toasts: Vec<ToastItem>,
    pub next_toast_id: u64,
    pub dismissed_lost: bool,
    pub guard_rx: Option<tokio::sync::mpsc::UnboundedReceiver<MissionGuardOutcome>>,
    pub diff_dialog_open: bool,
    pub diff_dialog_counts: (usize, usize),
    pub event_log_filter: EventLogFilter,
    pub video_swapped: bool,
    pub vehicle_card_collapsed: bool,
    pub show_messages_window: bool,
    pub messages_window_state: MessagesWindowState,
    pub edit_mode: bool,
    pub editor_state: DashboardEditorState,
}

impl Default for FlyPageState {
    fn default() -> Self {
        Self {
            confirm_dialog: ConfirmDialogState::default(),
            mode_menu_open: false,
            mode_menu_btn_rect: Rect::ZERO,
            goto_menu: None,
            pending_goto_target: None,
            active_command: None,
            toasts: Vec::new(),
            next_toast_id: 1,
            dismissed_lost: false,
            guard_rx: None,
            diff_dialog_open: false,
            diff_dialog_counts: (0, 0),
            event_log_filter: EventLogFilter::All,
            video_swapped: false,
            vehicle_card_collapsed: false,
            show_messages_window: false,
            messages_window_state: MessagesWindowState::default(),
            edit_mode: false,
            editor_state: DashboardEditorState::default(),
        }
    }
}

impl FlyPageState {
    pub fn add_toast(&mut self, is_error: bool, message: impl Into<String>) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        let duration_s = if is_error { 10.0 } else { 6.0 };

        self.toasts.push(ToastItem {
            id,
            is_error,
            message: message.into(),
            created_at: Instant::now(),
            duration_s,
        });

        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    pub fn prune_toasts(&mut self) {
        self.toasts
            .retain(|t| t.created_at.elapsed().as_secs_f32() < t.duration_s);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_fly_page(
    ui: &mut Ui,
    state: &mut FlyPageState,
    layout_store: &mut LayoutStore,
    session: &Session,
    snapshot: &SessionSnapshot,
    map_state: &mut MapState,
    armed_since: Option<Instant>,
    settings: &AppSettings,
    video_view: &mut VideoView,
    video_enabled: bool,
    current_page: &mut crate::pages::Page,
    colors: &ThemeColors,
) {
    if !video_enabled {
        state.video_swapped = false;
    }
    state.prune_toasts();

    let is_armed = snapshot.telemetry.armed == Some(true);
    if state.edit_mode && is_armed {
        state.edit_mode = false;
        state.editor_state.reset_transient();
        if let Err(err) = layout_store.save() {
            state.add_toast(true, err.to_string());
        } else {
            state.add_toast(false, i18n::t(Key::FlyArmedLayoutSaved));
        }
    }
    if state.edit_mode {
        map_state.pending_goto_click = None;
        state.mode_menu_open = false;
        state.goto_menu = None;
        state.show_messages_window = false;
    }

    // 0. Process asynchronous mission guard check outcomes
    let mut outcomes = Vec::new();
    if let Some(rx) = &mut state.guard_rx {
        while let Ok(outcome) = rx.try_recv() {
            outcomes.push(outcome);
        }
    }
    for outcome in outcomes {
        state.active_command = None;
        match outcome {
            MissionGuardOutcome::Refused(err_msg) => {
                state.add_toast(true, err_msg);
            }
            MissionGuardOutcome::Ready {
                vehicle_count,
                items,
            } => {
                session.set_vehicle_mission(items);
                state.confirm_dialog.open(
                    "start_mission",
                    i18n::t(Key::FlyStartMissionTitle),
                    i18n::fly_start_mission_consequence(vehicle_count),
                    true,
                );
            }
            MissionGuardOutcome::Different {
                draft_count,
                vehicle_count,
                items,
            } => {
                session.set_vehicle_mission(items);
                state.diff_dialog_open = true;
                state.diff_dialog_counts = (draft_count, vehicle_count);
            }
        }
    }

    // 1. Process asynchronous command outcomes from the session
    for outcome in session.poll_outcomes() {
        state.active_command = None;
        match outcome.result {
            Ok(()) => {
                state.add_toast(false, i18n::t(Key::FlyAccepted));
            }
            Err(e) => {
                state.add_toast(true, e.message_tr.clone());
                // If this was an Arm rejection, show pre-arm rejection reasons
                if outcome.name == "Arm" {
                    let reasons_part: Vec<String> = if e.message_tr.starts_with("Araç reddetti: ")
                    {
                        e.message_tr
                            .replace("Araç reddetti: ", "")
                            .split(", ")
                            .map(|s| s.to_string())
                            .collect()
                    } else {
                        vec![e.message_tr]
                    };
                    state.confirm_dialog.open(
                        "arm",
                        i18n::t(Key::FlyArmVehicleTitle),
                        i18n::t(Key::FlyArmVehicleConsequence),
                        true,
                    );
                    state.confirm_dialog.propeller_warning = true;
                    state.confirm_dialog.rejection_reasons = reasons_part;
                }
            }
        }
    }

    // 2. Render dashboard from the active layout view (split for editor panel when editing)
    let full_rect = ui.available_rect_before_wrap();
    shared::set_header_bottom(ui.ctx(), full_rect.min.y);
    let (editor_panel_rect, content_rect) = if state.edit_mode {
        let panel_w = 260.0_f32.min(shared::non_neg(full_rect.width() * 0.4));
        let gap = 8.0_f32;
        let p_rect = Rect::from_min_size(full_rect.min, vec2(panel_w, full_rect.height()));
        let c_min_x = (p_rect.max.x + gap).min(full_rect.max.x);
        let c_rect = Rect::from_min_max(Pos2::new(c_min_x, full_rect.min.y), full_rect.max);
        (Some(p_rect), c_rect)
    } else {
        (None, full_rect)
    };

    let is_edit_mode = state.edit_mode;
    let outcome = {
        let view = layout_store.active_view();
        render_dashboard(
            ui,
            content_rect,
            view,
            DashboardContext {
                state,
                snapshot,
                map_state,
                armed_since,
                settings,
                video_view,
                video_enabled,
                edit_mode: is_edit_mode,
                colors,
            },
        )
    };

    // 2.5. Edit mode canvas overlay + side panel
    if state.edit_mode {
        render_edit_canvas_overlay(
            ui,
            content_rect,
            layout_store,
            &mut state.editor_state,
            colors,
        );
        if let Some(panel_rect) = editor_panel_rect {
            let ed_outcome = render_editor_panel(
                ui,
                panel_rect,
                layout_store,
                &mut state.editor_state,
                colors,
            );
            if let Some((is_err, msg)) = ed_outcome.toast {
                state.add_toast(is_err, msg);
            }
            if ed_outcome.exit_and_save {
                match layout_store.save() {
                    Ok(()) => {
                        state.edit_mode = false;
                        state.editor_state.reset_transient();
                        state.add_toast(false, i18n::t(Key::FlyLayoutSaved));
                    }
                    Err(err) => {
                        state.add_toast(true, err.to_string());
                    }
                }
            }
        }
    }

    // 3. Check for map secondary click (right-click) for "Buraya git"
    if !state.edit_mode
        && let Some((click_pos, lat, lon)) = map_state.pending_goto_click.take()
        && snapshot.status == SessionStatus::Connected
    {
        let alt_current = snapshot.telemetry.alt_rel_m.unwrap_or(10.0);
        let default_alt = alt_current.clamp(1.0, 120.0).round();
        state.goto_menu = Some((click_pos, lat, lon, default_alt));
    }

    // 4. Handle Vehicle widget actions
    if !state.edit_mode
        && let Some(tool_action) = outcome.tool_action
    {
        match tool_action {
            FlyToolAction::Arm => {
                let blockers = session.arm_blockers().unwrap_or_default();
                state.confirm_dialog.open(
                    "arm",
                    i18n::t(Key::FlyArmVehicleTitle),
                    i18n::t(Key::FlyArmVehicleConsequence),
                    true,
                );
                state.confirm_dialog.propeller_warning = true;
                state.confirm_dialog.blockers = blockers;
            }
            FlyToolAction::Disarm => {
                let alt = snapshot.telemetry.alt_rel_m.unwrap_or(0.0);
                if alt > 1.0 {
                    state.confirm_dialog.open(
                        "disarm",
                        i18n::t(Key::FlyDisarmAirTitle),
                        i18n::t(Key::FlyDisarmAirConsequence),
                        true,
                    );
                } else {
                    state.confirm_dialog.open(
                        "disarm",
                        i18n::t(Key::FlyDisarm),
                        i18n::t(Key::FlyDisarmConsequence),
                        false,
                    );
                }
            }
            FlyToolAction::Takeoff => {
                state.confirm_dialog.open(
                    "takeoff",
                    i18n::t(Key::FlyTakeoffTitle),
                    i18n::t(Key::FlyTakeoffConsequence),
                    true,
                );
                state.confirm_dialog.has_altitude = true;
                state.confirm_dialog.altitude = 10.0;
            }
            FlyToolAction::Land => {
                state.confirm_dialog.open(
                    "land",
                    i18n::t(Key::ActionLand),
                    i18n::t(Key::FlyLandConsequence),
                    false,
                );
            }
            FlyToolAction::Rtl => {
                state.confirm_dialog.open(
                    "rtl",
                    i18n::t(Key::FlyRtlTitle),
                    i18n::t(Key::FlyRtlConsequence),
                    false,
                );
            }
            FlyToolAction::StartMission => {
                use lunar_app::SessionStatus;
                let draft_items = snapshot.mission_draft.items.clone();
                if let Some(mc) = session.mission_client_for_start() {
                    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                    state.guard_rx = Some(rx);
                    state.active_command = Some(i18n::t(Key::FlyMissionCheckCmd).to_string());
                    state.add_toast(false, i18n::t(Key::FlyCheckingMissionToast));

                    if let Some(handle) = session.runtime_handle() {
                        handle.spawn(async move {
                            let outcome =
                                match lunar_app::start_mission_guard(&mc, &draft_items).await {
                                    Ok((
                                        lunar_app::StartMissionGuard::Ready { vehicle_count },
                                        items,
                                    )) => MissionGuardOutcome::Ready {
                                        vehicle_count,
                                        items,
                                    },
                                    Ok((
                                        lunar_app::StartMissionGuard::Different {
                                            draft_count,
                                            vehicle_count,
                                        },
                                        items,
                                    )) => MissionGuardOutcome::Different {
                                        draft_count,
                                        vehicle_count,
                                        items,
                                    },
                                    Err(e) => MissionGuardOutcome::Refused(e),
                                };
                            let _ = tx.send(outcome);
                        });
                    }
                } else if session.snapshot().status == SessionStatus::Connected {
                    state.add_toast(true, i18n::t(Key::FlyPermissionDenied));
                } else {
                    state.add_toast(true, i18n::t(Key::FlyNoVehicleConnected));
                }
            }
            FlyToolAction::Pause => {
                state.confirm_dialog.open(
                    "pause",
                    i18n::t(Key::FlyPauseTitle),
                    i18n::t(Key::FlyPauseConsequence),
                    false,
                );
            }
            FlyToolAction::OpenModeMenu { btn_rect } => {
                state.mode_menu_open = true;
                state.mode_menu_btn_rect = btn_rect;
            }
        }
    }

    // 5. Mode Menu Popup
    if state.mode_menu_open {
        let current_mode = snapshot.telemetry.custom_mode;
        if let Some(new_mode) = render_mode_menu_popup(
            ui.ctx(),
            &mut state.mode_menu_open,
            state.mode_menu_btn_rect,
            current_mode,
            colors,
        ) {
            state.active_command = Some(i18n::t(Key::FlyModeCmd).to_string());
            session.send_set_mode(new_mode);
        }
    }

    // 6. Right-click "Buraya git" Context Menu
    if state.show_messages_window
        || shared::is_drawer_open(ui.ctx())
        || state.confirm_dialog.is_open
        || state.diff_dialog_open
        || shared::is_modal_open(ui.ctx())
    {
        state.goto_menu = None;
    }
    if let Some((pos, lat, lon, default_alt)) = state.goto_menu {
        let is_guided = snapshot.telemetry.custom_mode == Some(4)
            || snapshot.telemetry.mode_name == Some("GUIDED");

        Area::new(Id::new("goto_context_menu_area"))
            .order(Order::Middle)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                Frame::NONE
                    .fill(colors.surface)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(220.0);
                        if !is_guided {
                            ui.label(
                                RichText::new(i18n::t(Key::FlyGotoRequiresGuided))
                                    .size(12.0)
                                    .color(colors.warn),
                            );
                            ui.add_space(4.0);
                        }

                        let btn_label = i18n::fly_goto_btn_label(default_alt);
                        let btn =
                            egui::Button::new(RichText::new(&btn_label).size(13.0).strong().color(
                                if is_guided {
                                    colors.info
                                } else {
                                    colors.fg_muted
                                },
                            ))
                            .min_size(vec2(
                                crate::widgets::shared::non_neg(ui.available_width()),
                                36.0,
                            ));

                        if ui.add_enabled(is_guided, btn).clicked() {
                            state.goto_menu = None;
                            state.pending_goto_target = Some((lat, lon));
                            state.confirm_dialog.open(
                                "goto",
                                i18n::t(Key::FlyGotoTitle),
                                i18n::fly_goto_consequence(lat, lon, default_alt),
                                true,
                            );
                            state.confirm_dialog.has_altitude = true;
                            state.confirm_dialog.altitude = default_alt;
                        }

                        if ui
                            .button(
                                RichText::new(i18n::t(Key::Cancel))
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            )
                            .clicked()
                        {
                            state.goto_menu = None;
                        }
                    });
            });

        // Close on outside click
        if ui.ctx().input(|i| i.pointer.any_pressed())
            && let Some(ptr_pos) = ui.ctx().input(|i| i.pointer.interact_pos())
        {
            let menu_rect = Rect::from_min_size(pos, vec2(230.0, 110.0));
            if !menu_rect.contains(ptr_pos) {
                state.goto_menu = None;
            }
        }
    }

    // 7. Modal Confirmation Dialog (never active in edit mode)
    if !state.edit_mode {
        match render_confirm_dialog(ui.ctx(), &mut state.confirm_dialog, colors) {
            DialogResult::Confirmed {
                action_id,
                altitude,
            } => {
                state.active_command = Some(action_id.to_string());
                match action_id {
                    "arm" => session.send_arm(false),
                    "disarm" => session.send_disarm(false),
                    "takeoff" => session.send_takeoff(altitude),
                    "land" => session.send_land(),
                    "rtl" => session.send_rtl(),
                    "start_mission" => session.send_start_mission(),
                    "pause" => session.send_pause(),
                    "goto" => {
                        if let Some((t_lat, t_lon)) = state.pending_goto_target.take() {
                            session.send_goto(t_lat, t_lon, altitude);
                            map_state.target_pos = Some((t_lat, t_lon, altitude));
                        }
                    }
                    _ => {}
                }
            }
            DialogResult::Closed => {
                state.pending_goto_target = None;
            }
            DialogResult::None => {}
        }
    }

    // 7.5. Three-choice Dialog for when vehicle mission differs from draft
    if state.diff_dialog_open {
        let screen_rect = ui.ctx().content_rect();
        Area::new(Id::new("diff_dialog_scrim"))
            .order(Order::Middle)
            .fixed_pos(screen_rect.min)
            .show(ui.ctx(), |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(non_neg_vec2(screen_rect.size()), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(160));
            });

        egui::Window::new(i18n::t(Key::FlyDiffMissionTitle))
            .id(Id::new("diff_dialog_window"))
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(screen_rect.center())
            .frame(
                Frame::NONE
                    .fill(colors.surface)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(20)),
            )
            .show(ui.ctx(), |ui| {
                ui.set_width(420.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::FlyDiffMissionTitle))
                            .size(18.0)
                            .strong()
                            .color(colors.fg),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(
                                RichText::new(icons::CLOSE)
                                    .size(14.0)
                                    .color(colors.fg_muted),
                            )
                            .clicked()
                        {
                            state.diff_dialog_open = false;
                        }
                    });
                });

                ui.add_space(8.0);
                ui.label(
                    RichText::new(i18n::t(Key::FlyDiffMissionDesc))
                        .size(14.0)
                        .color(colors.fg_muted),
                );

                ui.add_space(8.0);
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(i18n::t(Key::FlyDiffOnVehicle))
                                    .size(13.0)
                                    .color(colors.fg_muted),
                            );
                            ui.label(
                                RichText::new(i18n::fly_waypoint_count(state.diff_dialog_counts.1))
                                    .size(13.0)
                                    .strong()
                                    .color(colors.fg),
                            );
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(i18n::t(Key::FlyDiffInDraft))
                                    .size(13.0)
                                    .color(colors.fg_muted),
                            );
                            ui.label(
                                RichText::new(i18n::fly_waypoint_count(state.diff_dialog_counts.0))
                                    .size(13.0)
                                    .strong()
                                    .color(colors.warn),
                            );
                        });
                    });

                ui.add_space(8.0);
                ui.label(
                    RichText::new(i18n::t(Key::FlyDiffWhichPrompt))
                        .size(13.0)
                        .color(colors.fg),
                );

                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                    // 1. Taslağı yükle ve başlat
                    let btn_upload_start = egui::Button::new(
                        RichText::new(i18n::t(Key::FlyDiffUploadAndStart))
                            .size(14.0)
                            .strong()
                            .color(colors.fg_on_solid),
                    )
                    .fill(colors.info)
                    .min_size(vec2(
                        crate::widgets::shared::non_neg(ui.available_width()),
                        38.0,
                    ));

                    if ui.add(btn_upload_start).clicked() {
                        state.diff_dialog_open = false;
                        state.active_command = Some(i18n::t(Key::FlyStartMissionCmd).to_string());
                        session.upload_and_start_mission();
                    }

                    // 2. Araçtakini başlat
                    let btn_start_vehicle = egui::Button::new(
                        RichText::new(i18n::t(Key::FlyDiffStartVehicle))
                            .size(14.0)
                            .strong()
                            .color(colors.info),
                    )
                    .fill(colors.surface2)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .min_size(vec2(
                        crate::widgets::shared::non_neg(ui.available_width()),
                        38.0,
                    ));

                    if ui.add(btn_start_vehicle).clicked() {
                        state.diff_dialog_open = false;
                        state.active_command = Some(i18n::t(Key::FlyStartMissionCmd).to_string());
                        session.send_start_mission();
                    }

                    // 3. İptal
                    let btn_cancel = egui::Button::new(
                        RichText::new(i18n::t(Key::Cancel))
                            .size(13.0)
                            .color(colors.fg_muted),
                    )
                    .fill(Color32::TRANSPARENT)
                    .min_size(vec2(
                        crate::widgets::shared::non_neg(ui.available_width()),
                        32.0,
                    ));

                    if ui.add(btn_cancel).clicked() {
                        state.diff_dialog_open = false;
                    }
                });
            });
    }

    // 7.6. Floating top-right overlay over map (under KPI strip): Mission chips + "Ekranı düzenle" pencil button
    let hide_map_chips = state.show_messages_window
        || shared::is_drawer_open(ui.ctx())
        || state.confirm_dialog.is_open
        || state.diff_dialog_open
        || shared::is_modal_open(ui.ctx());
    if !state.edit_mode && !hide_map_chips {
        let is_draft_different = !snapshot.mission_draft.items.is_empty()
            && !lunar_app::missions_equal(
                Some(&snapshot.mission_draft.items),
                snapshot.mission_on_vehicle.as_deref(),
            );

        let view = layout_store.active_view();
        let screen_rect = ui.ctx().content_rect();
        let chips_right_x = view
            .widgets
            .iter()
            .filter(|w| {
                !matches!(
                    w.kind,
                    WidgetKind::Map
                        | WidgetKind::TeknofestMission
                        | WidgetKind::TestFlightTelemetry
                        | WidgetKind::TestFlightLog
                        | WidgetKind::Video
                ) && w.rect.y < 0.15
                    && w.rect.x > 0.45
            })
            .map(|w| norm_to_pixel_rect(&w.rect, content_rect).min.x - 8.0)
            .fold(outcome.map_rect.max.x - 12.0, f32::min)
            .max(outcome.map_rect.min.x + 44.0);
        let chip_offset = vec2(
            chips_right_x - screen_rect.max.x,
            (outcome.map_rect.min.y + 12.0) - screen_rect.min.y,
        );
        let float_bg = Color32::from_rgba_unmultiplied(
            colors.surface.r(),
            colors.surface.g(),
            colors.surface.b(),
            240,
        );
        Area::new(Id::new("fly_map_mission_chips_area"))
            .order(Order::Middle)
            .anchor(Align2::RIGHT_TOP, chip_offset)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    if snapshot.mission_on_vehicle.is_none() {
                        Frame::NONE
                            .fill(float_bg)
                            .stroke(Stroke::new(1.0_f32, colors.border))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 5))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::FlyVehicleMissionUnknown))
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                );
                            });
                    }

                    if is_draft_different {
                        Frame::NONE
                            .fill(colors.warn)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 5))
                            .show(ui, |ui| {
                                if ui
                                    .button(
                                        RichText::new(format!(
                                            "{} {}",
                                            icons::WARNING,
                                            i18n::t(Key::FlyDraftNotUploaded)
                                        ))
                                        .font(theme::font_meta())
                                        .color(colors.accent_fg),
                                    )
                                    .clicked()
                                {
                                    *current_page = crate::pages::Page::Plan;
                                }
                            });
                    }

                    let edit_btn = ui
                        .add_enabled_ui(!is_armed, |ui| {
                            shared::icon_button(ui, colors, icons::PENCIL)
                        })
                        .inner;
                    let edit_btn = if is_armed {
                        edit_btn
                            .on_disabled_hover_text(i18n::t(Key::FlyCannotEditArmed))
                            .on_hover_text(i18n::t(Key::FlyCannotEditArmed))
                    } else {
                        edit_btn
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(i18n::t(Key::FlyEditScreenTooltip))
                    };
                    if edit_btn.clicked() && !is_armed {
                        state.edit_mode = true;
                        state.mode_menu_open = false;
                        state.goto_menu = None;
                        state.diff_dialog_open = false;
                        state.confirm_dialog.close();
                        state.show_messages_window = false;
                    }
                });
            });
    }

    // 8.8. Messages window when opened from the "Tümü" link in the Mesajlar card
    render_messages_window(
        ui.ctx(),
        session,
        snapshot,
        &mut state.messages_window_state,
        &mut state.show_messages_window,
        colors,
    );

    // 9. Toast Notification Layer (top center under alert banner or top bar)
    if !state.toasts.is_empty() {
        let alert_showing = (snapshot.status == SessionStatus::Lost && !state.dismissed_lost)
            || snapshot.newest_danger_alert.is_some();
        let toast_y = if alert_showing { 84.0 } else { 52.0 };
        Area::new(Id::new("toast_notification_layer"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0.0, toast_y))
            .show(ui.ctx(), |ui| {
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                    let mut dismiss_id = None;

                    for toast in &state.toasts {
                        let bg = if toast.is_error {
                            colors.danger
                        } else {
                            colors.ok
                        };

                        Frame::NONE
                            .fill(bg)
                            .corner_radius(CornerRadius::same(10))
                            .stroke(Stroke::new(1.0_f32, bg))
                            .inner_margin(Margin::symmetric(14, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                    let icon = if toast.is_error {
                                        icons::CLOSE
                                    } else {
                                        icons::CHECK
                                    };
                                    ui.label(
                                        RichText::new(icon)
                                            .size(14.0)
                                            .strong()
                                            .color(colors.fg_on_solid),
                                    );
                                    ui.label(
                                        RichText::new(&toast.message)
                                            .size(13.0)
                                            .strong()
                                            .color(colors.fg_on_solid),
                                    );
                                    if ui
                                        .button(
                                            RichText::new(icons::CLOSE)
                                                .size(12.0)
                                                .color(colors.fg_on_solid),
                                        )
                                        .clicked()
                                    {
                                        dismiss_id = Some(toast.id);
                                    }
                                });
                            });
                    }

                    if let Some(did) = dismiss_id {
                        state.toasts.retain(|t| t.id != did);
                    }
                });
            });
    }
}
