//! Uçuş (Fly) page: full-screen map, floating tools strip, instrument panel, modals, and toasts.

use std::time::Instant;

use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Id, Margin, Order, Pos2, Rect, RichText, Stroke,
    Ui, vec2,
};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};

use crate::theme::ThemeColors;
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::fly_tools::{FlyToolAction, render_fly_tools_strip};
use crate::widgets::instrument_panel::render_instrument_panel;
use crate::widgets::map_view::{MapState, render_map};
use crate::widgets::mode_menu::render_mode_menu_popup;

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub is_error: bool,
    pub message: String,
    pub created_at: Instant,
    pub duration_s: f32,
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

pub fn render_fly_page(
    ui: &mut Ui,
    state: &mut FlyPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    map_state: &mut MapState,
    armed_since: Option<Instant>,
    colors: &ThemeColors,
) {
    state.prune_toasts();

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

    // 2. Render Full Map in central space
    render_map(ui, map_state, snapshot, colors);

    // 3. Check for map secondary click (right-click) for "Buraya git"
    if let Some((click_pos, lat, lon)) = map_state.pending_goto_click.take()
        && snapshot.status == SessionStatus::Connected
    {
        let alt_current = snapshot.telemetry.alt_rel_m.unwrap_or(10.0);
        let default_alt = alt_current.clamp(1.0, 120.0).round();
        state.goto_menu = Some((click_pos, lat, lon, default_alt));
    }

    let is_busy = state.active_command.is_some();

    // 4. Floating Fly-Tools Strip (over map's left edge, not nav rail)
    // Left edge of map is at x=64.0 (nav rail width). Strip floats at x=76.0, y=68.0.
    Area::new(Id::new("fly_tools_strip_area"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(76.0, 68.0))
        .show(ui.ctx(), |ui| {
            if let Some(tool_action) = render_fly_tools_strip(ui, snapshot, is_busy, colors) {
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
                        state.confirm_dialog.open(
                            "start_mission",
                            "Görevi Başlat",
                            "Araçta kayıtlı görev başlatılır. Araç otonom olarak rotayı takip edecek.",
                            true,
                        );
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
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(220.0);
                        if !is_guided {
                            ui.label(
                                RichText::new(
                                    "Buraya git için araç GUIDED modunda ve havada olmalı (Kalkış: GUIDED → Arm → Kalkış).",
                                )
                                .size(11.0)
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
                        .min_size(vec2(ui.available_width(), 36.0));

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

    // 8. Instrument Panel in Area anchored RIGHT_BOTTOM (-16, -16) with order Foreground
    Area::new(Id::new("instrument_panel_area"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -16.0))
        .show(ui.ctx(), |ui| {
            render_instrument_panel(ui, snapshot, armed_since, colors);
        });

    // 9. Critical Alert Strip (top center, anchored at CENTER_TOP, vec2(0.0, 68.0))
    let mut show_alert_strip = false;
    let mut alert_strip_text = String::new();
    let mut alert_strip_id = None;

    if snapshot.status == SessionStatus::Lost && !state.dismissed_lost {
        show_alert_strip = true;
        let secs = snapshot.lost_silent_for_s.unwrap_or(3.0);
        alert_strip_text = format!("Bağlantı koptu ({:.0} sn sessiz)", secs);
    } else if let Some(alert) = &snapshot.newest_danger_alert {
        show_alert_strip = true;
        alert_strip_text = if alert.hint.is_empty() {
            alert.title.clone()
        } else {
            format!("{}: {}", alert.title, alert.hint)
        };
        alert_strip_id = Some(alert.id);
    }

    if snapshot.status != SessionStatus::Lost {
        state.dismissed_lost = false;
    }

    if show_alert_strip {
        Area::new(Id::new("critical_alert_strip_area"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 68.0))
            .show(ui.ctx(), |ui| {
                Frame::NONE
                    .fill(colors.danger_solid)
                    .corner_radius(CornerRadius::same(6))
                    .stroke(Stroke::new(1.0_f32, colors.danger))
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                            ui.label(RichText::new("⚠").size(16.0).strong().color(Color32::WHITE));
                            ui.label(
                                RichText::new(&alert_strip_text)
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            if ui
                                .button(
                                    RichText::new("✕ Kapat")
                                        .size(12.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .clicked()
                            {
                                if let Some(id) = alert_strip_id {
                                    session.dismiss_alert(id);
                                } else {
                                    state.dismissed_lost = true;
                                }
                            }
                        });
                    });
            });
    }

    // 10. Toast Notification Layer (top center under alert strip or top bar)
    if !state.toasts.is_empty() {
        let toast_y = if show_alert_strip { 124.0 } else { 68.0 };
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
                            .corner_radius(CornerRadius::same(4))
                            .stroke(Stroke::new(1.0_f32, bg))
                            .inner_margin(Margin::symmetric(14, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                    let icon = if toast.is_error { "✕" } else { "✓" };
                                    ui.label(
                                        RichText::new(icon)
                                            .size(14.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    ui.label(
                                        RichText::new(&toast.message)
                                            .size(13.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    if ui
                                        .button(RichText::new("✕").size(12.0).color(Color32::WHITE))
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
