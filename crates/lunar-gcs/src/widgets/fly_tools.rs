//! Floating fly-tools action strip on the left edge of the map (QGC layout, 56×56 buttons).

use egui::{CornerRadius, Frame, Margin, Rect, Stroke, Ui, vec2};
use lunar_app::session::SessionSnapshot;

use crate::icons;
use crate::theme::ThemeColors;

pub enum FlyToolAction {
    Arm,
    Disarm,
    Takeoff,
    Land,
    Rtl,
    StartMission,
    Pause,
    OpenModeMenu { btn_rect: Rect },
}

pub fn render_fly_tools_strip(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    is_busy: bool,
    colors: &ThemeColors,
) -> Option<FlyToolAction> {
    let mut action = None;
    let is_connected = snapshot.status == lunar_app::session::SessionStatus::Connected;
    let armed = snapshot.telemetry.armed.unwrap_or(false);
    let current_mode_name = snapshot.telemetry.mode_name.unwrap_or("Mod");

    let disabled_reason_conn = if !is_connected {
        Some("Önce araca bağlanın")
    } else if is_busy {
        Some("Komut gönderiliyor…")
    } else {
        None
    };

    Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(4))
        .shadow(ui.visuals().window_shadow)
        .show(ui, |ui| {
            ui.set_width(64.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 4.0);

            // 1. Arm / Disarm Button (56×56)
            let (arm_icon, arm_label, arm_color) = if armed {
                (icons::POWER, "Disarm", colors.danger)
            } else {
                (icons::POWER, "Arm", colors.warn)
            };

            if render_strip_button(
                ui,
                arm_icon,
                arm_label,
                arm_color,
                disabled_reason_conn,
                colors,
            ) {
                action = Some(if armed {
                    FlyToolAction::Disarm
                } else {
                    FlyToolAction::Arm
                });
            }

            // 2. Kalkış (Takeoff)
            if render_strip_button(
                ui,
                icons::TAKEOFF,
                "Kalkış",
                colors.fg,
                disabled_reason_conn,
                colors,
            ) {
                action = Some(FlyToolAction::Takeoff);
            }

            // 3. İniş (Land)
            if render_strip_button(
                ui,
                icons::LAND,
                "İniş",
                colors.fg,
                disabled_reason_conn,
                colors,
            ) {
                action = Some(FlyToolAction::Land);
            }

            // 4. RTL
            if render_strip_button(
                ui,
                icons::HOME,
                "RTL",
                colors.fg,
                disabled_reason_conn,
                colors,
            ) {
                action = Some(FlyToolAction::Rtl);
            }

            // 5. Görev başlat (Start Mission - requires armed)
            let mission_disabled_reason = if !is_connected {
                Some("Önce araca bağlanın")
            } else if !armed {
                Some("Araç arm değil")
            } else if is_busy {
                Some("Komut gönderiliyor…")
            } else {
                None
            };

            if render_strip_button(
                ui,
                icons::PLAY,
                "Görev",
                colors.fg,
                mission_disabled_reason,
                colors,
            ) {
                action = Some(FlyToolAction::StartMission);
            }

            // 6. Duraklat (BRAKE mode 17 - requires armed)
            let pause_disabled_reason = if !is_connected {
                Some("Önce araca bağlanın")
            } else if !armed {
                Some("Araç arm değil")
            } else if is_busy {
                Some("Komut gönderiliyor…")
            } else {
                None
            };

            if render_strip_button(
                ui,
                icons::PAUSE,
                "Duraklat",
                colors.fg,
                pause_disabled_reason,
                colors,
            ) {
                action = Some(FlyToolAction::Pause);
            }

            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);

            // 7. Mod Selector Button
            let mode_btn_rect = ui.available_rect_before_wrap();
            let mode_rect = Rect::from_min_size(mode_btn_rect.min, vec2(56.0, 56.0));
            if render_strip_button(
                ui,
                icons::MODE,
                current_mode_name,
                colors.info,
                disabled_reason_conn,
                colors,
            ) {
                action = Some(FlyToolAction::OpenModeMenu {
                    btn_rect: mode_rect,
                });
            }
        });

    action
}

fn render_strip_button(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    icon_color: egui::Color32,
    disabled_reason: Option<&str>,
    colors: &ThemeColors,
) -> bool {
    let is_enabled = disabled_reason.is_none();
    let btn_size = vec2(64.0, 58.0);

    let (rect, response) = ui.allocate_exact_size(
        btn_size,
        if is_enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let response = if is_enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    // No outline per button: the strip itself is the framed block (DESIGN.md §4).
    let painter = ui.painter();
    if is_enabled && response.is_pointer_button_down_on() {
        painter.rect_filled(rect, CornerRadius::same(4), colors.info_bg);
    } else if is_enabled && response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), colors.surface2);
    }

    let (actual_icon_color, text_color) = if is_enabled {
        (icon_color, colors.fg)
    } else {
        (
            colors.fg_muted.gamma_multiply(0.55),
            colors.fg_muted.gamma_multiply(0.75),
        )
    };

    painter.text(
        rect.center() - vec2(0.0, 9.0),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::new(22.0, egui::FontFamily::Proportional),
        actual_icon_color,
    );

    // Long labels (mode names like STABILIZE) get a smaller size instead of being cut.
    let label_size = if label.chars().count() > 8 {
        10.0
    } else {
        12.0
    };
    painter.text(
        rect.center() + vec2(0.0, 16.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::new(label_size, egui::FontFamily::Proportional),
        text_color,
    );

    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            CornerRadius::same(4),
            Stroke::new(2.0_f32, colors.info),
            egui::StrokeKind::Inside,
        );
    }

    let response = if let Some(reason) = disabled_reason {
        response
            .on_disabled_hover_text(reason)
            .on_hover_text(reason)
    } else {
        response
    };

    response.clicked()
}
