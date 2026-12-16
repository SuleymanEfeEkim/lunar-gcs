//! Setup (Kurulum) page implementation in native Rust/egui (N6).
//!
//! 11-step wizard for ArduPilot vehicle setup:
//! 1. Firmware
//! 2. Çerçeve (Frame)
//! 3. İvmeölçer (Accel 6-axis)
//! 4. Seviye & sensörler (Level, Gyro, Baro)
//! 5. Pusula (Compass)
//! 6. Kumanda (RC channels, min/max/trim, reverse, RCMAP)
//! 7. Uçuş modları (Flight modes FLTMODE_CH, FLTMODE1..6)
//! 8. Güç & batarya (Battery)
//! 9. Servo çıkışları (Servo outputs & relays)
//! 10. Failsafe & coğrafi çit
//! 11. Motor testi (Motor test with safety caps)
//! 12. ESC kalibrasyonu

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Shape, Stroke, Ui, Vec2, vec2,
};
use lunar_app::servo_functions::{SERVO_FUNCTIONS, format_servo_function, is_motor_function};
use lunar_app::session::EventSource;
use lunar_app::setup::{
    CompassMotStatusUi, RelayInfo, ServoOutputConfig, ServoParamWrite, ServoRowWriteStatus,
    ServoWriteUpdate, check_compassmot_preconditions, compassmot_interference_tier,
    diff_servo_outputs, extract_relays, extract_servo_outputs, servo_changes_require_motor_confirm,
    validate_servo_output,
};
use lunar_app::{
    CalibStatus, CompassCalUiStatus, MotorTestUiStatus, Session, SessionSnapshot, SessionStatus,
    SetupStep, UiError, calculate_volt_mult, compute_active_slot,
};
use lunar_core::command::{SERVO_PWM_MAX, SERVO_PWM_MIN};
use lunar_core::params::ParamPullStatus;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::illustrations::{
    self, BatteryMonitorState, FailsafeFlowState, FirmwareBoardState, FlightModesState,
    FrameDiagramState, LevelBoardState, RcSticksState,
};
use crate::widgets::shared::{self, BadgeTone, callout, non_neg};

const COPTER_MODES: &[(i32, &str)] = &[
    (0, "Stabilize"),
    (1, "Acro"),
    (2, "AltHold"),
    (3, "Auto"),
    (4, "Guided"),
    (5, "Loiter"),
    (6, "RTL"),
    (7, "Circle"),
    (9, "Land"),
    (11, "Drift"),
    (13, "Sport"),
    (14, "Flip"),
    (15, "AutoTune"),
    (16, "PosHold"),
    (17, "Brake"),
    (18, "Throw"),
    (20, "Guided_NoGPS"),
    (21, "Smart_RTL"),
    (25, "Follow"),
];

type CompassMotOutcomeRx<T> = Arc<Mutex<Option<UnboundedReceiver<Result<T, UiError>>>>>;
type UiRx<T> = Arc<Mutex<Option<UnboundedReceiver<T>>>>;

#[derive(Debug, Clone)]
pub struct SetupPageState {
    pub active_step: SetupStep,
    pub confirm_dialog: ConfirmDialogState,

    // Step 1: Firmware
    pub firmware_option: usize, // 0: official, 1: beta, 2: dev, 3: custom
    pub custom_firmware_path: String,
    pub firmware_manifest_loaded: bool,
    pub firmware_error: Option<String>,

    // Step 2: Frame
    pub frame_class: i32,
    pub frame_type: i32,
    pub frame_initialized: bool,
    /// Last `(FRAME_CLASS, FRAME_TYPE)` seen from the vehicle.
    pub frame_last_vehicle: Option<(i32, i32)>,
    pub frame_save_feedback: Option<String>,

    // Step 6: RC
    pub rc_map_roll: i32,
    pub rc_map_pitch: i32,
    pub rc_map_throttle: i32,
    pub rc_map_yaw: i32,
    pub rc_reversed: [bool; 8],
    pub rc_min: [u16; 8],
    pub rc_max: [u16; 8],
    pub rc_trim: [u16; 8],
    pub rc_initialized: bool,
    pub rc_save_feedback: Option<String>,

    // Step 7: Flight Modes
    pub fltmode_ch: i32,
    pub fltmodes: [i32; 6],
    pub fltmode_initialized: bool,
    pub fltmode_save_feedback: Option<String>,

    // Step 8: Battery
    pub batt_monitor: i32,
    pub batt_capacity: i32,
    pub batt_volt_mult: f32,
    pub batt_amp_per_vlt: f32,
    pub measured_voltage_input: String,
    pub batt_initialized: bool,
    pub batt_save_feedback: Option<String>,

    // Step 9: Failsafe
    pub fs_thr_enable: i32,
    pub fs_thr_value: i32,
    pub fs_gcs_enable: i32,
    pub batt_fs_low_act: i32,
    pub batt_low_volt: f32,
    pub batt_fs_crt_act: i32,
    pub batt_crt_volt: f32,
    pub fence_enable: i32,
    pub fence_action: i32,
    pub fence_alt_max: i32,
    pub fs_initialized: bool,
    pub fs_save_feedback: Option<String>,

    // Step 5: CompassMot
    pub compassmot_expanded: bool,
    pub compassmot_chk_secured: bool,
    pub compassmot_chk_props: bool,
    pub compassmot_chk_rc: bool,
    pub compassmot_phase: CompassMotPhase,
    compassmot_start_rx: CompassMotOutcomeRx<()>,
    compassmot_params_rx: CompassMotOutcomeRx<Vec<(String, f32)>>,
    /// Result of sending the CompassMot finish (COMMAND_ACK): None = sending, Some(Err) = failed.
    compassmot_finish_status: Arc<Mutex<Option<Result<(), String>>>>,

    // Step 11: Motor Test
    pub motor_test_motor: u8,
    pub motor_test_throttle: f32,
    pub motor_test_duration: f32,

    // Step 9: Servo Outputs & Relays
    pub servo_vehicle: Vec<ServoOutputConfig>,
    pub servo_draft: Vec<ServoOutputConfig>,
    pub servo_initialized: bool,
    pub servo_stream_active: bool,
    pub servo_pull_requested: bool,
    pub servo_test_open_ch: Option<u8>,
    pub servo_test_pwm: [u16; 16],
    pub servo_test_status: [Option<Result<String, String>>; 16],
    pub relay_status: [Option<Result<String, String>>; 6],
    pub servo_write_status: [Option<ServoRowWriteStatus>; 16],
    pub servo_is_writing: bool,
    pub servo_save_feedback: Option<Result<String, String>>,
    servo_write_rx: UiRx<ServoWriteUpdate>,
    servo_test_rx: UiRx<(u8, Result<String, UiError>)>,
    relay_rx: UiRx<(u8, Result<String, UiError>)>,

    // Navigation and stream state
    pub last_stream_step: Option<SetupStep>,
    pub last_stepper_step: Option<SetupStep>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum CompassMotPhase {
    #[default]
    Idle,
    Starting {
        started_at: Instant,
        started_sys: SystemTime,
    },
    Running {
        started_at: Instant,
        started_sys: SystemTime,
        saw_status: bool,
        saw_armed: bool,
        stop_hint_shown: bool,
        last_status: Option<CompassMotStatusUi>,
    },
    ReadingParams {
        started_sys: SystemTime,
        final_status: Option<CompassMotStatusUi>,
    },
    Finished {
        started_sys: SystemTime,
        final_status: Option<CompassMotStatusUi>,
        params: Vec<(String, f32)>,
        param_error: Option<String>,
        cancelled_or_failed: bool,
    },
    Error {
        title: String,
        detail: String,
    },
}

impl Default for SetupPageState {
    fn default() -> Self {
        Self {
            active_step: SetupStep::Firmware,
            confirm_dialog: ConfirmDialogState::default(),

            firmware_option: 0,
            custom_firmware_path: String::new(),
            firmware_manifest_loaded: false,
            firmware_error: None,

            frame_class: 1, // Quad
            frame_type: 1,  // X
            frame_initialized: false,
            frame_last_vehicle: None,
            frame_save_feedback: None,

            rc_map_roll: 1,
            rc_map_pitch: 2,
            rc_map_throttle: 3,
            rc_map_yaw: 4,
            rc_reversed: [false; 8],
            rc_min: [1000; 8],
            rc_max: [2000; 8],
            rc_trim: [1500; 8],
            rc_initialized: false,
            rc_save_feedback: None,

            fltmode_ch: 5,
            fltmodes: [0, 2, 5, 3, 6, 9], // Stabilize, AltHold, Loiter, Auto, RTL, Land
            fltmode_initialized: false,
            fltmode_save_feedback: None,

            batt_monitor: 4,
            batt_capacity: 5000,
            batt_volt_mult: 10.1,
            batt_amp_per_vlt: 18.0,
            measured_voltage_input: String::new(),
            batt_initialized: false,
            batt_save_feedback: None,

            fs_thr_enable: 1,
            fs_thr_value: 975,
            fs_gcs_enable: 1,
            batt_fs_low_act: 1,
            batt_low_volt: 14.0,
            batt_fs_crt_act: 2,
            batt_crt_volt: 13.2,
            fence_enable: 1,
            fence_action: 1,
            fence_alt_max: 120,
            fs_initialized: false,
            fs_save_feedback: None,

            motor_test_motor: 1,
            motor_test_throttle: 5.0,
            motor_test_duration: 2.0,

            compassmot_expanded: false,
            compassmot_chk_secured: false,
            compassmot_chk_props: false,
            compassmot_chk_rc: false,
            compassmot_phase: CompassMotPhase::Idle,
            compassmot_start_rx: Arc::new(Mutex::new(None)),
            compassmot_params_rx: Arc::new(Mutex::new(None)),
            compassmot_finish_status: Arc::new(Mutex::new(None)),

            servo_vehicle: Vec::new(),
            servo_draft: Vec::new(),
            servo_initialized: false,
            servo_stream_active: false,
            servo_pull_requested: false,
            servo_test_open_ch: None,
            servo_test_pwm: [1500; 16],
            servo_test_status: [const { None }; 16],
            relay_status: [const { None }; 6],
            servo_write_status: [const { None }; 16],
            servo_is_writing: false,
            servo_save_feedback: None,
            servo_write_rx: Arc::new(Mutex::new(None)),
            servo_test_rx: Arc::new(Mutex::new(None)),
            relay_rx: Arc::new(Mutex::new(None)),

            last_stream_step: None,
            last_stepper_step: None,
        }
    }
}

/// Main entry point to render the Setup page in native GCS.
pub fn render_setup_page(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
    ctx: &egui::Context,
) {
    // 1. Sync parameter drafts on initial load
    sync_parameters_if_needed(state, snapshot);

    // 1b. Poll CompassMot & Servo background tasks
    poll_compassmot_tasks(state, session, snapshot, ctx);
    poll_servo_tasks(state, ctx);

    // 2. Manage RC & Servo output streaming per active step
    let needs_rc_stream = matches!(state.active_step, SetupStep::Rc | SetupStep::FlightModes);
    if state.last_stream_step != Some(state.active_step) {
        session.setup_set_rc_stream(needs_rc_stream);
        state.last_stream_step = Some(state.active_step);
    }
    let needs_servo_stream =
        state.active_step == SetupStep::ServoOutputs && snapshot.status == SessionStatus::Connected;
    if needs_servo_stream != state.servo_stream_active {
        session.setup_set_servo_stream(needs_servo_stream);
        state.servo_stream_active = needs_servo_stream;
    }

    if state.active_step == SetupStep::ServoOutputs
        && snapshot.status == SessionStatus::Connected
        && !state.servo_pull_requested
        && extract_servo_outputs(&snapshot.params).is_empty()
        && !matches!(snapshot.param_pull_status, ParamPullStatus::Pulling { .. })
    {
        state.servo_pull_requested = true;
        session.pull_params();
    }

    // 3. Trigger firmware detection if on Firmware step and no detection yet
    if state.active_step == SetupStep::Firmware
        && snapshot.setup.detected_board.is_none()
        && !state.firmware_manifest_loaded
    {
        state.firmware_manifest_loaded = true;
        session.setup_detect_board();
    }

    let available_w = ui.available_width();
    let is_narrow = available_w < 1100.0;

    egui::TopBottomPanel::bottom("setup_bottom_nav")
        .show_separator_line(false)
        .frame(Frame::NONE.fill(colors.bg).inner_margin(Margin {
            left: 0,
            right: 0,
            top: 8,
            bottom: 0,
        }))
        .show_inside(ui, |ui| render_bottom_nav_bar(ui, state, colors));

    if !is_narrow {
        egui::SidePanel::left("setup_wizard_sidebar")
            .resizable(false)
            .exact_width(232.0)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(colors.bg).inner_margin(Margin {
                left: 0,
                right: 10,
                top: 0,
                bottom: 0,
            }))
            .show_inside(ui, |ui| {
                render_wizard_sidebar(ui, state, snapshot, colors);
            });
    }

    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(colors.bg))
        .show_inside(ui, |ui| {
            if is_narrow {
                // Narrow mode (<1100px): compact horizontal stepper at the top
                render_horizontal_stepper(ui, state, snapshot, colors);
                ui.add_space(8.0);
            }

            shared::card_frame(colors).show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.set_height(non_neg(ui.available_height()));

                // Scrollable container for the active step content (fits 1024x600)
                egui::ScrollArea::vertical()
                    .id_salt("setup_step_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        render_step_header(ui, state.active_step, snapshot, colors);
                        ui.add_space(12.0);

                        // Disconnected warning (avoid stacking when the step has a primary warning callout)
                        if snapshot.status != SessionStatus::Connected
                            && state.active_step != SetupStep::Firmware
                        {
                            let step_has_primary_callout =
                                matches!(state.active_step, SetupStep::MotorTest | SetupStep::Esc)
                                    || (state.active_step == SetupStep::Failsafe
                                        && !snapshot.failsafe_issues.is_empty());

                            if step_has_primary_callout {
                                render_quiet_notice(
                                    ui,
                                    i18n::t(Key::SetupDisconnectedNotice),
                                    colors,
                                );
                            } else {
                                render_disconnected_banner(ui, colors);
                            }
                            ui.add_space(10.0);
                        }

                        match state.active_step {
                            SetupStep::Firmware => {
                                render_firmware_step(ui, state, session, snapshot, colors);
                            }
                            SetupStep::Frame => {
                                render_frame_step(ui, state, session, snapshot, colors);
                            }
                            SetupStep::Accel => {
                                render_accel_step(ui, session, snapshot, colors);
                            }
                            SetupStep::Level => {
                                render_level_step(ui, session, snapshot, colors);
                            }
                            SetupStep::Compass => {
                                render_compass_step(ui, state, session, snapshot, colors);
                            }
                            SetupStep::Rc => {
                                render_rc_step(ui, state, session, snapshot, colors);
                            }
                            SetupStep::FlightModes => {
                                render_flight_modes_step(ui, state, session, snapshot, colors);
                            }
                            SetupStep::Battery => {
                                render_battery_step(ui, state, session, snapshot, colors);
                            }
                            SetupStep::ServoOutputs => {
                                render_servo_outputs_step(ui, state, session, snapshot, colors);
                            }
                            SetupStep::Failsafe => {
                                render_failsafe_step(ui, state, session, snapshot, colors);
                            }
                            SetupStep::MotorTest => {
                                render_motor_test_step(ui, state, session, snapshot, colors);
                            }
                            SetupStep::Esc => {
                                render_esc_step(ui, state, snapshot, colors);
                            }
                        }

                        ui.add_space(12.0);
                    });
            });
        });

    // 4. Modal Confirmation Dialog handling
    handle_confirm_dialog(ctx, state, session, snapshot, colors);
}

// ---------------------------------------------------------------------------
// Wizard Navigation Components
// ---------------------------------------------------------------------------

fn paint_active_step_underline(painter: &egui::Painter, rect: egui::Rect, colors: &ThemeColors) {
    let inset = 12.0_f32.min(rect.width() * 0.2);
    let x0 = rect.min.x + inset;
    let x1 = rect.max.x - inset;
    if x1 <= x0 {
        return;
    }
    let y = rect.max.y - 2.0;
    for (h, alpha) in [(14.0_f32, 0.05_f32), (10.0, 0.10), (6.0, 0.18)] {
        let glow_rect = egui::Rect::from_min_max(
            Pos2::new(x0, y - h * 0.5 + 0.5),
            Pos2::new(x1, y + h * 0.5 + 0.5),
        );
        painter.rect_filled(
            glow_rect,
            CornerRadius::same(255),
            colors.accent.gamma_multiply(alpha),
        );
    }
    let line_rect = egui::Rect::from_min_max(Pos2::new(x0, y - 1.0), Pos2::new(x1, y + 1.0));
    painter.rect_filled(line_rect, CornerRadius::same(1), colors.accent);
}

fn render_wizard_sidebar(
    ui: &mut Ui,
    state: &mut SetupPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.set_height(non_neg(ui.available_height()));

        ui.label(
            RichText::new(i18n::t(Key::SetupSidebarTitle))
                .font(FontId::new(14.0, theme::semibold()))
                .color(colors.fg),
        );
        ui.add_space(8.0);

        egui::ScrollArea::vertical()
            .id_salt("setup_sidebar_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for step in SetupStep::ALL {
                    let idx = step.index();
                    let is_active = state.active_step == step;
                    let is_completed = snapshot.setup.is_step_completed(step);

                    let bg_idx = ui.painter().add(Shape::Noop);
                    let row = Frame::NONE
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.horizontal(|ui| {
                                // Step number badge
                                let badge_bg = if is_active {
                                    colors.accent.gamma_multiply(0.16)
                                } else if is_completed {
                                    colors.ok
                                } else {
                                    colors.surface2
                                };
                                let badge_fg = if is_active {
                                    colors.accent
                                } else if is_completed {
                                    colors.fg_on_solid
                                } else {
                                    colors.fg_muted
                                };

                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                                ui.painter()
                                    .rect_filled(rect, CornerRadius::same(255), badge_bg);
                                if is_completed {
                                    ui.painter().text(
                                        rect.center(),
                                        Align2::CENTER_CENTER,
                                        icons::CHECK,
                                        FontId::proportional(11.0),
                                        badge_fg,
                                    );
                                } else {
                                    ui.painter().text(
                                        rect.center(),
                                        Align2::CENTER_CENTER,
                                        format!("{}", idx + 1),
                                        FontId::new(10.5, theme::mono()),
                                        badge_fg,
                                    );
                                }

                                ui.add_space(4.0);

                                // Step title
                                let title_color = if is_active { colors.accent } else { colors.fg };
                                ui.label(
                                    RichText::new(i18n::setup_step_title(step))
                                        .font(if is_active {
                                            theme::font_body_semibold()
                                        } else {
                                            theme::font_body()
                                        })
                                        .color(title_color),
                                );
                            });
                        });
                    // The whole row is clickable, not only the title text.
                    let row_rect = row.response.rect;
                    let row_resp = row
                        .response
                        .interact(Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if row_resp.hovered() && ui.is_rect_visible(row_rect) {
                        ui.painter().set(
                            bg_idx,
                            Shape::rect_filled(
                                row_rect,
                                CornerRadius::same(8),
                                colors.surface_hover,
                            ),
                        );
                    }
                    if is_active && ui.is_rect_visible(row_rect) {
                        paint_active_step_underline(ui.painter(), row_rect, colors);
                    }
                    if row_resp.clicked() {
                        state.active_step = step;
                    }

                    ui.add_space(4.0);
                }
            });
    });
}

fn render_horizontal_stepper(
    ui: &mut Ui,
    state: &mut SetupPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let step_changed = state.last_stepper_step != Some(state.active_step);
    state.last_stepper_step = Some(state.active_step);

    Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            egui::ScrollArea::horizontal()
                .id_salt("setup_horizontal_stepper")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                        for (i, step) in SetupStep::ALL.iter().copied().enumerate() {
                            let is_active = state.active_step == step;
                            let is_completed = snapshot.setup.is_step_completed(step);

                            let label = i18n::setup_step_title(step);
                            let font = if is_active {
                                theme::font_body_semibold()
                            } else {
                                theme::font_body()
                            };
                            let text_col = if is_active {
                                colors.accent
                            } else if is_completed {
                                colors.fg
                            } else {
                                colors.fg_muted
                            };

                            let label_w = ui
                                .painter()
                                .layout_no_wrap(
                                    label.to_string(),
                                    theme::font_body_semibold(),
                                    text_col,
                                )
                                .size()
                                .x;
                            let pill_w = 8.0 + 20.0 + 6.0 + label_w + 10.0;
                            let (pill_rect, resp) =
                                ui.allocate_exact_size(vec2(pill_w, 30.0), Sense::click());
                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

                            if ui.is_rect_visible(pill_rect) {
                                let hovered = resp.hovered();
                                if hovered {
                                    ui.painter().rect_filled(
                                        pill_rect,
                                        CornerRadius::same(8),
                                        colors.surface_hover,
                                    );
                                }

                                let dot_center =
                                    Pos2::new(pill_rect.min.x + 18.0, pill_rect.center().y);
                                let (dot_bg, dot_fg) = if is_active {
                                    (colors.accent.gamma_multiply(0.16), colors.accent)
                                } else if is_completed {
                                    (colors.ok, colors.fg_on_solid)
                                } else {
                                    (colors.surface2, colors.fg_muted)
                                };
                                ui.painter().circle_filled(dot_center, 9.5, dot_bg);
                                if is_completed {
                                    ui.painter().text(
                                        dot_center,
                                        Align2::CENTER_CENTER,
                                        icons::CHECK,
                                        FontId::proportional(10.0),
                                        dot_fg,
                                    );
                                } else {
                                    ui.painter().text(
                                        dot_center,
                                        Align2::CENTER_CENTER,
                                        format!("{}", i + 1),
                                        FontId::new(10.0, theme::mono()),
                                        dot_fg,
                                    );
                                }

                                let galley =
                                    ui.painter()
                                        .layout_no_wrap(label.to_string(), font, text_col);
                                let text_pos = Pos2::new(
                                    pill_rect.min.x + 33.0,
                                    pill_rect.center().y - galley.size().y * 0.5,
                                );
                                ui.painter().galley(text_pos, galley, text_col);

                                if is_active {
                                    paint_active_step_underline(ui.painter(), pill_rect, colors);
                                }
                            }

                            if resp.clicked() {
                                state.active_step = step;
                            }
                            if step_changed && is_active {
                                resp.scroll_to_me(Some(Align::Center));
                            }

                            if i + 1 < SetupStep::ALL.len() {
                                let (conn_rect, _) =
                                    ui.allocate_exact_size(vec2(12.0, 30.0), Sense::hover());
                                if ui.is_rect_visible(conn_rect) {
                                    let line_col = if is_completed {
                                        colors.ok
                                    } else {
                                        colors.border
                                    };
                                    ui.painter().line_segment(
                                        [
                                            Pos2::new(conn_rect.min.x, conn_rect.center().y),
                                            Pos2::new(conn_rect.max.x, conn_rect.center().y),
                                        ],
                                        Stroke::new(1.5_f32, line_col),
                                    );
                                }
                            }
                        }
                    });
                });
        });
}

fn render_step_header(
    ui: &mut Ui,
    step: SetupStep,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let (pill_tone, pill_label) = if snapshot.setup.is_step_completed(step) {
        (BadgeTone::Ok, i18n::t(Key::SetupStatusCompleted))
    } else if matches!(step, SetupStep::Firmware | SetupStep::Esc) {
        (BadgeTone::Warn, i18n::t(Key::SetupStatusWaitingHardware))
    } else {
        (BadgeTone::Muted, i18n::t(Key::SetupStatusPending))
    };

    ui.horizontal(|ui| {
        ui.set_width(non_neg(ui.available_width()));

        // Left: step number chip (accent soft) + title 18 semibold + one-line description
        let (chip_rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
        if ui.is_rect_visible(chip_rect) {
            ui.painter().rect(
                chip_rect,
                CornerRadius::same(8),
                colors.accent.gamma_multiply(0.16),
                Stroke::new(1.0_f32, colors.accent.gamma_multiply(0.35)),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                chip_rect.center(),
                Align2::CENTER_CENTER,
                format!("{}", step.index() + 1),
                FontId::new(13.0, theme::mono()),
                colors.accent,
            );
        }

        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            ui.label(
                RichText::new(i18n::setup_step_title(step))
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.label(
                RichText::new(i18n::setup_step_desc(step))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            shared::status_badge(ui, colors, pill_tone, pill_label);
        });
    });
}

fn render_step_two_columns(
    ui: &mut Ui,
    colors: &ThemeColors,
    instructions: &[&str],
    draw_illustration: impl FnOnce(&mut Ui, Vec2),
    render_controls: impl FnOnce(&mut Ui),
) {
    let avail_w = non_neg(ui.available_width());
    if avail_w >= 900.0 {
        let left_w = 320.0_f32;
        let gap = 16.0_f32;
        let right_w = non_neg(avail_w - left_w - gap);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, 0.0);

            ui.allocate_ui_with_layout(vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left_w);
                render_illustration_card(ui, colors, vec2(left_w - 24.0, 224.0), draw_illustration);
            });

            ui.allocate_ui_with_layout(vec2(right_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(right_w);
                render_numbered_instructions(ui, colors, instructions);
                ui.add_space(12.0);
                render_controls(ui);
            });
        });
    } else {
        let ill_w = non_neg(avail_w - 24.0).clamp(180.0, 320.0);
        render_illustration_card(ui, colors, vec2(ill_w, 168.0), draw_illustration);
        ui.add_space(10.0);
        render_numbered_instructions(ui, colors, instructions);
        ui.add_space(10.0);
        render_controls(ui);
    }
}

fn render_illustration_card(
    ui: &mut Ui,
    colors: &ThemeColors,
    canvas_size: Vec2,
    draw_illustration: impl FnOnce(&mut Ui, Vec2),
) {
    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.vertical_centered(|ui| {
                draw_illustration(ui, canvas_size);
            });
        });
}

fn render_numbered_instructions(ui: &mut Ui, colors: &ThemeColors, instructions: &[&str]) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
        for (idx, text) in instructions.iter().enumerate() {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                let (num_rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                if ui.is_rect_visible(num_rect) {
                    ui.painter().circle_filled(
                        num_rect.center(),
                        9.5,
                        colors.accent.gamma_multiply(0.14),
                    );
                    ui.painter().text(
                        num_rect.center(),
                        Align2::CENTER_CENTER,
                        format!("{}", idx + 1),
                        FontId::new(10.5, theme::mono()),
                        colors.accent,
                    );
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(*text)
                            .font(theme::font_body())
                            .color(colors.fg),
                    )
                    .wrap(),
                );
            });
        }
    });
}

fn render_quiet_notice(ui: &mut Ui, text: &str, colors: &ThemeColors) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        ui.label(
            RichText::new(icons::INFO)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
        ui.add(
            egui::Label::new(
                RichText::new(text)
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            )
            .wrap(),
        );
    });
}

fn render_disconnected_banner(ui: &mut Ui, colors: &ThemeColors) {
    callout(
        ui,
        colors,
        BadgeTone::Warn,
        icons::SHIELD_WARNING,
        i18n::t(Key::SetupDisconnectedNotice),
    );
}

fn render_bottom_nav_bar(ui: &mut Ui, state: &mut SetupPageState, colors: &ThemeColors) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 0.0);

        let is_first = state.active_step == SetupStep::Firmware;
        let is_last = state.active_step == SetupStep::Esc;

        // Back button
        if secondary_button_enabled(
            ui,
            colors,
            &format!("{} {}", icons::CARET_LEFT, i18n::t(Key::SetupNavBack)),
            !is_first,
        )
        .clicked()
        {
            let idx = state.active_step.index();
            if idx > 0
                && let Some(&prev) = SetupStep::ALL.get(idx - 1)
            {
                state.active_step = prev;
            }
        }

        ui.label(
            RichText::new(i18n::setup_step_counter(state.active_step.index() + 1))
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );

        // Next button
        if primary_button_enabled(
            ui,
            colors,
            &format!("{} {}", i18n::t(Key::SetupNavNext), icons::CARET_RIGHT),
            !is_last,
        )
        .clicked()
        {
            let idx = state.active_step.index();
            if let Some(&next) = SetupStep::ALL.get(idx + 1) {
                state.active_step = next;
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Step 1: Firmware
// ---------------------------------------------------------------------------

fn render_firmware_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    #[cfg(target_os = "android")]
    {
        let _ = (state, session, snapshot);
        render_quiet_notice(ui, i18n::android_desktop_only_notice(), colors);
    }
    #[cfg(not(target_os = "android"))]
    render_firmware_step_desktop(ui, state, session, snapshot, colors);
}

#[cfg(not(target_os = "android"))]
fn render_firmware_step_desktop(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let detected_board_id = snapshot
        .setup
        .detected_board
        .as_ref()
        .map(|b| b.board_id)
        .filter(|&id| id != 0);
    let board_detected = snapshot.setup.detected_board.is_some();
    let is_bootloader = snapshot
        .setup
        .detected_board
        .as_ref()
        .is_some_and(|b| b.is_bootloader);

    let ill_state = FirmwareBoardState {
        board_detected,
        is_bootloader,
        is_flashing: snapshot.setup.is_flashing,
        flash_fraction: snapshot.setup.flash_progress.as_ref().map(|p| p.fraction),
        board_name: snapshot
            .setup
            .detected_board
            .as_ref()
            .map(|b| b.name.as_str()),
    };

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // One prominent callout (propeller warning); secondary info as quiet muted text.
        render_propeller_warning_banner(ui, colors);
        render_quiet_notice(ui, i18n::t(Key::SetupFwExperimentalNotice), colors);

        let instructions = [
            i18n::t(Key::SetupFwInstr1),
            i18n::t(Key::SetupFwInstr2),
            i18n::t(Key::SetupFwInstr3),
            i18n::t(Key::SetupFwInstr4),
        ];

        render_step_two_columns(
            ui,
            colors,
            &instructions,
            |ui, size| {
                illustrations::draw_firmware_board(ui, size, colors, &ill_state);
            },
            |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

                    // Board detection card
                    Frame::NONE
                        .fill(colors.surface2)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(icons::CPU).size(18.0).color(colors.accent));
                                ui.add_space(6.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(i18n::t(Key::SetupFwDetectedBoard))
                                            .size(13.0)
                                            .strong()
                                            .color(colors.fg),
                                    );
                                    if let Some(board) = &snapshot.setup.detected_board {
                                        let port_str = board
                                            .port
                                            .as_deref()
                                            .unwrap_or(i18n::t(Key::SetupFwCurrentLink));
                                        let mode_str = if board.is_bootloader {
                                            "Bootloader"
                                        } else {
                                            i18n::t(Key::ConnPortAutopilot)
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "{} — {} ({})",
                                                board.name, port_str, mode_str
                                            ))
                                            .size(12.0)
                                            .color(colors.ok),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(i18n::t(Key::SetupFwNoBoard))
                                                .size(12.0)
                                                .color(colors.fg_muted),
                                        );
                                    }
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if shared::secondary_button(
                                        ui,
                                        colors,
                                        format!(
                                            "{} {}",
                                            icons::REFRESH,
                                            i18n::t(Key::SetupFwRefresh)
                                        ),
                                    )
                                    .clicked()
                                    {
                                        session.setup_detect_board();
                                        let target_id = snapshot
                                            .setup
                                            .detected_board
                                            .as_ref()
                                            .map(|b| b.board_id);
                                        session.setup_fetch_manifest(target_id);
                                    }
                                });
                            });
                        });

                    // Release Options
                    ui.label(
                        RichText::new(i18n::t(Key::SetupFwReleaseTitle))
                            .size(13.0)
                            .strong()
                            .color(colors.fg),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(14.0, 6.0);
                        ui.radio_value(
                            &mut state.firmware_option,
                            0,
                            i18n::t(Key::SetupFwOptOfficial),
                        );
                        ui.radio_value(&mut state.firmware_option, 1, i18n::t(Key::SetupFwOptBeta));
                        ui.radio_value(&mut state.firmware_option, 2, i18n::t(Key::SetupFwOptDev));
                        ui.radio_value(
                            &mut state.firmware_option,
                            3,
                            i18n::t(Key::SetupFwOptCustom),
                        );
                    });

                    if state.firmware_option == 3 {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(i18n::t(Key::SetupFwFilePath))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut state.custom_firmware_path)
                                    .hint_text(i18n::t(Key::SetupFwFileHint)),
                            );
                        });
                    }

                    // Flashing progress
                    if let Some(prog) = &snapshot.setup.flash_progress {
                        render_flash_progress(ui, prog, colors);
                    }

                    if snapshot.status == SessionStatus::Connected && !snapshot.is_usb_link {
                        ui.add(
                            egui::Label::new(
                                RichText::new(i18n::t(Key::SetupFwUsbOnlyWarn))
                                    .font(theme::font_meta())
                                    .color(colors.danger),
                            )
                            .wrap(),
                        );
                    }

                    // Action button
                    let is_armed = snapshot.telemetry.armed == Some(true);
                    let has_board = detected_board_id.is_some();
                    let can_flash = has_board
                        && !is_armed
                        && (state.firmware_option == 3 && !state.custom_firmware_path.is_empty()
                            || state.firmware_option < 3);

                    if danger_button_enabled(ui, colors, i18n::t(Key::SetupFwFlashBtn), can_flash)
                        .clicked()
                    {
                        state.firmware_error = None;
                        state.confirm_dialog.open(
                            "flash_firmware",
                            i18n::t(Key::SetupFwFlashBtn),
                            i18n::t(Key::SetupFwFlashConfirmDesc),
                            true,
                        );
                        state.confirm_dialog.propeller_warning = true;
                    }

                    // A failed flash already shows its reason in the progress card above.
                    let flash_failed_shown =
                        snapshot.setup.flash_progress.as_ref().is_some_and(|p| {
                            p.stage == lunar_app::setup::FlashStage::Failed && p.message.is_some()
                        });
                    if let Some(err) = state.firmware_error.as_deref().or(snapshot
                        .setup
                        .firmware_error
                        .as_deref()
                        .filter(|_| !flash_failed_shown))
                    {
                        ui.label(RichText::new(err).size(12.0).color(colors.danger));
                    }
                });
            },
        );
    });
}

#[cfg(not(target_os = "android"))]
fn render_flash_progress(
    ui: &mut Ui,
    prog: &lunar_app::setup::FlashProgressUi,
    colors: &ThemeColors,
) {
    use lunar_app::setup::FlashStage;
    let failed = prog.stage == FlashStage::Failed;
    let done = prog.stage == FlashStage::Done;
    let (tone, tone_bg) = if failed {
        (colors.danger, colors.danger_bg)
    } else if done {
        (colors.ok, colors.ok_bg)
    } else {
        (colors.accent, colors.surface2)
    };
    // Only programming has a real percentage; the other stages have no measurable progress.
    let determinate = matches!(prog.stage, FlashStage::Programming | FlashStage::Done);

    Frame::NONE
        .fill(tone_bg)
        .stroke(Stroke::new(1.0_f32, tone.gamma_multiply(0.35)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.horizontal(|ui| {
                let icon = if failed {
                    crate::icons::WARNING
                } else if done {
                    crate::icons::CHECK
                } else {
                    crate::icons::CPU
                };
                ui.label(RichText::new(icon).size(15.0).color(tone));
                ui.label(
                    RichText::new(i18n::flash_stage_label(prog.stage))
                        .font(theme::font_body())
                        .strong()
                        .color(colors.fg),
                );
                if determinate && !failed {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.0}%", prog.fraction.clamp(0.0, 1.0) * 100.0))
                                .font(FontId::new(13.0, theme::mono()))
                                .color(colors.fg_muted),
                        );
                    });
                }
            });

            if !failed {
                let w = non_neg(ui.available_width());
                let (rect, _) = ui.allocate_exact_size(vec2(w, 6.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(3), colors.border);
                if determinate {
                    let frac = prog.fraction.clamp(0.0, 1.0);
                    if frac > 0.0 {
                        let mut fill = rect;
                        fill.set_width((rect.width() * frac).max(6.0));
                        p.rect_filled(fill, CornerRadius::same(3), tone);
                    }
                } else {
                    // Indeterminate: a short segment sliding back and forth.
                    let t = ui.input(|i| i.time) as f32;
                    let seg = rect.width() * 0.25;
                    let phase = (t * 0.8).fract();
                    let x = rect.left() + (rect.width() + seg) * phase - seg;
                    let seg_rect = egui::Rect::from_min_max(
                        egui::pos2(x.max(rect.left()), rect.top()),
                        egui::pos2((x + seg).min(rect.right()), rect.bottom()),
                    );
                    if seg_rect.width() > 0.0 {
                        p.rect_filled(seg_rect, CornerRadius::same(3), tone);
                    }
                    ui.ctx().request_repaint();
                }
            }

            if let Some(msg) = &prog.message {
                ui.add(
                    egui::Label::new(RichText::new(msg).font(theme::font_meta()).color(
                        if failed {
                            colors.danger
                        } else {
                            colors.fg_muted
                        },
                    ))
                    .wrap(),
                );
            }
        });
}

// ---------------------------------------------------------------------------
// Step 2: Frame
// ---------------------------------------------------------------------------

fn render_frame_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let instructions = [
        i18n::t(Key::SetupFrameInstr1),
        i18n::t(Key::SetupFrameInstr2),
        i18n::t(Key::SetupFrameInstr3),
    ];
    let frame_state = FrameDiagramState {
        frame_class: state.frame_class,
        frame_type: state.frame_type,
        highlight_motor: None,
        highlight_frame: true,
    };

    render_step_two_columns(
        ui,
        colors,
        &instructions,
        |ui, size| {
            illustrations::draw_frame_diagram(ui, size, colors, &frame_state);
        },
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 12.0);

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(20.0, 8.0);

                    // Frame Class selector
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SetupFrameClassLabel))
                                .size(13.0)
                                .strong()
                                .color(colors.fg),
                        );
                        egui::ComboBox::from_id_salt("frame_class_combo")
                            .selected_text(frame_class_name(state.frame_class))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut state.frame_class,
                                    1,
                                    i18n::t(Key::SetupFrameQuad),
                                );
                                ui.selectable_value(
                                    &mut state.frame_class,
                                    2,
                                    i18n::t(Key::SetupFrameHexa),
                                );
                                ui.selectable_value(
                                    &mut state.frame_class,
                                    3,
                                    i18n::t(Key::SetupFrameOcta),
                                );
                                ui.selectable_value(
                                    &mut state.frame_class,
                                    4,
                                    i18n::t(Key::SetupFrameOctaQuad),
                                );
                                ui.selectable_value(
                                    &mut state.frame_class,
                                    5,
                                    i18n::t(Key::SetupFrameY6),
                                );
                            });
                    });

                    // Frame Type selector
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SetupFrameTypeLabel))
                                .size(13.0)
                                .strong()
                                .color(colors.fg),
                        );
                        egui::ComboBox::from_id_salt("frame_type_combo")
                            .selected_text(frame_type_name(state.frame_type))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.frame_type, 1, "X");
                                ui.selectable_value(&mut state.frame_type, 0, "Plus +");
                                ui.selectable_value(&mut state.frame_type, 2, "V");
                                ui.selectable_value(&mut state.frame_type, 3, "H");
                            });
                    });
                });

                render_quiet_notice(
                    ui,
                    &i18n::setup_frame_notice(
                        frame_class_name(state.frame_class),
                        frame_type_name(state.frame_type),
                    ),
                    colors,
                );

                // Save button & feedback
                ui.horizontal(|ui| {
                    let connected = snapshot.status == SessionStatus::Connected;
                    if primary_button_enabled(
                        ui,
                        colors,
                        i18n::t(Key::SetupFrameSaveBtn),
                        connected,
                    )
                    .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                    .clicked()
                    {
                        session.setup_write_frame(state.frame_class, state.frame_type);
                        state.frame_save_feedback =
                            Some(i18n::t(Key::SetupFrameSavedFeedback).to_string());
                    }

                    if let Some(fb) = &state.frame_save_feedback {
                        ui.label(RichText::new(fb).size(12.0).color(colors.ok));
                    }
                });
            });
        },
    );
}

fn frame_class_name(class: i32) -> &'static str {
    match class {
        1 => i18n::t(Key::SetupFrameQuad),
        2 => i18n::t(Key::SetupFrameHexa),
        3 => i18n::t(Key::SetupFrameOcta),
        4 => i18n::t(Key::SetupFrameOctaQuad),
        5 => i18n::t(Key::SetupFrameY6),
        _ => i18n::t(Key::SetupCustom),
    }
}

fn frame_type_name(ftype: i32) -> &'static str {
    match ftype {
        0 => "Plus +",
        1 => "X",
        2 => "V",
        3 => "H",
        _ => i18n::t(Key::SetupCustom),
    }
}

// ---------------------------------------------------------------------------
// Step 3: Accel (6-position)
// ---------------------------------------------------------------------------

fn render_accel_step(
    ui: &mut Ui,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let instructions = [
        i18n::t(Key::SetupAccelInstr1),
        i18n::t(Key::SetupAccelInstr2),
        i18n::t(Key::SetupAccelInstr3),
        i18n::t(Key::SetupAccelInstr4),
    ];
    let current_pos = snapshot.setup.accel_pos.unwrap_or(1);

    render_step_two_columns(
        ui,
        colors,
        &instructions,
        |ui, size| {
            illustrations::draw_accel_poses_overview(
                ui,
                size,
                colors,
                snapshot.setup.accel_pos,
                snapshot.setup.accel_status,
            );
        },
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 12.0);

                // Vehicle live message
                if let Some(msg) = &snapshot.setup.accel_message {
                    let msg_col = match snapshot.setup.accel_status {
                        CalibStatus::Success => colors.ok,
                        CalibStatus::Failed => colors.danger,
                        _ => colors.info,
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(msg)
                                .font(theme::font_body_semibold())
                                .color(msg_col),
                        )
                        .wrap(),
                    );
                }

                // Controls
                ui.horizontal(|ui| {
                    let connected = snapshot.status == SessionStatus::Connected;
                    match snapshot.setup.accel_status {
                        CalibStatus::Idle | CalibStatus::Failed | CalibStatus::Success => {
                            if primary_button_enabled(
                                ui,
                                colors,
                                i18n::t(Key::SetupAccelStartBtn),
                                connected,
                            )
                            .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                            .clicked()
                            {
                                session.setup_start_accel();
                            }
                        }
                        CalibStatus::Running => {
                            if primary_button_enabled(
                                ui,
                                colors,
                                &i18n::setup_accel_confirm_pos(current_pos),
                                connected,
                            )
                            .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                            .clicked()
                            {
                                session.setup_send_accel_pos(current_pos);
                            }

                            if secondary_button_enabled(ui, colors, i18n::t(Key::Cancel), true)
                                .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                                .clicked()
                            {
                                session.setup_cancel_accel();
                            }
                        }
                    }
                });
            });
        },
    );
}

// ---------------------------------------------------------------------------
// Step 4: Level & Sensors (Level, Gyro, Baro)
// ---------------------------------------------------------------------------

fn render_level_step(
    ui: &mut Ui,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let connected = snapshot.status == SessionStatus::Connected;
    let roll_deg = if connected {
        snapshot.telemetry.roll_deg
    } else {
        None
    };
    let pitch_deg = if connected {
        snapshot.telemetry.pitch_deg
    } else {
        None
    };
    let level_state = LevelBoardState {
        roll_deg,
        pitch_deg,
        level_status: snapshot.setup.level_status,
        gyro_status: snapshot.setup.gyro_status,
        baro_status: snapshot.setup.baro_status,
    };
    let instructions = [
        i18n::t(Key::SetupLevelInstr1),
        i18n::t(Key::SetupLevelInstr2),
        i18n::t(Key::SetupLevelInstr3),
    ];

    render_step_two_columns(
        ui,
        colors,
        &instructions,
        |ui, size| {
            illustrations::draw_level_board(ui, size, colors, &level_state);
        },
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

                render_sensor_cal_row(
                    ui,
                    colors,
                    icons::SLIDERS,
                    i18n::t(Key::SetupLevelTitle),
                    i18n::t(Key::SetupLevelDesc),
                    snapshot.setup.level_message.as_deref(),
                    i18n::t(Key::SetupLevelBtn),
                    true,
                    connected,
                    || session.setup_calibrate_level(),
                );

                render_sensor_cal_row(
                    ui,
                    colors,
                    icons::COMPASS,
                    i18n::t(Key::SetupGyroTitle),
                    i18n::t(Key::SetupGyroDesc),
                    snapshot.setup.gyro_message.as_deref(),
                    i18n::t(Key::SetupGyroBtn),
                    false,
                    connected,
                    || session.setup_calibrate_gyro(),
                );

                render_sensor_cal_row(
                    ui,
                    colors,
                    icons::GAUGE,
                    i18n::t(Key::SetupBaroTitle),
                    i18n::t(Key::SetupBaroDesc),
                    snapshot.setup.baro_message.as_deref(),
                    i18n::t(Key::SetupBaroBtn),
                    false,
                    connected,
                    || session.setup_calibrate_baro(),
                );
            });
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn render_sensor_cal_row(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    title: &str,
    desc: &str,
    message: Option<&str>,
    button_label: &str,
    is_primary: bool,
    connected: bool,
    on_click: impl FnOnce(),
) {
    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            let row_w = non_neg(ui.available_width());
            ui.set_width(row_w);
            ui.horizontal(|ui| {
                let text_w = non_neg(row_w - 190.0).max(120.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, 0.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.label(RichText::new(icon).size(18.0).color(colors.accent));
                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(title).size(13.0).strong().color(colors.fg));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(desc).size(12.0).color(colors.fg_muted),
                                )
                                .wrap(),
                            );
                            if let Some(msg) = message {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(msg).size(11.0).color(colors.info),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    },
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let resp = if is_primary {
                        primary_button_enabled(ui, colors, button_label, connected)
                    } else {
                        secondary_button_enabled(ui, colors, button_label, connected)
                    };
                    if resp
                        .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                        .clicked()
                    {
                        on_click();
                    }
                });
            });
        });
}

// ---------------------------------------------------------------------------
// Step 5: Compass
// ---------------------------------------------------------------------------

fn render_compass_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let mut compasses: Vec<(u8, u8)> = snapshot
        .setup
        .compass_progress
        .iter()
        .map(|(&id, prog)| (id, prog.pct))
        .collect();
    compasses.sort_by_key(|&(id, _)| id);

    let instructions = [
        i18n::t(Key::SetupCompassInstr1),
        i18n::t(Key::SetupCompassInstr2),
        i18n::t(Key::SetupCompassInstr3),
        i18n::t(Key::SetupCompassInstr4),
    ];

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 14.0);

        render_step_two_columns(
            ui,
            colors,
            &instructions,
            |ui, size| {
                illustrations::draw_compass_dance(
                    ui,
                    size,
                    colors,
                    &compasses,
                    snapshot.setup.compass_status,
                );
            },
            |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

                    // Per-compass progress bars
                    if !snapshot.setup.compass_progress.is_empty() {
                        ui.label(
                            RichText::new(i18n::t(Key::SetupCompassProgressTitle))
                                .size(13.0)
                                .strong()
                                .color(colors.fg),
                        );

                        let mut sorted_ids: Vec<u8> =
                            snapshot.setup.compass_progress.keys().copied().collect();
                        sorted_ids.sort();

                        for id in sorted_ids {
                            if let Some(prog) = snapshot.setup.compass_progress.get(&id) {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(i18n::setup_compass_id(id))
                                            .size(12.0)
                                            .color(colors.fg),
                                    );
                                    ui.add(
                                        egui::ProgressBar::new((prog.pct as f32) / 100.0)
                                            .text(format!("{} %", prog.pct)),
                                    );
                                });
                            }
                        }
                    }

                    // Reboot required banner
                    if snapshot.setup.compass_reboot_required {
                        let connected = snapshot.status == SessionStatus::Connected;
                        let armed = snapshot.telemetry.armed == Some(true);
                        let can_reboot = connected && !armed;
                        let disabled_tip = if armed {
                            i18n::t(Key::RebootDisarmFirst)
                        } else {
                            i18n::t(Key::FlyConnectFirst)
                        };
                        Frame::NONE
                            .fill(colors.warn_bg)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_width(non_neg(ui.available_width()));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(icons::SHIELD_WARNING)
                                            .size(16.0)
                                            .color(colors.warn),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(i18n::t(Key::SetupCompassRebootDesc))
                                            .font(theme::font_body())
                                            .color(colors.fg),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if secondary_button_enabled(
                                            ui,
                                            colors,
                                            i18n::t(Key::SetupCompassRebootBtn),
                                            can_reboot,
                                        )
                                        .on_disabled_hover_text(disabled_tip)
                                        .clicked()
                                        {
                                            state.confirm_dialog.open(
                                                "reboot_autopilot",
                                                i18n::t(Key::RebootConfirmTitle),
                                                i18n::t(Key::RebootConfirmDesc),
                                                false,
                                            );
                                        }
                                    });
                                });
                            });
                    }

                    // Controls
                    ui.horizontal(|ui| {
                        let connected = snapshot.status == SessionStatus::Connected;
                        match snapshot.setup.compass_status {
                            CompassCalUiStatus::Idle | CompassCalUiStatus::Failed => {
                                if primary_button_enabled(
                                    ui,
                                    colors,
                                    i18n::t(Key::SetupCompassStartBtn),
                                    connected,
                                )
                                .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                                .clicked()
                                {
                                    session.setup_start_compass();
                                }
                            }
                            CompassCalUiStatus::Running => {
                                ui.label(
                                    RichText::new(i18n::t(Key::SetupCompassRunningMsg))
                                        .size(12.0)
                                        .color(colors.info),
                                );
                                if secondary_button_enabled(ui, colors, i18n::t(Key::Cancel), true)
                                    .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                                    .clicked()
                                {
                                    session.setup_cancel_compass();
                                }
                            }
                            CompassCalUiStatus::WaitingAccept => {
                                if primary_button_enabled(
                                    ui,
                                    colors,
                                    i18n::t(Key::SetupCompassAcceptBtn),
                                    connected,
                                )
                                .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                                .clicked()
                                {
                                    state.confirm_dialog.open(
                                        "compass_accept",
                                        i18n::t(Key::SetupCompassAcceptTitle),
                                        i18n::t(Key::SetupCompassAcceptDesc),
                                        true,
                                    );
                                }

                                if secondary_button_enabled(ui, colors, i18n::t(Key::Cancel), true)
                                    .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                                    .clicked()
                                {
                                    session.setup_cancel_compass();
                                }
                            }
                            CompassCalUiStatus::Success => {
                                ui.label(
                                    RichText::new(i18n::t(Key::SetupCompassSuccessMsg))
                                        .size(12.0)
                                        .color(colors.ok),
                                );
                            }
                        }
                    });
                });
            },
        );

        render_compassmot_card(ui, state, session, snapshot, colors);
    });
}

fn spawn_compassmot_param_read(
    state: &mut SetupPageState,
    session: &Session,
    ctx: &egui::Context,
    started_sys: SystemTime,
    final_status: Option<CompassMotStatusUi>,
) {
    state.compassmot_phase = CompassMotPhase::ReadingParams {
        started_sys,
        final_status,
    };
    if let (Some(rt), Some(params)) = (session.rt_handle(), session.param_client()) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        *state
            .compassmot_params_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(rx);
        let ctx_clone = ctx.clone();
        rt.spawn(async move {
            let res = lunar_app::setup::read_compassmot_params(&params).await;
            let _ = tx.send(res);
            ctx_clone.request_repaint();
        });
    } else {
        state.compassmot_phase = CompassMotPhase::Finished {
            started_sys,
            final_status,
            params: Vec::new(),
            param_error: Some(i18n::t(Key::SetupCompassMotNoParamsMsg).to_string()),
            cancelled_or_failed: true,
        };
    }
}

fn compassmot_vehicle_msgs(snapshot: &SessionSnapshot, since: SystemTime) -> Vec<String> {
    snapshot
        .events
        .iter()
        .filter(|e| e.source == EventSource::Vehicle && e.time >= since)
        .map(|e| e.text.clone())
        .collect()
}

fn has_compassmot_finish_statustext(snapshot: &SessionSnapshot, since: SystemTime) -> bool {
    compassmot_vehicle_msgs(snapshot, since).iter().any(|text| {
        let low = text.to_ascii_lowercase();
        low.contains("compassmot")
            || low.contains("interference")
            || low.contains("calibration successful")
            || low.contains("calibration cancelled")
            || low.contains("calibration failed")
    })
}

fn has_compassmot_cancel_or_fail_statustext(snapshot: &SessionSnapshot, since: SystemTime) -> bool {
    compassmot_vehicle_msgs(snapshot, since).iter().any(|text| {
        let low = text.to_ascii_lowercase();
        low.contains("cancel")
            || low.contains("fail")
            || low.contains("abort")
            || low.contains("iptal")
    })
}

fn poll_compassmot_tasks(
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    ctx: &egui::Context,
) {
    // 1. Drain start command result
    let start_outcome = {
        let mut guard = state
            .compassmot_start_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.as_mut().and_then(|rx| rx.try_recv().ok())
    };
    if let Some(res) = start_outcome {
        *state
            .compassmot_start_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        match res {
            Ok(()) => {
                if let CompassMotPhase::Starting {
                    started_at,
                    started_sys,
                } = state.compassmot_phase
                {
                    state.compassmot_phase = CompassMotPhase::Running {
                        started_at,
                        started_sys,
                        saw_status: false,
                        saw_armed: snapshot.telemetry.armed == Some(true),
                        stop_hint_shown: false,
                        last_status: None,
                    };
                }
            }
            Err(err) => {
                state.compassmot_phase = CompassMotPhase::Error {
                    title: err.message_tr,
                    detail: err.detail,
                };
            }
        }
    }

    // 2. Drain parameter readback result
    let param_outcome = {
        let mut guard = state
            .compassmot_params_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.as_mut().and_then(|rx| rx.try_recv().ok())
    };
    if let Some(res) = param_outcome {
        *state
            .compassmot_params_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        if let CompassMotPhase::ReadingParams {
            started_sys,
            final_status,
        } = state.compassmot_phase.clone()
        {
            match res {
                Ok(params) => {
                    let cancelled_or_failed =
                        has_compassmot_cancel_or_fail_statustext(snapshot, started_sys)
                            || params.is_empty();
                    state.compassmot_phase = CompassMotPhase::Finished {
                        started_sys,
                        final_status,
                        params,
                        param_error: None,
                        cancelled_or_failed,
                    };
                }
                Err(err) => {
                    state.compassmot_phase = CompassMotPhase::Finished {
                        started_sys,
                        final_status,
                        params: Vec::new(),
                        param_error: Some(err.detail),
                        cancelled_or_failed: true,
                    };
                }
            }
        }
    }

    // 3. Handle live running / disconnect / completion transitions
    let mut trigger_param_read: Option<(SystemTime, Option<CompassMotStatusUi>)> = None;
    let mut disconnected_while_active = false;

    match &mut state.compassmot_phase {
        CompassMotPhase::Starting { .. } | CompassMotPhase::ReadingParams { .. } => {
            if snapshot.status != SessionStatus::Connected {
                disconnected_while_active = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        CompassMotPhase::Running {
            started_at,
            started_sys,
            saw_status,
            saw_armed,
            last_status,
            ..
        } => {
            if snapshot.status != SessionStatus::Connected {
                disconnected_while_active = true;
            } else {
                if snapshot
                    .setup
                    .compassmot_received_at
                    .is_some_and(|t| t >= *started_at)
                {
                    *saw_status = true;
                    *last_status = snapshot.setup.compassmot_last;
                }
                if snapshot.telemetry.armed == Some(true) {
                    *saw_armed = true;
                }

                let disarmed_after_arm =
                    *saw_status && *saw_armed && snapshot.telemetry.armed == Some(false);
                let finished_via_statustext = *saw_status
                    && !*saw_armed
                    && snapshot.telemetry.armed != Some(true)
                    && snapshot
                        .setup
                        .compassmot_received_at
                        .is_some_and(|t| t.elapsed() >= Duration::from_millis(1500))
                    && has_compassmot_finish_statustext(snapshot, *started_sys);

                if disarmed_after_arm || finished_via_statustext {
                    trigger_param_read = Some((*started_sys, *last_status));
                } else {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            }
        }
        CompassMotPhase::Idle
        | CompassMotPhase::Finished { .. }
        | CompassMotPhase::Error { .. } => {}
    }

    if disconnected_while_active {
        state.compassmot_phase = CompassMotPhase::Error {
            title: i18n::t(Key::SetupCompassMotTitle).to_string(),
            detail: i18n::t(Key::SetupCompassMotDisconnectedErr).to_string(),
        };
    } else if let Some((started_sys, final_status)) = trigger_param_read {
        spawn_compassmot_param_read(state, session, ctx, started_sys, final_status);
    }
}

fn render_compassmot_bar(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    fraction: f32,
    fill_color: Color32,
    value_text: &str,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
        ui.allocate_ui_with_layout(
            vec2(104.0, 22.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new(label)
                        .font(theme::font_body())
                        .color(colors.fg),
                );
            },
        );

        let bar_w = non_neg(ui.available_width() - 140.0).clamp(90.0, 280.0);
        let (bar_rect, _) = ui.allocate_exact_size(vec2(bar_w, 14.0), Sense::hover());
        if ui.is_rect_visible(bar_rect) {
            ui.painter().rect(
                bar_rect,
                CornerRadius::same(4),
                colors.surface,
                Stroke::new(1.0_f32, colors.border),
                egui::StrokeKind::Inside,
            );
            let frac = fraction.clamp(0.0, 1.0);
            if frac > 0.005 {
                let inner = bar_rect.shrink(2.0);
                let fill_rect =
                    Rect::from_min_size(inner.min, vec2(inner.width() * frac, inner.height()));
                ui.painter()
                    .rect_filled(fill_rect, CornerRadius::same(3), fill_color);
            }
        }

        ui.label(
            RichText::new(value_text)
                .font(FontId::new(12.5, theme::mono()))
                .color(colors.fg),
        );
    });
}

fn render_compassmot_card(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let is_active = matches!(
        state.compassmot_phase,
        CompassMotPhase::Starting { .. }
            | CompassMotPhase::Running { .. }
            | CompassMotPhase::ReadingParams { .. }
    );
    if is_active {
        state.compassmot_expanded = true;
    }

    let connected = snapshot.status == SessionStatus::Connected;
    let identity = session.command_client().and_then(|c| c.identity());
    let is_armed = snapshot.telemetry.armed == Some(true)
        || session
            .command_client()
            .is_some_and(|c| c.is_armed_or_arming());
    let batt_monitor = snapshot
        .params
        .iter()
        .find(|p| p.name == "BATT_MONITOR")
        .map(|p| p.value.round() as i32);
    let precheck = check_compassmot_preconditions(identity.as_ref(), is_armed, batt_monitor);
    let mut finish_clicked = false;
    let state_finish_status = Arc::clone(&state.compassmot_finish_status);

    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));

            // Collapsible header
            let caret = if state.compassmot_expanded {
                icons::CARET_DOWN
            } else {
                icons::CARET_RIGHT
            };
            let header_resp = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    ui.label(RichText::new(caret).size(13.0).color(colors.fg_muted));
                    ui.label(
                        RichText::new(icons::COMPASS)
                            .size(16.0)
                            .color(colors.accent),
                    );
                    ui.label(
                        RichText::new(i18n::t(Key::SetupCompassMotTitle))
                            .font(theme::font_body_semibold())
                            .color(colors.fg),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        match &state.compassmot_phase {
                            CompassMotPhase::Starting { .. } | CompassMotPhase::Running { .. } => {
                                shared::status_badge(
                                    ui,
                                    colors,
                                    BadgeTone::Warn,
                                    i18n::t(Key::InstStatusWarn),
                                );
                            }
                            CompassMotPhase::ReadingParams { .. } => {
                                shared::status_badge(
                                    ui,
                                    colors,
                                    BadgeTone::Info,
                                    i18n::t(Key::SetupStatusPending),
                                );
                            }
                            CompassMotPhase::Finished {
                                cancelled_or_failed,
                                param_error,
                                ..
                            } => {
                                let (tone, label) = if *cancelled_or_failed || param_error.is_some()
                                {
                                    (BadgeTone::Danger, i18n::t(Key::SetupFlashFailed))
                                } else {
                                    (BadgeTone::Ok, i18n::t(Key::SetupStatusCompleted))
                                };
                                shared::status_badge(ui, colors, tone, label);
                            }
                            CompassMotPhase::Error { .. } => {
                                shared::status_badge(
                                    ui,
                                    colors,
                                    BadgeTone::Danger,
                                    i18n::t(Key::SetupFlashFailed),
                                );
                            }
                            CompassMotPhase::Idle => {}
                        }
                    });
                })
                .response
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);

            if header_resp.clicked() && !is_active {
                state.compassmot_expanded = !state.compassmot_expanded;
            }

            if !state.compassmot_expanded {
                return;
            }

            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

                ui.add(
                    egui::Label::new(
                        RichText::new(i18n::t(Key::SetupCompassMotDesc))
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    )
                    .wrap(),
                );

                // Current-sensor warning (non-blocking)
                if let Some(warn) = &precheck.current_sensor_warning {
                    callout(ui, colors, BadgeTone::Warn, icons::WARNING, warn);
                }

                match &mut state.compassmot_phase {
                    CompassMotPhase::Idle
                    | CompassMotPhase::Error { .. }
                    | CompassMotPhase::Finished { .. } => {
                        // Show prior error or finished result above checklist/start
                        if let CompassMotPhase::Error { title, detail } = &state.compassmot_phase {
                            callout(
                                ui,
                                colors,
                                BadgeTone::Danger,
                                icons::WARNING,
                                &format!("{title}: {detail}"),
                            );
                        } else if let CompassMotPhase::Finished {
                            started_sys,
                            final_status,
                            params,
                            param_error,
                            cancelled_or_failed,
                        } = state.compassmot_phase.clone()
                        {
                            render_compassmot_finished(
                                ui,
                                state,
                                session,
                                snapshot,
                                colors,
                                started_sys,
                                final_status,
                                &params,
                                param_error.as_deref(),
                                cancelled_or_failed,
                            );
                        }

                        // Precondition blocker when idle/not running
                        if let Some(blocker) = &precheck.blocker {
                            if connected && session.command_client().is_none() {
                                callout(
                                    ui,
                                    colors,
                                    BadgeTone::Warn,
                                    icons::LOCK,
                                    i18n::t(Key::FlyPermissionDenied),
                                );
                            } else if connected {
                                callout(
                                    ui,
                                    colors,
                                    BadgeTone::Danger,
                                    icons::SHIELD_WARNING,
                                    &blocker.detail,
                                );
                            }
                        }

                        // Mandatory 3-item safety checklist
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                            ui.checkbox(
                                &mut state.compassmot_chk_secured,
                                i18n::t(Key::SetupCompassMotChkSecured),
                            );
                            ui.checkbox(
                                &mut state.compassmot_chk_props,
                                i18n::t(Key::SetupCompassMotChkProps),
                            );
                            ui.checkbox(
                                &mut state.compassmot_chk_rc,
                                i18n::t(Key::SetupCompassMotChkRc),
                            );
                        });

                        let all_checked = state.compassmot_chk_secured
                            && state.compassmot_chk_props
                            && state.compassmot_chk_rc;
                        let can_start = connected
                            && all_checked
                            && precheck.blocker.is_none()
                            && session.calibration_client().is_some();

                        let disabled_hint = if !connected {
                            i18n::t(Key::FlyConnectFirst)
                        } else if !all_checked {
                            i18n::t(Key::SetupCompassMotCheckAllHint)
                        } else if let Some(b) = &precheck.blocker {
                            b.detail.as_str()
                        } else {
                            i18n::t(Key::FlyPermissionDenied)
                        };

                        if danger_button_enabled(
                            ui,
                            colors,
                            i18n::t(Key::SetupCompassMotStartBtn),
                            can_start,
                        )
                        .on_disabled_hover_text(disabled_hint)
                        .clicked()
                        {
                            state.confirm_dialog.open(
                                "compassmot",
                                i18n::t(Key::SetupCompassMotConfirmTitle),
                                i18n::t(Key::SetupCompassMotConfirmDesc),
                                true,
                            );
                            state.confirm_dialog.propeller_warning = true;
                        }
                    }

                    CompassMotPhase::Starting { .. } => {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                            ui.label(RichText::new(icons::ACTIVITY).size(15.0).color(colors.info));
                            ui.label(
                                RichText::new(i18n::t(Key::SetupCompassMotStartingMsg))
                                    .font(theme::font_body())
                                    .color(colors.info),
                            );
                        });
                    }

                    CompassMotPhase::Running {
                        started_at,
                        started_sys,
                        saw_status,
                        saw_armed,
                        stop_hint_shown,
                        last_status,
                    } => {
                        callout(
                            ui,
                            colors,
                            BadgeTone::Info,
                            icons::INFO,
                            i18n::t(Key::SetupCompassMotRunInstr),
                        );

                        let no_msg_for_3s = match snapshot
                            .setup
                            .compassmot_received_at
                            .filter(|&t| t >= *started_at)
                        {
                            Some(t) => t.elapsed() >= Duration::from_secs(3),
                            None => started_at.elapsed() >= Duration::from_secs(3),
                        };

                        if no_msg_for_3s {
                            let warn_text = if !*saw_status && *saw_armed {
                                i18n::t(Key::SetupCompassMotArmedByOther)
                            } else {
                                i18n::t(Key::SetupCompassMotStaleWarn)
                            };
                            callout(ui, colors, BadgeTone::Warn, icons::WARNING, warn_text);
                        }

                        if let Some(st) = last_status {
                            render_compassmot_bar(
                                ui,
                                colors,
                                i18n::t(Key::SetupCompassMotThrottleLabel),
                                st.throttle_pct / 100.0,
                                colors.accent,
                                &format!("{:.1} %", st.throttle_pct),
                            );

                            render_compassmot_bar(
                                ui,
                                colors,
                                i18n::t(Key::SetupCompassMotCurrentLabel),
                                st.current_a / 60.0,
                                colors.info,
                                &format!("{:.1} A", st.current_a),
                            );

                            let tier = compassmot_interference_tier(st.interference_pct);
                            let (int_color, tier_label) = match tier {
                                0 => (colors.ok, i18n::t(Key::SetupCompassMotTierGood)),
                                1 => (colors.warn, i18n::t(Key::SetupCompassMotTierWarn)),
                                _ => (colors.danger, i18n::t(Key::SetupCompassMotTierHigh)),
                            };
                            render_compassmot_bar(
                                ui,
                                colors,
                                i18n::t(Key::SetupCompassMotInterferenceLabel),
                                f32::from(st.interference_pct) / 100.0,
                                int_color,
                                &format!("{} %  ({tier_label})", st.interference_pct),
                            );

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                ui.label(
                                    RichText::new(i18n::t(Key::SetupCompassMotCompLabel))
                                        .font(theme::font_body())
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "X: {:.3}   Y: {:.3}   Z: {:.3}",
                                        st.comp_x, st.comp_y, st.comp_z
                                    ))
                                    .font(FontId::new(12.5, theme::mono()))
                                    .color(colors.fg),
                                );
                            });
                        } else if !no_msg_for_3s {
                            ui.label(
                                RichText::new(i18n::t(Key::SetupCompassMotWaitingData))
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            );
                        }

                        // Vehicle STATUSTEXT messages received during run
                        let msgs = compassmot_vehicle_msgs(snapshot, *started_sys);
                        if !msgs.is_empty() {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                ui.label(
                                    RichText::new(i18n::t(Key::SetupCompassMotVehicleMsgsTitle))
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                );
                                for msg in msgs.iter().rev().take(4).rev() {
                                    ui.label(
                                        RichText::new(msg)
                                            .font(theme::font_meta())
                                            .color(colors.fg),
                                    );
                                }
                            });
                        }

                        // Big Finish button: ArduCopter keeps CompassMot (and the motors) running
                        // until the GCS sends a COMMAND_ACK; only then it stops, saves and disarms.
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
                            let stop_btn = egui::Button::new(
                                RichText::new(format!(
                                    "{} {}",
                                    icons::STOP,
                                    i18n::t(Key::SetupCompassMotStopBtn)
                                ))
                                .font(theme::font_body_semibold())
                                .color(colors.fg_on_solid),
                            )
                            .fill(colors.danger_solid)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(160.0, 40.0));
                            if ui
                                .add(stop_btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                *stop_hint_shown = true;
                                finish_clicked = true;
                            }

                            if *stop_hint_shown {
                                let status = state_finish_status
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                                    .clone();
                                let (text, color) = match status {
                                    None => (
                                        i18n::t(Key::SetupCompassMotFinishSending).to_string(),
                                        colors.info,
                                    ),
                                    Some(Ok(())) => (
                                        i18n::t(Key::SetupCompassMotStopHint).to_string(),
                                        colors.warn,
                                    ),
                                    Some(Err(e)) => (
                                        format!(
                                            "{} {e}",
                                            i18n::t(Key::SetupCompassMotFinishFailed)
                                        ),
                                        colors.danger,
                                    ),
                                };
                                ui.label(
                                    RichText::new(text)
                                        .font(theme::font_body_semibold())
                                        .color(color),
                                );
                            }
                        });
                    }

                    CompassMotPhase::ReadingParams { .. } => {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                            ui.label(RichText::new(icons::REFRESH).size(15.0).color(colors.info));
                            ui.label(
                                RichText::new(i18n::t(Key::SetupCompassMotReadingParams))
                                    .font(theme::font_body())
                                    .color(colors.info),
                            );
                        });
                    }
                }
            });
        });

    if finish_clicked {
        spawn_compassmot_finish(
            session,
            ui.ctx(),
            Arc::clone(&state.compassmot_finish_status),
        );
    }
}

/// Sends the CompassMot finish (COMMAND_ACK). Never blocked by the arm state: it is the stop.
fn spawn_compassmot_finish(
    session: &Session,
    ctx: &egui::Context,
    status: Arc<Mutex<Option<Result<(), String>>>>,
) {
    *status
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    let (Some(rt), Some(calib)) = (session.rt_handle(), session.calibration_client()) else {
        *status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some(Err(i18n::t(Key::FlyNoVehicleConnected).to_string()));
        return;
    };
    let ctx = ctx.clone();
    rt.spawn(async move {
        let res = lunar_app::setup::finish_compassmot(&calib)
            .await
            .map_err(|e| e.detail);
        *status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(res);
        ctx.request_repaint();
    });
}

#[allow(clippy::too_many_arguments)]
fn render_compassmot_finished(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
    started_sys: SystemTime,
    final_status: Option<CompassMotStatusUi>,
    params: &[(String, f32)],
    param_error: Option<&str>,
    cancelled_or_failed: bool,
) {
    let ctx = ui.ctx().clone();
    Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

                ui.label(
                    RichText::new(i18n::t(Key::SetupCompassMotResultTitle))
                        .font(theme::font_body_semibold())
                        .color(colors.fg),
                );

                if let Some(err) = param_error {
                    callout(
                        ui,
                        colors,
                        BadgeTone::Danger,
                        icons::WARNING,
                        &format!("{}: {err}", i18n::t(Key::SetupCompassMotNoParamsMsg)),
                    );
                } else if cancelled_or_failed {
                    callout(
                        ui,
                        colors,
                        BadgeTone::Warn,
                        icons::WARNING,
                        i18n::t(Key::SetupCompassMotCancelledMsg),
                    );
                }

                if let Some(st) = final_status {
                    let tier = compassmot_interference_tier(st.interference_pct);
                    let int_color = match tier {
                        0 => colors.ok,
                        1 => colors.warn,
                        _ => colors.danger,
                    };
                    ui.label(
                        RichText::new(i18n::setup_compassmot_final_interference(
                            st.interference_pct,
                        ))
                        .font(FontId::new(13.0, theme::mono()))
                        .color(int_color),
                    );
                }

                if !params.is_empty() {
                    ui.label(
                        RichText::new(i18n::t(Key::SetupCompassMotSavedParamsTitle))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                    egui::Grid::new("compassmot_readback_grid")
                        .spacing(vec2(16.0, 4.0))
                        .show(ui, |ui| {
                            for (name, val) in params {
                                ui.label(
                                    RichText::new(name)
                                        .font(FontId::new(12.0, theme::mono()))
                                        .color(colors.fg),
                                );
                                let formatted = if name == "COMPASS_MOTCT" {
                                    format!("{}", val.round() as i32)
                                } else {
                                    format!("{val:.3}")
                                };
                                ui.label(
                                    RichText::new(formatted)
                                        .font(FontId::new(12.0, theme::mono()))
                                        .color(colors.fg_muted),
                                );
                                ui.end_row();
                            }
                        });
                }

                let msgs = compassmot_vehicle_msgs(snapshot, started_sys);
                if !msgs.is_empty() {
                    ui.label(
                        RichText::new(i18n::t(Key::SetupCompassMotVehicleMsgsTitle))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                    for msg in msgs.iter().rev().take(4).rev() {
                        ui.label(RichText::new(msg).font(theme::font_meta()).color(colors.fg));
                    }
                }

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    if secondary_button_enabled(
                        ui,
                        colors,
                        i18n::t(Key::SetupCompassMotRefreshParamsBtn),
                        snapshot.status == SessionStatus::Connected,
                    )
                    .clicked()
                    {
                        spawn_compassmot_param_read(
                            state,
                            session,
                            &ctx,
                            started_sys,
                            final_status,
                        );
                    }
                    if shared::secondary_button(ui, colors, i18n::t(Key::SetupCompassMotResetBtn))
                        .clicked()
                    {
                        state.compassmot_phase = CompassMotPhase::Idle;
                    }
                });
            });
        });
}

// ---------------------------------------------------------------------------
// Step 6: RC (Kumanda)
// ---------------------------------------------------------------------------

fn render_rc_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let connected = snapshot.status == SessionStatus::Connected;
    let live = connected && snapshot.setup.rc_stream_active;

    let ch_val = |ch: i32| -> u16 {
        let idx = (ch - 1).clamp(0, 15) as usize;
        let raw = snapshot.setup.rc_channels.get(idx).copied().unwrap_or(1500);
        if idx < 8 && state.rc_reversed[idx] {
            3000_u16.saturating_sub(raw).clamp(1000, 2000)
        } else {
            raw
        }
    };
    let ch_range = |ch: i32| -> Option<(u16, u16)> {
        let idx = (ch - 1).clamp(0, 15) as usize;
        let mi = snapshot.setup.rc_min.get(idx).copied().unwrap_or(0);
        let ma = snapshot.setup.rc_max.get(idx).copied().unwrap_or(0);
        (mi > 0 && ma > mi).then_some((mi, ma))
    };

    let ch_trim = |ch: i32| -> Option<u16> {
        let idx = (ch - 1).clamp(0, 15) as usize;
        let t = snapshot.setup.rc_trim.get(idx).copied().unwrap_or(0);
        (live && (800..=2200).contains(&t)).then_some(t)
    };

    let sticks_state = RcSticksState {
        live,
        throttle: ch_val(state.rc_map_throttle),
        yaw: ch_val(state.rc_map_yaw),
        pitch: ch_val(state.rc_map_pitch),
        roll: ch_val(state.rc_map_roll),
        throttle_range: ch_range(state.rc_map_throttle),
        yaw_range: ch_range(state.rc_map_yaw),
        pitch_range: ch_range(state.rc_map_pitch),
        roll_range: ch_range(state.rc_map_roll),
        throttle_trim: ch_trim(state.rc_map_throttle),
        yaw_trim: ch_trim(state.rc_map_yaw),
        pitch_trim: ch_trim(state.rc_map_pitch),
        roll_trim: ch_trim(state.rc_map_roll),
    };

    let instructions = [
        i18n::t(Key::SetupRcInstr1),
        i18n::t(Key::SetupRcInstr2),
        i18n::t(Key::SetupRcInstr3),
        i18n::t(Key::SetupRcInstr4),
    ];

    render_step_two_columns(
        ui,
        colors,
        &instructions,
        |ui, size| {
            illustrations::draw_rc_sticks(ui, size, colors, &sticks_state);
        },
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

                // 8 Live Channel Bars
                egui::Grid::new("rc_channels_grid")
                    .spacing(vec2(10.0, 6.0))
                    .show(ui, |ui| {
                        for ch in 1..=8 {
                            let idx = ch - 1;
                            let pwm = snapshot.setup.rc_channels.get(idx).copied().unwrap_or(1500);
                            let min = snapshot.setup.rc_min.get(idx).copied().unwrap_or(1000);
                            let max = snapshot.setup.rc_max.get(idx).copied().unwrap_or(2000);
                            let trim = snapshot.setup.rc_trim.get(idx).copied().unwrap_or(1500);

                            let label = match ch {
                                1 => "CH1 (Roll)",
                                2 => "CH2 (Pitch)",
                                3 => i18n::t(Key::SetupRcCh3Throttle),
                                4 => "CH4 (Yaw)",
                                _ => &format!("CH{ch}"),
                            };

                            ui.label(RichText::new(label).size(12.0).strong().color(colors.fg));

                            let frac = ((pwm as f32) - 1000.0) / 1000.0;
                            let frac_clamped = frac.clamp(0.0, 1.0);
                            ui.add(
                                egui::ProgressBar::new(frac_clamped)
                                    .desired_width(136.0)
                                    .text(format!("{pwm} µs")),
                            );

                            ui.label(
                                RichText::new(format!("Min {min}  Max {max}  Trim {trim}"))
                                    .font(FontId::new(10.5, theme::mono()))
                                    .color(colors.fg_muted),
                            );

                            if ui
                                .checkbox(
                                    &mut state.rc_reversed[idx],
                                    i18n::t(Key::SetupRcReversed),
                                )
                                .changed()
                            {
                                // Marked dirty
                            }

                            ui.end_row();
                        }
                    });

                // Calibration control buttons
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                    if !snapshot.setup.rc_is_calibrating {
                        if secondary_button_enabled(
                            ui,
                            colors,
                            i18n::t(Key::SetupRcStartCalBtn),
                            connected,
                        )
                        .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                        .clicked()
                        {
                            session.setup_start_rc_cal();
                        }
                    } else {
                        if secondary_button_enabled(
                            ui,
                            colors,
                            i18n::t(Key::SetupRcSaveTrimBtn),
                            connected,
                        )
                        .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                        .clicked()
                        {
                            session.setup_save_rc_trim();
                        }

                        if primary_button_enabled(
                            ui,
                            colors,
                            i18n::t(Key::SetupRcFinishCalBtn),
                            connected,
                        )
                        .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                        .clicked()
                        {
                            session.setup_stop_rc_cal();
                        }
                    }
                });

                // RCMAP parameter selection
                ui.label(
                    RichText::new(i18n::t(Key::SetupRcMapTitle))
                        .size(13.0)
                        .strong()
                        .color(colors.fg),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);

                    ui.label(RichText::new("Roll:").size(12.0).color(colors.fg));
                    egui::ComboBox::from_id_salt("rcmap_roll")
                        .selected_text(format!("CH{}", state.rc_map_roll))
                        .show_ui(ui, |ui| {
                            for c in 1..=8 {
                                ui.selectable_value(&mut state.rc_map_roll, c, format!("CH{c}"));
                            }
                        });

                    ui.label(RichText::new("Pitch:").size(12.0).color(colors.fg));
                    egui::ComboBox::from_id_salt("rcmap_pitch")
                        .selected_text(format!("CH{}", state.rc_map_pitch))
                        .show_ui(ui, |ui| {
                            for c in 1..=8 {
                                ui.selectable_value(&mut state.rc_map_pitch, c, format!("CH{c}"));
                            }
                        });

                    ui.label(RichText::new("Throttle:").size(12.0).color(colors.fg));
                    egui::ComboBox::from_id_salt("rcmap_throttle")
                        .selected_text(format!("CH{}", state.rc_map_throttle))
                        .show_ui(ui, |ui| {
                            for c in 1..=8 {
                                ui.selectable_value(
                                    &mut state.rc_map_throttle,
                                    c,
                                    format!("CH{c}"),
                                );
                            }
                        });

                    ui.label(RichText::new("Yaw:").size(12.0).color(colors.fg));
                    egui::ComboBox::from_id_salt("rcmap_yaw")
                        .selected_text(format!("CH{}", state.rc_map_yaw))
                        .show_ui(ui, |ui| {
                            for c in 1..=8 {
                                ui.selectable_value(&mut state.rc_map_yaw, c, format!("CH{c}"));
                            }
                        });
                });

                // Save parameters button with confirmation dialog & propeller warning
                ui.horizontal(|ui| {
                    let is_cal = snapshot.setup.rc_is_calibrating;
                    let save_resp = if is_cal {
                        secondary_button_enabled(
                            ui,
                            colors,
                            i18n::t(Key::SetupRcSaveBtn),
                            connected,
                        )
                    } else {
                        primary_button_enabled(ui, colors, i18n::t(Key::SetupRcSaveBtn), connected)
                    };

                    if save_resp
                        .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                        .clicked()
                    {
                        state.confirm_dialog.open(
                            "rc_write",
                            i18n::t(Key::SetupRcSaveBtn),
                            i18n::t(Key::SetupRcSaveConfirmDesc),
                            true,
                        );
                        state.confirm_dialog.propeller_warning = true;
                    }

                    if let Some(fb) = &state.rc_save_feedback {
                        ui.label(RichText::new(fb).size(12.0).color(colors.ok));
                    }
                });
            });
        },
    );
}

// ---------------------------------------------------------------------------
// Step 7: Flight Modes
// ---------------------------------------------------------------------------

fn render_flight_modes_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let ch_idx = (state.fltmode_ch - 1).clamp(0, 15) as usize;
    let current_pwm = snapshot.setup.rc_channels.get(ch_idx).copied().unwrap_or(0);
    let active_slot = compute_active_slot(current_pwm);
    let live = snapshot.status == SessionStatus::Connected && snapshot.setup.rc_stream_active;
    let active_mode_name = active_slot
        .and_then(|s| state.fltmodes.get((s - 1) as usize).copied())
        .map(copter_mode_name);

    let fltmode_ch = state.fltmode_ch;
    let instructions = [
        i18n::t(Key::SetupFmInstr1),
        i18n::t(Key::SetupFmInstr2),
        i18n::t(Key::SetupFmInstr3),
    ];

    let slot_modes = [
        copter_mode_name(state.fltmodes[0]),
        copter_mode_name(state.fltmodes[1]),
        copter_mode_name(state.fltmodes[2]),
        copter_mode_name(state.fltmodes[3]),
        copter_mode_name(state.fltmodes[4]),
        copter_mode_name(state.fltmodes[5]),
    ];

    let modes_state = FlightModesState {
        channel: fltmode_ch,
        current_pwm,
        active_slot,
        live,
        active_mode_name,
        slot_modes,
    };

    render_step_two_columns(
        ui,
        colors,
        &instructions,
        |ui, size| {
            illustrations::draw_flight_modes(ui, size, colors, &modes_state);
        },
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                // Flight mode channel selector
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    ui.label(
                        RichText::new(i18n::t(Key::SetupFmChannelLabel))
                            .size(13.0)
                            .strong()
                            .color(colors.fg),
                    );
                    egui::ComboBox::from_id_salt("fltmode_ch_combo")
                        .selected_text(format!("CH{}", state.fltmode_ch))
                        .show_ui(ui, |ui| {
                            for ch in 1..=8 {
                                ui.selectable_value(&mut state.fltmode_ch, ch, format!("CH{ch}"));
                            }
                        });

                    let slot_str = active_slot
                        .map(|s| format!("#{s}"))
                        .unwrap_or_else(|| "-".to_string());
                    ui.label(
                        RichText::new(format!("PWM: {current_pwm} µs"))
                            .font(FontId::new(12.0, theme::mono()))
                            .color(colors.fg_muted),
                    );
                    ui.label(
                        RichText::new(i18n::setup_fm_active_slot(&slot_str))
                            .size(12.0)
                            .strong()
                            .color(colors.info),
                    );
                });

                // 6 Flight Mode Slots
                for slot in 1..=6 {
                    let is_slot_active = active_slot == Some(slot as u8);
                    let slot_idx = slot - 1;

                    let pwm_range = match slot {
                        1 => "0 - 1230 µs",
                        2 => "1231 - 1360 µs",
                        3 => "1361 - 1490 µs",
                        4 => "1491 - 1620 µs",
                        5 => "1621 - 1749 µs",
                        _ => "1750+ µs",
                    };

                    let bg = colors.surface2;
                    let stroke = if is_slot_active {
                        Stroke::new(1.5_f32, colors.accent)
                    } else {
                        Stroke::new(1.0_f32, colors.border)
                    };

                    Frame::NONE
                        .fill(bg)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::setup_fm_slot_label(slot))
                                        .size(12.0)
                                        .strong()
                                        .color(colors.fg),
                                );
                                ui.label(
                                    RichText::new(pwm_range)
                                        .font(FontId::new(11.0, theme::mono()))
                                        .color(colors.fg_muted),
                                );

                                egui::ComboBox::from_id_salt(format!("fltmode_slot_{slot}"))
                                    .selected_text(copter_mode_name(state.fltmodes[slot_idx]))
                                    .show_ui(ui, |ui| {
                                        for (mode_id, name) in COPTER_MODES {
                                            ui.selectable_value(
                                                &mut state.fltmodes[slot_idx],
                                                *mode_id,
                                                *name,
                                            );
                                        }
                                    });

                                if is_slot_active {
                                    ui.label(
                                        RichText::new(i18n::t(Key::SetupFmSlotActive))
                                            .size(11.0)
                                            .strong()
                                            .color(colors.accent),
                                    );
                                }
                            });
                        });
                }

                ui.add_space(4.0);

                // Save button
                ui.horizontal(|ui| {
                    let connected = snapshot.status == SessionStatus::Connected;
                    if primary_button_enabled(ui, colors, i18n::t(Key::SetupFmSaveBtn), connected)
                        .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                        .clicked()
                    {
                        session.setup_write_flight_modes(state.fltmode_ch, state.fltmodes);
                        state.fltmode_save_feedback =
                            Some(i18n::t(Key::SetupFmSavedFeedback).to_string());
                    }

                    if let Some(fb) = &state.fltmode_save_feedback {
                        ui.label(RichText::new(fb).size(12.0).color(colors.ok));
                    }
                });
            });
        },
    );
}

fn copter_mode_name(mode_id: i32) -> &'static str {
    COPTER_MODES
        .iter()
        .find(|(id, _)| *id == mode_id)
        .map(|(_, name)| *name)
        .unwrap_or_else(|| i18n::t(Key::SetupUnknownMode))
}

// ---------------------------------------------------------------------------
// Step 8: Battery
// ---------------------------------------------------------------------------

fn render_battery_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let connected = snapshot.status == SessionStatus::Connected;
    let batt_state = BatteryMonitorState {
        monitor_type: state.batt_monitor,
        voltage_v: if connected {
            snapshot.telemetry.battery_voltage_v
        } else {
            None
        },
        current_a: if connected {
            snapshot.telemetry.battery_current_a
        } else {
            None
        },
    };
    let instructions = [
        i18n::t(Key::SetupBattInstr1),
        i18n::t(Key::SetupBattInstr2),
        i18n::t(Key::SetupBattInstr3),
        i18n::t(Key::SetupBattInstr4),
    ];

    render_step_two_columns(
        ui,
        colors,
        &instructions,
        |ui, size| {
            illustrations::draw_battery_monitor(ui, size, colors, &batt_state);
        },
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

                // Live telemetry readings
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let no_data = i18n::t(Key::NoData);
                            let v_str = snapshot
                                .telemetry
                                .battery_voltage_v
                                .map(|v| format!("{:.2} V", v))
                                .unwrap_or_else(|| no_data.to_string());
                            let a_str = snapshot
                                .telemetry
                                .battery_current_a
                                .map(|a| format!("{:.2} A", a))
                                .unwrap_or_else(|| no_data.to_string());
                            let pct_str = snapshot
                                .telemetry
                                .battery_remaining_pct
                                .map(|p| format!("{} %", p))
                                .unwrap_or_else(|| no_data.to_string());

                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::PopupBattVoltage))
                                        .size(11.0)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(v_str)
                                        .font(FontId::new(14.0, theme::mono()))
                                        .color(colors.fg),
                                );
                            });
                            ui.add_space(24.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::PopupBattCurrent))
                                        .size(11.0)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(a_str)
                                        .font(FontId::new(14.0, theme::mono()))
                                        .color(colors.fg),
                                );
                            });
                            ui.add_space(24.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::PopupBattRemaining))
                                        .size(11.0)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(pct_str)
                                        .font(FontId::new(14.0, theme::mono()))
                                        .color(colors.fg),
                                );
                            });
                        });
                    });

                // Battery Monitor parameters
                egui::Grid::new("battery_params_grid")
                    .spacing(vec2(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SetupBattMonitorLabel))
                                .size(12.0)
                                .color(colors.fg),
                        );
                        egui::ComboBox::from_id_salt("batt_monitor_combo")
                            .selected_text(batt_monitor_name(state.batt_monitor))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut state.batt_monitor,
                                    0,
                                    i18n::t(Key::SetupBattDisabled),
                                );
                                ui.selectable_value(
                                    &mut state.batt_monitor,
                                    3,
                                    i18n::t(Key::SetupBattVoltOnly),
                                );
                                ui.selectable_value(
                                    &mut state.batt_monitor,
                                    4,
                                    i18n::t(Key::SetupBattVoltCurr),
                                );
                            });
                        ui.end_row();

                        ui.label(
                            RichText::new(i18n::t(Key::SetupBattCapacityLabel))
                                .size(12.0)
                                .color(colors.fg),
                        );
                        ui.add(
                            egui::DragValue::new(&mut state.batt_capacity)
                                .speed(50)
                                .range(100..=100000),
                        );
                        ui.end_row();

                        ui.label(
                            RichText::new(i18n::t(Key::SetupBattVoltMultLabel))
                                .size(12.0)
                                .color(colors.fg),
                        );
                        ui.add(
                            egui::DragValue::new(&mut state.batt_volt_mult)
                                .speed(0.01)
                                .range(0.1..=100.0),
                        );
                        ui.end_row();

                        ui.label(
                            RichText::new(i18n::t(Key::SetupBattAmpPerVltLabel))
                                .size(12.0)
                                .color(colors.fg),
                        );
                        ui.add(
                            egui::DragValue::new(&mut state.batt_amp_per_vlt)
                                .speed(0.01)
                                .range(0.1..=100.0),
                        );
                        ui.end_row();
                    });

                // Voltage Calibration Calculator
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                            ui.label(
                                RichText::new(i18n::t(Key::SetupBattMeasuredLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut state.measured_voltage_input)
                                    .desired_width(96.0)
                                    .hint_text(i18n::t(Key::SetupBattMeasuredHint)),
                            );

                            if shared::secondary_button(ui, colors, i18n::t(Key::SetupBattCalcBtn))
                                .clicked()
                                && let Ok(measured) = state.measured_voltage_input.parse::<f32>()
                                && let Some(telemetry_v) = snapshot.telemetry.battery_voltage_v
                                && let Some(new_mult) =
                                    calculate_volt_mult(state.batt_volt_mult, measured, telemetry_v)
                            {
                                state.batt_volt_mult = new_mult;
                            }
                        });
                    });

                // Save button
                ui.horizontal(|ui| {
                    if primary_button_enabled(ui, colors, i18n::t(Key::SetupBattSaveBtn), connected)
                        .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                        .clicked()
                    {
                        session.setup_write_battery(
                            state.batt_monitor,
                            state.batt_capacity,
                            state.batt_volt_mult,
                            state.batt_amp_per_vlt,
                        );
                        state.batt_save_feedback =
                            Some(i18n::t(Key::SetupBattSavedFeedback).to_string());
                    }

                    if let Some(fb) = &state.batt_save_feedback {
                        ui.label(RichText::new(fb).size(12.0).color(colors.ok));
                    }
                });
            });
        },
    );
}

fn batt_monitor_name(val: i32) -> &'static str {
    match val {
        0 => i18n::t(Key::SetupBattDisabled),
        3 => i18n::t(Key::SetupBattVoltOnly),
        4 => i18n::t(Key::SetupBattVoltCurr),
        _ => i18n::t(Key::SetupCustom),
    }
}

// ---------------------------------------------------------------------------
// Step 9: Servo Outputs & Relays
// ---------------------------------------------------------------------------

fn render_servo_outputs_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let connected = snapshot.status == SessionStatus::Connected;
    let is_armed = snapshot.telemetry.armed == Some(true);
    let relays = extract_relays(&snapshot.params);

    if is_armed {
        callout(
            ui,
            colors,
            BadgeTone::Danger,
            icons::WARNING,
            i18n::t(Key::SetupServoArmedWarning),
        );
        ui.add_space(10.0);
    }

    let is_pulling = matches!(snapshot.param_pull_status, ParamPullStatus::Pulling { .. });
    if state.servo_draft.is_empty() {
        let msg = if is_pulling {
            i18n::t(Key::SetupServoPullingParams)
        } else {
            i18n::t(Key::SetupServoNoParams)
        };
        callout(ui, colors, BadgeTone::Info, icons::INFO, msg);
    } else {
        let validation_err = state
            .servo_draft
            .iter()
            .find_map(|cfg| validate_servo_output(cfg).err().map(|_| cfg.channel));

        let pending_writes = diff_servo_outputs(&state.servo_vehicle, &state.servo_draft);
        let has_changes = !pending_writes.is_empty();

        // Top action & status bar
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                    ui.label(
                        RichText::new(i18n::t(Key::SetupServoPwmStreamHint))
                            .font(theme::font_body_semibold())
                            .color(colors.fg_muted),
                    );
                    if has_changes {
                        shared::status_badge(
                            ui,
                            colors,
                            BadgeTone::Warn,
                            i18n::t(Key::SetupServoUnsavedNotice),
                        );
                    }
                });

                if let Some(ch) = validation_err {
                    ui.add_space(6.0);
                    callout(
                        ui,
                        colors,
                        BadgeTone::Danger,
                        icons::WARNING,
                        &i18n::setup_servo_validation_notice(ch),
                    );
                }

                ui.add_space(8.0);

                render_servo_table(ui, state, snapshot, colors, connected, is_armed);

                // Inline test controls when a non-motor output's Test button is open
                if let Some(test_ch) = state.servo_test_open_ch {
                    let row_is_motor = state
                        .servo_draft
                        .iter()
                        .find(|r| r.channel == test_ch)
                        .is_some_and(|r| is_motor_function(r.function));
                    if row_is_motor || is_armed || !connected {
                        state.servo_test_open_ch = None;
                    } else {
                        ui.add_space(10.0);
                        render_servo_test_strip(ui, state, session, colors, test_ch);
                    }
                }

                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);

                    let can_save = connected
                        && !is_armed
                        && has_changes
                        && validation_err.is_none()
                        && !state.servo_is_writing;
                    let save_label = if state.servo_is_writing {
                        i18n::t(Key::SetupServoSavingBtn)
                    } else {
                        i18n::t(Key::SetupServoSaveBtn)
                    };
                    if primary_button_enabled(ui, colors, save_label, can_save)
                        .on_disabled_hover_text(if is_armed {
                            i18n::t(Key::SetupServoArmedWarning)
                        } else if !connected {
                            i18n::t(Key::FlyConnectFirst)
                        } else {
                            save_label
                        })
                        .clicked()
                    {
                        if servo_changes_require_motor_confirm(
                            &state.servo_vehicle,
                            &state.servo_draft,
                        ) {
                            state.confirm_dialog.open(
                                "servo_write",
                                i18n::t(Key::SetupServoMotorConfirmTitle),
                                i18n::t(Key::SetupServoMotorConfirmDesc),
                                true,
                            );
                            state.confirm_dialog.propeller_warning = true;
                        } else {
                            dispatch_servo_write(state, session, pending_writes);
                        }
                    }

                    if secondary_button_enabled(
                        ui,
                        colors,
                        i18n::t(Key::SetupServoRevertBtn),
                        has_changes && !state.servo_is_writing,
                    )
                    .clicked()
                    {
                        state.servo_draft = state.servo_vehicle.clone();
                        state.servo_write_status = [const { None }; 16];
                        state.servo_save_feedback = None;
                    }

                    if let Some(feedback) = &state.servo_save_feedback {
                        match feedback {
                            Ok(msg) => {
                                ui.label(
                                    RichText::new(format!("{} {msg}", icons::CHECK))
                                        .size(12.0)
                                        .color(colors.ok),
                                );
                            }
                            Err(msg) => {
                                ui.label(
                                    RichText::new(format!("{} {msg}", icons::WARNING))
                                        .size(12.0)
                                        .color(colors.danger),
                                );
                            }
                        }
                    }
                });
            });
    }

    ui.add_space(12.0);
    render_relays_card(ui, state, session, colors, &relays, connected, is_armed);
}

fn render_servo_table(
    ui: &mut Ui,
    state: &mut SetupPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
    connected: bool,
    is_armed: bool,
) {
    let editable = connected && !is_armed && !state.servo_is_writing;

    egui::Grid::new("servo_outputs_table")
        .num_columns(9)
        .spacing(vec2(6.0, 6.0))
        // Not striped: the stripe colour equals the checkbox and PWM-bar track colour.
        .striped(false)
        .show(ui, |ui| {
            let hdr = |ui: &mut Ui, text: &str, w: f32| {
                ui.allocate_ui_with_layout(
                    vec2(w, 20.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new(text)
                                .size(11.0)
                                .strong()
                                .color(colors.fg_muted),
                        );
                    },
                );
            };
            hdr(ui, i18n::t(Key::SetupServoColOutput), 48.0);
            hdr(ui, i18n::t(Key::SetupServoColPwm), 96.0);
            hdr(ui, i18n::t(Key::SetupServoColFunction), 192.0);
            hdr(ui, i18n::t(Key::SetupServoColMin), 56.0);
            hdr(ui, i18n::t(Key::SetupServoColTrim), 56.0);
            hdr(ui, i18n::t(Key::SetupServoColMax), 56.0);
            hdr(ui, i18n::t(Key::SetupServoColRev), 36.0);
            hdr(ui, i18n::t(Key::SetupServoColTest), 56.0);
            hdr(ui, i18n::t(Key::SetupServoColStatus), 52.0);
            ui.end_row();

            for row in &mut state.servo_draft {
                let idx = (row.channel as usize).saturating_sub(1);
                let live_pwm = snapshot.telemetry.servo_outputs.get(idx).copied().flatten();
                let is_motor = is_motor_function(row.function);
                let row_invalid = validate_servo_output(row).is_err();

                // 1. Output number
                ui.allocate_ui_with_layout(
                    vec2(48.0, 24.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new(i18n::setup_servo_channel_label(row.channel))
                                .font(FontId::new(11.5, theme::mono()))
                                .color(if is_motor { colors.accent } else { colors.fg }),
                        );
                    },
                );

                // 2. Live PWM bar + number ("—" when absent)
                ui.allocate_ui_with_layout(
                    vec2(96.0, 24.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let (bar_rect, _) = ui.allocate_exact_size(vec2(46.0, 8.0), Sense::hover());
                        if ui.is_rect_visible(bar_rect) {
                            ui.painter().rect_filled(
                                bar_rect,
                                CornerRadius::same(3),
                                colors.surface2,
                            );
                            if let Some(pwm) = live_pwm {
                                let frac = ((f32::from(pwm) - 800.0) / 1400.0).clamp(0.0, 1.0);
                                let fill_w = (bar_rect.width() * frac).max(2.0);
                                let fill_rect = Rect::from_min_size(
                                    bar_rect.min,
                                    vec2(fill_w, bar_rect.height()),
                                );
                                ui.painter().rect_filled(
                                    fill_rect,
                                    CornerRadius::same(3),
                                    if is_motor { colors.accent } else { colors.info },
                                );
                            }
                        }
                        let pwm_str = live_pwm.map_or_else(|| "—".to_string(), |v| v.to_string());
                        ui.label(
                            RichText::new(pwm_str)
                                .font(FontId::new(11.5, theme::mono()))
                                .color(if live_pwm.is_some() {
                                    colors.fg
                                } else {
                                    colors.fg_muted
                                }),
                        );
                    },
                );

                // 3. Function selector combo
                ui.add_enabled_ui(editable, |ui| {
                    let current_text = format_servo_function(row.function);
                    egui::ComboBox::from_id_salt(("servo_func", row.channel))
                        .width(192.0)
                        .selected_text(RichText::new(current_text).size(11.5))
                        .show_ui(ui, |ui| {
                            for &(code, _name) in SERVO_FUNCTIONS {
                                let label = format_servo_function(code);
                                ui.selectable_value(&mut row.function, code, label);
                            }
                        });
                });

                // 4-6. Min / Trim / Max drag values (800..=2200)
                ui.add_enabled_ui(editable, |ui| {
                    let dv_min = egui::DragValue::new(&mut row.min)
                        .range(SERVO_PWM_MIN..=SERVO_PWM_MAX)
                        .speed(2.0);
                    ui.add_sized(vec2(56.0, 22.0), dv_min);
                });
                ui.add_enabled_ui(editable, |ui| {
                    let dv_trim = egui::DragValue::new(&mut row.trim)
                        .range(SERVO_PWM_MIN..=SERVO_PWM_MAX)
                        .speed(2.0);
                    ui.add_sized(vec2(56.0, 22.0), dv_trim);
                });
                ui.add_enabled_ui(editable, |ui| {
                    let dv_max = egui::DragValue::new(&mut row.max)
                        .range(SERVO_PWM_MIN..=SERVO_PWM_MAX)
                        .speed(2.0);
                    ui.add_sized(vec2(56.0, 22.0), dv_max);
                });

                // 7. Reversed checkbox
                ui.allocate_ui_with_layout(
                    vec2(36.0, 24.0),
                    Layout::centered_and_justified(egui::Direction::LeftToRight),
                    |ui| {
                        ui.add_enabled_ui(editable, |ui| {
                            ui.checkbox(&mut row.reversed, "");
                        });
                    },
                );

                // 8. Test button (disabled for motors & when armed/disconnected)
                ui.allocate_ui_with_layout(
                    vec2(56.0, 24.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let test_allowed = connected && !is_armed && !is_motor;
                        let is_open = state.servo_test_open_ch == Some(row.channel);
                        let label = if is_motor {
                            icons::LOCK
                        } else {
                            i18n::t(Key::SetupServoTestBtn)
                        };
                        let btn =
                            egui::Button::new(RichText::new(label).size(11.0).color(if is_open {
                                colors.accent_fg
                            } else if test_allowed {
                                colors.fg
                            } else {
                                colors.fg_muted
                            }))
                            .fill(if is_open {
                                colors.accent
                            } else {
                                colors.surface2
                            })
                            .stroke(Stroke::new(1.0_f32, colors.border))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(50.0, 22.0));

                        let resp = ui.add_enabled(test_allowed, btn);
                        let resp = if is_motor {
                            resp.on_disabled_hover_text(i18n::t(Key::SetupServoMotorLockedTooltip))
                        } else if is_armed {
                            resp.on_disabled_hover_text(i18n::t(Key::SetupServoArmedWarning))
                        } else {
                            resp
                        };
                        if resp.clicked() {
                            if is_open {
                                state.servo_test_open_ch = None;
                            } else {
                                state.servo_test_open_ch = Some(row.channel);
                                if let Some(slot) = state.servo_test_pwm.get_mut(idx) {
                                    *slot = row.trim.clamp(1000, 2000);
                                }
                            }
                        }
                    },
                );

                // 9. Per-row write/validation status
                ui.allocate_ui_with_layout(
                    vec2(52.0, 24.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        if row_invalid {
                            ui.label(
                                RichText::new(icons::WARNING)
                                    .size(13.0)
                                    .color(colors.danger),
                            )
                            .on_hover_text(i18n::t(Key::SetupServoValidationOrder));
                        } else if let Some(status) =
                            state.servo_write_status.get(idx).and_then(|s| s.as_ref())
                        {
                            match status {
                                ServoRowWriteStatus::Pending => {
                                    ui.spinner();
                                }
                                ServoRowWriteStatus::Ok => {
                                    ui.label(
                                        RichText::new(icons::CHECK).size(13.0).color(colors.ok),
                                    )
                                    .on_hover_text(i18n::t(Key::SetupServoSaveSuccess));
                                }
                                ServoRowWriteStatus::Error(err) => {
                                    ui.label(
                                        RichText::new(icons::WARNING)
                                            .size(13.0)
                                            .color(colors.danger),
                                    )
                                    .on_hover_text(err);
                                }
                            }
                        }
                    },
                );

                ui.end_row();
            }
        });
}

fn render_servo_test_strip(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    colors: &ThemeColors,
    channel: u8,
) {
    let idx = (channel as usize).saturating_sub(1);
    let Some(pwm_slot) = state.servo_test_pwm.get_mut(idx) else {
        return;
    };

    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.accent.gamma_multiply(0.4)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                let fn_label = state
                    .servo_draft
                    .iter()
                    .find(|r| r.channel == channel)
                    .map(|r| format_servo_function(r.function))
                    .unwrap_or_default();
                ui.label(
                    RichText::new(format!(
                        "{} ({fn_label})",
                        i18n::setup_servo_channel_label(channel)
                    ))
                    .font(theme::font_body_semibold())
                    .color(colors.fg),
                );
                ui.label(
                    RichText::new(i18n::t(Key::SetupServoTestPwmLabel))
                        .size(12.0)
                        .color(colors.fg_muted),
                );
                ui.add(egui::Slider::new(pwm_slot, 1000..=2000).suffix(" us"));

                let pwm_val = *pwm_slot;
                if shared::primary_button(ui, colors, i18n::t(Key::SetupServoTestSend)).clicked() {
                    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                    *state
                        .servo_test_rx
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(rx);
                    if let Some(slot) = state.servo_test_status.get_mut(idx) {
                        *slot = None;
                    }
                    session.setup_test_servo(channel, pwm_val, tx);
                }

                if shared::secondary_button(ui, colors, i18n::t(Key::SetupServoTestClose)).clicked()
                {
                    state.servo_test_open_ch = None;
                }

                if let Some(res) = state.servo_test_status.get(idx).and_then(|s| s.as_ref()) {
                    match res {
                        Ok(ack) => {
                            ui.label(
                                RichText::new(format!("{} {ack}", icons::CHECK))
                                    .size(12.0)
                                    .color(colors.ok),
                            );
                        }
                        Err(err) => {
                            ui.label(
                                RichText::new(format!("{} {err}", icons::WARNING))
                                    .size(12.0)
                                    .color(colors.danger),
                            );
                        }
                    }
                }
            });
        });
}

fn render_relays_card(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    colors: &ThemeColors,
    relays: &[RelayInfo],
    connected: bool,
    is_armed: bool,
) {
    Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.label(
                RichText::new(i18n::t(Key::SetupServoRelaysTitle))
                    .font(theme::font_card_title())
                    .color(colors.fg),
            );
            ui.add_space(6.0);

            if relays.is_empty() {
                ui.label(
                    RichText::new(i18n::t(Key::SetupServoRelaysEmpty))
                        .size(12.0)
                        .color(colors.fg_muted),
                );
                return;
            }

            let relay_enabled = connected && !is_armed;
            egui::Grid::new("servo_relays_grid")
                .num_columns(5)
                .spacing(vec2(10.0, 6.0))
                .show(ui, |ui| {
                    for relay in relays {
                        ui.label(
                            RichText::new(i18n::setup_servo_relay_title(relay.number))
                                .font(theme::font_body_semibold())
                                .color(colors.fg),
                        );
                        let pin_txt = relay.pin.map_or_else(
                            || format!("{} —", i18n::t(Key::SetupServoRelayPinPrefix)),
                            |p| format!("{} {p}", i18n::t(Key::SetupServoRelayPinPrefix)),
                        );
                        ui.label(
                            RichText::new(pin_txt)
                                .font(FontId::new(11.5, theme::mono()))
                                .color(colors.fg_muted),
                        );

                        if secondary_button_enabled(
                            ui,
                            colors,
                            i18n::t(Key::SetupServoRelayOn),
                            relay_enabled,
                        )
                        .on_disabled_hover_text(if is_armed {
                            i18n::t(Key::SetupServoArmedWarning)
                        } else {
                            i18n::t(Key::FlyConnectFirst)
                        })
                        .clicked()
                        {
                            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                            *state
                                .relay_rx
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(rx);
                            if let Some(slot) = state.relay_status.get_mut(relay.instance as usize)
                            {
                                *slot = None;
                            }
                            session.setup_set_relay(relay.instance, true, tx);
                        }

                        if secondary_button_enabled(
                            ui,
                            colors,
                            i18n::t(Key::SetupServoRelayOff),
                            relay_enabled,
                        )
                        .on_disabled_hover_text(if is_armed {
                            i18n::t(Key::SetupServoArmedWarning)
                        } else {
                            i18n::t(Key::FlyConnectFirst)
                        })
                        .clicked()
                        {
                            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                            *state
                                .relay_rx
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(rx);
                            if let Some(slot) = state.relay_status.get_mut(relay.instance as usize)
                            {
                                *slot = None;
                            }
                            session.setup_set_relay(relay.instance, false, tx);
                        }

                        if let Some(res) = state
                            .relay_status
                            .get(relay.instance as usize)
                            .and_then(|s| s.as_ref())
                        {
                            match res {
                                Ok(ack) => {
                                    ui.label(
                                        RichText::new(format!("{} {ack}", icons::CHECK))
                                            .size(11.5)
                                            .color(colors.ok),
                                    );
                                }
                                Err(err) => {
                                    ui.label(
                                        RichText::new(format!("{} {err}", icons::WARNING))
                                            .size(11.5)
                                            .color(colors.danger),
                                    );
                                }
                            }
                        } else {
                            ui.label("");
                        }

                        ui.end_row();
                    }
                });
        });
}

fn dispatch_servo_write(
    state: &mut SetupPageState,
    session: &Session,
    writes: Vec<ServoParamWrite>,
) {
    if writes.is_empty() {
        return;
    }
    state.servo_write_status = [const { None }; 16];
    for w in &writes {
        if let Some(slot) = state
            .servo_write_status
            .get_mut((w.channel as usize).saturating_sub(1))
        {
            *slot = Some(ServoRowWriteStatus::Pending);
        }
    }
    state.servo_is_writing = true;
    state.servo_save_feedback = None;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    *state
        .servo_write_rx
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(rx);
    session.setup_write_servo_params(writes, tx);
}

fn poll_servo_tasks(state: &mut SetupPageState, ctx: &egui::Context) {
    let mut finish_write = false;
    {
        let mut guard = state
            .servo_write_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(rx) = guard.as_mut() {
            while let Ok(upd) = rx.try_recv() {
                match upd {
                    ServoWriteUpdate::Row { channel, status } => {
                        if let Some(slot) = state
                            .servo_write_status
                            .get_mut((channel as usize).saturating_sub(1))
                        {
                            *slot = Some(status);
                        }
                        ctx.request_repaint();
                    }
                    ServoWriteUpdate::Finished => {
                        state.servo_is_writing = false;
                        let had_errors = state
                            .servo_write_status
                            .iter()
                            .any(|s| matches!(s, Some(ServoRowWriteStatus::Error(_))));
                        state.servo_save_feedback = Some(if had_errors {
                            Err(i18n::t(Key::SetupServoSaveFailed).to_string())
                        } else {
                            Ok(i18n::t(Key::SetupServoSaveSuccess).to_string())
                        });
                        finish_write = true;
                        ctx.request_repaint();
                    }
                }
            }
        }
        if finish_write {
            *guard = None;
        }
    }

    let mut clear_test_rx = false;
    {
        let mut guard = state
            .servo_test_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(rx) = guard.as_mut() {
            while let Ok((ch, res)) = rx.try_recv() {
                if let Some(slot) = state
                    .servo_test_status
                    .get_mut((ch as usize).saturating_sub(1))
                {
                    *slot = Some(res.map_err(|e| e.to_string()));
                }
                clear_test_rx = true;
                ctx.request_repaint();
            }
        }
        if clear_test_rx {
            *guard = None;
        }
    }

    let mut clear_relay_rx = false;
    {
        let mut guard = state
            .relay_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(rx) = guard.as_mut() {
            while let Ok((instance, res)) = rx.try_recv() {
                if let Some(slot) = state.relay_status.get_mut(instance as usize) {
                    *slot = Some(res.map_err(|e| e.to_string()));
                }
                clear_relay_rx = true;
                ctx.request_repaint();
            }
        }
        if clear_relay_rx {
            *guard = None;
        }
    }
}

// ---------------------------------------------------------------------------
// Step 9: Failsafe
// ---------------------------------------------------------------------------

fn render_failsafe_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let thr_action_label = if state.fs_thr_enable == 0 {
        i18n::t(Key::SetupIllFsOff)
    } else {
        "RTL"
    };
    let gcs_action_label = if state.fs_gcs_enable == 0 {
        i18n::t(Key::SetupIllFsOff)
    } else {
        "RTL"
    };
    let batt_enabled = state.batt_fs_low_act != 0 || state.batt_fs_crt_act != 0;
    let batt_action_label = if !batt_enabled {
        i18n::t(Key::SetupIllFsOff)
    } else if state.batt_fs_low_act == 1 && state.batt_fs_crt_act == 1 {
        i18n::t(Key::SetupIllFsActionLand)
    } else if state.batt_fs_low_act == 2
        && (state.batt_fs_crt_act == 0 || state.batt_fs_crt_act == 2)
        || (state.batt_fs_low_act == 0 && state.batt_fs_crt_act == 2)
    {
        "RTL"
    } else {
        i18n::t(Key::SetupFsActionRtlLand)
    };
    let fence_action_label = if state.fence_enable == 0 {
        i18n::t(Key::SetupIllFsOff)
    } else if state.fence_action == 2 || state.fence_action == 4 {
        i18n::t(Key::SetupIllFsActionLand)
    } else if state.fence_action == 3 {
        "RTL"
    } else {
        i18n::t(Key::SetupFsActionRtlLand)
    };
    let fs_state = FailsafeFlowState {
        params_loaded: state.fs_initialized,
        thr_enabled: state.fs_thr_enable != 0,
        gcs_enabled: state.fs_gcs_enable != 0,
        batt_enabled,
        fence_enabled: state.fence_enable != 0,
        thr_value: state.fs_thr_value,
        gcs_enable: state.fs_gcs_enable,
        batt_low_volt: state.batt_low_volt,
        batt_crt_volt: state.batt_crt_volt,
        fence_alt_max: state.fence_alt_max,
        thr_action_label,
        gcs_action_label,
        batt_action_label,
        fence_action_label,
    };
    let instructions = [
        i18n::t(Key::SetupFsInstr1),
        i18n::t(Key::SetupFsInstr2),
        i18n::t(Key::SetupFsInstr3),
    ];

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // Failsafe issues warning banner (at most one callout on this step)
        if !snapshot.failsafe_issues.is_empty() {
            let lines: Vec<String> = snapshot
                .failsafe_issues
                .iter()
                .map(|issue| format!("- {}: {}", issue.param, issue.message_tr))
                .collect();
            let text = i18n::setup_fs_warnings_banner(&lines.join("\n"));
            callout(ui, colors, BadgeTone::Warn, icons::WARNING, &text);
        }

        render_step_two_columns(
            ui,
            colors,
            &instructions,
            |ui, size| {
                illustrations::draw_failsafe_flow(ui, size, colors, &fs_state);
            },
            |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

                    egui::Grid::new("failsafe_params_grid")
                        .spacing(vec2(12.0, 6.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(i18n::t(Key::SetupFsThrEnableLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            egui::ComboBox::from_id_salt("fs_thr_enable")
                                .selected_text(if state.fs_thr_enable == 1 {
                                    i18n::t(Key::SetupFsEnabledRtl)
                                } else {
                                    i18n::t(Key::SetupBattDisabled)
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut state.fs_thr_enable,
                                        1,
                                        i18n::t(Key::SetupFsEnabled1),
                                    );
                                    ui.selectable_value(
                                        &mut state.fs_thr_enable,
                                        0,
                                        i18n::t(Key::SetupBattDisabled),
                                    );
                                });
                            ui.end_row();

                            ui.label(
                                RichText::new(i18n::t(Key::SetupFsThrValLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::DragValue::new(&mut state.fs_thr_value)
                                    .speed(1)
                                    .range(800..=1200),
                            );
                            ui.end_row();

                            ui.label(
                                RichText::new(i18n::t(Key::SetupFsGcsEnableLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            egui::ComboBox::from_id_salt("fs_gcs_enable")
                                .selected_text(if state.fs_gcs_enable == 1 {
                                    i18n::t(Key::SetupFsEnabledRtl)
                                } else {
                                    i18n::t(Key::SetupBattDisabled)
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut state.fs_gcs_enable,
                                        1,
                                        i18n::t(Key::SetupFsEnabled1),
                                    );
                                    ui.selectable_value(
                                        &mut state.fs_gcs_enable,
                                        0,
                                        i18n::t(Key::SetupBattDisabled),
                                    );
                                });
                            ui.end_row();

                            ui.label(
                                RichText::new(i18n::t(Key::SetupFsLowVoltLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::DragValue::new(&mut state.batt_low_volt)
                                    .speed(0.1)
                                    .range(5.0..=60.0),
                            );
                            ui.end_row();

                            ui.label(
                                RichText::new(i18n::t(Key::SetupFsCritVoltLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::DragValue::new(&mut state.batt_crt_volt)
                                    .speed(0.1)
                                    .range(5.0..=60.0),
                            );
                            ui.end_row();

                            ui.label(
                                RichText::new(i18n::t(Key::SetupFsFenceEnableLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            egui::ComboBox::from_id_salt("fence_enable")
                                .selected_text(if state.fence_enable == 1 {
                                    i18n::t(Key::SetupFsEnabled1)
                                } else {
                                    i18n::t(Key::SetupBattDisabled)
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut state.fence_enable,
                                        1,
                                        i18n::t(Key::SetupFsEnabled1),
                                    );
                                    ui.selectable_value(
                                        &mut state.fence_enable,
                                        0,
                                        i18n::t(Key::SetupBattDisabled),
                                    );
                                });
                            ui.end_row();

                            ui.label(
                                RichText::new(i18n::t(Key::SetupFsMaxAltLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::DragValue::new(&mut state.fence_alt_max)
                                    .speed(5)
                                    .range(10..=1000),
                            );
                            ui.end_row();
                        });

                    // Save button
                    ui.horizontal(|ui| {
                        let connected = snapshot.status == SessionStatus::Connected;
                        if primary_button_enabled(
                            ui,
                            colors,
                            i18n::t(Key::SetupFsSaveBtn),
                            connected,
                        )
                        .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                        .clicked()
                        {
                            session.setup_write_failsafe(
                                state.fs_thr_enable,
                                state.fs_thr_value,
                                state.fs_gcs_enable,
                                state.batt_fs_low_act,
                                state.batt_low_volt,
                                state.batt_fs_crt_act,
                                state.batt_crt_volt,
                                state.fence_enable,
                                state.fence_action,
                                state.fence_alt_max,
                            );
                            state.fs_save_feedback =
                                Some(i18n::t(Key::SetupFsSavedFeedback).to_string());
                        }

                        if let Some(fb) = &state.fs_save_feedback {
                            ui.label(RichText::new(fb).size(12.0).color(colors.ok));
                        }
                    });
                });
            },
        );
    });
}

// ---------------------------------------------------------------------------
// Step 10: Motor Test
// ---------------------------------------------------------------------------

fn render_motor_test_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    _session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    // Always the frame the vehicle reports, never the unsaved selection of the frame step.
    let vehicle = vehicle_frame(snapshot);
    let (frame_class, frame_type) = vehicle.unwrap_or((state.frame_class, state.frame_type));
    let motor_count = illustrations::frame_motors(frame_class, frame_type).len() as u8;
    let frame_supported = vehicle.is_some() && motor_count > 0;
    if motor_count > 0 && !(1..=motor_count).contains(&state.motor_test_motor) {
        state.motor_test_motor = 1;
    }
    // The session reports the test sequence it sent; show it as the diagram's motor number.
    let seq_to_num = |seq: u8| -> u8 {
        illustrations::motor_num_for_test_seq(frame_class, frame_type, seq).unwrap_or(seq)
    };
    let highlight_motor = match &snapshot.setup.motor_test {
        MotorTestUiStatus::Testing { motor } => seq_to_num(*motor),
        _ => state.motor_test_motor,
    };
    let frame_state = FrameDiagramState {
        frame_class,
        frame_type,
        highlight_motor: Some(highlight_motor),
        highlight_frame: false,
    };
    let instructions = [
        i18n::t(Key::SetupMotorInstr1),
        i18n::t(Key::SetupMotorInstr2),
        i18n::t(Key::SetupMotorInstr3),
        i18n::t(Key::SetupMotorInstr4),
    ];

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // Mandatory Propeller Warning (the one prominent callout on this step)
        render_propeller_warning_banner(ui, colors);

        render_step_two_columns(
            ui,
            colors,
            &instructions,
            |ui, size| {
                illustrations::draw_frame_diagram(ui, size, colors, &frame_state);
            },
            |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

                    let is_armed = snapshot.telemetry.armed == Some(true);
                    if is_armed {
                        ui.add(
                            egui::Label::new(
                                RichText::new(i18n::t(Key::SetupMotorArmedErr))
                                    .font(theme::font_body_semibold())
                                    .color(colors.danger),
                            )
                            .wrap(),
                        );
                    }

                    // Frame as reported by the vehicle (FRAME_CLASS / FRAME_TYPE)
                    match vehicle {
                        Some((class, ftype)) if motor_count > 0 => {
                            ui.label(
                                RichText::new(format!(
                                    "{}: {}  ·  FRAME_CLASS {class}, FRAME_TYPE {ftype}",
                                    i18n::t(Key::SetupMotorFrameDetected),
                                    illustrations::frame_short_label(class, ftype),
                                ))
                                .size(12.0)
                                .color(colors.fg_muted),
                            );
                        }
                        Some(_) => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(i18n::t(Key::SetupMotorFrameUnsupported))
                                        .size(12.0)
                                        .color(colors.warn),
                                )
                                .wrap(),
                            );
                        }
                        None => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(i18n::t(Key::SetupMotorFrameWaiting))
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                )
                                .wrap(),
                            );
                        }
                    }

                    // Motor selection buttons: one per motor on the vehicle's frame
                    ui.label(
                        RichText::new(i18n::t(Key::SetupMotorSelectLabel))
                            .size(13.0)
                            .strong()
                            .color(colors.fg),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for m in 1..=motor_count {
                            let is_sel = state.motor_test_motor == m;
                            let seq_letter =
                                illustrations::motor_test_seq(frame_class, frame_type, m)
                                    .map(|s| char::from(b'A' + s.saturating_sub(1)))
                                    .unwrap_or('?');
                            let btn = egui::Button::new(
                                RichText::new(format!("{m}"))
                                    .font(FontId::new(13.0, theme::mono()))
                                    .color(if is_sel { colors.accent_fg } else { colors.fg }),
                            )
                            .fill(if is_sel {
                                colors.accent
                            } else {
                                colors.surface2
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(36.0, 32.0));

                            if ui
                                .add_enabled(frame_supported, btn)
                                .on_hover_text(format!(
                                    "{}: {seq_letter}",
                                    i18n::t(Key::SetupMotorTestOrderHint)
                                ))
                                .clicked()
                            {
                                state.motor_test_motor = m;
                            }
                        }
                    });

                    // Throttle and Duration Sliders (capped at 20 % and 5 s)
                    egui::Grid::new("motor_test_sliders")
                        .spacing(vec2(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(i18n::t(Key::SetupMotorThrottleLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::Slider::new(&mut state.motor_test_throttle, 1.0..=20.0)
                                    .text("%"),
                            );
                            ui.end_row();

                            ui.label(
                                RichText::new(i18n::t(Key::SetupMotorDurationLabel))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::Slider::new(&mut state.motor_test_duration, 1.0..=5.0)
                                    .text(i18n::t(Key::SetupSecondsUnit)),
                            );
                            ui.end_row();
                        });

                    // Motor test status feedback
                    match &snapshot.setup.motor_test {
                        MotorTestUiStatus::Testing { motor } => {
                            ui.label(
                                RichText::new(i18n::setup_motor_testing(seq_to_num(*motor)))
                                    .size(12.0)
                                    .color(colors.info),
                            );
                        }
                        MotorTestUiStatus::Completed { motor } => {
                            ui.label(
                                RichText::new(i18n::setup_motor_completed(seq_to_num(*motor)))
                                    .size(12.0)
                                    .color(colors.ok),
                            );
                        }
                        MotorTestUiStatus::Failed { motor, reason } => {
                            ui.label(
                                RichText::new(i18n::setup_motor_failed(seq_to_num(*motor), reason))
                                    .size(12.0)
                                    .color(colors.danger),
                            );
                        }
                        MotorTestUiStatus::Idle => {}
                    }

                    // Action button with Slide-to-confirm and propeller warning
                    let connected = snapshot.status == SessionStatus::Connected;
                    let start_btn_label = i18n::setup_motor_start_btn(state.motor_test_motor);
                    if danger_button_enabled(
                        ui,
                        colors,
                        &start_btn_label,
                        connected && !is_armed && frame_supported,
                    )
                    .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                    .clicked()
                    {
                        state.confirm_dialog.open(
                            "motor_test",
                            start_btn_label,
                            i18n::setup_motor_confirm_desc(
                                state.motor_test_motor,
                                state.motor_test_throttle,
                                state.motor_test_duration,
                            ),
                            true,
                        );
                        state.confirm_dialog.propeller_warning = true;
                    }
                });
            },
        );
    });
}

// ---------------------------------------------------------------------------
// Step 11: ESC
// ---------------------------------------------------------------------------

fn render_esc_step(
    ui: &mut Ui,
    state: &mut SetupPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let instructions = [
        i18n::t(Key::SetupEscInstr1),
        i18n::t(Key::SetupEscInstr2),
        i18n::t(Key::SetupEscInstr3),
        i18n::t(Key::SetupEscInstr4),
        i18n::t(Key::SetupEscInstr5),
    ];

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // Propeller warning (the one prominent callout on this step)
        render_propeller_warning_banner(ui, colors);
        render_quiet_notice(ui, i18n::t(Key::SetupEscExperimentalNotice), colors);

        render_step_two_columns(
            ui,
            colors,
            &instructions,
            |ui, size| {
                illustrations::draw_esc_calibration(ui, size, colors);
            },
            |ui| {
                let connected = snapshot.status == SessionStatus::Connected;
                let is_armed = snapshot.telemetry.armed == Some(true);

                if is_armed {
                    ui.label(
                        RichText::new(i18n::t(Key::SetupEscArmedErr))
                            .font(theme::font_body_semibold())
                            .color(colors.danger),
                    );
                    ui.add_space(6.0);
                }

                if danger_button_enabled(
                    ui,
                    colors,
                    i18n::t(Key::SetupEscStartBtn),
                    connected && !is_armed,
                )
                .on_disabled_hover_text(i18n::t(Key::FlyConnectFirst))
                .clicked()
                {
                    state.confirm_dialog.open(
                        "esc_cal",
                        i18n::t(Key::SetupEscConfirmTitle),
                        i18n::t(Key::SetupEscConfirmDesc),
                        true,
                    );
                    state.confirm_dialog.propeller_warning = true;
                }
            },
        );
    });
}

// ---------------------------------------------------------------------------
// Common Helper Banners
// ---------------------------------------------------------------------------

fn render_propeller_warning_banner(ui: &mut Ui, colors: &ThemeColors) {
    callout(
        ui,
        colors,
        BadgeTone::Danger,
        icons::SHIELD_WARNING,
        i18n::t(Key::SetupPropellerBanner),
    );
}

fn primary_button_enabled(
    ui: &mut Ui,
    colors: &ThemeColors,
    text: &str,
    enabled: bool,
) -> egui::Response {
    if enabled {
        shared::primary_button(ui, colors, text)
    } else {
        let btn = egui::Button::new(
            RichText::new(text)
                .color(colors.fg_muted.gamma_multiply(0.55))
                .font(theme::font_body_semibold()),
        )
        .fill(colors.accent.gamma_multiply(0.30))
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(vec2(0.0, 32.0));
        ui.add_enabled(false, btn)
    }
}

fn secondary_button_enabled(
    ui: &mut Ui,
    colors: &ThemeColors,
    text: &str,
    enabled: bool,
) -> egui::Response {
    if enabled {
        shared::secondary_button(ui, colors, text)
    } else {
        let btn = egui::Button::new(
            RichText::new(text)
                .color(colors.fg_muted.gamma_multiply(0.55))
                .font(theme::font_body()),
        )
        .fill(colors.surface2.gamma_multiply(0.60))
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(vec2(0.0, 32.0));
        ui.add_enabled(false, btn)
    }
}

fn danger_button_enabled(
    ui: &mut Ui,
    colors: &ThemeColors,
    text: &str,
    enabled: bool,
) -> egui::Response {
    if enabled {
        shared::danger_button(ui, colors, text)
    } else {
        let btn = egui::Button::new(
            RichText::new(text)
                .color(colors.danger.gamma_multiply(0.45))
                .font(theme::font_body_semibold()),
        )
        .fill(colors.danger_bg.gamma_multiply(0.50))
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(vec2(0.0, 32.0));
        ui.add_enabled(false, btn)
    }
}

// ---------------------------------------------------------------------------
// Parameter Syncing Helper
// ---------------------------------------------------------------------------

/// `(FRAME_CLASS, FRAME_TYPE)` as reported by the connected vehicle, once both are known.
fn vehicle_frame(snapshot: &SessionSnapshot) -> Option<(i32, i32)> {
    let get = |name: &str| {
        snapshot
            .params
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.value.round() as i32)
    };
    Some((get("FRAME_CLASS")?, get("FRAME_TYPE")?))
}

fn sync_parameters_if_needed(state: &mut SetupPageState, snapshot: &SessionSnapshot) {
    if snapshot.status != SessionStatus::Connected && state.servo_initialized {
        state.servo_vehicle.clear();
        state.servo_draft.clear();
        state.servo_initialized = false;
        state.servo_pull_requested = false;
        state.servo_test_open_ch = None;
        state.servo_write_status = [const { None }; 16];
        state.servo_save_feedback = None;
        state.servo_is_writing = false;
    }

    if snapshot.params.is_empty() {
        return;
    }

    let fresh_servos = extract_servo_outputs(&snapshot.params);
    if !fresh_servos.is_empty() {
        if !state.servo_initialized {
            state.servo_vehicle = fresh_servos.clone();
            state.servo_draft = fresh_servos;
            state.servo_initialized = true;
        } else {
            let old_vehicle = std::mem::replace(&mut state.servo_vehicle, fresh_servos.clone());
            for fresh in &fresh_servos {
                let was_in_old = old_vehicle.iter().find(|r| r.channel == fresh.channel);
                match state
                    .servo_draft
                    .iter_mut()
                    .find(|r| r.channel == fresh.channel)
                {
                    Some(draft_row) => {
                        if let Some(prev) = was_in_old
                            && draft_row == prev
                        {
                            *draft_row = *fresh;
                        }
                    }
                    None => {
                        state.servo_draft.push(*fresh);
                    }
                }
            }
            state.servo_draft.sort_by_key(|r| r.channel);
        }
    }

    // Follow the vehicle's frame: initialise once both params arrived, and re-sync whenever
    // the vehicle reports a different frame (after a write, reboot or another vehicle).
    if let Some(frame) = vehicle_frame(snapshot)
        && (!state.frame_initialized || state.frame_last_vehicle != Some(frame))
    {
        (state.frame_class, state.frame_type) = frame;
        state.frame_last_vehicle = Some(frame);
        state.frame_initialized = true;
    }

    if !state.rc_initialized {
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "RCMAP_ROLL") {
            state.rc_map_roll = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "RCMAP_PITCH") {
            state.rc_map_pitch = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "RCMAP_THROTTLE") {
            state.rc_map_throttle = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "RCMAP_YAW") {
            state.rc_map_yaw = p.value.round() as i32;
        }
        for ch in 1..=8 {
            let name = format!("RC{ch}_REVERSED");
            if let Some(p) = snapshot.params.iter().find(|p| p.name == name) {
                state.rc_reversed[ch - 1] = p.value.round() as i32 == 1;
            }
            let name_min = format!("RC{ch}_MIN");
            if let Some(p) = snapshot.params.iter().find(|p| p.name == name_min) {
                let v = p.value.round() as u16;
                if (800..=2200).contains(&v) {
                    state.rc_min[ch - 1] = v;
                }
            }
            let name_max = format!("RC{ch}_MAX");
            if let Some(p) = snapshot.params.iter().find(|p| p.name == name_max) {
                let v = p.value.round() as u16;
                if (800..=2200).contains(&v) {
                    state.rc_max[ch - 1] = v;
                }
            }
            let name_trim = format!("RC{ch}_TRIM");
            if let Some(p) = snapshot.params.iter().find(|p| p.name == name_trim) {
                let v = p.value.round() as u16;
                if (800..=2200).contains(&v) {
                    state.rc_trim[ch - 1] = v;
                }
            }
        }
        state.rc_initialized = true;
    }

    if !state.fltmode_initialized {
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "FLTMODE_CH") {
            state.fltmode_ch = p.value.round() as i32;
        }
        for slot in 1..=6 {
            let name = format!("FLTMODE{slot}");
            if let Some(p) = snapshot.params.iter().find(|p| p.name == name) {
                state.fltmodes[slot - 1] = p.value.round() as i32;
            }
        }
        state.fltmode_initialized = true;
    }

    if !state.batt_initialized {
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "BATT_MONITOR") {
            state.batt_monitor = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "BATT_CAPACITY") {
            state.batt_capacity = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "BATT_VOLT_MULT") {
            state.batt_volt_mult = p.raw_f32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "BATT_AMP_PERVLT") {
            state.batt_amp_per_vlt = p.raw_f32;
        }
        state.batt_initialized = true;
    }

    if !state.fs_initialized {
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "FS_THR_ENABLE") {
            state.fs_thr_enable = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "FS_THR_VALUE") {
            state.fs_thr_value = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "FS_GCS_ENABLE") {
            state.fs_gcs_enable = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "BATT_FS_LOW_ACT") {
            state.batt_fs_low_act = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "BATT_LOW_VOLT") {
            state.batt_low_volt = p.raw_f32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "BATT_FS_CRT_ACT") {
            state.batt_fs_crt_act = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "BATT_CRT_VOLT") {
            state.batt_crt_volt = p.raw_f32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "FENCE_ENABLE") {
            state.fence_enable = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "FENCE_ACTION") {
            state.fence_action = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "FENCE_ALT_MAX") {
            state.fence_alt_max = p.value.round() as i32;
        }
        state.fs_initialized = true;
    }
}

// ---------------------------------------------------------------------------
// Confirmation Dialog Dispatcher
// ---------------------------------------------------------------------------

fn handle_confirm_dialog(
    ctx: &egui::Context,
    state: &mut SetupPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    if !state.confirm_dialog.is_open {
        return;
    }

    match render_confirm_dialog(ctx, &mut state.confirm_dialog, colors) {
        DialogResult::Confirmed { action_id, .. } => match action_id {
            "motor_test" => {
                // ArduPilot's MAV_CMD_DO_MOTOR_TEST addresses motors by test sequence
                // (clockwise from the nose), not by motor number. Map the motor number the
                // user picked on the diagram through the vehicle's real frame; never send
                // a test when the frame is unknown.
                if let Some(seq) = vehicle_frame(snapshot).and_then(|(class, ftype)| {
                    illustrations::motor_test_seq(class, ftype, state.motor_test_motor)
                }) {
                    session.setup_motor_test(
                        seq,
                        state.motor_test_throttle,
                        state.motor_test_duration,
                    );
                }
            }
            "esc_cal" => {
                session.setup_write_esc_calibration();
            }
            "compass_accept" => {
                session.setup_accept_compass();
            }
            "reboot_autopilot" => {
                if snapshot.status == SessionStatus::Connected
                    && snapshot.telemetry.armed != Some(true)
                {
                    session.setup_reboot_autopilot();
                }
            }
            "compassmot" => {
                let calib = session.calibration_client();
                let cmd = session.command_client();
                let params = session.param_client();
                if let (Some(rt), Some(cal), Some(c), Some(p)) =
                    (session.rt_handle(), calib, cmd, params)
                {
                    *state
                        .compassmot_finish_status
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    state.compassmot_phase = CompassMotPhase::Starting {
                        started_at: Instant::now(),
                        started_sys: SystemTime::now(),
                    };
                    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                    *state
                        .compassmot_start_rx
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(rx);
                    let ctx_clone = ctx.clone();
                    rt.spawn(async move {
                        let res = lunar_app::setup::start_compassmot(&cal, &c, &p).await;
                        let _ = tx.send(res);
                        ctx_clone.request_repaint();
                    });
                } else {
                    let detail = if snapshot.status != SessionStatus::Connected {
                        i18n::t(Key::FlyNoVehicleConnected).to_string()
                    } else {
                        i18n::t(Key::FlyPermissionDenied).to_string()
                    };
                    state.compassmot_phase = CompassMotPhase::Error {
                        title: i18n::t(Key::SetupCompassMotTitle).to_string(),
                        detail,
                    };
                }
            }
            "rc_write" => {
                let mut min = state.rc_min;
                let mut max = state.rc_max;
                let mut trim = state.rc_trim;
                let mut calibrated = [false; 8];
                for i in 0..8 {
                    let s_min = snapshot.setup.rc_min.get(i).copied().unwrap_or(0);
                    let s_trim = snapshot.setup.rc_trim.get(i).copied().unwrap_or(0);
                    let s_max = snapshot.setup.rc_max.get(i).copied().unwrap_or(0);
                    if s_max.saturating_sub(s_min) >= 200 {
                        calibrated[i] = true;
                        min[i] = s_min;
                        max[i] = s_max;
                        trim[i] = if s_min < s_trim && s_trim < s_max {
                            s_trim
                        } else {
                            (s_min + s_max) / 2
                        };
                    }
                }
                session.setup_write_rc_params(
                    state.rc_map_roll,
                    state.rc_map_pitch,
                    state.rc_map_throttle,
                    state.rc_map_yaw,
                    state.rc_reversed,
                    min,
                    max,
                    trim,
                    calibrated,
                );
            }
            "servo_write" => {
                if state
                    .servo_draft
                    .iter()
                    .all(|r| validate_servo_output(r).is_ok())
                    && snapshot.status == SessionStatus::Connected
                    && snapshot.telemetry.armed != Some(true)
                {
                    let writes = diff_servo_outputs(&state.servo_vehicle, &state.servo_draft);
                    dispatch_servo_write(state, session, writes);
                }
            }
            "flash_firmware" => {
                let target_board_id = snapshot
                    .setup
                    .detected_board
                    .as_ref()
                    .map(|b| b.board_id)
                    .filter(|&id| id != 0);

                if let Some(board_id) = target_board_id {
                    let source_type = if state.firmware_option == 3 {
                        "file".to_string()
                    } else {
                        "manifest".to_string()
                    };
                    let source = match state.firmware_option {
                        3 => state.custom_firmware_path.clone(),
                        1 => "beta".to_string(),
                        2 => "dev".to_string(),
                        _ => "official".to_string(),
                    };
                    session.setup_flash_firmware(source_type, source, Some(board_id));
                } else {
                    state.firmware_error = Some(i18n::t(Key::SetupFwErrNoBoard).to_string());
                }
            }
            _ => {}
        },
        DialogResult::Closed | DialogResult::None => {}
    }
}
