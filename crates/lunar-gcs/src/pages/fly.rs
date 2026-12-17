//! Uçuş (Fly) page: full-screen map, floating tools strip, instrument panel, modals, and toasts.

use std::time::Instant;

use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Id, Margin, Order, Pos2, Rect, RichText, Stroke,
    Ui, vec2,
};
use lunar_app::alerts::{TrafficProximity, TrafficThreat, evaluate_traffic_proximity};
use lunar_app::layout::{LayoutStore, WidgetKind};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::AppSettings;
use lunar_app::telemetry::TrafficTarget;
use walkers::lat_lon;

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::video::VideoView;
use crate::widgets::camera_widget::{CameraWidgetAction, CameraWidgetState};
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
    pub toasts: shared::ToastQueue,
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
    pub camera_widget: CameraWidgetState,
    pub traffic_list_open: bool,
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
            toasts: shared::ToastQueue::default(),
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
            camera_widget: CameraWidgetState::default(),
            traffic_list_open: false,
        }
    }
}

impl FlyPageState {
    pub fn add_toast(&mut self, is_error: bool, message: impl Into<String>) {
        self.toasts.push(is_error, message);
    }

    pub fn prune_toasts(&mut self) {
        self.toasts.prune();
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
    wx_ui: &mut shared::WxUiState,
    video_view: &mut VideoView,
    video_enabled: bool,
    current_page: &mut crate::pages::Page,
    colors: &ThemeColors,
) {
    if !video_enabled {
        state.video_swapped = false;
    }
    shared::set_map_traffic_prefs(
        ui.ctx(),
        shared::MapTrafficPrefs {
            show_traffic: settings.map_show_traffic,
            alt_unit: settings.alt_unit,
            speed_unit: settings.speed_unit,
        },
    );
    state.prune_toasts();

    let is_armed = snapshot.telemetry.armed == Some(true);
    if state.edit_mode && is_armed {
        state.edit_mode = false;
        state.editor_state.reset_transient();
        if settings.no_save {
            state.add_toast(false, i18n::t(Key::FlyArmedLayoutSaved));
        } else if let Err(err) = layout_store.save() {
            state.add_toast(true, err.to_string());
        } else {
            state.add_toast(false, i18n::t(Key::FlyArmedLayoutSaved));
        }
    }
    if state.edit_mode {
        map_state.pending_goto_click = None;
        map_state.pending_select_vehicle = None;
        state.mode_menu_open = false;
        state.goto_menu = None;
        state.show_messages_window = false;
        state.traffic_list_open = false;
    }

    if !state.edit_mode
        && let Some(sysid) = map_state.pending_select_vehicle.take()
    {
        match session.select_vehicle(sysid) {
            Ok(()) => {
                state.add_toast(false, i18n::active_vehicle_toast(sysid));
            }
            Err(err) => {
                state.add_toast(true, err);
            }
        }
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
                state.add_toast(false, i18n::command_accepted(&outcome.name));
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
        let panel_w = 280.0_f32.min(shared::non_neg(full_rect.width() * 0.4));
        let gap = 8.0_f32;
        let p_rect = Rect::from_min_size(full_rect.min, vec2(panel_w, full_rect.height()));
        let c_min_x = (p_rect.max.x + gap).min(full_rect.max.x);
        let c_rect = Rect::from_min_max(Pos2::new(c_min_x, full_rect.min.y), full_rect.max);
        (Some(p_rect), c_rect)
    } else {
        (None, full_rect)
    };

    let is_edit_mode = state.edit_mode;
    let can_command = session.can_flight_control();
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
                can_command,
                edit_mode: is_edit_mode,
                colors,
            },
        )
    };

    if let Some(bounds) = map_state.last_visible_bounds {
        let zoom = (map_state.map_memory.zoom().floor() as u8).clamp(
            crate::offline_tiles::MIN_OFFLINE_ZOOM,
            crate::offline_tiles::MAX_ESRI_ZOOM,
        );
        crate::widgets::map_view::record_fly_viewport(
            ui.ctx(),
            crate::widgets::map_view::FlyMapViewport { bounds, zoom },
        );
    }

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
                if settings.no_save {
                    state.edit_mode = false;
                    state.editor_state.reset_transient();
                    state.add_toast(false, i18n::t(Key::FlyLayoutSaved));
                } else {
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
            FlyToolAction::ToggleJoystick => {
                if session.is_manual_control_active() {
                    session.stop_manual_control();
                } else if let Some(reason) = shared::joystick_ui_state(ui.ctx()).gate_blocker {
                    state.add_toast(true, reason);
                } else if session.start_manual_control() {
                    state.add_toast(false, i18n::t(Key::JoystickToastEnabled));
                } else {
                    state.add_toast(true, i18n::t(Key::FlyPermissionDenied));
                }
            }
        }
    }

    if let Some(cam_action) = outcome.camera_action {
        match cam_action {
            CameraWidgetAction::TakePhoto => session.send_take_photo(),
            CameraWidgetAction::SetTriggerDistance(dist) => {
                session.send_camera_trigger_distance(dist);
            }
            CameraWidgetAction::DisableTriggerDistance => {
                session.send_camera_trigger_distance(0.0);
            }
            CameraWidgetAction::SetGimbalAngles { pitch_deg, yaw_deg } => {
                session.send_gimbal_angles(pitch_deg, yaw_deg);
            }
            CameraWidgetAction::GimbalNeutral => session.send_gimbal_neutral(),
            CameraWidgetAction::GimbalRc => session.send_gimbal_rc(),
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
        let is_connected = snapshot.status == SessionStatus::Connected;
        let can_cmd = session.can_flight_control();
        let can_roi = is_connected && can_cmd;
        let is_guided = snapshot.telemetry.custom_mode == Some(4)
            || snapshot.telemetry.mode_name == Some("GUIDED");
        let can_goto = can_roi && is_guided;

        let area_resp = Area::new(Id::new("goto_context_menu_area"))
            .order(Order::Middle)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                Frame::NONE
                    .fill(colors.surface)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(230.0);
                        if !is_connected {
                            ui.label(
                                RichText::new(i18n::t(Key::FlyMapNoVehicle))
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            );
                            ui.add_space(4.0);
                        } else if !can_cmd {
                            ui.label(
                                RichText::new(i18n::t(Key::FlyMapPermissionDenied))
                                    .size(12.0)
                                    .color(colors.warn),
                            );
                            ui.add_space(4.0);
                        } else if !is_guided {
                            ui.label(
                                RichText::new(i18n::t(Key::FlyGotoRequiresGuided))
                                    .size(12.0)
                                    .color(colors.warn),
                            );
                            ui.add_space(4.0);
                        }

                        let btn_w = crate::widgets::shared::non_neg(ui.available_width());
                        let btn_label = i18n::fly_goto_btn_label(default_alt);
                        let btn =
                            egui::Button::new(RichText::new(&btn_label).size(13.0).strong().color(
                                if can_goto {
                                    colors.info
                                } else {
                                    colors.fg_muted
                                },
                            ))
                            .min_size(vec2(btn_w, 34.0));

                        if ui.add_enabled(can_goto, btn).clicked() {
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

                        ui.add_space(4.0);
                        let roi_btn = egui::Button::new(
                            RichText::new(format!(
                                "{} {}",
                                icons::LOCATE,
                                i18n::t(Key::FlyGotoRoiHere)
                            ))
                            .size(12.5)
                            .color(if can_roi {
                                colors.fg
                            } else {
                                colors.fg_muted
                            }),
                        )
                        .min_size(vec2(btn_w, 30.0));
                        if ui.add_enabled(can_roi, roi_btn).clicked() {
                            state.goto_menu = None;
                            session.send_set_roi(lat, lon, default_alt);
                        }

                        let clear_roi_btn = egui::Button::new(
                            RichText::new(format!(
                                "{} {}",
                                icons::CLOSE,
                                i18n::t(Key::FlyClearRoi)
                            ))
                            .size(12.5)
                            .color(if can_roi {
                                colors.fg
                            } else {
                                colors.fg_muted
                            }),
                        )
                        .min_size(vec2(btn_w, 30.0));
                        if ui.add_enabled(can_roi, clear_roi_btn).clicked() {
                            state.goto_menu = None;
                            session.send_clear_roi();
                        }

                        ui.add_space(4.0);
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
            && !area_resp.response.rect.contains(ptr_pos)
        {
            state.goto_menu = None;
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
                        if crate::widgets::shared::dialog_close_button(ui, colors).clicked() {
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
    if !settings.map_show_traffic || snapshot.telemetry.traffic.is_empty() || hide_map_chips {
        state.traffic_list_open = false;
    }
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
                        | WidgetKind::Camera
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
        let float_bg = shared::float_fill(colors.surface);
        let traffic_count = snapshot.telemetry.traffic.len();
        let show_traffic_badge = settings.map_show_traffic && traffic_count > 0;
        let worst_threat = snapshot
            .telemetry
            .traffic
            .values()
            .filter_map(|t| evaluate_traffic_proximity(&snapshot.telemetry, t))
            .map(|p| p.threat)
            .max()
            .unwrap_or(TrafficThreat::Normal);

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
                        // One pill in the standard warning-badge colors (a default button inside
                        // a solid amber frame left dark-on-dark text). Click opens the Plan page.
                        let badge = egui::Button::new(
                            RichText::new(format!(
                                "{} {}",
                                icons::WARNING,
                                i18n::t(Key::FlyDraftNotUploaded)
                            ))
                            .font(theme::font_meta())
                            .color(colors.warn),
                        )
                        .fill(colors.warn_bg)
                        .stroke(egui::Stroke::new(1.0_f32, colors.warn.gamma_multiply(0.5)))
                        .corner_radius(CornerRadius::same(255))
                        .min_size(vec2(0.0, 28.0));
                        if ui
                            .add(badge)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            *current_page = crate::pages::Page::Plan;
                        }
                    }

                    if show_traffic_badge {
                        let (fill, stroke_c, fg) = match worst_threat {
                            TrafficThreat::Danger => (
                                colors.danger_bg,
                                colors.danger.gamma_multiply(0.6),
                                colors.danger,
                            ),
                            TrafficThreat::Warn => {
                                (colors.warn_bg, colors.warn.gamma_multiply(0.6), colors.warn)
                            }
                            TrafficThreat::Normal => (float_bg, colors.border, colors.fg),
                        };
                        let badge = egui::Button::new(
                            RichText::new(format!(
                                "{} {}",
                                icons::TRAFFIC,
                                i18n::fly_traffic_badge(traffic_count)
                            ))
                            .font(theme::font_meta())
                            .color(fg),
                        )
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, stroke_c))
                        .corner_radius(CornerRadius::same(255))
                        .min_size(vec2(0.0, 28.0));
                        if ui
                            .add(badge)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            state.traffic_list_open = !state.traffic_list_open;
                        }
                    }

                    if settings.wx_enabled {
                        render_fly_wx_chip(ui, settings, wx_ui, current_page, colors);
                    }

                    let edit_btn = ui
                        .add_enabled_ui(!is_armed, |ui| {
                            shared::float_icon_button(ui, colors, icons::PENCIL)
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
                        state.traffic_list_open = false;
                    }
                });
            });

        if show_traffic_badge && state.traffic_list_open {
            render_traffic_popup(
                ui.ctx(),
                snapshot,
                map_state,
                settings,
                chip_offset + vec2(0.0, 36.0),
                chips_right_x - outcome.map_rect.min.x,
                outcome.map_rect.height(),
                &mut state.traffic_list_open,
                colors,
            );
        }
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

    // 9. Toast Notification Layer (bottom-centre of the map area, above map controls)
    shared::render_toasts(
        ui.ctx(),
        Id::new("toast_notification_layer"),
        &mut state.toasts,
        outcome.map_rect,
        colors,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_traffic_popup(
    ctx: &egui::Context,
    snapshot: &SessionSnapshot,
    map_state: &mut MapState,
    settings: &AppSettings,
    anchor_offset: egui::Vec2,
    avail_w: f32,
    map_h: f32,
    open: &mut bool,
    colors: &ThemeColors,
) {
    let mut targets: Vec<(&TrafficTarget, Option<TrafficProximity>)> = snapshot
        .telemetry
        .traffic
        .values()
        .map(|t| (t, evaluate_traffic_proximity(&snapshot.telemetry, t)))
        .collect();
    targets.sort_by(|(a, pa), (b, pb)| {
        let da = pa.map_or(f64::INFINITY, |p| p.horizontal_dist_m);
        let db = pb.map_or(f64::INFINITY, |p| p.horizontal_dist_m);
        da.total_cmp(&db).then_with(|| a.icao.cmp(&b.icao))
    });

    let popup_w = (avail_w - 12.0).clamp(220.0, 320.0);
    let max_scroll_h = (map_h - 140.0).clamp(110.0, 240.0);
    let mut close_clicked = false;
    let mut center_target: Option<(f64, f64)> = None;

    Area::new(Id::new("fly_traffic_list_area"))
        .order(Order::Middle)
        .anchor(Align2::RIGHT_TOP, anchor_offset)
        .show(ctx, |ui| {
            let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
                ui.set_width(popup_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

                ui.horizontal(|ui| {
                    ui.set_width(popup_w);
                    ui.label(
                        RichText::new(i18n::fly_traffic_list_header(targets.len()))
                            .font(theme::font_card_title())
                            .color(colors.fg),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn = egui::Button::new(
                            RichText::new(icons::CLOSE)
                                .size(13.0)
                                .color(colors.fg_muted),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(vec2(24.0, 24.0));
                        if ui
                            .add(btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(i18n::t(Key::FlyTrafficCloseTooltip))
                            .clicked()
                        {
                            close_clicked = true;
                        }
                    });
                });

                shared::hairline_divider(ui, colors);

                egui::ScrollArea::vertical()
                    .id_salt("fly_traffic_list_scroll")
                    .max_height(max_scroll_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(popup_w);
                        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);

                        for (idx, (tgt, prox)) in targets.iter().enumerate() {
                            if idx > 0 {
                                shared::hairline_divider(ui, colors);
                            }
                            let threat = prox.map(|p| p.threat).unwrap_or(TrafficThreat::Normal);
                            let dot_color = match threat {
                                TrafficThreat::Danger => colors.danger,
                                TrafficThreat::Warn => colors.warn,
                                TrafficThreat::Normal => colors.info,
                            };
                            let callsign = tgt
                                .callsign
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                                .unwrap_or_else(|| format!("{:06X}", tgt.icao));
                            let meta_line = match tgt.squawk {
                                Some(sq) => format!("{:06X} · SQ {sq:04}", tgt.icao),
                                None => format!("{:06X}", tgt.icao),
                            };
                            let dist_str = prox
                                .map(|p| {
                                    crate::widgets::map_view::format_traffic_distance(
                                        p.horizontal_dist_m,
                                    )
                                })
                                .unwrap_or_else(|| "—".to_string());
                            let alt_str = match (prox.and_then(|p| p.rel_alt_m), tgt.alt_m) {
                                (Some(rel_m), _) => crate::widgets::map_view::format_rel_alt(
                                    rel_m,
                                    settings.alt_unit,
                                ),
                                (None, Some(abs_m)) => {
                                    let (v, u) = settings.alt_unit.format(abs_m);
                                    format!("{v} {u}")
                                }
                                (None, None) => "—".to_string(),
                            };
                            let speed_str = tgt
                                .hor_speed_m_s
                                .map(|s| {
                                    let (v, u) = settings.speed_unit.format(s);
                                    format!("{v} {u}")
                                })
                                .unwrap_or_else(|| "—".to_string());

                            let row_resp = ui
                                .allocate_ui_with_layout(
                                    vec2(popup_w, 36.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                        let (dot_r, _) = ui.allocate_exact_size(
                                            vec2(8.0, 20.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dot_r.center(), 4.0, dot_color);

                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                                            ui.label(
                                                RichText::new(&callsign)
                                                    .font(theme::font_body_semibold())
                                                    .color(colors.fg),
                                            );
                                            ui.label(
                                                RichText::new(&meta_line)
                                                    .font(egui::FontId::new(11.0, theme::mono()))
                                                    .color(colors.fg_muted),
                                            );
                                        });

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{dist_str} · {alt_str}"
                                                                ))
                                                                .font(egui::FontId::new(
                                                                    12.0,
                                                                    theme::mono(),
                                                                ))
                                                                .color(
                                                                    if threat
                                                                        == TrafficThreat::Normal
                                                                    {
                                                                        colors.fg
                                                                    } else {
                                                                        dot_color
                                                                    },
                                                                ),
                                                            );
                                                        },
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(&speed_str)
                                                                    .font(egui::FontId::new(
                                                                        11.0,
                                                                        theme::mono(),
                                                                    ))
                                                                    .color(colors.fg_muted),
                                                            );
                                                        },
                                                    );
                                                });
                                            },
                                        );
                                    },
                                )
                                .response;

                            let row_click = ui.interact(
                                row_resp.rect,
                                ui.make_persistent_id(("fly_traffic_row", tgt.icao)),
                                egui::Sense::click(),
                            );
                            if row_click
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(i18n::t(Key::FlyTrafficCenterTooltip))
                                .clicked()
                            {
                                center_target = Some((tgt.lat, tgt.lon));
                            }
                        }
                    });
            });
            shared::paint_overlay_top_highlight(
                ui.painter(),
                card_resp.response.rect,
                10.0,
                colors,
            );
        });

    if close_clicked {
        *open = false;
    }
    if let Some((lat, lon)) = center_target {
        let pos = lat_lon(lat, lon);
        map_state.following_vehicle = false;
        map_state.center_pos = pos;
        map_state.map_memory.center_at(pos);
    }
}

fn render_fly_wx_chip(
    ui: &mut Ui,
    settings: &AppSettings,
    wx_ui: &mut shared::WxUiState,
    current_page: &mut crate::pages::Page,
    colors: &ThemeColors,
) {
    let float_bg = shared::float_fill(colors.surface);
    let has_fix = wx_ui.has_fix();
    if !has_fix || wx_ui.offline {
        let tip = if !has_fix {
            i18n::t(Key::WxWaitingVehicleFix)
        } else {
            i18n::t(Key::WxNoInternet)
        };
        let label = format!("{} —", egui_phosphor::regular::CLOUD_SUN);
        let btn = egui::Button::new(
            RichText::new(label)
                .font(theme::font_meta())
                .color(colors.fg_muted.gamma_multiply(0.6)),
        )
        .fill(float_bg)
        .stroke(Stroke::new(1.0_f32, colors.border.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(255))
        .min_size(vec2(0.0, 28.0));
        ui.add_enabled(false, btn).on_disabled_hover_text(tip);
        return;
    }

    let assess_opt = wx_ui.current_assessment(settings);
    let Some((hour, kp_opt, sats_opt, assessment)) = assess_opt else {
        let label = format!(
            "{} {}",
            egui_phosphor::regular::CLOUD_SUN,
            i18n::t(Key::WxRefreshing)
        );
        let btn = egui::Button::new(
            RichText::new(label)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        )
        .fill(float_bg)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(255))
        .min_size(vec2(0.0, 28.0));
        if ui
            .add(btn)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            *current_page = crate::pages::Page::Weather;
        }
        return;
    };

    let (dot_col, _bg_col, _) = crate::pages::weather::verdict_colors(assessment.level, colors);
    let wind_ms = match assessment.wind_alt_used_m {
        Some(120) => hour.wind_120m_ms.or(hour.wind_10m_ms),
        Some(80) => hour.wind_80m_ms.or(hour.wind_10m_ms),
        _ => hour.wind_10m_ms,
    };
    let (wv, wu) = settings.wind_unit.format_opt(wind_ms);
    let wind_str = if wv == "—" {
        "—".to_string()
    } else {
        format!("{wv} {wu}")
    };
    let kp_str = match kp_opt {
        Some(k) => format!("Kp {k:.1}"),
        None => "Kp —".to_string(),
    };
    let sats_str = match sats_opt {
        Some(c) => format!("{} sat", c.total),
        None => "— sat".to_string(),
    };
    let text = format!("{wind_str} · {kp_str} · {sats_str}");

    let galley = ui
        .painter()
        .layout_no_wrap(text, theme::font_meta(), colors.fg);
    let pad_x = 10.0_f32;
    let dot_d = 7.0_f32;
    let gap = 6.0_f32;
    let total_w = pad_x * 2.0 + dot_d + gap + galley.size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, 28.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() {
            colors.surface_hover
        } else {
            float_bg
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(255),
            fill,
            Stroke::new(1.0_f32, dot_col.gamma_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
        let dot_center = Pos2::new(rect.min.x + pad_x + dot_d * 0.5, rect.center().y);
        ui.painter().circle_filled(dot_center, dot_d * 0.5, dot_col);
        let text_pos = Pos2::new(
            rect.min.x + pad_x + dot_d + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, colors.fg);
    }

    let reason_strs: Vec<String> = assessment
        .reasons
        .iter()
        .map(|r| {
            i18n::wx_reason_text(
                r,
                settings.wind_unit,
                settings.temp_unit,
                assessment.wind_alt_used_m,
            )
        })
        .collect();
    let tip = i18n::wx_fly_chip_tooltip(
        crate::pages::weather::verdict_label(assessment.level),
        &reason_strs,
    );
    if resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
    {
        *current_page = crate::pages::Page::Weather;
    }
}
