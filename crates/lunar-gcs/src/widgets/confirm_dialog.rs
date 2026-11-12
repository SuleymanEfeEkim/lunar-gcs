//! Modal confirmation dialog for flight actions with optional slide-to-confirm.

use egui::{Area, Color32, CornerRadius, Frame, Id, Key, Margin, Order, RichText, Stroke, vec2};

use crate::icons;
use crate::theme::ThemeColors;
use crate::widgets::shared::{non_neg, non_neg_vec2};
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

pub fn render_confirm_dialog(
    ctx: &egui::Context,
    state: &mut ConfirmDialogState,
    colors: &ThemeColors,
) -> DialogResult {
    if !state.is_open {
        return DialogResult::None;
    }

    // Esc closes dialog
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.close();
        return DialogResult::Closed;
    }

    let screen_rect = ctx.content_rect();
    let mut result = DialogResult::None;

    // 1. Scrim overlay dimming the background
    Area::new(Id::new("modal_scrim"))
        .order(Order::Middle)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(non_neg_vec2(screen_rect.size()), egui::Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(160));
            if response.clicked() {
                // Clicking outside does not dismiss critical actions accidentally
            }
        });

    // 2. Centered Modal Dialog Window
    let dialog_width = non_neg(440.0_f32.min(screen_rect.width() - 32.0));
    egui::Window::new(&state.title)
        .id(Id::new("confirm_dialog_window"))
        .order(Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(screen_rect.center())
        .frame(
            Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(20)),
        )
        .show(ctx, |ui| {
            ui.set_width(dialog_width);

            // Header: Title and Close button
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&state.title)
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
                        result = DialogResult::Closed;
                    }
                });
            });

            ui.add_space(8.0);

            // Consequence text
            ui.label(
                RichText::new(&state.consequence)
                    .size(14.0)
                    .color(colors.fg_muted),
            );

            // Propeller Warning for Arm
            if state.propeller_warning {
                ui.add_space(8.0);
                Frame::NONE
                    .fill(colors.danger_bg)
                    .stroke(Stroke::new(1.0_f32, colors.danger))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(icons::WARNING)
                                    .size(16.0)
                                    .color(colors.danger),
                            );
                            ui.label(
                                RichText::new(
                                    "Pervanelerin çevresinde kimse olmadığından emin olun",
                                )
                                .size(14.0)
                                .strong()
                                .color(colors.danger),
                            );
                        });
                    });
            }

            // Altitude input field if applicable
            if state.has_altitude {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Hedef irtifa (1 – 120 m)")
                        .size(12.0)
                        .strong()
                        .color(colors.fg),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut state.altitude)
                            .range(1.0..=120.0)
                            .speed(0.5)
                            .suffix(" m"),
                    );
                    ui.label(
                        RichText::new("metre (1 – 120 m)")
                            .size(12.0)
                            .color(colors.fg_muted),
                    );
                });
            }

            // Arm Gate Blockers
            let is_blocked = !state.blockers.is_empty();
            if is_blocked {
                ui.add_space(8.0);
                Frame::NONE
                    .fill(colors.danger_bg)
                    .stroke(Stroke::new(1.0_f32, colors.danger))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Arm engelleri:")
                                    .size(14.0)
                                    .strong()
                                    .color(colors.danger),
                            );
                            for b in &state.blockers {
                                ui.label(
                                    RichText::new(format!("- {b}"))
                                        .size(12.0)
                                        .color(colors.danger),
                                );
                            }
                            ui.label(
                                RichText::new("Güvenlik engelleri nedeniyle işlem engellendi.")
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            );
                        });
                    });
            }

            // Vehicle rejection reasons (Pre-Arm failed)
            if !state.rejection_reasons.is_empty() {
                ui.add_space(8.0);
                Frame::NONE
                    .fill(colors.danger_bg)
                    .stroke(Stroke::new(1.0_f32, colors.danger))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Araç reddetti (Pre-arm kontrolleri):")
                                    .size(14.0)
                                    .strong()
                                    .color(colors.danger),
                            );
                            for r in &state.rejection_reasons {
                                ui.label(
                                    RichText::new(format!("- {r}"))
                                        .size(12.0)
                                        .color(colors.danger),
                                );
                            }
                        });
                    });
            }

            ui.add_space(14.0);

            // Confirmation controls
            if state.require_slide {
                let slide_label = if is_blocked {
                    "Engellendi"
                } else {
                    "Kaydırarak onayla"
                };

                let confirmed = render_slide_to_confirm(
                    ui,
                    &mut state.slide_state,
                    slide_label,
                    is_blocked,
                    if state.propeller_warning {
                        SlideTone::Danger
                    } else {
                        SlideTone::Info
                    },
                    colors,
                );

                ui.add_space(4.0);
                ui.label(
                    RichText::new("Klavyeden: Enter veya Boşluk tuşuna 1,5 sn basılı tutun")
                        .size(12.0)
                        .color(colors.fg_muted),
                );

                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(RichText::new("İptal").size(14.0)).clicked() {
                        result = DialogResult::Closed;
                    }
                });

                if confirmed && !is_blocked {
                    result = DialogResult::Confirmed {
                        action_id: state.action_id,
                        altitude: state.altitude,
                    };
                }
            } else {
                // Simple OK / Cancel confirmation
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let confirm_btn = egui::Button::new(
                        RichText::new("Onayla")
                            .size(14.0)
                            .strong()
                            .color(colors.fg_on_solid),
                    )
                    .fill(colors.info)
                    .min_size(vec2(80.0, 36.0));

                    if ui.add_enabled(!is_blocked, confirm_btn).clicked() {
                        result = DialogResult::Confirmed {
                            action_id: state.action_id,
                            altitude: state.altitude,
                        };
                    }

                    if ui
                        .add(
                            egui::Button::new(RichText::new("İptal").size(14.0))
                                .min_size(vec2(80.0, 36.0)),
                        )
                        .clicked()
                    {
                        result = DialogResult::Closed;
                    }
                });
            }
        });

    if matches!(
        result,
        DialogResult::Closed | DialogResult::Confirmed { .. }
    ) {
        state.close();
    }

    result
}
