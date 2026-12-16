use eframe::egui::{self, RichText, Slider, Ui, UiBuilder, vec2};
use lunar_app::session::SessionSnapshot;
use lunar_core::command::{
    GIMBAL_PITCH_MAX_DEG, GIMBAL_PITCH_MIN_DEG, GIMBAL_YAW_MAX_DEG, GIMBAL_YAW_MIN_DEG,
};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared;

/// Persistent UI state for the Fly-page Camera & Gimbal dashboard widget.
#[derive(Debug, Clone)]
pub struct CameraWidgetState {
    pub trigger_distance_m: f32,
    pub gimbal_pitch_deg: f32,
    pub gimbal_yaw_deg: f32,
}

impl Default for CameraWidgetState {
    fn default() -> Self {
        Self {
            trigger_distance_m: 10.0,
            gimbal_pitch_deg: 0.0,
            gimbal_yaw_deg: 0.0,
        }
    }
}

/// User actions emitted by the Camera & Gimbal widget to be dispatched by `Session`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraWidgetAction {
    TakePhoto,
    SetTriggerDistance(f32),
    DisableTriggerDistance,
    SetGimbalAngles { pitch_deg: f32, yaw_deg: f32 },
    GimbalNeutral,
    GimbalRc,
}

/// Renders the compact Camera & Gimbal dashboard widget card.
pub fn render_camera_card(
    ui: &mut Ui,
    rect: egui::Rect,
    snapshot: &SessionSnapshot,
    can_command: bool,
    state: &mut CameraWidgetState,
    colors: &ThemeColors,
) -> Option<CameraWidgetAction> {
    let mut action: Option<CameraWidgetAction> = None;

    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        let inner_w = (rect.width() - 26.0).max(0.0);
        let inner_h = (rect.height() - 26.0).max(0.0);

        let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));

            egui::ScrollArea::vertical()
                .id_salt("widget_camera_scroll")
                .max_height(inner_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.vertical(|ui| {
                        // Card header with Phosphor camera icon
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(icons::VIDEO_CAMERA)
                                    .size(14.0)
                                    .color(colors.fg_muted),
                            );
                            ui.label(
                                RichText::new(i18n::t(Key::DashCameraTitle))
                                    .font(theme::font_card_title())
                                    .color(colors.fg_muted),
                            );
                        });
                        ui.add_space(6.0);

                        let is_connected =
                            snapshot.status == lunar_app::session::SessionStatus::Connected;
                        let controls_enabled = is_connected && can_command;
                        let disabled_reason = if !is_connected {
                            Some(i18n::t(Key::DashCameraDisabledNoVehicle))
                        } else if !can_command {
                            Some(i18n::t(Key::DashCameraDisabledNoPerm))
                        } else {
                            None
                        };

                        // Live camera & gimbal telemetry strip (shows "—" when unavailable)
                        let photo_text =
                            if is_connected || snapshot.telemetry.camera_photo_count > 0 {
                                snapshot.telemetry.camera_photo_count.to_string()
                            } else {
                                "—".to_string()
                            };
                        let gimbal_text = match (
                            snapshot.telemetry.gimbal_pitch_deg,
                            snapshot.telemetry.gimbal_yaw_deg,
                        ) {
                            (Some(p), Some(y)) => format!("{p:.1}° / {y:.1}°"),
                            (Some(p), None) => format!("{p:.1}° / —"),
                            (None, Some(y)) => format!("— / {y:.1}°"),
                            (None, None) => "—".to_string(),
                        };

                        egui::Grid::new("camera_widget_telem_grid")
                            .num_columns(2)
                            .spacing([8.0, 2.0])
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::DashCameraPhotoCount))
                                        .size(11.5)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(photo_text)
                                        .size(12.0)
                                        .strong()
                                        .color(colors.fg),
                                );
                                ui.end_row();

                                ui.label(
                                    RichText::new(i18n::t(Key::DashCameraGimbalAttitude))
                                        .size(11.5)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(gimbal_text)
                                        .size(12.0)
                                        .strong()
                                        .color(colors.fg),
                                );
                                ui.end_row();
                            });

                        if let Some(reason) = disabled_reason {
                            ui.add_space(4.0);
                            ui.label(RichText::new(reason).size(11.0).color(
                                if !can_command && is_connected {
                                    colors.warn
                                } else {
                                    colors.fg_muted
                                },
                            ));
                        }

                        ui.add_space(6.0);

                        ui.add_enabled_ui(controls_enabled, |ui| {
                            // 1. Single photo trigger
                            let photo_btn = ui.add_sized(
                                [inner_w.max(80.0), 28.0],
                                egui::Button::new(
                                    RichText::new(format!(
                                        "{} {}",
                                        icons::VIDEO_CAMERA,
                                        i18n::t(Key::DashCameraTakePhoto)
                                    ))
                                    .size(12.5)
                                    .strong()
                                    .color(colors.accent_fg),
                                )
                                .fill(colors.accent)
                                .corner_radius(6.0),
                            );
                            let photo_btn = if let Some(reason) = disabled_reason {
                                photo_btn.on_disabled_hover_text(reason)
                            } else {
                                photo_btn
                            };
                            if photo_btn.clicked() {
                                action = Some(CameraWidgetAction::TakePhoto);
                            }

                            ui.add_space(6.0);

                            // 2. Distance trigger (meters) + On/Off buttons
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::DashCameraTriggerDistLabel))
                                        .size(11.5)
                                        .color(colors.fg_muted),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut state.trigger_distance_m)
                                        .range(1.0..=500.0)
                                        .speed(0.5)
                                        .max_decimals(1)
                                        .suffix(" m"),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(i18n::t(Key::DashCameraTriggerOn))
                                                .size(11.5)
                                                .color(colors.fg),
                                        )
                                        .fill(colors.surface2)
                                        .corner_radius(5.0),
                                    )
                                    .clicked()
                                {
                                    action = Some(CameraWidgetAction::SetTriggerDistance(
                                        state.trigger_distance_m,
                                    ));
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(i18n::t(Key::DashCameraTriggerOff))
                                                .size(11.5)
                                                .color(colors.fg_muted),
                                        )
                                        .fill(colors.surface2)
                                        .corner_radius(5.0),
                                    )
                                    .clicked()
                                {
                                    action = Some(CameraWidgetAction::DisableTriggerDistance);
                                }
                            });

                            ui.add_space(6.0);

                            // 3. Gimbal pitch & yaw sliders (dispatched on drag release or Apply)
                            let mut commit_gimbal = false;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::DashCameraPitchLabel))
                                        .size(11.5)
                                        .color(colors.fg_muted),
                                );
                                let pitch_resp = ui.add(
                                    Slider::new(
                                        &mut state.gimbal_pitch_deg,
                                        GIMBAL_PITCH_MIN_DEG..=GIMBAL_PITCH_MAX_DEG,
                                    )
                                    .step_by(1.0)
                                    .suffix("°"),
                                );
                                if pitch_resp.drag_stopped()
                                    || (pitch_resp.changed() && !pitch_resp.dragged())
                                {
                                    commit_gimbal = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::DashCameraYawLabel))
                                        .size(11.5)
                                        .color(colors.fg_muted),
                                );
                                let yaw_resp = ui.add(
                                    Slider::new(
                                        &mut state.gimbal_yaw_deg,
                                        GIMBAL_YAW_MIN_DEG..=GIMBAL_YAW_MAX_DEG,
                                    )
                                    .step_by(1.0)
                                    .suffix("°"),
                                );
                                if yaw_resp.drag_stopped()
                                    || (yaw_resp.changed() && !yaw_resp.dragged())
                                {
                                    commit_gimbal = true;
                                }
                            });
                            if commit_gimbal {
                                action = Some(CameraWidgetAction::SetGimbalAngles {
                                    pitch_deg: state.gimbal_pitch_deg,
                                    yaw_deg: state.gimbal_yaw_deg,
                                });
                            }

                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(i18n::t(Key::DashCameraGimbalApply))
                                                .size(11.5)
                                                .color(colors.fg),
                                        )
                                        .fill(colors.surface2)
                                        .corner_radius(5.0),
                                    )
                                    .clicked()
                                {
                                    action = Some(CameraWidgetAction::SetGimbalAngles {
                                        pitch_deg: state.gimbal_pitch_deg,
                                        yaw_deg: state.gimbal_yaw_deg,
                                    });
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(i18n::t(Key::DashCameraGimbalNeutral))
                                                .size(11.5)
                                                .color(colors.fg),
                                        )
                                        .fill(colors.surface2)
                                        .corner_radius(5.0),
                                    )
                                    .clicked()
                                {
                                    state.gimbal_pitch_deg = 0.0;
                                    state.gimbal_yaw_deg = 0.0;
                                    action = Some(CameraWidgetAction::GimbalNeutral);
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(i18n::t(Key::DashCameraGimbalRc))
                                                .size(11.5)
                                                .color(colors.fg),
                                        )
                                        .fill(colors.surface2)
                                        .corner_radius(5.0),
                                    )
                                    .clicked()
                                {
                                    action = Some(CameraWidgetAction::GimbalRc);
                                }
                            });
                        });
                    });
                });
        });
        shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
    });

    action
}
