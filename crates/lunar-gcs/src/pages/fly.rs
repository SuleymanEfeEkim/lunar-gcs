//! Uçuş (Fly) page: full-screen map, floating tools strip, instrument panel, modals, and toasts.

use std::time::Instant;

use egui::{
    Align2, Area, Color32, CornerRadius, FontId, Frame, Id, Margin, Order, Pos2, Rect, RichText,
    Stroke, Ui, vec2,
};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::{AppSettings, FlyLayoutProfile};

use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::video::{VideoStatus, VideoView};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::fly_tools::{FlyToolAction, render_vehicle_card};
use crate::widgets::instrument_panel::render_avionics_column;
use crate::widgets::map_view::{MapState, render_map};
use crate::widgets::messages_window::{MessagesWindowState, render_messages_window};
use crate::widgets::mode_menu::render_mode_menu_popup;
use crate::widgets::shared::{self, non_neg, non_neg_vec2};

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
                    "Görevi Başlat",
                    format!(
                        "Araçta kayıtlı {vehicle_count} noktalı görev başlatılır. Araç otonom olarak rotayı takip edecek."
                    ),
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
                state.add_toast(false, "Kabul edildi");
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
                        "Aracı Arm Et",
                        "Motorlar dönmeye başlayacak ve araç uçuşa hazır hale gelecek.",
                        true,
                    );
                    state.confirm_dialog.propeller_warning = true;
                    state.confirm_dialog.rejection_reasons = reasons_part;
                }
            }
        }
    }

    // 2. Content split: Map card (left, flexible) + Right avionics column (272, or 240 when window < 1200 px), 8 px gap
    let window_w = ui.ctx().content_rect().width();
    let right_col_w = if window_w < 1200.0 { 240.0 } else { 272.0 };
    let col_gap = 8.0_f32;
    let avail_w = non_neg(ui.available_width());
    let avail_h = non_neg(ui.available_height());
    let map_card_w = non_neg(avail_w - right_col_w - col_gap);

    let pip_size = if map_card_w < 640.0 {
        vec2(240.0, 135.0)
    } else {
        vec2(280.0, 158.0)
    };
    map_state.pip_reserved_height = if video_enabled { pip_size.y + 8.0 } else { 0.0 };

    let mut map_inner_rect = Rect::ZERO;
    ui.horizontal(|ui| {
        ui.set_height(avail_h);
        ui.spacing_mut().item_spacing = vec2(col_gap, 0.0);

        // Left: Map card (`card_frame` with 6 px inner margin, map clipped to radius-10 rect)
        ui.allocate_ui_with_layout(
            vec2(map_card_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(map_card_w);
                ui.set_height(avail_h);
                shared::card_frame(colors)
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        let inner_w = non_neg(ui.available_width());
                        let inner_h = non_neg(ui.available_height());
                        ui.set_width(inner_w);
                        ui.set_height(inner_h);
                        map_inner_rect = ui.available_rect_before_wrap();
                        ui.set_clip_rect(map_inner_rect);

                        if video_enabled && state.video_swapped {
                            render_fullscreen_video(ui, video_view, colors);
                        } else {
                            render_map(ui, map_state, snapshot, colors);
                        }

                        paint_rounded_corner_mask(
                            ui.painter(),
                            map_inner_rect,
                            10.0,
                            colors.surface,
                        );
                        ui.painter().rect_stroke(
                            map_inner_rect,
                            CornerRadius::same(10),
                            Stroke::new(1.0_f32, colors.border),
                            egui::StrokeKind::Inside,
                        );
                    });
            },
        );

        // Right: Avionics column (scrolls vertically if it doesn't fit)
        ui.allocate_ui_with_layout(
            vec2(right_col_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(right_col_w);
                ui.set_height(avail_h);
                render_avionics_column(
                    ui,
                    snapshot,
                    armed_since,
                    settings,
                    &mut state.show_messages_window,
                    colors,
                );
            },
        );
    });

    // 2.5. Render PiP window bottom-right of the map when video is enabled
    if video_enabled {
        if state.video_swapped {
            render_map_pip(
                ui.ctx(),
                state,
                map_state,
                snapshot,
                map_inner_rect,
                pip_size,
                colors,
            );
        } else {
            render_video_pip(
                ui.ctx(),
                state,
                video_view,
                map_inner_rect,
                pip_size,
                colors,
            );
        }
    }

    // 3. Check for map secondary click (right-click) for "Buraya git"
    if let Some((click_pos, lat, lon)) = map_state.pending_goto_click.take()
        && snapshot.status == SessionStatus::Connected
    {
        let alt_current = snapshot.telemetry.alt_rel_m.unwrap_or(10.0);
        let default_alt = alt_current.clamp(1.0, 120.0).round();
        state.goto_menu = Some((click_pos, lat, lon, default_alt));
    }

    let is_busy = state.active_command.is_some();

    // 4. Floating Vehicle Card top-left of the map (12 px inset, width 240)
    Area::new(Id::new("fly_vehicle_card_area"))
        .order(Order::Foreground)
        .fixed_pos(map_inner_rect.min + vec2(12.0, 12.0))
        .show(ui.ctx(), |ui| {
            // Leave room for the bottom-left map controls on short windows.
            let card_max_h = (map_inner_rect.height() - 72.0).max(120.0);
            let card_action = egui::ScrollArea::vertical()
                .id_salt("fly_vehicle_card_scroll")
                .max_height(card_max_h)
                .show(ui, |ui| {
                    render_vehicle_card(
                        ui,
                        snapshot,
                        settings,
                        is_busy,
                        &mut state.vehicle_card_collapsed,
                        colors,
                    )
                })
                .inner;
            if let Some(tool_action) = card_action {
                match tool_action {
                    FlyToolAction::Arm => {
                        let blockers = session.arm_blockers().unwrap_or_default();
                        state.confirm_dialog.open(
                            "arm",
                            "Aracı Arm Et",
                            "Motorlar dönmeye başlayacak ve araç uçuşa hazır hale gelecek.",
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
                                "Uçuş Sırasında Disarm",
                                "DİKKAT: Araç havadayken motorlar durdurulacak! Araç düşebilir.",
                                true,
                            );
                        } else {
                            state.confirm_dialog.open(
                                "disarm",
                                "Disarm",
                                "Motorlar durdurulacak.",
                                false,
                            );
                        }
                    }
                    FlyToolAction::Takeoff => {
                        state.confirm_dialog.open(
                            "takeoff",
                            "Kalkış Yap",
                            "Araç hedeflenen irtifaya tırmanacak ve Loiter/Guided modunda bekleyecek.",
                            true,
                        );
                        state.confirm_dialog.has_altitude = true;
                        state.confirm_dialog.altitude = 10.0;
                    }
                    FlyToolAction::Land => {
                        state.confirm_dialog.open(
                            "land",
                            "İniş",
                            "Araç bulunduğu noktaya iniş yapacak.",
                            false,
                        );
                    }
                    FlyToolAction::Rtl => {
                        state.confirm_dialog.open(
                            "rtl",
                            "RTL (Eve Dönüş)",
                            "Araç kalkış noktasına (Home) dönecek ve iniş yapacak.",
                            false,
                        );
                    }
                    FlyToolAction::StartMission => {
                        use lunar_app::SessionStatus;
                        let draft_items = snapshot.mission_draft.items.clone();
                        if let Some(mc) = session.mission_client_for_start() {
                            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                            state.guard_rx = Some(rx);
                            state.active_command = Some("Görev Kontrolü".to_string());
                            state.add_toast(false, "Araçtaki görev kontrol ediliyor…");

                            if let Some(handle) = session.runtime_handle() {
                                handle.spawn(async move {
                                    let outcome = match lunar_app::start_mission_guard(&mc, &draft_items).await {
                                        Ok((lunar_app::StartMissionGuard::Ready { vehicle_count }, items)) => {
                                            MissionGuardOutcome::Ready { vehicle_count, items }
                                        }
                                        Ok((lunar_app::StartMissionGuard::Different { draft_count, vehicle_count }, items)) => {
                                            MissionGuardOutcome::Different { draft_count, vehicle_count, items }
                                        }
                                        Err(e) => MissionGuardOutcome::Refused(e),
                                    };
                                    let _ = tx.send(outcome);
                                });
                            }
                        } else if session.snapshot().status == SessionStatus::Connected {
                            state.add_toast(true, "Bu işlem için yetkiniz yok");
                        } else {
                            state.add_toast(true, "Bağlı araç yok");
                        }
                    }
                    FlyToolAction::Pause => {
                        state.confirm_dialog.open(
                            "pause",
                            "Aracı Duraklat (BRAKE)",
                            "Araç olduğu yerde duracak ve pozisyonunu koruyacak (BRAKE modu).",
                            false,
                        );
                    }
                    FlyToolAction::OpenModeMenu { btn_rect } => {
                        state.mode_menu_open = true;
                        state.mode_menu_btn_rect = btn_rect;
                    }
                }
            }
        });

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
            state.active_command = Some("Mod".to_string());
            session.send_set_mode(new_mode);
        }
    }

    // 6. Right-click "Buraya git" Context Menu
    if let Some((pos, lat, lon, default_alt)) = state.goto_menu {
        let is_guided = snapshot.telemetry.custom_mode == Some(4)
            || snapshot.telemetry.mode_name == Some("GUIDED");

        Area::new(Id::new("goto_context_menu_area"))
            .order(Order::Foreground)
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
                                RichText::new(
                                    "Buraya git için araç GUIDED modunda ve havada olmalı (Kalkış: GUIDED -> Arm -> Kalkış).",
                                )
                                .size(12.0)
                                .color(colors.warn),
                            );
                            ui.add_space(4.0);
                        }

                        let btn_label = format!("Buraya git (irtifa {default_alt:.0} m)");
                        let btn = egui::Button::new(
                            RichText::new(&btn_label)
                                .size(13.0)
                                .strong()
                                .color(if is_guided { colors.info } else { colors.fg_muted }),
                        )
                        .min_size(vec2(non_neg(ui.available_width()), 36.0));

                        if ui.add_enabled(is_guided, btn).clicked() {
                            state.goto_menu = None;
                            state.pending_goto_target = Some((lat, lon));
                            state.confirm_dialog.open(
                                "goto",
                                "Buraya Git",
                                format!(
                                    "Araç belirlenen konuma gidecek: Enlem {lat:.6}, Boylam {lon:.6}, İrtifa {default_alt:.0} m"
                                ),
                                true,
                            );
                            state.confirm_dialog.has_altitude = true;
                            state.confirm_dialog.altitude = default_alt;
                        }

                        if ui.button(RichText::new("İptal").size(12.0).color(colors.fg_muted)).clicked() {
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

    // 7. Modal Confirmation Dialog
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

        egui::Window::new("Araçtaki görev farklı")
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
                        RichText::new("Araçtaki görev farklı")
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
                    RichText::new(
                        "Araçtaki görev ile plan sayfasındaki taslağınız birbirinden farklı:",
                    )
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
                            ui.label(RichText::new("Araçta:").size(13.0).color(colors.fg_muted));
                            ui.label(
                                RichText::new(format!("{} nokta", state.diff_dialog_counts.1))
                                    .size(13.0)
                                    .strong()
                                    .color(colors.fg),
                            );
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Taslakta:").size(13.0).color(colors.fg_muted));
                            ui.label(
                                RichText::new(format!("{} nokta", state.diff_dialog_counts.0))
                                    .size(13.0)
                                    .strong()
                                    .color(colors.warn),
                            );
                        });
                    });

                ui.add_space(8.0);
                ui.label(
                    RichText::new("Hangi görevi başlatmak istersiniz?")
                        .size(13.0)
                        .color(colors.fg),
                );

                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                    // 1. Taslağı yükle ve başlat
                    let btn_upload_start = egui::Button::new(
                        RichText::new("Taslağı yükle ve başlat")
                            .size(14.0)
                            .strong()
                            .color(colors.fg_on_solid),
                    )
                    .fill(colors.info)
                    .min_size(vec2(non_neg(ui.available_width()), 38.0));

                    if ui.add(btn_upload_start).clicked() {
                        state.diff_dialog_open = false;
                        state.active_command = Some("Görev Başlat".to_string());
                        session.upload_and_start_mission();
                    }

                    // 2. Araçtakini başlat
                    let btn_start_vehicle = egui::Button::new(
                        RichText::new("Araçtakini başlat")
                            .size(14.0)
                            .strong()
                            .color(colors.info),
                    )
                    .fill(colors.surface2)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .min_size(vec2(non_neg(ui.available_width()), 38.0));

                    if ui.add(btn_start_vehicle).clicked() {
                        state.diff_dialog_open = false;
                        state.active_command = Some("Görev Başlat".to_string());
                        session.send_start_mission();
                    }

                    // 3. İptal
                    let btn_cancel =
                        egui::Button::new(RichText::new("İptal").size(13.0).color(colors.fg_muted))
                            .fill(Color32::TRANSPARENT)
                            .min_size(vec2(non_neg(ui.available_width()), 32.0));

                    if ui.add(btn_cancel).clicked() {
                        state.diff_dialog_open = false;
                    }
                });
            });
    }

    // 7.6. Floating Chips on map (top-right of map card): Mission Truth & Unuploaded Draft status
    let is_draft_different = !snapshot.mission_draft.items.is_empty()
        && !lunar_app::missions_equal(
            Some(&snapshot.mission_draft.items),
            snapshot.mission_on_vehicle.as_deref(),
        );

    let screen_rect = ui.ctx().content_rect();
    if snapshot.mission_on_vehicle.is_none() || is_draft_different {
        let chip_offset = vec2(
            (map_inner_rect.max.x - 12.0) - screen_rect.max.x,
            (map_inner_rect.min.y + 12.0) - screen_rect.min.y,
        );
        let float_bg = Color32::from_rgba_unmultiplied(
            colors.surface.r(),
            colors.surface.g(),
            colors.surface.b(),
            240,
        );
        Area::new(Id::new("fly_map_mission_chips_area"))
            .order(Order::Foreground)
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
                                    RichText::new("Araçtaki görev bilinmiyor")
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
                                            "{} Plan taslağı araca yüklenmedi",
                                            icons::WARNING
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
                });
            });
    }

    // 8.5. Profile-specific overlays (inside map card, never overlapping vehicle card or right column)
    let chips_offset_y = if snapshot.mission_on_vehicle.is_none() || is_draft_different {
        44.0
    } else {
        12.0
    };
    match settings.fly_layout {
        FlyLayoutProfile::Default => {}
        FlyLayoutProfile::Teknofest => {
            render_teknofest_block(
                ui.ctx(),
                snapshot,
                settings,
                map_inner_rect,
                chips_offset_y,
                colors,
            );
        }
        FlyLayoutProfile::TestFlight => {
            render_test_flight_blocks(
                ui.ctx(),
                state,
                snapshot,
                map_inner_rect,
                chips_offset_y,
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

fn render_teknofest_block(
    ctx: &egui::Context,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    map_inner_rect: Rect,
    top_offset: f32,
    colors: &ThemeColors,
) {
    let screen_rect = ctx.content_rect();
    let offset = vec2(
        (map_inner_rect.max.x - 12.0) - screen_rect.max.x,
        (map_inner_rect.min.y + top_offset) - screen_rect.min.y,
    );
    Area::new(Id::new("teknofest_mission_block"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_TOP, offset)
        .show(ctx, |ui| {
            shared::float_card_frame(colors)
                .corner_radius(CornerRadius::same(10))
                .show(ui, |ui| {
                    ui.set_width(260.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Teknofest görevi")
                                    .size(12.0)
                                    .strong()
                                    .color(colors.info),
                            );
                        });
                        ui.add_space(4.0);

                        let total_wp = snapshot
                            .mission_on_vehicle
                            .as_ref()
                            .map(|m| m.len())
                            .unwrap_or(0);
                        let current_wp = snapshot.mission_current_seq.unwrap_or(0);
                        let dist_m: Option<f32> = match (
                            snapshot.telemetry.lat,
                            snapshot.telemetry.lon,
                            snapshot.mission_on_vehicle.as_ref(),
                            snapshot.mission_current_seq,
                        ) {
                            (Some(v_lat), Some(v_lon), Some(items), Some(seq)) => {
                                items.get(seq as usize).and_then(|item| {
                                    let i_lat = item.lat();
                                    let i_lon = item.lon();
                                    if i_lat != 0.0 || i_lon != 0.0 {
                                        let dlat = (i_lat - v_lat).to_radians();
                                        let dlon = (i_lon - v_lon).to_radians();
                                        let lat1 = v_lat.to_radians();
                                        let lat2 = i_lat.to_radians();
                                        let a = (dlat / 2.0).sin().powi(2)
                                            + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
                                        let c = 2.0_f64 * a.sqrt().atan2((1.0_f64 - a).sqrt());
                                        Some((6_371_000.0_f64 * c) as f32)
                                    } else {
                                        None
                                    }
                                })
                            }
                            _ => None,
                        };

                        if total_wp > 0 {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Hedef Nokta:")
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(format!("WP {current_wp} / {total_wp}"))
                                        .size(13.0)
                                        .strong()
                                        .color(colors.info),
                                );
                            });

                            let dist_str = dist_m
                                .map(|d| {
                                    let (val, unit) = settings.alt_unit.format(d);
                                    format!("{val} {unit}")
                                })
                                .unwrap_or_else(|| "—".to_string());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Kalan Mesafe:")
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(dist_str).size(13.0).strong().color(colors.fg),
                                );
                            });

                            let pct = (current_wp as f32 / total_wp as f32).clamp(0.0, 1.0);
                            ui.add(egui::ProgressBar::new(pct).show_percentage());
                        } else {
                            ui.label(
                                RichText::new("Araçta yüklü görev bulunmuyor")
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            );
                        }
                    });
                });
        });
}

fn render_test_flight_blocks(
    ctx: &egui::Context,
    state: &mut FlyPageState,
    snapshot: &SessionSnapshot,
    map_inner_rect: Rect,
    top_offset: f32,
    colors: &ThemeColors,
) {
    let screen_rect = ctx.content_rect();
    let rt_offset = vec2(
        (map_inner_rect.max.x - 12.0) - screen_rect.max.x,
        (map_inner_rect.min.y + top_offset) - screen_rect.min.y,
    );
    // 1. Top-right of map card: detailed telemetry & link stats
    Area::new(Id::new("test_flight_telemetry_column"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_TOP, rt_offset)
        .show(ctx, |ui| {
            shared::float_card_frame(colors)
                .corner_radius(CornerRadius::same(10))
                .show(ui, |ui| {
                    ui.set_width(280.0);
                    ui.set_max_height(220.0);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Test uçuşu telemetrisi")
                                    .size(12.0)
                                    .strong()
                                    .color(colors.info),
                            );
                            ui.separator();

                            // EKF
                            ui.label(
                                RichText::new("EKF & Titreşim")
                                    .size(12.0)
                                    .strong()
                                    .color(colors.fg_muted),
                            );
                            let ekf_flags = snapshot.telemetry.ekf_flags.unwrap_or(0);
                            let ekf_ok = (ekf_flags & 0x01) != 0;
                            let ekf_color = if ekf_ok { colors.ok } else { colors.warn };
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(if ekf_ok {
                                        "EKF Normal"
                                    } else {
                                        "EKF Uyarısı"
                                    })
                                    .size(12.0)
                                    .color(ekf_color),
                                );
                                if let Some(var) = snapshot.telemetry.ekf_variance_max {
                                    ui.label(
                                        RichText::new(format!("Varyans: {var:.2}"))
                                            .size(12.0)
                                            .color(colors.fg_muted),
                                    );
                                }
                            });

                            ui.separator();
                            // GPS
                            ui.label(
                                RichText::new("GPS Durumu")
                                    .size(12.0)
                                    .strong()
                                    .color(colors.fg_muted),
                            );
                            let fix = snapshot.telemetry.gps_fix.as_deref().unwrap_or("—");
                            let sats = snapshot
                                .telemetry
                                .satellites
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| "—".to_string());
                            let hdop_str = snapshot
                                .telemetry
                                .hdop
                                .map(|h| format!(" · HDOP: {h:.2}"))
                                .unwrap_or_default();
                            ui.label(
                                RichText::new(format!("Fix: {fix} · Uydu: {sats}{hdop_str}"))
                                    .size(12.0)
                                    .color(colors.fg),
                            );

                            ui.separator();
                            // Link
                            ui.label(
                                RichText::new("Bağlantı İstatistikleri")
                                    .size(12.0)
                                    .strong()
                                    .color(colors.fg_muted),
                            );
                            if let Some(stats) = &snapshot.link_stats {
                                let loss_pct = stats.loss_percent;
                                let loss_color = if loss_pct > 10.0 {
                                    colors.danger
                                } else if loss_pct > 2.0 {
                                    colors.warn
                                } else {
                                    colors.ok
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("Kayıp: {loss_pct:.1}%"))
                                            .size(12.0)
                                            .color(loss_color),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "TX: {} · RX: {}",
                                            stats.tx_packets, stats.rx_packets
                                        ))
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                    );
                                });
                            } else {
                                ui.label(
                                    RichText::new("Veri yok").size(12.0).color(colors.fg_muted),
                                );
                            }

                            ui.separator();
                            // Batarya
                            ui.label(
                                RichText::new("Güç")
                                    .size(12.0)
                                    .strong()
                                    .color(colors.fg_muted),
                            );
                            let volt = snapshot
                                .telemetry
                                .battery_voltage_v
                                .map(|v| format!("{v:.2} V"))
                                .unwrap_or_else(|| "—".to_string());
                            let curr = snapshot
                                .telemetry
                                .battery_current_a
                                .map(|a| format!("{a:.1} A"))
                                .unwrap_or_else(|| "—".to_string());
                            let rem = snapshot
                                .telemetry
                                .battery_remaining_pct
                                .map(|r| format!("{r}%"))
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                RichText::new(format!("{volt} · {curr} · {rem}"))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                        });
                    });
                });
        });

    // 2. Bottom event log panel inside map card (above bottom-left map controls)
    let log_width = (map_inner_rect.width() - 24.0).clamp(240.0, 440.0);
    let lb_offset = vec2(
        (map_inner_rect.min.x + 12.0) - screen_rect.min.x,
        (map_inner_rect.max.y - 52.0) - screen_rect.max.y,
    );

    Area::new(Id::new("test_flight_event_log_panel"))
        .order(Order::Foreground)
        .anchor(Align2::LEFT_BOTTOM, lb_offset)
        .show(ctx, |ui| {
            shared::float_card_frame(colors)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(non_neg(log_width));
                    ui.set_height(140.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Olay Kaydı")
                                    .size(12.0)
                                    .strong()
                                    .color(colors.fg),
                            );
                            ui.add_space(8.0);

                            // Filter chips
                            let chips = [
                                (EventLogFilter::All, "Hepsi"),
                                (EventLogFilter::Critical, "Kritik"),
                                (EventLogFilter::Warning, "Uyarı"),
                                (EventLogFilter::Info, "Bilgi"),
                            ];
                            for (flt, label) in chips {
                                let is_active = state.event_log_filter == flt;
                                if ui.selectable_label(is_active, label).clicked() {
                                    state.event_log_filter = flt;
                                }
                            }
                        });
                        ui.separator();

                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                let filtered_events =
                                    snapshot.events.iter().filter(|e| {
                                        match state.event_log_filter {
                                            EventLogFilter::All => true,
                                            EventLogFilter::Critical => matches!(
                                                e.severity,
                                                lunar_app::session::EventSeverity::Emergency
                                                    | lunar_app::session::EventSeverity::Alert
                                                    | lunar_app::session::EventSeverity::Critical
                                            ),
                                            EventLogFilter::Warning => matches!(
                                                e.severity,
                                                lunar_app::session::EventSeverity::Error
                                                    | lunar_app::session::EventSeverity::Warning
                                            ),
                                            EventLogFilter::Info => matches!(
                                                e.severity,
                                                lunar_app::session::EventSeverity::Notice
                                                    | lunar_app::session::EventSeverity::Info
                                                    | lunar_app::session::EventSeverity::Debug
                                            ),
                                        }
                                    });

                                let mut count = 0;
                                for ev in filtered_events {
                                    count += 1;
                                    let col = match ev.severity {
                                        lunar_app::session::EventSeverity::Emergency
                                        | lunar_app::session::EventSeverity::Alert
                                        | lunar_app::session::EventSeverity::Critical => {
                                            colors.danger
                                        }
                                        lunar_app::session::EventSeverity::Error
                                        | lunar_app::session::EventSeverity::Warning => colors.warn,
                                        _ => colors.fg,
                                    };
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{:?}", ev.severity))
                                                .size(10.0)
                                                .color(col),
                                        );
                                        ui.label(
                                            RichText::new(&ev.text).size(11.0).color(colors.fg),
                                        );
                                    });
                                }
                                if count == 0 {
                                    ui.label(
                                        RichText::new("Kayıt yok")
                                            .size(11.0)
                                            .color(colors.fg_muted),
                                    );
                                }
                            });
                    });
                });
        });
}

fn render_fullscreen_video(ui: &mut Ui, video_view: &mut VideoView, colors: &ThemeColors) {
    let (rect, _) = ui.allocate_exact_size(non_neg_vec2(ui.available_size()), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, colors.bg);

    let status = video_view.status();
    let texture_opt = video_view.latest(ui.ctx());

    if let (VideoStatus::Live { fps, width, height }, Some(texture)) = (&status, texture_opt) {
        let video_aspect = if *height > 0 {
            *width as f32 / *height as f32
        } else {
            16.0 / 9.0
        };
        let avail_w = rect.width();
        let avail_h = rect.height();
        let avail_aspect = if avail_h > 0.0 {
            avail_w / avail_h
        } else {
            1.0
        };
        let (draw_w, draw_h) = if video_aspect > avail_aspect {
            (
                avail_w,
                if video_aspect > 0.0 {
                    avail_w / video_aspect
                } else {
                    avail_h
                },
            )
        } else {
            (avail_h * video_aspect, avail_h)
        };
        let offset_x = (avail_w - draw_w) / 2.0;
        let offset_y = (avail_h - draw_h) / 2.0;
        let draw_rect =
            Rect::from_min_size(rect.min + vec2(offset_x, offset_y), vec2(draw_w, draw_h));
        ui.painter().image(
            texture.id(),
            draw_rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );

        let label_text = format!("{fps:.0} fps · {width}x{height}");
        let label_pos = Pos2::new(rect.min.x + 80.0, rect.max.y - 32.0);
        ui.painter().rect_filled(
            Rect::from_min_size(label_pos - vec2(4.0, 2.0), vec2(120.0, 20.0)),
            CornerRadius::same(2),
            Color32::from_black_alpha(160),
        );
        ui.painter().text(
            label_pos,
            Align2::LEFT_TOP,
            label_text,
            FontId::proportional(12.0),
            Color32::WHITE,
        );
    } else {
        let msg = match &status {
            VideoStatus::Waiting => "Video bekleniyor…",
            VideoStatus::Stalled => "Video durdu",
            VideoStatus::Error(e) => &format!("Video hatası: {e}"),
            _ => "Video kapalı",
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(14.0),
            colors.fg_muted,
        );
    }
}

fn render_video_pip(
    ctx: &egui::Context,
    state: &mut FlyPageState,
    video_view: &mut VideoView,
    map_inner_rect: Rect,
    pip_size: egui::Vec2,
    colors: &ThemeColors,
) {
    let screen_rect = ctx.content_rect();
    let br_offset = vec2(
        (map_inner_rect.max.x - 12.0) - screen_rect.max.x,
        (map_inner_rect.max.y - 12.0) - screen_rect.max.y,
    );
    Area::new(Id::new("fly_video_pip_area"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, br_offset)
        .show(ctx, |ui| {
            let shadow_alpha = if colors.bg.r() < 128 { 40 } else { 18 };
            Frame::NONE
                .fill(colors.bg)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(4))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(shadow_alpha),
                })
                .show(ui, |ui| {
                    let inner_size = pip_size - vec2(8.0, 8.0);
                    let (rect, response) = ui.allocate_exact_size(inner_size, egui::Sense::click());
                    if response.clicked() {
                        state.video_swapped = true;
                    }

                    let status = video_view.status();
                    let texture_opt = video_view.latest(ctx);

                    if let (VideoStatus::Live { fps, width, height }, Some(texture)) =
                        (&status, texture_opt)
                    {
                        let video_aspect = if *height > 0 {
                            *width as f32 / *height as f32
                        } else {
                            16.0 / 9.0
                        };
                        let box_aspect = inner_size.x / inner_size.y.max(1.0);
                        let (draw_w, draw_h) = if video_aspect > box_aspect {
                            (inner_size.x, inner_size.x / video_aspect)
                        } else {
                            (inner_size.y * video_aspect, inner_size.y)
                        };
                        let offset_x = (inner_size.x - draw_w) / 2.0;
                        let offset_y = (inner_size.y - draw_h) / 2.0;
                        let draw_rect = Rect::from_min_size(
                            rect.min + vec2(offset_x, offset_y),
                            vec2(draw_w, draw_h),
                        );
                        ui.painter().image(
                            texture.id(),
                            draw_rect,
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );

                        let label_text = format!("{fps:.0} fps · {width}x{height}");
                        let label_pos = Pos2::new(rect.min.x + 8.0, rect.max.y - 20.0);
                        ui.painter().rect_filled(
                            Rect::from_min_size(label_pos - vec2(3.0, 2.0), vec2(120.0, 16.0)),
                            CornerRadius::same(6),
                            Color32::from_black_alpha(180),
                        );
                        ui.painter().text(
                            label_pos,
                            Align2::LEFT_TOP,
                            label_text,
                            FontId::new(11.0, crate::theme::mono()),
                            Color32::WHITE,
                        );
                    } else {
                        let msg = match &status {
                            VideoStatus::Waiting => "Video bekleniyor…",
                            VideoStatus::Stalled => "Video durdu",
                            VideoStatus::Error(e) => &format!("Video hatası: {e}"),
                            _ => "Video kapalı",
                        };
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            msg,
                            FontId::proportional(12.0),
                            colors.fg_muted,
                        );
                    }

                    // Button to toggle "büyüt"
                    let btn_rect = Rect::from_min_size(
                        Pos2::new(rect.max.x - 66.0, rect.min.y + 6.0),
                        vec2(60.0, 22.0),
                    );
                    let btn = egui::Button::new(
                        RichText::new("Büyüt")
                            .size(11.0)
                            .strong()
                            .color(colors.fg_on_solid),
                    )
                    .fill(Color32::from_black_alpha(180))
                    .corner_radius(CornerRadius::same(6));
                    if ui.put(btn_rect, btn).clicked() {
                        state.video_swapped = true;
                    }
                });
        });
}

fn render_map_pip(
    ctx: &egui::Context,
    state: &mut FlyPageState,
    map_state: &mut MapState,
    snapshot: &SessionSnapshot,
    map_inner_rect: Rect,
    pip_size: egui::Vec2,
    colors: &ThemeColors,
) {
    let screen_rect = ctx.content_rect();
    let br_offset = vec2(
        (map_inner_rect.max.x - 12.0) - screen_rect.max.x,
        (map_inner_rect.max.y - 12.0) - screen_rect.max.y,
    );
    Area::new(Id::new("fly_map_pip_area"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, br_offset)
        .show(ctx, |ui| {
            let shadow_alpha = if colors.bg.r() < 128 { 40 } else { 18 };
            Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(4))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(shadow_alpha),
                })
                .show(ui, |ui| {
                    let inner_size = pip_size - vec2(8.0, 8.0);
                    ui.set_min_size(inner_size);
                    ui.set_max_size(inner_size);
                    let initial_min = ui.max_rect().min;
                    render_map(ui, map_state, snapshot, colors);

                    // Button to toggle "küçült"
                    let btn_rect = Rect::from_min_size(
                        Pos2::new(initial_min.x + inner_size.x - 66.0, initial_min.y + 6.0),
                        vec2(60.0, 22.0),
                    );
                    let btn = egui::Button::new(
                        RichText::new("Küçült")
                            .size(11.0)
                            .strong()
                            .color(colors.fg_on_solid),
                    )
                    .fill(Color32::from_black_alpha(180))
                    .corner_radius(CornerRadius::same(6));
                    if ui.put(btn_rect, btn).clicked() {
                        state.video_swapped = false;
                    }
                });
        });
}

fn paint_rounded_corner_mask(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    mask_color: Color32,
) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    if r <= 0.5 {
        return;
    }

    const STEPS: usize = 8;
    let corners = [
        (
            rect.left_top(),
            rect.left_top() + vec2(r, r),
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
        (
            rect.right_top(),
            rect.right_top() + vec2(-r, r),
            1.5 * std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
        ),
        (
            rect.right_bottom(),
            rect.right_bottom() + vec2(-r, -r),
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            rect.left_bottom(),
            rect.left_bottom() + vec2(r, -r),
            0.5 * std::f32::consts::PI,
            std::f32::consts::PI,
        ),
    ];

    let mut mesh = egui::Mesh::default();
    for (corner, arc_center, start_a, end_a) in corners {
        let base_idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, mask_color);
        for step in 0..=STEPS {
            let t = step as f32 / STEPS as f32;
            let a = start_a + (end_a - start_a) * t;
            let pt = arc_center + vec2(a.cos() * r, a.sin() * r);
            mesh.colored_vertex(pt, mask_color);
        }
        for step in 0..STEPS {
            mesh.add_triangle(
                base_idx,
                base_idx + 1 + step as u32,
                base_idx + 2 + step as u32,
            );
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}
