//! Modal confirmation dialog for flight actions with optional slide-to-confirm.

use egui::{CornerRadius, Frame, Id, Margin, RichText, Stroke, vec2};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, ModalResult, ModalSpec, ModalTone, non_neg};
use crate::widgets::slide_to_confirm::{SlideState, SlideTone, render_slide_to_confirm};

#[derive(Debug, Clone)]
pub struct ConfirmDialogState {
    pub is_open: bool,
    pub title: String,
    pub consequence: String,
    pub propeller_warning: bool,
    pub blockers: Vec<String>,
    pub rejection_reasons: Vec<String>,
    pub require_slide: bool,
    pub slide_state: SlideState,
    pub altitude: f32,
    pub has_altitude: bool,
    pub action_id: &'static str,
}

impl Default for ConfirmDialogState {
    fn default() -> Self {
        Self {
            is_open: false,
            title: String::new(),
            consequence: String::new(),
            propeller_warning: false,
            blockers: Vec::new(),
            rejection_reasons: Vec::new(),
            require_slide: true,
            slide_state: SlideState::default(),
            altitude: 10.0,
            has_altitude: false,
            action_id: "",
        }
    }
}

impl ConfirmDialogState {
    pub fn open(
        &mut self,
        action_id: &'static str,
        title: impl Into<String>,
        consequence: impl Into<String>,
        require_slide: bool,
    ) {
        self.is_open = true;
        self.action_id = action_id;
        self.title = title.into();
        self.consequence = consequence.into();
        self.require_slide = require_slide;
        self.propeller_warning = false;
        self.blockers.clear();
        self.rejection_reasons.clear();
        self.has_altitude = false;
        self.altitude = 10.0;
        self.slide_state.reset();
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.slide_state.reset();
    }
}

pub enum DialogResult {
    None,
    Confirmed {
        action_id: &'static str,
        altitude: f32,
    },
    Closed,
}

/// Returns `true` when the confirmation represents a dangerous or destructive action.
pub fn is_dangerous_action(state: &ConfirmDialogState) -> bool {
    state.propeller_warning
        || matches!(
            state.action_id,
            "arm" | "motor_test" | "esc_cal" | "flash_firmware" | "rc_write"
        )
        || state.action_id.starts_with("delete_")
        || (state.action_id == "disconnect" && state.consequence.contains("ARMED"))
        || (state.action_id == "disarm" && state.require_slide)
}

fn action_label_for(action_id: &str) -> &'static str {
    match action_id {
        "disconnect" => i18n::t(Key::ActionDisconnect),
        "delete_profile" | "delete_key" | "delete_user" | "delete_view" => i18n::t(Key::Delete),
        "delete_close_app" => i18n::t(Key::Close),
        "reset_layout" => i18n::t(Key::ActionResetLayout),
        "disable_plugin" => i18n::t(Key::ActionDisablePlugin),
        "land" => i18n::t(Key::ActionLand),
        "rtl" => "RTL",
        "pause" => i18n::t(Key::ActionPause),
        "disarm" => "Disarm",
        _ => i18n::t(Key::Confirm),
    }
}

/// Returns `true` for confirmation dialogs that issue a vehicle command (arm, takeoff, mode,
/// mission start, motor test, reboot, ESC/RC/firmware, etc.), vs local GCS UI actions.
pub fn is_vehicle_command_action(action_id: &str) -> bool {
    !action_id.is_empty()
        && !matches!(
            action_id,
            "disconnect" | "reset_layout" | "disable_plugin" | "clear_alerts"
        )
        && !action_id.starts_with("delete_")
}

/// Resolves the rendered dialog title, adding `"Araç #N"` / `"Vehicle #N"` when `multi_sysid` is `Some`.
pub fn format_dialog_title(action_id: &str, title: &str, multi_sysid: Option<u8>) -> String {
    if is_vehicle_command_action(action_id)
        && let Some(sysid) = multi_sysid
    {
        i18n::vehicle_dialog_title(sysid, title)
    } else {
        title.to_string()
    }
}

pub fn render_confirm_dialog(
    ctx: &egui::Context,
    state: &mut ConfirmDialogState,
    colors: &ThemeColors,
) -> DialogResult {
    if !state.is_open {
        return DialogResult::None;
    }

    let is_dangerous = is_dangerous_action(state);
    let is_blocked = !state.blockers.is_empty();
    let tone = if is_dangerous {
        ModalTone::Danger
    } else {
        ModalTone::Neutral
    };
    let action_label = if state.require_slide {
        None
    } else {
        Some(action_label_for(state.action_id))
    };

    let mut slide_confirmed = false;
    let mut slide_cancelled = false;
    let display_title = format_dialog_title(
        state.action_id,
        &state.title,
        shared::multi_vehicle_active_sysid(ctx),
    );

    let modal_res = shared::modal_with(
        ctx,
        colors,
        &ModalSpec {
            id: Id::new(("confirm_dialog_modal", state.action_id)),
            title: &display_title,
            width: 360.0,
            tone,
            action_label,
            action_enabled: !is_blocked,
            allow_enter_confirm: !is_dangerous,
        },
        |ui| {
            // Consequence text (wraps cleanly inside 360 px modal)
            ui.add(
                egui::Label::new(
                    RichText::new(&state.consequence)
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                )
                .wrap(),
            );

            // Propeller Warning for Arm / Motor Test / ESC Cal / Firmware / RC write
            if state.propeller_warning {
                ui.add_space(10.0);
                shared::callout(
                    ui,
                    colors,
                    shared::BadgeTone::Danger,
                    icons::WARNING,
                    i18n::t(Key::PropellerWarning),
                );
            }

            // Altitude input field if applicable
            if state.has_altitude {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(i18n::t(Key::TargetAltitudeLabel))
                        .font(theme::font_body_semibold())
                        .color(colors.fg),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    ui.add(
                        egui::DragValue::new(&mut state.altitude)
                            .range(1.0..=120.0)
                            .speed(0.5)
                            .suffix(" m"),
                    );
                    ui.label(
                        RichText::new(i18n::t(Key::TargetAltitudeUnitHint))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                });
            }

            // Arm Gate Blockers
            if is_blocked {
                ui.add_space(10.0);
                Frame::NONE
                    .fill(colors.danger_bg)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                ui.label(
                                    RichText::new(icons::WARNING)
                                        .size(14.0)
                                        .color(colors.danger),
                                );
                                ui.label(
                                    RichText::new(i18n::t(Key::ArmBlockersHeader))
                                        .font(theme::font_body_semibold())
                                        .color(colors.fg),
                                );
                            });
                            for b in &state.blockers {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("- {b}"))
                                            .font(theme::font_meta())
                                            .color(colors.fg),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(i18n::t(Key::ArmBlockersFooter))
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                )
                                .wrap(),
                            );
                        });
                    });
            }

            // Vehicle rejection reasons (Pre-Arm failed)
            if !state.rejection_reasons.is_empty() {
                ui.add_space(10.0);
                Frame::NONE
                    .fill(colors.danger_bg)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                ui.label(
                                    RichText::new(icons::WARNING)
                                        .size(14.0)
                                        .color(colors.danger),
                                );
                                ui.label(
                                    RichText::new(i18n::t(Key::VehicleRejectedHeader))
                                        .font(theme::font_body_semibold())
                                        .color(colors.fg),
                                );
                            });
                            for r in &state.rejection_reasons {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("- {r}"))
                                            .font(theme::font_meta())
                                            .color(colors.fg),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    });
            }

            // Slide-to-confirm footer when required
            if state.require_slide {
                ui.add_space(14.0);
                let slide_label = if is_blocked {
                    i18n::t(Key::SlideBlocked)
                } else {
                    i18n::t(Key::SlideToConfirm)
                };

                let confirmed = render_slide_to_confirm(
                    ui,
                    &mut state.slide_state,
                    slide_label,
                    is_blocked,
                    if is_dangerous {
                        SlideTone::Danger
                    } else {
                        SlideTone::Info
                    },
                    colors,
                );
                if confirmed && !is_blocked {
                    slide_confirmed = true;
                }

                ui.add_space(6.0);
                ui.label(
                    RichText::new(i18n::t(Key::SlideKeyboardHint))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );

                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if shared::secondary_button(ui, colors, i18n::t(Key::ConfirmCancel)).clicked() {
                        slide_cancelled = true;
                    }
                });
            }
        },
    );

    let result = match modal_res {
        ModalResult::Confirmed => DialogResult::Confirmed {
            action_id: state.action_id,
            altitude: state.altitude,
        },
        ModalResult::Cancelled => DialogResult::Closed,
        ModalResult::Open => {
            if slide_confirmed && !is_blocked {
                DialogResult::Confirmed {
                    action_id: state.action_id,
                    altitude: state.altitude,
                }
            } else if slide_cancelled {
                DialogResult::Closed
            } else {
                DialogResult::None
            }
        }
    };

    if matches!(
        result,
        DialogResult::Closed | DialogResult::Confirmed { .. }
    ) {
        state.close();
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_confirm_danger_classification() {
        let mut s = ConfirmDialogState::default();

        s.open(
            "disconnect",
            "Bağlantı kesilsin mi?",
            "Telemetri akışı durur.",
            false,
        );
        assert!(!is_dangerous_action(&s));

        s.open(
            "disconnect",
            "Bağlantı kesilsin mi?",
            "Araç ARMED durumda! Bağlantı kesilirse telemetri durur.",
            false,
        );
        assert!(is_dangerous_action(&s));

        s.open("reset_layout", "Varsayılana Dön", "Sıfırlanacak.", false);
        assert!(!is_dangerous_action(&s));

        s.open("arm", "Aracı Arm Et", "Motorlar döner.", true);
        assert!(is_dangerous_action(&s));

        s.open("motor_test", "Motor 1 testini başlat", "Döner.", true);
        assert!(is_dangerous_action(&s));

        s.open("esc_cal", "ESC kalibrasyonu", "ESC", true);
        assert!(is_dangerous_action(&s));

        s.open("flash_firmware", "Firmware yükle", "Flash", true);
        assert!(is_dangerous_action(&s));

        s.open("disarm", "Disarm", "Motorlar durdurulacak.", false);
        assert!(!is_dangerous_action(&s));

        s.open("disarm", "Uçuş Sırasında Disarm", "DİKKAT", true);
        assert!(is_dangerous_action(&s));
    }

    #[test]
    fn test_vehicle_dialog_title_prefix() {
        i18n::set_lang(i18n::Lang::Tr);
        assert_eq!(
            format_dialog_title("arm", "Aracı Arm Et", None),
            "Aracı Arm Et"
        );
        assert_eq!(
            format_dialog_title("arm", "Aracı Arm Et", Some(2)),
            "Araç #2 — Aracı Arm Et"
        );
        assert_eq!(
            format_dialog_title("reboot_autopilot", "Yeniden Başlat", Some(3)),
            "Araç #3 — Yeniden Başlat"
        );
        assert_eq!(
            format_dialog_title("disconnect", "Bağlantıyı Kes", Some(2)),
            "Bağlantıyı Kes"
        );
        assert_eq!(
            format_dialog_title("delete_profile", "Profili Sil", Some(2)),
            "Profili Sil"
        );
    }
}
