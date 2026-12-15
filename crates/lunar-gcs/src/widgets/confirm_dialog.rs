//! Modal confirmation dialog for flight actions with optional slide-to-confirm.

use egui::{
    Area, Color32, CornerRadius, FontId, Frame, Id, Key, Margin, Order, RichText, Stroke, vec2,
};

use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, non_neg, non_neg_vec2};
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
    let shadow_alpha = if colors.bg.r() < 128 { 40 } else { 18 };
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
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(20))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(shadow_alpha),
                }),
        )
        .show(ctx, |ui| {
            ui.set_width(dialog_width);

            // Header: Title (16 semibold) and Close button
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&state.title)
                        .font(FontId::new(16.0, theme::semibold()))
                        .color(colors.fg),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if shared::icon_button(ui, colors, icons::CLOSE).clicked() {
                        result = DialogResult::Closed;
                    }
                });
            });

            ui.add_space(8.0);

            // Consequence text
            ui.label(
                RichText::new(&state.consequence)
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );

            // Propeller Warning for Arm
            if state.propeller_warning {
                ui.add_space(8.0);
                shared::callout(
                    ui,
                    colors,
                    shared::BadgeTone::Danger,
                    icons::WARNING,
                    "Pervanelerin çevresinde kimse olmadığından emin olun",
                );
            }

            // Altitude input field if applicable
            if state.has_altitude {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Hedef irtifa (1 – 120 m)")
                        .font(theme::font_body_semibold())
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
                            .font(theme::font_meta())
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
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(icons::WARNING)
                                        .size(14.0)
                                        .color(colors.danger),
                                );
                                ui.label(
                                    RichText::new("Arm engelleri:")
                                        .font(theme::font_body_semibold())
                                        .color(colors.fg),
                                );
                            });
                            for b in &state.blockers {
                                ui.label(
                                    RichText::new(format!("- {b}"))
                                        .font(theme::font_meta())
                                        .color(colors.fg),
                                );
                            }
                            ui.label(
                                RichText::new("Güvenlik engelleri nedeniyle işlem engellendi.")
                                    .font(theme::font_meta())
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
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(icons::WARNING)
                                        .size(14.0)
                                        .color(colors.danger),
                                );
                                ui.label(
                                    RichText::new("Araç reddetti (Pre-arm kontrolleri):")
                                        .font(theme::font_body_semibold())
                                        .color(colors.fg),
                                );
                            });
                            for r in &state.rejection_reasons {
                                ui.label(
                                    RichText::new(format!("- {r}"))
                                        .font(theme::font_meta())
                                        .color(colors.fg),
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
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );

                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if shared::secondary_button(ui, colors, "İptal").clicked() {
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
                let is_dangerous =
                    state.propeller_warning || state.action_id.starts_with("delete_");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                    let (btn_fill, btn_fg) = if is_dangerous {
                        (colors.danger_solid, colors.fg_on_solid)
                    } else {
                        (colors.accent, colors.accent_fg)
                    };
                    let confirm_btn = egui::Button::new(
                        RichText::new("Onayla")
                            .font(theme::font_body_semibold())
                            .color(btn_fg),
                    )
                    .fill(btn_fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6))
                    .min_size(vec2(80.0, 32.0));

                    if ui.add_enabled(!is_blocked, confirm_btn).clicked() {
                        result = DialogResult::Confirmed {
                            action_id: state.action_id,
                            altitude: state.altitude,
                        };
                    }

                    if shared::secondary_button(ui, colors, "İptal").clicked() {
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
