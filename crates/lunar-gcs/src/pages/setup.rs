//! Setup (Kurulum) page implementation in native Rust/egui (N6).
//!
//! 11-step wizard for ArduPilot vehicle setup:
//! 1. Firmware
//! 2. Ã‡erÃ§eve (Frame)
//! 3. Ä°vmeÃ¶lÃ§er (Accel 6-axis)
//! 4. Seviye & sensÃ¶rler (Level, Gyro, Baro)
//! 5. Pusula (Compass)
//! 6. Kumanda (RC channels, min/max/trim, reverse, RCMAP)
//! 7. UÃ§uÅŸ modlarÄ± (Flight modes FLTMODE_CH, FLTMODE1..6)
//! 8. GÃ¼Ã§ & batarya (Battery)
//! 9. Failsafe & coÄŸrafi Ã§it
//! 10. Motor testi (Motor test with safety caps)
//! 11. ESC kalibrasyonu

use std::f32::consts::PI;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Ui, vec2,
};
use lunar_app::{
    CalibStatus, CompassCalUiStatus, MotorTestUiStatus, Session, SessionSnapshot, SessionStatus,
    SetupStep, calculate_volt_mult, compute_active_slot,
};

use crate::icons;
use crate::theme::ThemeColors;
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::shared::{BadgeTone, callout, non_neg};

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

    // Step 10: Motor Test
    pub motor_test_motor: u8,
    pub motor_test_throttle: f32,
    pub motor_test_duration: f32,

    // Navigation and stream state
    pub last_stream_step: Option<SetupStep>,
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

            last_stream_step: None,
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

    // 2. Manage RC channel streaming when on RC or FlightModes step
    let needs_rc_stream = matches!(state.active_step, SetupStep::Rc | SetupStep::FlightModes);
    if state.last_stream_step != Some(state.active_step) {
        session.setup_set_rc_stream(needs_rc_stream);
        state.last_stream_step = Some(state.active_step);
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
        .show_inside(ui, |ui| render_bottom_nav_bar(ui, state, colors));

    if !is_narrow {
        egui::SidePanel::left("setup_wizard_sidebar")
            .resizable(false)
            .exact_width(220.0)
            .show_inside(ui, |ui| {
                render_wizard_sidebar(ui, state, snapshot, colors);
            });
    }

    egui::CentralPanel::default().show_inside(ui, |ui| {
        if is_narrow {
            // Narrow mode (<1100px): top combo box for step selection
            render_narrow_step_selector(ui, state, snapshot, colors);
            ui.separator();
        }

        // Scrollable container for the active step content (fits 1024x600)
        egui::ScrollArea::vertical()
            .id_salt("setup_step_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                render_step_header(ui, state.active_step, colors);
                ui.add_space(12.0);

                // Disconnected warning (informational for all steps except firmware)
                if snapshot.status != SessionStatus::Connected
                    && state.active_step != SetupStep::Firmware
                {
                    render_disconnected_banner(ui, colors);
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

                ui.add_space(24.0);
            });
    });

    // 4. Modal Confirmation Dialog handling
    handle_confirm_dialog(ctx, state, session, snapshot, colors);
}

// ---------------------------------------------------------------------------
// Wizard Navigation Components
// ---------------------------------------------------------------------------

fn render_wizard_sidebar(
    ui: &mut Ui,
    state: &mut SetupPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    ui.allocate_ui_with_layout(
        vec2(220.0, non_neg(ui.available_height() - 50.0)),
        Layout::top_down(Align::Min),
        |ui| {
            ui.add_space(8.0);
            ui.label(
                RichText::new("Kurulum adÄ±mlarÄ±")
                    .size(14.0)
                    .strong()
                    .color(colors.fg),
            );
            ui.add_space(8.0);

            for step in SetupStep::ALL {
                let idx = step.index();
                let is_active = state.active_step == step;
                let is_completed = snapshot.setup.is_step_completed(step);

                let bg_color = if is_active {
                    colors.surface2
                } else {
                    Color32::TRANSPARENT
                };
                let stroke = if is_active {
                    Stroke::new(1.0_f32, colors.info)
                } else {
                    Stroke::NONE
                };

                let row = Frame::NONE
                    .fill(bg_color)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.horizontal(|ui| {
                            // Step number badge
                            let badge_bg = if is_active {
                                colors.info
                            } else if is_completed {
                                colors.ok
                            } else {
                                colors.surface
                            };
                            let badge_fg = if is_active || is_completed {
                                colors.fg_on_solid
                            } else {
                                colors.fg_muted
                            };

                            let (rect, _) =
                                ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(3), badge_bg);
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
                                    FontId::proportional(10.0),
                                    badge_fg,
                                );
                            }

                            ui.add_space(4.0);

                            // Step title
                            let title_color = if is_active { colors.info } else { colors.fg };
                            ui.label(
                                RichText::new(step.title_tr())
                                    .size(12.0)
                                    .strong()
                                    .color(title_color),
                            );
                        });
                    });
                // The whole row is clickable, not only the title text.
                if row
                    .response
                    .interact(Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    state.active_step = step;
                }

                ui.add_space(2.0);
            }
        },
    );
}

fn render_narrow_step_selector(
    ui: &mut Ui,
    state: &mut SetupPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("AdÄ±m:")
                .size(13.0)
                .strong()
                .color(colors.fg_muted),
        );

        let current_title = format!(
            "{}. {}",
            state.active_step.index() + 1,
            state.active_step.title_tr()
        );

        egui::ComboBox::from_id_salt("setup_step_combo")
            .selected_text(RichText::new(current_title).size(13.0).color(colors.fg))
            .show_ui(ui, |ui| {
                for step in SetupStep::ALL {
                    let completed = snapshot.setup.is_step_completed(step);
                    let label = if completed {
                        format!("{} {}. {}", icons::CHECK, step.index() + 1, step.title_tr())
                    } else {
                        format!("{}. {}", step.index() + 1, step.title_tr())
                    };

                    let is_selected = state.active_step == step;
                    if ui
                        .selectable_value(&mut state.active_step, step, label)
                        .clicked()
                        && !is_selected
                    {
                        // Active step changed
                    }
                }
            });
    });
}

fn render_step_header(ui: &mut Ui, step: SetupStep, colors: &ThemeColors) {
    ui.vertical(|ui| {
        ui.label(
            RichText::new(format!("{}. {}", step.index() + 1, step.title_tr()))
                .size(18.0)
                .strong()
                .color(colors.fg),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(step.desc_tr())
                .size(12.0)
                .color(colors.fg_muted),
        );
    });
}

fn render_disconnected_banner(ui: &mut Ui, colors: &ThemeColors) {
    callout(
        ui,
        colors,
        BadgeTone::Warn,
        icons::SHIELD_WARNING,
        "AraÃ§ baÄŸlÄ± deÄŸil â€” ayarlarÄ± gÃ¶rÃ¼ntÃ¼lemek ve kalibrasyon yapmak iÃ§in araca baÄŸlanÄ±n.",
    );
}

fn render_bottom_nav_bar(ui: &mut Ui, state: &mut SetupPageState, colors: &ThemeColors) {
    ui.separator();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 0.0);

        let is_first = state.active_step == SetupStep::Firmware;
        let is_last = state.active_step == SetupStep::Esc;

        // Geri button
        let back_btn = egui::Button::new(
            RichText::new(format!("{} Geri", icons::CARET_LEFT))
                .size(13.0)
                .color(if is_first { colors.fg_muted } else { colors.fg }),
        )
        .min_size(vec2(80.0, 36.0));

        if ui.add_enabled(!is_first, back_btn).clicked() {
            let idx = state.active_step.index();
            if idx > 0
                && let Some(&prev) = SetupStep::ALL.get(idx - 1)
            {
                state.active_step = prev;
            }
        }

        ui.label(
            RichText::new(format!("AdÄ±m {} / 11", state.active_step.index() + 1))
                .size(12.0)
                .color(colors.fg_muted),
        );

        // Ä°leri button
        let next_btn = egui::Button::new(
            RichText::new(format!("Ä°leri {}", icons::CARET_RIGHT))
                .size(13.0)
                .color(if is_last {
                    colors.fg_muted
                } else {
                    colors.fg_on_solid
                }),
        )
        .fill(if is_last {
            colors.surface2
        } else {
            colors.info
        })
        .min_size(vec2(80.0, 36.0));

        if ui.add_enabled(!is_last, next_btn).clicked() {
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
        ui.add_space(8.0);

        // Hardware pending warning
        render_hardware_pending_notice(ui, "Firmware yÃ¼kleme donanÄ±m bekliyor â€” gerÃ§ek kartta henÃ¼z denenmedi.", colors);

        // Propeller warning banner
        render_propeller_warning_banner(ui, colors);

        // Non-USB warning
        if snapshot.status == SessionStatus::Connected && !snapshot.is_usb_link {
            callout(
                ui,
                colors,
                BadgeTone::Danger,
                icons::SHIELD_WARNING,
                "Telemetri veya kablosuz baÄŸlantÄ± Ã¼zerinden firmware yÃ¼klenemez. KartÄ± USB kablo ile baÄŸlayÄ±n.",
            );
        }

        // Board detection card
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::CPU).size(18.0).color(colors.info));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("AlgÄ±lanan otopilot kartÄ±").size(13.0).strong().color(colors.fg));
                        if let Some(board) = &snapshot.setup.detected_board {
                            let port_str = board.port.as_deref().unwrap_or("Mevcut baÄŸlantÄ±");
                            let mode_str = if board.is_bootloader { "Bootloader" } else { "Otopilot" };
                            ui.label(
                                RichText::new(format!("{} â€” {} ({})", board.name, port_str, mode_str))
                                    .size(12.0)
                                    .color(colors.ok),
                            );
                        } else {
                            ui.label(
                                RichText::new("BaÄŸlÄ± kart algÄ±lanamadÄ±. USB kablosunu kontrol edin.")
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            );
                        }
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(format!("{} Yenile", icons::REFRESH)).clicked() {
                            session.setup_detect_board();
                            let target_id = snapshot.setup.detected_board.as_ref().map(|b| b.board_id);
                            session.setup_fetch_manifest(target_id);
                        }
                    });
                });
            });

        // Release Options
        ui.label(RichText::new("YÃ¼klenecek sÃ¼rÃ¼m").size(13.0).strong().color(colors.fg));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(16.0, 0.0);
            ui.radio_value(&mut state.firmware_option, 0, "Resmi sÃ¼rÃ¼m (Official)");
            ui.radio_value(&mut state.firmware_option, 1, "Beta sÃ¼rÃ¼m");
            ui.radio_value(&mut state.firmware_option, 2, "GeliÅŸtirici (Dev)");
            ui.radio_value(&mut state.firmware_option, 3, "Ã–zel .apj dosyasÄ±");
        });

        if state.firmware_option == 3 {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Dosya yolu:").size(12.0).color(colors.fg));
                ui.add(egui::TextEdit::singleline(&mut state.custom_firmware_path).hint_text("C:\\yol\\arducopter.apj"));
            });
        }

        // Flashing progress
        if let Some(prog) = &snapshot.setup.flash_progress {
            render_flash_progress(ui, prog, colors);
        }

        // Action button
        let detected_board_id = snapshot
            .setup
            .detected_board
            .as_ref()
            .map(|b| b.board_id)
            .filter(|&id| id != 0);

        let is_armed = snapshot.telemetry.armed == Some(true);
        let has_board = detected_board_id.is_some();
        let can_flash = has_board
            && !is_armed
            && (state.firmware_option == 3 && !state.custom_firmware_path.is_empty()
                || state.firmware_option < 3);

        let flash_btn = if can_flash {
            egui::Button::new(
                RichText::new("Firmware yÃ¼kle")
                    .size(13.0)
                    .strong()
                    .color(colors.fg_on_solid),
            )
            .fill(colors.danger)
            .min_size(vec2(160.0, 36.0))
        } else {
            egui::Button::new(
                RichText::new("Firmware yÃ¼kle")
                    .size(13.0)
                    .strong()
                    .color(colors.fg_muted),
            )
            .fill(colors.surface2)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .min_size(vec2(160.0, 36.0))
        };

        if ui.add_enabled(can_flash, flash_btn).clicked() {
            state.firmware_error = None;
            state.confirm_dialog.open(
                "flash_firmware",
                "Firmware yÃ¼kle",
                "Otopilota yeni firmware yazÄ±lacak. Kart bootloader moduna geÃ§ecek ve mevcut baÄŸlantÄ± kesilecektir.",
                true,
            );
            state.confirm_dialog.propeller_warning = true;
        }

        if let Some(err) = state
            .firmware_error
            .as_deref()
            .or(snapshot.setup.firmware_error.as_deref())
        {
            ui.label(RichText::new(err).size(12.0).color(colors.danger));
        }
    });
}

fn render_flash_progress(
    ui: &mut Ui,
    prog: &lunar_app::setup::FlashProgressUi,
    colors: &ThemeColors,
) {
    let frame_response = Frame::NONE
        .fill(colors.info_bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(format!("AÅŸama: {}", prog.stage.label_tr()))
                        .size(12.0)
                        .strong()
                        .color(colors.info),
                );
                ui.add(egui::ProgressBar::new(prog.fraction).show_percentage());
                if let Some(msg) = &prog.message {
                    ui.label(RichText::new(msg).size(11.0).color(colors.fg_muted));
                }
            });
        });
    let rect = frame_response.response.rect;
    let bar_rect = Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + 3.0, rect.bottom()));
    ui.painter()
        .rect_filled(bar_rect, CornerRadius::same(2), colors.info);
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 12.0);

        ui.horizontal(|ui| {
            // Frame Class selector
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Ã‡erÃ§eve sÄ±nÄ±fÄ± (FRAME_CLASS)")
                        .size(13.0)
                        .strong()
                        .color(colors.fg),
                );
                egui::ComboBox::from_id_salt("frame_class_combo")
                    .selected_text(frame_class_name(state.frame_class))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.frame_class, 1, "Quad (4 motor)");
                        ui.selectable_value(&mut state.frame_class, 2, "Hexa (6 motor)");
                        ui.selectable_value(&mut state.frame_class, 3, "Octa (8 motor)");
                        ui.selectable_value(
                            &mut state.frame_class,
                            4,
                            "OctaQuad (8 motor koaksiyel)",
                        );
                        ui.selectable_value(&mut state.frame_class, 5, "Y6 (6 motor Y-tipi)");
                    });
            });

            ui.add_space(20.0);

            // Frame Type selector
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Ã‡erÃ§eve tipi (FRAME_TYPE)")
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

        // Visual Painter Diagram of the selected frame
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {} Motor DÃ¼zeni",
                            frame_class_name(state.frame_class),
                            frame_type_name(state.frame_type)
                        ))
                        .size(13.0)
                        .strong()
                        .color(colors.fg),
                    );
                    ui.add_space(8.0);

                    let (rect, _) = ui.allocate_exact_size(vec2(180.0, 180.0), Sense::hover());
                    draw_frame_diagram(
                        ui.painter(),
                        rect,
                        state.frame_class,
                        state.frame_type,
                        colors,
                    );
                });
            });

        // Save button & feedback
        ui.horizontal(|ui| {
            let connected = snapshot.status == SessionStatus::Connected;
            let save_btn = egui::Button::new(
                RichText::new("Ã‡erÃ§eve parametrelerini kaydet")
                    .size(13.0)
                    .strong()
                    .color(colors.accent_fg),
            )
            .fill(colors.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(3))
            .min_size(vec2(0.0, 32.0));

            if ui
                .add_enabled(connected, save_btn)
                .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                .clicked()
            {
                session.setup_write_frame(state.frame_class, state.frame_type);
                state.frame_save_feedback = Some("Parametreler otopilota gÃ¶nderildi.".to_string());
            }

            if let Some(fb) = &state.frame_save_feedback {
                ui.label(RichText::new(fb).size(12.0).color(colors.ok));
            }
        });
    });
}

fn frame_class_name(class: i32) -> &'static str {
    match class {
        1 => "Quad (4 motor)",
        2 => "Hexa (6 motor)",
        3 => "Octa (8 motor)",
        4 => "OctaQuad (8 motor koaksiyel)",
        5 => "Y6 (6 motor Y-tipi)",
        _ => "Ã–zel",
    }
}

fn frame_type_name(ftype: i32) -> &'static str {
    match ftype {
        0 => "Plus +",
        1 => "X",
        2 => "V",
        3 => "H",
        _ => "Ã–zel",
    }
}

fn draw_frame_diagram(
    painter: &egui::Painter,
    rect: Rect,
    frame_class: i32,
    frame_type: i32,
    colors: &ThemeColors,
) {
    let center = rect.center();
    let radius = (rect.width().min(rect.height()) * 0.42).max(0.0);

    // Background circle
    painter.circle_stroke(center, radius, Stroke::new(1.0_f32, colors.border));

    // Center body
    painter.circle_filled(center, 18.0, colors.surface2);
    painter.circle_stroke(center, 18.0, Stroke::new(1.5_f32, colors.border));

    // Forward direction arrow pointing UP
    let arrow_top = Pos2::new(center.x, center.y - 14.0);
    painter.arrow(
        Pos2::new(center.x, center.y + 4.0),
        vec2(0.0, -18.0),
        Stroke::new(2.5_f32, colors.info),
    );
    painter.text(
        arrow_top,
        Align2::CENTER_BOTTOM,
        "Ã–N",
        FontId::proportional(10.0),
        colors.info,
    );

    // Motor positions: (x_offset, y_offset, motor_number, is_ccw)
    let motors: Vec<(f32, f32, u8, bool)> = match (frame_class, frame_type) {
        // Quad X: 1: FR (CCW), 2: RL (CCW), 3: FL (CW), 4: RR (CW)
        (1, 1) | (_, 1) => vec![
            (0.707, -0.707, 1, true),   // Front Right
            (-0.707, 0.707, 2, true),   // Rear Left
            (-0.707, -0.707, 3, false), // Front Left
            (0.707, 0.707, 4, false),   // Rear Right
        ],
        // Quad Plus: 1: Front (CCW), 2: Rear (CCW), 3: Left (CW), 4: Right (CW)
        (1, 0) | (_, 0) => vec![
            (0.0, -1.0, 1, true),  // Front
            (0.0, 1.0, 2, true),   // Rear
            (-1.0, 0.0, 3, false), // Left
            (1.0, 0.0, 4, false),  // Right
        ],
        // Hexa X: 6 motors
        (2, _) => {
            let mut list = Vec::new();
            for i in 0..6 {
                let angle = (i as f32) * (PI / 3.0) - (PI / 6.0);
                list.push((angle.cos(), angle.sin(), (i + 1) as u8, i % 2 == 0));
            }
            list
        }
        _ => vec![
            (0.707, -0.707, 1, true),
            (-0.707, 0.707, 2, true),
            (-0.707, -0.707, 3, false),
            (0.707, 0.707, 4, false),
        ],
    };

    for (dx, dy, num, is_ccw) in motors {
        let pos = Pos2::new(center.x + dx * radius, center.y + dy * radius);

        // Arm
        painter.line_segment([center, pos], Stroke::new(2.0_f32, colors.fg_muted));

        // Motor circle
        let motor_color = if is_ccw { colors.info } else { colors.ok };
        painter.circle_filled(pos, 14.0, colors.surface);
        painter.circle_stroke(pos, 14.0, Stroke::new(2.0_f32, motor_color));

        // Motor number
        painter.text(
            pos,
            Align2::CENTER_CENTER,
            format!("{num}"),
            FontId::proportional(11.0),
            colors.fg,
        );

        // Rotation indicator text
        let rot_str = if is_ccw { "CCW" } else { "CW" };
        painter.text(
            Pos2::new(pos.x, pos.y + 16.0),
            Align2::CENTER_TOP,
            rot_str,
            FontId::proportional(8.0),
            motor_color,
        );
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 12.0);

        // Instructions
        ui.label(
            RichText::new("AracÄ± belirtilen 6 pozisyona sÄ±rayla getirin ve her pozisyonda sabit tutarak Pozisyonu Onayla butonuna basÄ±n.")
                .size(12.0)
                .color(colors.fg),
        );

        // Vehicle live message
        if let Some(msg) = &snapshot.setup.accel_message {
            callout(ui, colors, BadgeTone::Info, icons::INFO, msg);
        }

        // 6 Position Cards in a 3-column grid
        let current_pos = snapshot.setup.accel_pos.unwrap_or(1);
        for row in [1..=3_u32, 4..=6_u32] {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for pos in row {
                    let is_active = snapshot.setup.accel_status == CalibStatus::Running
                        && snapshot.setup.accel_pos == Some(pos);
                    let is_done = (snapshot
                        .setup
                        .accel_pos
                        .is_some_and(|p| p > pos)
                        && snapshot.setup.accel_status == CalibStatus::Running)
                        || snapshot.setup.accel_status == CalibStatus::Success;

                    render_accel_position_card(ui, pos, is_active, is_done, colors);
                }
            });
            ui.add_space(12.0);
        }

        // Controls
        ui.horizontal(|ui| {
            let connected = snapshot.status == SessionStatus::Connected;
            match snapshot.setup.accel_status {
                CalibStatus::Idle | CalibStatus::Failed | CalibStatus::Success => {
                    let btn_start = egui::Button::new(
                        RichText::new("Ä°vmeÃ¶lÃ§er kalibrasyonunu baÅŸlat")
                            .size(13.0)
                            .strong()
                            .color(colors.accent_fg),
                    )
                    .fill(colors.accent)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(3))
                    .min_size(vec2(180.0, 36.0));

                    if ui
                        .add_enabled(connected, btn_start)
                        .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                        .clicked()
                    {
                        session.setup_start_accel();
                    }
                }
                CalibStatus::Running => {
                    let btn_next = egui::Button::new(
                        RichText::new(format!("Pozisyonu onayla (#{current_pos})"))
                            .size(13.0)
                            .strong()
                            .color(colors.fg_on_solid),
                    )
                    .fill(colors.ok)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(3))
                    .min_size(vec2(180.0, 36.0));

                    if ui
                        .add_enabled(connected, btn_next)
                        .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                        .clicked()
                    {
                        session.setup_send_accel_pos(current_pos);
                    }

                    let btn_cancel = egui::Button::new("Ä°ptal")
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(3))
                        .min_size(vec2(0.0, 36.0));

                    if ui
                        .add_enabled(true, btn_cancel)
                        .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                        .clicked()
                    {
                        session.setup_cancel_accel();
                    }
                }
            }
        });
    });
}

fn render_accel_position_card(
    ui: &mut Ui,
    pos: u32,
    is_active: bool,
    is_done: bool,
    colors: &ThemeColors,
) {
    let (title, subtitle) = match pos {
        1 => ("DÃ¼z", "Seviye Ã¼zerinde"),
        2 => ("Sol yan", "90 derece sola yatÄ±k"),
        3 => ("SaÄŸ yan", "90 derece saÄŸa yatÄ±k"),
        4 => ("Burun aÅŸaÄŸÄ±", "90 derece aÅŸaÄŸÄ± doÄŸru"),
        5 => ("Burun yukarÄ±", "90 derece yukarÄ± doÄŸru"),
        6 => ("SÄ±rtÃ¼stÃ¼", "Ters Ã§evrilmiÅŸ"),
        _ => ("Pozisyon", ""),
    };

    let bg = if is_active {
        colors.surface2
    } else {
        colors.surface
    };
    let stroke = if is_active {
        Stroke::new(1.5_f32, colors.info)
    } else if is_done {
        Stroke::new(1.0_f32, colors.ok)
    } else {
        Stroke::new(1.0_f32, colors.border)
    };

    Frame::NONE
        .fill(bg)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(160.0);
            ui.set_height(110.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("#{pos}"))
                            .size(11.0)
                            .color(colors.fg_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if is_done {
                            ui.label(RichText::new(icons::CHECK).size(13.0).color(colors.ok));
                        } else if is_active {
                            ui.label(
                                RichText::new("Bekleniyor")
                                    .size(10.0)
                                    .strong()
                                    .color(colors.info),
                            );
                        }
                    });
                });

                ui.add_space(4.0);
                // Position drawing
                let (rect, _) = ui
                    .allocate_exact_size(vec2(non_neg(ui.available_width()), 44.0), Sense::hover());
                draw_accel_card_diagram(ui.painter(), rect, pos, is_active, colors);

                ui.add_space(4.0);
                ui.label(RichText::new(title).size(12.0).strong().color(colors.fg));
                ui.label(RichText::new(subtitle).size(10.0).color(colors.fg_muted));
            });
        });
}

fn draw_accel_card_diagram(
    painter: &egui::Painter,
    rect: Rect,
    pos: u32,
    is_active: bool,
    colors: &ThemeColors,
) {
    let center = rect.center();
    let col = if is_active {
        colors.info
    } else {
        colors.fg_muted
    };

    match pos {
        1 => {
            // Level: horizontal drone
            painter.line_segment(
                [
                    Pos2::new(center.x - 24.0, center.y),
                    Pos2::new(center.x + 24.0, center.y),
                ],
                Stroke::new(2.5_f32, col),
            );
            painter.circle_filled(center, 4.0, col);
            painter.line_segment(
                [
                    Pos2::new(center.x - 24.0, center.y - 4.0),
                    Pos2::new(center.x - 24.0, center.y + 4.0),
                ],
                Stroke::new(2.0_f32, col),
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 24.0, center.y - 4.0),
                    Pos2::new(center.x + 24.0, center.y + 4.0),
                ],
                Stroke::new(2.0_f32, col),
            );
        }
        2 => {
            // Left side tilted
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y - 18.0),
                    Pos2::new(center.x, center.y + 18.0),
                ],
                Stroke::new(2.5_f32, col),
            );
            painter.circle_filled(center, 4.0, col);
            painter.line_segment(
                [
                    Pos2::new(center.x - 4.0, center.y - 18.0),
                    Pos2::new(center.x + 4.0, center.y - 18.0),
                ],
                Stroke::new(2.0_f32, col),
            );
        }
        3 => {
            // Right side tilted
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y - 18.0),
                    Pos2::new(center.x, center.y + 18.0),
                ],
                Stroke::new(2.5_f32, col),
            );
            painter.circle_filled(center, 4.0, col);
            painter.line_segment(
                [
                    Pos2::new(center.x - 4.0, center.y + 18.0),
                    Pos2::new(center.x + 4.0, center.y + 18.0),
                ],
                Stroke::new(2.0_f32, col),
            );
        }
        4 => {
            // Nose down (arrow pointing down)
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y - 16.0),
                    Pos2::new(center.x, center.y + 16.0),
                ],
                Stroke::new(2.5_f32, col),
            );
            painter.arrow(
                Pos2::new(center.x, center.y),
                vec2(0.0, 16.0),
                Stroke::new(2.0_f32, col),
            );
        }
        5 => {
            // Nose up (arrow pointing up)
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y - 16.0),
                    Pos2::new(center.x, center.y + 16.0),
                ],
                Stroke::new(2.5_f32, col),
            );
            painter.arrow(
                Pos2::new(center.x, center.y),
                vec2(0.0, -16.0),
                Stroke::new(2.0_f32, col),
            );
        }
        6 => {
            // Back: inverted horizontal drone
            painter.line_segment(
                [
                    Pos2::new(center.x - 24.0, center.y),
                    Pos2::new(center.x + 24.0, center.y),
                ],
                Stroke::new(2.5_f32, col),
            );
            painter.circle_filled(center, 4.0, col);
            painter.line_segment(
                [
                    Pos2::new(center.x - 24.0, center.y + 4.0),
                    Pos2::new(center.x - 24.0, center.y - 4.0),
                ],
                Stroke::new(2.0_f32, col),
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 24.0, center.y + 4.0),
                    Pos2::new(center.x + 24.0, center.y - 4.0),
                ],
                Stroke::new(2.0_f32, col),
            );
        }
        _ => {}
    }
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 14.0);

        // 1. Level horizon card
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::hover());
                    draw_artificial_horizon(ui.painter(), rect, colors);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Yapay ufuk / seviye kalibrasyonu")
                                .size(14.0)
                                .strong()
                                .color(colors.fg),
                        );
                        ui.label(
                            RichText::new("AracÄ± tamamen dÃ¼z ve hareketsiz bir zemine koyun.")
                                .size(12.0)
                                .color(colors.fg_muted),
                        );
                        if let Some(msg) = &snapshot.setup.level_message {
                            ui.label(RichText::new(msg).size(11.0).color(colors.info));
                        }
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let btn_level = egui::Button::new(
                            RichText::new("Seviyeyi kalibre et")
                                .size(13.0)
                                .strong()
                                .color(colors.accent_fg),
                        )
                        .fill(colors.accent)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(3))
                        .min_size(vec2(0.0, 32.0));

                        if ui
                            .add_enabled(connected, btn_level)
                            .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                            .clicked()
                        {
                            session.setup_calibrate_level();
                        }
                    });
                });
            });

        // 2. Gyro card
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::COMPASS).size(20.0).color(colors.info));
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Jiroskop (Gyro) kalibrasyonu")
                                .size(14.0)
                                .strong()
                                .color(colors.fg),
                        );
                        ui.label(
                            RichText::new(
                                "AracÄ± tamamen hareketsiz tutun. SÄ±fÄ±r ofsetleri hesaplanacaktÄ±r.",
                            )
                            .size(12.0)
                            .color(colors.fg_muted),
                        );
                        if let Some(msg) = &snapshot.setup.gyro_message {
                            ui.label(RichText::new(msg).size(11.0).color(colors.info));
                        }
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let btn_gyro = egui::Button::new(
                            RichText::new("Jiroskop kalibre et")
                                .size(13.0)
                                .color(colors.fg),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(3))
                        .min_size(vec2(0.0, 32.0));

                        if ui
                            .add_enabled(connected, btn_gyro)
                            .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                            .clicked()
                        {
                            session.setup_calibrate_gyro();
                        }
                    });
                });
            });

        // 3. Baro card
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::GAUGE).size(20.0).color(colors.info));
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Barometre kalibrasyonu")
                                .size(14.0)
                                .strong()
                                .color(colors.fg),
                        );
                        ui.label(
                            RichText::new("Hava akÄ±mÄ± olmayan ortamda zemin irtifasÄ±nÄ± sÄ±fÄ±rlar.")
                                .size(12.0)
                                .color(colors.fg_muted),
                        );
                        if let Some(msg) = &snapshot.setup.baro_message {
                            ui.label(RichText::new(msg).size(11.0).color(colors.info));
                        }
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let btn_baro = egui::Button::new(
                            RichText::new("Barometre kalibre et")
                                .size(13.0)
                                .color(colors.fg),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(3))
                        .min_size(vec2(0.0, 32.0));

                        if ui
                            .add_enabled(connected, btn_baro)
                            .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                            .clicked()
                        {
                            session.setup_calibrate_baro();
                        }
                    });
                });
            });
    });
}

fn draw_artificial_horizon(painter: &egui::Painter, rect: Rect, colors: &ThemeColors) {
    let center = rect.center();
    let r = (rect.width().min(rect.height()) * 0.45).max(0.0);

    painter.circle_stroke(center, r, Stroke::new(1.5_f32, colors.border));
    painter.line_segment(
        [
            Pos2::new(center.x - r + 4.0, center.y),
            Pos2::new(center.x + r - 4.0, center.y),
        ],
        Stroke::new(2.0_f32, colors.info),
    );
    painter.circle_filled(center, 3.0, colors.info);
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 12.0);

        ui.label(
            RichText::new("AracÄ± manyetik metal ve elektrik kaynaklarÄ±ndan uzak bir alanda her eksende yavaÅŸÃ§a dÃ¶ndÃ¼rÃ¼n.")
                .size(12.0)
                .color(colors.fg),
        );

        // Per-compass progress bars
        if !snapshot.setup.compass_progress.is_empty() {
            ui.label(RichText::new("Kalibrasyon ilerlemesi").size(13.0).strong().color(colors.fg));

            let mut sorted_ids: Vec<u8> = snapshot.setup.compass_progress.keys().copied().collect();
            sorted_ids.sort();

            for id in sorted_ids {
                if let Some(prog) = snapshot.setup.compass_progress.get(&id) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Pusula #{id}:")).size(12.0).color(colors.fg));
                        ui.add(egui::ProgressBar::new((prog.pct as f32) / 100.0).text(format!("{} %", prog.pct)));
                    });
                }
            }
        }

        // Reboot required banner
        if snapshot.setup.compass_reboot_required {
            let connected = snapshot.status == SessionStatus::Connected;
            let frame_response = Frame::NONE
                .fill(colors.warn_bg)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icons::SHIELD_WARNING).size(16.0).color(colors.warn));
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Yeni pusula ofsetlerinin etkinleÅŸmesi iÃ§in otopilotu yeniden baÅŸlatÄ±n.")
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let btn_reboot = egui::Button::new(
                                RichText::new("Otopilotu yeniden baÅŸlat")
                                    .size(12.0)
                                    .color(colors.fg),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::new(1.0_f32, colors.border))
                            .corner_radius(CornerRadius::same(3))
                            .min_size(vec2(0.0, 28.0));

                            if ui
                                .add_enabled(connected, btn_reboot)
                                .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                                .clicked()
                            {
                                session.setup_reboot_autopilot();
                            }
                        });
                    });
                });
            let rect = frame_response.response.rect;
            let bar_rect = Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + 3.0, rect.bottom()));
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(2), colors.warn);
        }

        // Controls
        ui.horizontal(|ui| {
            let connected = snapshot.status == SessionStatus::Connected;
            match snapshot.setup.compass_status {
                CompassCalUiStatus::Idle | CompassCalUiStatus::Failed => {
                    let btn_start = egui::Button::new(
                        RichText::new("Pusula kalibrasyonunu baÅŸlat")
                            .size(13.0)
                            .strong()
                            .color(colors.accent_fg),
                    )
                    .fill(colors.accent)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(3))
                    .min_size(vec2(180.0, 36.0));

                    if ui
                        .add_enabled(connected, btn_start)
                        .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                        .clicked()
                    {
                        session.setup_start_compass();
                    }
                }
                CompassCalUiStatus::Running => {
                    ui.label(RichText::new("Pusula kalibrasyonu devam ediyor... AracÄ± dÃ¶ndÃ¼rÃ¼n.").size(12.0).color(colors.info));
                    let btn_cancel = egui::Button::new("Ä°ptal")
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(3))
                        .min_size(vec2(0.0, 32.0));

                    if ui
                        .add_enabled(true, btn_cancel)
                        .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                        .clicked()
                    {
                        session.setup_cancel_compass();
                    }
                }
                CompassCalUiStatus::WaitingAccept => {
                    let btn_accept = egui::Button::new(
                        RichText::new("Kalibrasyonu kabul et")
                            .size(13.0)
                            .strong()
                            .color(colors.fg_on_solid),
                    )
                    .fill(colors.ok)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(3))
                    .min_size(vec2(160.0, 36.0));

                    if ui
                        .add_enabled(connected, btn_accept)
                        .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                        .clicked()
                    {
                        state.confirm_dialog.open(
                            "compass_accept",
                            "Pusula kalibrasyonunu kabul et",
                            "Yeni pusula ofsetleri kaydedilecek. DeÄŸiÅŸikliklerin geÃ§erli olmasÄ± iÃ§in otopilotun yeniden baÅŸlatÄ±lmasÄ± gerekecektir.",
                            true,
                        );
                    }

                    let btn_cancel = egui::Button::new("Ä°ptal")
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(3))
                        .min_size(vec2(0.0, 32.0));

                    if ui
                        .add_enabled(true, btn_cancel)
                        .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                        .clicked()
                    {
                        session.setup_cancel_compass();
                    }
                }
                CompassCalUiStatus::Success => {
                    ui.label(RichText::new("Pusula kalibrasyonu baÅŸarÄ±yla tamamlandÄ±.").size(12.0).color(colors.ok));
                }
            }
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        ui.label(
            RichText::new("TÃ¼m Ã§ubuklarÄ± ve anahtarlarÄ± uÃ§ noktalarÄ±na kadar hareket ettirin. CanlÄ± PWM deÄŸerlerini izleyin.")
                .size(12.0)
                .color(colors.fg),
        );

        // 8 Live Channel Bars
        egui::Grid::new("rc_channels_grid")
            .spacing(vec2(12.0, 6.0))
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
                        3 => "CH3 (Gaz)",
                        4 => "CH4 (Yaw)",
                        _ => &format!("CH{ch}"),
                    };

                    ui.label(RichText::new(label).size(12.0).strong().color(colors.fg));

                    // Channel PWM Progress Bar (1000..2000 Âµs)
                    let frac = ((pwm as f32) - 1000.0) / 1000.0;
                    let frac_clamped = frac.clamp(0.0, 1.0);
                    ui.add(egui::ProgressBar::new(frac_clamped).text(format!("{pwm} Âµs")));

                    ui.label(
                        RichText::new(format!("Min: {min}  Max: {max}  Trim: {trim}"))
                            .size(10.0)
                            .color(colors.fg_muted),
                    );

                    // Reverse checkbox
                    if ui.checkbox(&mut state.rc_reversed[idx], "Ters").changed() {
                        // Marked dirty
                    }

                    ui.end_row();
                }
            });

        ui.add_space(8.0);

        // Calibration control buttons
        ui.horizontal(|ui| {
            let connected = snapshot.status == SessionStatus::Connected;
            if !snapshot.setup.rc_is_calibrating {
                let btn_start_cal = egui::Button::new(
                    RichText::new("Ã‡ubuk kalibrasyonu baÅŸlat")
                        .size(13.0)
                        .strong()
                        .color(colors.fg),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(3))
                .min_size(vec2(0.0, 32.0));

                if ui
                    .add_enabled(connected, btn_start_cal)
                    .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                    .clicked()
                {
                    session.setup_start_rc_cal();
                }
            } else {
                let btn_trim = egui::Button::new(
                    RichText::new("Trim noktalarÄ±nÄ± kaydet")
                        .size(13.0)
                        .color(colors.fg),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(3))
                .min_size(vec2(0.0, 32.0));

                if ui
                    .add_enabled(connected, btn_trim)
                    .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                    .clicked()
                {
                    session.setup_save_rc_trim();
                }

                let btn_stop_cal = egui::Button::new(
                    RichText::new("Kalibrasyonu tamamla")
                        .size(13.0)
                        .strong()
                        .color(colors.accent_fg),
                )
                .fill(colors.accent)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(3))
                .min_size(vec2(0.0, 32.0));

                if ui
                    .add_enabled(connected, btn_stop_cal)
                    .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                    .clicked()
                {
                    session.setup_stop_rc_cal();
                }
            }
        });

        ui.add_space(8.0);

        // RCMAP parameter selection
        ui.label(RichText::new("RCMAP Ã§ubuk kanal eÅŸlemeleri").size(13.0).strong().color(colors.fg));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Roll:").size(12.0).color(colors.fg));
            egui::ComboBox::from_id_salt("rcmap_roll").selected_text(format!("CH{}", state.rc_map_roll)).show_ui(ui, |ui| {
                for c in 1..=8 { ui.selectable_value(&mut state.rc_map_roll, c, format!("CH{c}")); }
            });

            ui.label(RichText::new("Pitch:").size(12.0).color(colors.fg));
            egui::ComboBox::from_id_salt("rcmap_pitch").selected_text(format!("CH{}", state.rc_map_pitch)).show_ui(ui, |ui| {
                for c in 1..=8 { ui.selectable_value(&mut state.rc_map_pitch, c, format!("CH{c}")); }
            });

            ui.label(RichText::new("Throttle:").size(12.0).color(colors.fg));
            egui::ComboBox::from_id_salt("rcmap_throttle").selected_text(format!("CH{}", state.rc_map_throttle)).show_ui(ui, |ui| {
                for c in 1..=8 { ui.selectable_value(&mut state.rc_map_throttle, c, format!("CH{c}")); }
            });

            ui.label(RichText::new("Yaw:").size(12.0).color(colors.fg));
            egui::ComboBox::from_id_salt("rcmap_yaw").selected_text(format!("CH{}", state.rc_map_yaw)).show_ui(ui, |ui| {
                for c in 1..=8 { ui.selectable_value(&mut state.rc_map_yaw, c, format!("CH{c}")); }
            });
        });

        // Save parameters button with confirmation dialog & propeller warning
        ui.horizontal(|ui| {
            let connected = snapshot.status == SessionStatus::Connected;
            let is_cal = snapshot.setup.rc_is_calibrating;
            let save_btn = if is_cal {
                egui::Button::new(
                    RichText::new("Kumanda parametrelerini kaydet")
                        .size(13.0)
                        .strong()
                        .color(colors.fg),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(3))
                .min_size(vec2(0.0, 32.0))
            } else {
                egui::Button::new(
                    RichText::new("Kumanda parametrelerini kaydet")
                        .size(13.0)
                        .strong()
                        .color(colors.accent_fg),
                )
                .fill(colors.accent)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(3))
                .min_size(vec2(0.0, 32.0))
            };

            if ui
                .add_enabled(connected, save_btn)
                .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                .clicked()
            {
                state.confirm_dialog.open(
                    "rc_write",
                    "Kumanda parametrelerini kaydet",
                    "RCMAP, yÃ¶n terslemeleri ve Ã§ubuk limitleri otopilota yazÄ±lacak. Kontrol yÃ¶nlerini mutlaka fiziki olarak kontrol edin.",
                    true,
                );
                state.confirm_dialog.propeller_warning = true;
            }

            if let Some(fb) = &state.rc_save_feedback {
                ui.label(RichText::new(fb).size(12.0).color(colors.ok));
            }
        });
    });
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // Flight mode channel selector
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("UÃ§uÅŸ modu kanalÄ± (FLTMODE_CH):")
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

            // Live PWM on this channel
            let ch_idx = (state.fltmode_ch - 1).clamp(0, 15) as usize;
            let current_pwm = snapshot.setup.rc_channels.get(ch_idx).copied().unwrap_or(0);
            let active_slot = compute_active_slot(current_pwm);

            let slot_str = active_slot
                .map(|s| format!("#{s}"))
                .unwrap_or_else(|| "-".to_string());
            ui.add_space(12.0);
            ui.label(
                RichText::new(format!("Mevcut PWM: {current_pwm} Âµs"))
                    .size(12.0)
                    .color(colors.fg_muted),
            );
            ui.label(
                RichText::new(format!("Aktif yuva: {slot_str}"))
                    .size(12.0)
                    .strong()
                    .color(colors.info),
            );
        });

        ui.add_space(4.0);

        // 6 Flight Mode Slots
        let current_pwm = snapshot
            .setup
            .rc_channels
            .get((state.fltmode_ch - 1).clamp(0, 15) as usize)
            .copied()
            .unwrap_or(0);
        let active_slot = compute_active_slot(current_pwm);

        for slot in 1..=6 {
            let is_slot_active = active_slot == Some(slot as u8);
            let slot_idx = (slot - 1) as usize;

            let pwm_range = match slot {
                1 => "0 - 1230 Âµs",
                2 => "1231 - 1360 Âµs",
                3 => "1361 - 1490 Âµs",
                4 => "1491 - 1620 Âµs",
                5 => "1621 - 1749 Âµs",
                _ => "1750+ Âµs",
            };

            let bg = if is_slot_active {
                colors.surface2
            } else {
                colors.surface
            };
            let stroke = if is_slot_active {
                Stroke::new(1.5_f32, colors.info)
            } else {
                Stroke::new(1.0_f32, colors.border)
            };

            Frame::NONE
                .fill(bg)
                .stroke(stroke)
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Yuva {slot}:"))
                                .size(12.0)
                                .strong()
                                .color(colors.fg),
                        );
                        ui.label(RichText::new(pwm_range).size(11.0).color(colors.fg_muted));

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
                                RichText::new("Aktif")
                                    .size(11.0)
                                    .strong()
                                    .color(colors.info),
                            );
                        }
                    });
                });

            ui.add_space(2.0);
        }

        // Save button
        ui.horizontal(|ui| {
            let connected = snapshot.status == SessionStatus::Connected;
            let save_btn = egui::Button::new(
                RichText::new("UÃ§uÅŸ modlarÄ±nÄ± kaydet")
                    .size(13.0)
                    .strong()
                    .color(colors.accent_fg),
            )
            .fill(colors.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(3))
            .min_size(vec2(0.0, 32.0));

            if ui
                .add_enabled(connected, save_btn)
                .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                .clicked()
            {
                session.setup_write_flight_modes(state.fltmode_ch, state.fltmodes);
                state.fltmode_save_feedback = Some("UÃ§uÅŸ modlarÄ± kaydedildi.".to_string());
            }

            if let Some(fb) = &state.fltmode_save_feedback {
                ui.label(RichText::new(fb).size(12.0).color(colors.ok));
            }
        });
    });
}

fn copter_mode_name(mode_id: i32) -> &'static str {
    COPTER_MODES
        .iter()
        .find(|(id, _)| *id == mode_id)
        .map(|(_, name)| *name)
        .unwrap_or("Bilinmeyen")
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 12.0);

        // Live telemetry readings
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let v_str = snapshot
                        .telemetry
                        .battery_voltage_v
                        .map(|v| format!("{:.2} V", v))
                        .unwrap_or_else(|| "Veri yok".to_string());
                    let a_str = snapshot
                        .telemetry
                        .battery_current_a
                        .map(|a| format!("{:.2} A", a))
                        .unwrap_or_else(|| "Veri yok".to_string());
                    let pct_str = snapshot
                        .telemetry
                        .battery_remaining_pct
                        .map(|p| format!("{} %", p))
                        .unwrap_or_else(|| "Veri yok".to_string());

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Gerilim").size(11.0).color(colors.fg_muted));
                        ui.label(RichText::new(v_str).size(14.0).strong().color(colors.fg));
                    });
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("AkÄ±m").size(11.0).color(colors.fg_muted));
                        ui.label(RichText::new(a_str).size(14.0).strong().color(colors.fg));
                    });
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Kalan").size(11.0).color(colors.fg_muted));
                        ui.label(RichText::new(pct_str).size(14.0).strong().color(colors.fg));
                    });
                });
            });

        // Battery Monitor parameters
        egui::Grid::new("battery_params_grid")
            .spacing(vec2(12.0, 8.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Ä°zleme tipi (BATT_MONITOR):")
                        .size(12.0)
                        .color(colors.fg),
                );
                egui::ComboBox::from_id_salt("batt_monitor_combo")
                    .selected_text(batt_monitor_name(state.batt_monitor))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.batt_monitor, 0, "Devre dÄ±ÅŸÄ± (0)");
                        ui.selectable_value(&mut state.batt_monitor, 3, "Sadece gerilim (3)");
                        ui.selectable_value(&mut state.batt_monitor, 4, "Gerilim ve akÄ±m (4)");
                    });
                ui.end_row();

                ui.label(
                    RichText::new("Kapasite (BATT_CAPACITY mAh):")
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
                    RichText::new("Gerilim Ã§arpanÄ± (BATT_VOLT_MULT):")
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
                    RichText::new("AkÄ±m Ã§arpanÄ± (BATT_AMP_PERVLT):")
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
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Voltmetre ile Ã¶lÃ§Ã¼len gerilim:")
                            .size(12.0)
                            .color(colors.fg),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.measured_voltage_input)
                            .hint_text("Ã–rn. 12.58"),
                    );

                    if ui.button("Ã‡arpanÄ± hesapla").clicked()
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
            let connected = snapshot.status == SessionStatus::Connected;
            let save_btn = egui::Button::new(
                RichText::new("Batarya parametrelerini kaydet")
                    .size(13.0)
                    .strong()
                    .color(colors.accent_fg),
            )
            .fill(colors.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(3))
            .min_size(vec2(0.0, 32.0));

            if ui
                .add_enabled(connected, save_btn)
                .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
                .clicked()
            {
                session.setup_write_battery(
                    state.batt_monitor,
                    state.batt_capacity,
                    state.batt_volt_mult,
                    state.batt_amp_per_vlt,
                );
                state.batt_save_feedback = Some("Batarya parametreleri kaydedildi.".to_string());
            }

            if let Some(fb) = &state.batt_save_feedback {
                ui.label(RichText::new(fb).size(12.0).color(colors.ok));
            }
        });
    });
}

fn batt_monitor_name(val: i32) -> &'static str {
    match val {
        0 => "Devre dÄ±ÅŸÄ± (0)",
        3 => "Sadece gerilim (3)",
        4 => "Gerilim ve akÄ±m (4)",
        _ => "Ã–zel",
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // Failsafe issues warning banner
        if !snapshot.failsafe_issues.is_empty() {
            let frame_response = Frame::NONE
                .fill(colors.warn_bg)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Failsafe uyarÄ±larÄ±:")
                                .size(12.0)
                                .strong()
                                .color(colors.warn),
                        );
                        for issue in &snapshot.failsafe_issues {
                            ui.label(
                                RichText::new(format!("- {}: {}", issue.param, issue.message_tr))
                                    .size(11.0)
                                    .color(colors.fg),
                            );
                        }
                    });
                });
            let rect = frame_response.response.rect;
            let bar_rect =
                Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + 3.0, rect.bottom()));
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(2), colors.warn);
        }

        egui::Grid::new("failsafe_params_grid")
            .spacing(vec2(12.0, 6.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Gaz failsafe (FS_THR_ENABLE):")
                        .size(12.0)
                        .color(colors.fg),
                );
                egui::ComboBox::from_id_salt("fs_thr_enable")
                    .selected_text(if state.fs_thr_enable == 1 {
                        "Etkin (RTL)"
                    } else {
                        "Devre dÄ±ÅŸÄ± (0)"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.fs_thr_enable, 1, "Etkin (1)");
                        ui.selectable_value(&mut state.fs_thr_enable, 0, "Devre dÄ±ÅŸÄ± (0)");
                    });
                ui.end_row();

                ui.label(
                    RichText::new("Gaz eÅŸik PWM (FS_THR_VALUE):")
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
                    RichText::new("GCS failsafe (FS_GCS_ENABLE):")
                        .size(12.0)
                        .color(colors.fg),
                );
                egui::ComboBox::from_id_salt("fs_gcs_enable")
                    .selected_text(if state.fs_gcs_enable == 1 {
                        "Etkin (RTL)"
                    } else {
                        "Devre dÄ±ÅŸÄ± (0)"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.fs_gcs_enable, 1, "Etkin (1)");
                        ui.selectable_value(&mut state.fs_gcs_enable, 0, "Devre dÄ±ÅŸÄ± (0)");
                    });
                ui.end_row();

                ui.label(
                    RichText::new("DÃ¼ÅŸÃ¼k batarya gerilimi (V):")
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
                    RichText::new("Kritik batarya gerilimi (V):")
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
                    RichText::new("CoÄŸrafi Ã§it (FENCE_ENABLE):")
                        .size(12.0)
                        .color(colors.fg),
                );
                egui::ComboBox::from_id_salt("fence_enable")
                    .selected_text(if state.fence_enable == 1 {
                        "Etkin (1)"
                    } else {
                        "Devre dÄ±ÅŸÄ± (0)"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.fence_enable, 1, "Etkin (1)");
                        ui.selectable_value(&mut state.fence_enable, 0, "Devre dÄ±ÅŸÄ± (0)");
                    });
                ui.end_row();

                ui.label(
                    RichText::new("Maksimum irtifa (m):")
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
            let save_btn = egui::Button::new(
                RichText::new("Failsafe parametrelerini kaydet")
                    .size(13.0)
                    .strong()
                    .color(colors.accent_fg),
            )
            .fill(colors.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(3))
            .min_size(vec2(0.0, 32.0));

            if ui
                .add_enabled(connected, save_btn)
                .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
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
                state.fs_save_feedback = Some("Failsafe parametreleri kaydedildi.".to_string());
            }

            if let Some(fb) = &state.fs_save_feedback {
                ui.label(RichText::new(fb).size(12.0).color(colors.ok));
            }
        });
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 12.0);

        // Mandatory Propeller Warning
        render_propeller_warning_banner(ui, colors);

        // Armed refusal check
        let is_armed = snapshot.telemetry.armed == Some(true);
        if is_armed {
            callout(
                ui,
                colors,
                BadgeTone::Danger,
                icons::SHIELD_WARNING,
                "AraÃ§ ARM durumunda. Motor testi yapabilmek iÃ§in Ã¶nce disarm edin.",
            );
        }

        // Motor selection buttons (1..8)
        ui.label(
            RichText::new("Test edilecek motor")
                .size(13.0)
                .strong()
                .color(colors.fg),
        );
        ui.horizontal(|ui| {
            for m in 1..=8 {
                let is_sel = state.motor_test_motor == m;
                let btn = egui::Button::new(RichText::new(format!("{m}")).size(13.0))
                    .fill(if is_sel { colors.info } else { colors.surface2 })
                    .min_size(vec2(36.0, 36.0));

                if ui.add(btn).clicked() {
                    state.motor_test_motor = m;
                }
            }
        });

        // Throttle and Duration Sliders (capped at 20 % and 5 s)
        egui::Grid::new("motor_test_sliders")
            .spacing(vec2(12.0, 8.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Gaz yÃ¼zdesi (Maks %20):")
                        .size(12.0)
                        .color(colors.fg),
                );
                ui.add(egui::Slider::new(&mut state.motor_test_throttle, 1.0..=20.0).text("%"));
                ui.end_row();

                ui.label(
                    RichText::new("SÃ¼re (Maks 5 sn):")
                        .size(12.0)
                        .color(colors.fg),
                );
                ui.add(egui::Slider::new(&mut state.motor_test_duration, 1.0..=5.0).text("sn"));
                ui.end_row();
            });

        // Motor test status feedback
        match &snapshot.setup.motor_test {
            MotorTestUiStatus::Testing { motor } => {
                ui.label(
                    RichText::new(format!("Motor {motor} test ediliyor..."))
                        .size(12.0)
                        .color(colors.info),
                );
            }
            MotorTestUiStatus::Completed { motor } => {
                ui.label(
                    RichText::new(format!("Motor {motor} testi baÅŸarÄ±yla tamamlandÄ±."))
                        .size(12.0)
                        .color(colors.ok),
                );
            }
            MotorTestUiStatus::Failed { motor, reason } => {
                ui.label(
                    RichText::new(format!("Motor {motor} testi baÅŸarÄ±sÄ±z: {reason}"))
                        .size(12.0)
                        .color(colors.danger),
                );
            }
            MotorTestUiStatus::Idle => {}
        }

        // Action button with Slide-to-confirm and propeller warning
        let connected = snapshot.status == SessionStatus::Connected;
        let btn_test = egui::Button::new(
            RichText::new(format!("Motor {} testini baÅŸlat", state.motor_test_motor))
                .size(13.0)
                .strong()
                .color(colors.fg_on_solid),
        )
        .fill(colors.danger)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(3))
        .min_size(vec2(180.0, 36.0));

        if ui
            .add_enabled(connected && !is_armed, btn_test)
            .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
            .clicked()
        {
            state.confirm_dialog.open(
                "motor_test",
                format!("Motor {} testini baÅŸlat", state.motor_test_motor),
                format!(
                    "Motor {} %{:.0} gazla {:.1} saniye boyunca dÃ¶necektir. AraÃ§tan uzak durun.",
                    state.motor_test_motor, state.motor_test_throttle, state.motor_test_duration
                ),
                true,
            );
            state.confirm_dialog.propeller_warning = true;
        }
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
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 12.0);

        // Hardware pending notice
        render_hardware_pending_notice(ui, "ESC kalibrasyonu donanÄ±m bekliyor â€” gerÃ§ek kartta henÃ¼z denenmedi.", colors);

        // Propeller warning
        render_propeller_warning_banner(ui, colors);

        // Step by step instructions
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Kalibrasyon AdÄ±mlarÄ±:").size(13.0).strong().color(colors.fg));
                    ui.add_space(4.0);
                    ui.label(RichText::new("1. Pervaneleri mutlaka sÃ¶kÃ¼n ve bataryayÄ± Ã§Ä±karÄ±n.").size(12.0).color(colors.fg));
                    ui.label(RichText::new("2. AÅŸaÄŸÄ±daki 'ESC Kalibrasyonunu BaÅŸlat' butonuna basÄ±n (ESC_CALIBRATION=3).").size(12.0).color(colors.fg));
                    ui.label(RichText::new("3. USB kablosunu Ã§Ä±karÄ±n ve bataryayÄ± takÄ±n.").size(12.0).color(colors.fg));
                    ui.label(RichText::new("4. LED'ler kÄ±rmÄ±zÄ±-mavi yanÄ±p sÃ¶ndÃ¼ÄŸÃ¼nde bataryayÄ± Ã§Ä±karÄ±p tekrar takÄ±n.").size(12.0).color(colors.fg));
                    ui.label(RichText::new("5. Gaz Ã§ubuÄŸunu en aÅŸaÄŸÄ± Ã§ekin. Onay bip seslerini dinleyin.").size(12.0).color(colors.fg));
                });
            });

        let connected = snapshot.status == SessionStatus::Connected;
        let is_armed = snapshot.telemetry.armed == Some(true);

        let btn_esc = egui::Button::new(
            RichText::new("ESC kalibrasyonunu baÅŸlat")
                .size(13.0)
                .strong()
                .color(colors.fg_on_solid),
        )
        .fill(colors.danger)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(3))
        .min_size(vec2(200.0, 36.0));

        if ui
            .add_enabled(connected && !is_armed, btn_esc)
            .on_disabled_hover_text("Ã–nce araca baÄŸlanÄ±n")
            .clicked()
        {
            state.confirm_dialog.open(
                "esc_cal",
                "ESC kalibrasyonu",
                "ESC_CALIBRATION parametresi 3 olarak ayarlanacak ve sonraki aÃ§Ä±lÄ±ÅŸta motorlar maksimum gaz sinyali alabilir.",
                true,
            );
            state.confirm_dialog.propeller_warning = true;
        }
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
        "Dikkat: Pervaneleri mutlaka sÃ¶kÃ¼n! Bu iÅŸlem sÄ±rasÄ±nda motorlar aniden dÃ¶nebilir.",
    );
}

fn render_hardware_pending_notice(ui: &mut Ui, text: &str, colors: &ThemeColors) {
    callout(ui, colors, BadgeTone::Warn, icons::HARD_DRIVE, text);
}

// ---------------------------------------------------------------------------
// Parameter Syncing Helper
// ---------------------------------------------------------------------------

fn sync_parameters_if_needed(state: &mut SetupPageState, snapshot: &SessionSnapshot) {
    if snapshot.params.is_empty() {
        return;
    }

    if !state.frame_initialized {
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "FRAME_CLASS") {
            state.frame_class = p.value.round() as i32;
        }
        if let Some(p) = snapshot.params.iter().find(|p| p.name == "FRAME_TYPE") {
            state.frame_type = p.value.round() as i32;
        }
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
                session.setup_motor_test(
                    state.motor_test_motor,
                    state.motor_test_throttle,
                    state.motor_test_duration,
                );
            }
            "esc_cal" => {
                session.setup_write_esc_calibration();
            }
            "compass_accept" => {
                session.setup_accept_compass();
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
                    let source = if state.firmware_option == 3 {
                        state.custom_firmware_path.clone()
                    } else {
                        "official".to_string()
                    };
                    session.setup_flash_firmware(source_type, source, Some(board_id));
                } else {
                    state.firmware_error =
                        Some("Kart algÄ±lanmadÄ±, firmware yÃ¼klenmedi".to_string());
                }
            }
            _ => {}
        },
        DialogResult::Closed | DialogResult::None => {}
    }
}
