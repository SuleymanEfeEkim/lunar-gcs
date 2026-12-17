//! Simülasyon (Simulation) page: one-click ArduPilot SITL download, launch,
//! map location picker, optional LAN UDP sharing, and live 200-line log tail.

use std::sync::{Arc, Mutex};
#[cfg(not(target_os = "android"))]
use std::time::Duration;
use std::time::Instant;

use egui::{
    Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::sim::{
    SimChannel, SimConfig, SimFrame, SimHome, SimManager, SimSnapshot, SimStatus, SimVehicleType,
    TargetOs, collect_lan_ipv4_addrs, format_lan_share_uri, gcs_connect_link, has_instance_eeprom,
    is_sitl_cached, read_cached_version, sitl_channel_dir, sitl_tcp_port,
};
use walkers::{Map, MapMemory, Plugin, Position, Projector, lat_lon};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::illustrations;
use crate::widgets::map_view::{MapState, keep_tiles_flowing};
use crate::widgets::shared::{self, BadgeTone, ModalResult, ModalSpec, ModalTone, non_neg};

/// Persistent UI state for the Simulation page.
pub struct SimulationPageState {
    pub config: SimConfig,
    pub lat_input: String,
    pub lon_input: String,
    pub alt_input: String,
    pub heading_input: String,
    pub port_input: String,
    pub action_error: Option<String>,
    pub action_notice: Option<(String, Instant)>,
    pub copied_chip: Option<(String, Instant)>,
    pub logs_copied_at: Option<Instant>,
    pub auto_connected_sim: bool,

    // Map location picker modal state
    pub picker_open: bool,
    pub picker_lat: f64,
    pub picker_lon: f64,
    pub picker_map_memory: MapMemory,
}

impl Default for SimulationPageState {
    fn default() -> Self {
        let config = SimConfig::default();
        let mut picker_map_memory = MapMemory::default();
        picker_map_memory.center_at(lat_lon(config.home.lat, config.home.lon));
        let _ = picker_map_memory.set_zoom(15.0);

        Self {
            lat_input: format!("{:.6}", config.home.lat),
            lon_input: format!("{:.6}", config.home.lon),
            alt_input: format!("{:.0}", config.home.alt_m),
            heading_input: format!("{:.0}", config.home.heading_deg),
            port_input: config.udp_port.to_string(),
            config,
            action_error: None,
            action_notice: None,
            copied_chip: None,
            logs_copied_at: None,
            auto_connected_sim: false,
            picker_open: false,
            picker_lat: SimHome::TEKNOFEST.lat,
            picker_lon: SimHome::TEKNOFEST.lon,
            picker_map_memory,
        }
    }
}

impl SimulationPageState {
    fn apply_home(&mut self, home: SimHome) {
        self.config.home = home;
        self.lat_input = format!("{:.6}", home.lat);
        self.lon_input = format!("{:.6}", home.lon);
        self.alt_input = format!("{:.0}", home.alt_m);
        self.heading_input = format!("{:.0}", home.heading_deg);
    }

    fn parse_inputs(&mut self) -> Result<SimConfig, String> {
        let lat: f64 = self
            .lat_input
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| i18n::t(Key::SimErrLatNan).to_string())?;
        let lon: f64 = self
            .lon_input
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| i18n::t(Key::SimErrLonNan).to_string())?;
        let alt_m: f32 = self
            .alt_input
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| i18n::t(Key::SimErrAltNan).to_string())?;
        let heading_deg: f32 = self
            .heading_input
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| i18n::t(Key::SimErrHeadingNan).to_string())?;
        let udp_port: u16 = self
            .port_input
            .trim()
            .parse()
            .map_err(|_| i18n::t(Key::SimErrPortRange).to_string())?;

        if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
            return Err(i18n::t(Key::SimErrLatRange).to_string());
        }
        if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
            return Err(i18n::t(Key::SimErrLonRange).to_string());
        }
        if !alt_m.is_finite() || !(-500.0..=10_000.0).contains(&alt_m) {
            return Err(i18n::t(Key::SimErrAltRange).to_string());
        }
        if !heading_deg.is_finite() {
            return Err(i18n::t(Key::SimErrHeadingInvalid).to_string());
        }
        if self.config.lan_share && udp_port == 0 {
            return Err(i18n::t(Key::SimErrPortRange).to_string());
        }

        let mut cfg = self.config.clone();
        cfg.home = SimHome {
            lat,
            lon,
            alt_m,
            heading_deg,
        };
        cfg.udp_port = udp_port;
        Ok(cfg)
    }
}

/// Renders the Simülasyon page (two columns >= 900 px, stacked below).
pub fn render_simulation_page(
    ui: &mut Ui,
    state: &mut SimulationPageState,
    sim: &SimManager,
    session: &Session,
    session_snapshot: &SessionSnapshot,
    map_state: &mut MapState,
    colors: &ThemeColors,
) {
    #[cfg(target_os = "android")]
    {
        let _ = (state, sim, session, session_snapshot, map_state);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
            ui.label(
                RichText::new(i18n::t(Key::SimTitle))
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            shared::callout(
                ui,
                colors,
                BadgeTone::Info,
                icons::INFO,
                i18n::android_desktop_only_notice(),
            );
        });
    }

    // ArduPilot publishes ready-made SITL binaries only for Windows and Linux.
    #[cfg(not(target_os = "android"))]
    if cfg!(target_os = "macos") {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
            ui.label(
                RichText::new(i18n::t(Key::SimTitle))
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            shared::callout(
                ui,
                colors,
                BadgeTone::Info,
                icons::INFO,
                i18n::macos_no_sitl_notice(),
            );
        });
    } else {
        render_simulation_page_desktop(
            ui,
            state,
            sim,
            session,
            session_snapshot,
            map_state,
            colors,
        );
    }
}

#[cfg(not(target_os = "android"))]
fn render_simulation_page_desktop(
    ui: &mut Ui,
    state: &mut SimulationPageState,
    sim: &SimManager,
    session: &Session,
    session_snapshot: &SessionSnapshot,
    map_state: &mut MapState,
    colors: &ThemeColors,
) {
    let snap = sim.snapshot();
    let is_idle = matches!(snap.status, SimStatus::Idle);

    if matches!(
        snap.status,
        SimStatus::Downloading { .. } | SimStatus::Starting | SimStatus::Stopping
    ) {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    } else if matches!(snap.status, SimStatus::Running { .. }) {
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }

    if let Some((_, at)) = &state.copied_chip
        && at.elapsed().as_secs_f32() >= 2.0
    {
        state.copied_chip = None;
    }
    if let Some(at) = state.logs_copied_at
        && at.elapsed().as_secs_f32() >= 2.0
    {
        state.logs_copied_at = None;
    }
    if let Some((_, at)) = &state.action_notice
        && at.elapsed().as_secs_f32() >= 3.0
    {
        state.action_notice = None;
    }

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // Compact header
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                ui.label(
                    RichText::new(i18n::t(Key::SimTitle))
                        .font(theme::font_page_title())
                        .color(colors.fg),
                );
                ui.label(
                    RichText::new(i18n::t(Key::SimSubtitle))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            });
        });

        let avail_w = non_neg(ui.available_width());
        let avail_h = non_neg(ui.available_height());

        if avail_w >= 900.0 {
            let left_w = (avail_w * 0.48).clamp(430.0, 520.0);
            ui.horizontal(|ui| {
                ui.set_height(avail_h);
                ui.spacing_mut().item_spacing = vec2(12.0, 0.0);

                ui.allocate_ui_with_layout(
                    vec2(left_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(left_w);
                        ui.set_height(avail_h);
                        render_setup_card(
                            ui,
                            state,
                            sim,
                            &snap,
                            session,
                            session_snapshot,
                            map_state,
                            colors,
                            true,
                        );
                    },
                );

                let right_w = non_neg(ui.available_width());
                ui.allocate_ui_with_layout(
                    vec2(right_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(right_w);
                        ui.set_height(avail_h);
                        render_status_card(ui, state, &snap, colors, true);
                    },
                );
            });
        } else {
            ScrollArea::vertical()
                .id_salt("sim_stacked_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(avail_w);
                    render_setup_card(
                        ui,
                        state,
                        sim,
                        &snap,
                        session,
                        session_snapshot,
                        map_state,
                        colors,
                        false,
                    );
                    ui.add_space(12.0);
                    render_status_card(ui, state, &snap, colors, false);
                });
        }
    });

    if state.picker_open && is_idle {
        render_map_picker_modal(ui.ctx(), state, map_state, colors);
    } else if !is_idle {
        state.picker_open = false;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_setup_card(
    ui: &mut Ui,
    state: &mut SimulationPageState,
    sim: &SimManager,
    snap: &SimSnapshot,
    session: &Session,
    session_snapshot: &SessionSnapshot,
    map_state: &MapState,
    colors: &ThemeColors,
    fill_height: bool,
) {
    let is_idle = matches!(snap.status, SimStatus::Idle);
    let is_stopping = matches!(snap.status, SimStatus::Stopping);

    let frame_resp = shared::card_frame(colors)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            if fill_height {
                ui.set_height(non_neg(ui.available_height()));
            }

            ui.label(
                RichText::new(i18n::t(Key::SimSetupTitle))
                    .font(theme::font_card_title())
                    .color(colors.fg_muted),
            );
            ui.add_space(8.0);

            let mut body = |ui: &mut Ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                // 1. Vehicle Type (Copter active, Plane/Rover disabled "yakında")
                field_label(ui, colors, i18n::t(Key::SimVehicleTypeLabel));
                render_vehicle_selector(ui, state, is_idle, colors);

                // 2. Frame segmented with tiny frame illustrations
                field_label(ui, colors, i18n::t(Key::SimFrameLabel));
                render_frame_selector(ui, &mut state.config.frame, is_idle, colors);

                // 3. Version / Channel
                field_label(ui, colors, i18n::t(Key::SimChannelLabel));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                    ui.add_enabled_ui(is_idle, |ui| {
                        let resp = ui.scope(|ui| {
                            shared::segmented_control(
                                ui,
                                colors,
                                &mut state.config.channel,
                                &[
                                    (
                                        SimChannel::Stable,
                                        i18n::sim_channel_label(SimChannel::Stable),
                                    ),
                                    (SimChannel::Dev, i18n::sim_channel_label(SimChannel::Dev)),
                                ],
                            );
                        });
                        if !is_idle {
                            resp.response
                                .on_disabled_hover_text(i18n::t(Key::SimLockedWhileRunning));
                        }
                    });

                    let os = TargetOs::current();
                    let cached = is_sitl_cached(state.config.channel, os);
                    let ver_text = if cached {
                        match read_cached_version(&sitl_channel_dir(state.config.channel)) {
                            Some(v) => i18n::sim_ready_version(&v),
                            None => i18n::t(Key::SimReadyCached).to_string(),
                        }
                    } else {
                        i18n::t(Key::SimDownloadOnLaunch).to_string()
                    };
                    ui.label(
                        RichText::new(ver_text)
                            .font(theme::font_meta())
                            .color(if cached { colors.ok } else { colors.fg_muted }),
                    );
                });

                // 4. Starting Location + Map Picker + Presets
                field_label(ui, colors, i18n::t(Key::SimStartLocationLabel));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                    coord_input(
                        ui,
                        colors,
                        i18n::t(Key::SimLatLabel),
                        &mut state.lat_input,
                        98.0,
                        is_idle,
                    );
                    coord_input(
                        ui,
                        colors,
                        i18n::t(Key::SimLonLabel),
                        &mut state.lon_input,
                        98.0,
                        is_idle,
                    );
                    coord_input(
                        ui,
                        colors,
                        i18n::t(Key::SimAltLabel),
                        &mut state.alt_input,
                        64.0,
                        is_idle,
                    );
                    coord_input(
                        ui,
                        colors,
                        i18n::t(Key::SimHeadingLabel),
                        &mut state.heading_input,
                        56.0,
                        is_idle,
                    );
                });

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);

                    let pick_btn = ui
                        .add_enabled_ui(is_idle, |ui| {
                            shared::secondary_button(
                                ui,
                                colors,
                                format!("{} {}", icons::MAP_PIN, i18n::t(Key::SimPickFromMap)),
                            )
                        })
                        .inner;
                    if !is_idle {
                        pick_btn
                            .clone()
                            .on_disabled_hover_text(i18n::t(Key::SimLockedWhileRunning));
                    }
                    if pick_btn.clicked() && is_idle {
                        let (lat, lon) = match state.parse_inputs() {
                            Ok(c) => (c.home.lat, c.home.lon),
                            Err(_) => (state.config.home.lat, state.config.home.lon),
                        };
                        state.picker_lat = lat;
                        state.picker_lon = lon;
                        state.picker_map_memory.center_at(lat_lon(lat, lon));
                        state.picker_open = true;
                    }

                    let tekno_btn = ui
                        .add_enabled_ui(is_idle, |ui| {
                            shared::ghost_button_enabled(
                                ui,
                                colors,
                                "",
                                i18n::t(Key::SimPresetTeknofest),
                                is_idle,
                            )
                        })
                        .inner;
                    if !is_idle {
                        tekno_btn
                            .clone()
                            .on_disabled_hover_text(i18n::t(Key::SimLockedWhileRunning));
                    }
                    if tekno_btn.clicked() && is_idle {
                        state.apply_home(SimHome::TEKNOFEST);
                    }

                    let center_btn = ui
                        .add_enabled_ui(is_idle, |ui| {
                            shared::ghost_button_enabled(
                                ui,
                                colors,
                                "",
                                i18n::t(Key::SimPresetMapCenter),
                                is_idle,
                            )
                        })
                        .inner;
                    if !is_idle {
                        center_btn
                            .clone()
                            .on_disabled_hover_text(i18n::t(Key::SimLockedWhileRunning));
                    }
                    if center_btn.clicked() && is_idle {
                        let mut home = state.config.home;
                        home.lat = map_state.center_pos.y();
                        home.lon = map_state.center_pos.x();
                        state.apply_home(home);
                    }
                });

                // 5. Speedup + LAN share row
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(16.0, 6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                        field_label(ui, colors, i18n::t(Key::SimSpeedupLabel));
                        ui.add_enabled_ui(is_idle, |ui| {
                            let r = ui.scope(|ui| {
                                shared::segmented_control(
                                    ui,
                                    colors,
                                    &mut state.config.speedup,
                                    &[(1_u8, "1x"), (2_u8, "2x"), (5_u8, "5x")],
                                );
                            });
                            if !is_idle {
                                r.response
                                    .on_disabled_hover_text(i18n::t(Key::SimLockedWhileRunning));
                            }
                        });
                    });

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                        field_label(ui, colors, i18n::t(Key::SimLanShareLabel));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                            ui.add_enabled_ui(is_idle, |ui| {
                                let sw =
                                    shared::toggle_switch(ui, colors, &mut state.config.lan_share);
                                if !is_idle {
                                    sw.on_disabled_hover_text(i18n::t(Key::SimLockedWhileRunning));
                                }
                            });

                            ui.label(
                                RichText::new(i18n::t(Key::SimUdpPortLabel))
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                            let port_enabled = is_idle && state.config.lan_share;
                            ui.add_enabled_ui(port_enabled, |ui| {
                                let resp = mono_input_box(
                                    ui,
                                    colors,
                                    &mut state.port_input,
                                    68.0,
                                    port_enabled,
                                );
                                if !is_idle {
                                    resp.on_disabled_hover_text(i18n::t(
                                        Key::SimLockedWhileRunning,
                                    ));
                                } else if !state.config.lan_share {
                                    resp.on_disabled_hover_text(i18n::t(
                                        Key::SimEnableLanShareFirst,
                                    ));
                                }
                            });
                        });
                    });
                });

                if state.config.lan_share {
                    shared::callout(
                        ui,
                        colors,
                        BadgeTone::Info,
                        icons::INFO,
                        i18n::t(Key::SimLanFirewallNotice),
                    );
                }

                if let Some(err) = &state.action_error {
                    shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
                }
                if let Some((notice, _)) = &state.action_notice {
                    shared::callout(ui, colors, BadgeTone::Ok, icons::CHECK, notice);
                }
            };

            if fill_height {
                let scroll_h = non_neg(ui.available_height() - 48.0);
                ScrollArea::vertical()
                    .id_salt("sim_setup_scroll")
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, body);
            } else {
                body(ui);
            }

            ui.add_space(10.0);
            shared::hairline_divider(ui, colors);
            ui.add_space(8.0);

            // Bottom action buttons
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                if is_idle {
                    let parsed = state.parse_inputs();
                    let can_start = parsed.is_ok();
                    let start_btn = ui
                        .add_enabled_ui(can_start, |ui| {
                            shared::primary_button(
                                ui,
                                colors,
                                format!("{}  {}", icons::PLAY, i18n::t(Key::SimStartBtn)),
                            )
                        })
                        .inner;
                    if let Err(reason) = &parsed {
                        start_btn.clone().on_disabled_hover_text(reason);
                    }
                    if start_btn.clicked()
                        && let Ok(cfg) = parsed
                    {
                        state.config = cfg.clone();
                        state.action_error = None;
                        state.action_notice = None;
                        state.auto_connected_sim = false;
                        match sim.start(cfg) {
                            Ok(()) => {
                                state.auto_connected_sim = true;
                            }
                            Err(e) => {
                                state.action_error = Some(e.to_string());
                            }
                        }
                    }
                } else if is_stopping {
                    let stop_btn = ui
                        .add_enabled_ui(false, |ui| {
                            shared::danger_button(ui, colors, i18n::t(Key::SimStoppingBtn))
                        })
                        .inner;
                    stop_btn.on_disabled_hover_text(i18n::t(Key::SimStoppingTooltip));
                } else {
                    if shared::danger_button(
                        ui,
                        colors,
                        format!("{}  {}", icons::STOP, i18n::t(Key::SimStopBtn)),
                    )
                    .clicked()
                    {
                        sim.stop();
                        if state.auto_connected_sim
                            && session_snapshot.status != SessionStatus::Idle
                        {
                            session.disconnect();
                        }
                        state.auto_connected_sim = false;
                    }
                }

                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let has_eeprom = has_instance_eeprom(state.config.instance, state.config.frame);
                    let can_reset = is_idle && has_eeprom;
                    let reset_resp = shared::ghost_button_enabled(
                        ui,
                        colors,
                        icons::UNDO,
                        i18n::t(Key::SimResetBtn),
                        can_reset,
                    );
                    if !is_idle {
                        reset_resp
                            .clone()
                            .on_disabled_hover_text(i18n::t(Key::SimStopFirstTooltip));
                    } else if !has_eeprom {
                        reset_resp
                            .clone()
                            .on_disabled_hover_text(i18n::t(Key::SimNoEepromTooltip));
                    } else {
                        reset_resp
                            .clone()
                            .on_hover_text(i18n::t(Key::SimResetEepromTooltip));
                    }
                    if reset_resp.clicked() && can_reset {
                        match sim.reset_eeprom(state.config.instance, state.config.frame) {
                            Ok(()) => {
                                state.action_error = None;
                                state.action_notice = Some((
                                    i18n::t(Key::SimEepromResetNotice).to_string(),
                                    Instant::now(),
                                ));
                            }
                            Err(e) => {
                                state.action_error = Some(e.to_string());
                            }
                        }
                    }
                });
            });
        });

    shared::paint_overlay_top_highlight(ui.painter(), frame_resp.response.rect, 10.0, colors);
}

fn render_vehicle_selector(
    ui: &mut Ui,
    state: &mut SimulationPageState,
    is_idle: bool,
    colors: &ThemeColors,
) {
    let is_dark = colors.bg.r() < 128;
    let (track_fill, track_stroke, active_fill) = if is_dark {
        (
            colors.surface,
            Stroke::new(1.0_f32, colors.border),
            colors.surface2,
        )
    } else {
        (colors.surface2, Stroke::NONE, colors.surface)
    };

    Frame::NONE
        .fill(track_fill)
        .stroke(track_stroke)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);

                for kind in [
                    SimVehicleType::Copter,
                    SimVehicleType::Plane,
                    SimVehicleType::Rover,
                ] {
                    let supported = kind.is_supported();
                    let active = state.config.vehicle_type == kind;
                    let label = if supported {
                        i18n::sim_vehicle_label(kind).to_string()
                    } else {
                        i18n::sim_vehicle_coming_soon(kind)
                    };
                    let font = if active {
                        theme::font_body_semibold()
                    } else {
                        theme::font_body()
                    };
                    let fg = if !supported {
                        colors.fg_muted.gamma_multiply(0.55)
                    } else if active {
                        colors.fg
                    } else {
                        colors.fg_muted
                    };
                    let text_w = ui
                        .painter()
                        .layout_no_wrap(label.clone(), font.clone(), fg)
                        .size()
                        .x;
                    let sense = if is_idle && supported {
                        Sense::click()
                    } else {
                        Sense::hover()
                    };
                    let (rect, mut resp) = ui.allocate_exact_size(vec2(text_w + 20.0, 30.0), sense);
                    if is_idle && supported {
                        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    }
                    if !supported {
                        resp = resp.on_hover_text(i18n::t(Key::SimCopterOnlyTooltip));
                    } else if !is_idle {
                        resp = resp.on_hover_text(i18n::t(Key::SimLockedWhileRunning));
                    }
                    if resp.clicked() && is_idle && supported {
                        state.config.vehicle_type = kind;
                    }

                    if ui.is_rect_visible(rect) {
                        if active {
                            ui.painter().rect(
                                rect,
                                CornerRadius::same(4),
                                active_fill,
                                Stroke::new(1.0_f32, colors.border),
                                StrokeKind::Inside,
                            );
                        }
                        let g = ui.painter().layout_no_wrap(label, font, fg);
                        ui.painter().galley(
                            Pos2::new(
                                rect.center().x - g.size().x * 0.5,
                                rect.center().y - g.size().y * 0.5,
                            ),
                            g,
                            fg,
                        );
                    }
                }
            });
        });
}

fn render_frame_selector(
    ui: &mut Ui,
    selected: &mut SimFrame,
    is_idle: bool,
    colors: &ThemeColors,
) {
    let is_dark = colors.bg.r() < 128;
    let (track_fill, track_stroke, active_fill) = if is_dark {
        (
            colors.surface,
            Stroke::new(1.0_f32, colors.border),
            colors.surface2,
        )
    } else {
        (colors.surface2, Stroke::NONE, colors.surface)
    };

    Frame::NONE
        .fill(track_fill)
        .stroke(track_stroke)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for frame in SimFrame::ALL {
                    let active = *selected == frame;
                    let font = if active {
                        theme::font_body_semibold()
                    } else {
                        theme::font_body()
                    };
                    let fg = if !is_idle && !active {
                        colors.fg_muted.gamma_multiply(0.6)
                    } else if active {
                        colors.fg
                    } else {
                        colors.fg_muted
                    };
                    let glyph_w = 18.0_f32;
                    let label_g = ui.painter().layout_no_wrap(
                        i18n::sim_frame_label(frame).to_string(),
                        font,
                        fg,
                    );
                    let total_w = 8.0 + glyph_w + 5.0 + label_g.size().x + 10.0;
                    let sense = if is_idle {
                        Sense::click()
                    } else {
                        Sense::hover()
                    };
                    let (rect, mut resp) = ui.allocate_exact_size(vec2(total_w, 30.0), sense);
                    if is_idle {
                        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    } else {
                        resp = resp.on_hover_text(i18n::t(Key::SimLockedWhileRunning));
                    }
                    if resp.clicked() && is_idle {
                        *selected = frame;
                    }

                    if ui.is_rect_visible(rect) {
                        if active {
                            ui.painter().rect(
                                rect,
                                CornerRadius::same(4),
                                active_fill,
                                Stroke::new(1.0_f32, colors.border),
                                StrokeKind::Inside,
                            );
                        }
                        let icon_rect = Rect::from_min_size(
                            Pos2::new(rect.min.x + 8.0, rect.center().y - glyph_w * 0.5),
                            vec2(glyph_w, glyph_w),
                        );
                        let icon_col = if active { colors.accent } else { fg };
                        paint_tiny_frame_icon(ui.painter(), icon_rect, frame, icon_col);

                        let text_pos = Pos2::new(
                            icon_rect.max.x + 5.0,
                            rect.center().y - label_g.size().y * 0.5,
                        );
                        ui.painter().galley(text_pos, label_g, fg);
                    }
                }
            });
        });
}

fn paint_tiny_frame_icon(painter: &egui::Painter, rect: Rect, frame: SimFrame, color: Color32) {
    let center = rect.center();
    let arm_r = rect.width().min(rect.height()) * 0.36;

    if let Some((class, ftype)) = frame.diagram_class_type() {
        let motors = illustrations::frame_motors(class, ftype);
        for m in &motors {
            if m.coaxial_layer == -1 {
                continue;
            }
            let pos = Pos2::new(center.x + m.x * arm_r, center.y + m.y * arm_r);
            painter.line_segment([center, pos], Stroke::new(1.25_f32, color));
            painter.circle_stroke(pos, 2.0, Stroke::new(1.1_f32, color));
        }
        painter.circle_filled(center, 1.8, color);
    } else {
        // Helicopter: main rotor cross + tail boom downward
        painter.line_segment(
            [
                Pos2::new(center.x - arm_r, center.y - arm_r * 0.55),
                Pos2::new(center.x + arm_r, center.y + arm_r * 0.15),
            ],
            Stroke::new(1.3_f32, color),
        );
        painter.line_segment(
            [
                Pos2::new(center.x + arm_r, center.y - arm_r * 0.55),
                Pos2::new(center.x - arm_r, center.y + arm_r * 0.15),
            ],
            Stroke::new(1.3_f32, color),
        );
        painter.line_segment(
            [
                Pos2::new(center.x, center.y - arm_r * 0.2),
                Pos2::new(center.x, center.y + arm_r * 1.1),
            ],
            Stroke::new(1.4_f32, color),
        );
        painter.line_segment(
            [
                Pos2::new(center.x - 2.5, center.y + arm_r * 1.0),
                Pos2::new(center.x + 2.5, center.y + arm_r * 1.0),
            ],
            Stroke::new(1.2_f32, color),
        );
    }
}

fn field_label(ui: &mut Ui, colors: &ThemeColors, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::font_meta())
            .color(colors.fg_muted),
    );
}

fn coord_input(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    value: &mut String,
    width: f32,
    enabled: bool,
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        ui.label(
            RichText::new(label)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
        ui.add_enabled_ui(enabled, |ui| {
            let r = mono_input_box(ui, colors, value, width, enabled);
            if !enabled {
                r.on_disabled_hover_text(i18n::t(Key::SimLockedWhileRunning));
            }
        });
    });
}

fn mono_input_box(
    ui: &mut Ui,
    colors: &ThemeColors,
    value: &mut String,
    width: f32,
    enabled: bool,
) -> egui::Response {
    let fill = if enabled {
        colors.surface2
    } else {
        colors.surface2.gamma_multiply(0.55)
    };
    Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 0))
        .show(ui, |ui| {
            ui.set_height(30.0);
            ui.set_width(width);
            ui.centered_and_justified(|ui| {
                ui.add(
                    egui::TextEdit::singleline(value)
                        .frame(false)
                        .font(FontId::new(12.5, theme::mono()))
                        .text_color(if enabled { colors.fg } else { colors.fg_muted })
                        .desired_width(width),
                )
            })
            .inner
        })
        .inner
}

fn render_status_card(
    ui: &mut Ui,
    state: &mut SimulationPageState,
    snap: &SimSnapshot,
    colors: &ThemeColors,
    fill_height: bool,
) {
    let frame_resp = shared::card_frame(colors)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            if fill_height {
                ui.set_height(non_neg(ui.available_height()));
            }

            // 1. Status Header
            let (badge_tone, badge_text, detail_line) = match &snap.status {
                SimStatus::Idle => {
                    if snap.last_error.is_some() {
                        (
                            BadgeTone::Danger,
                            i18n::t(Key::SimStatusError),
                            i18n::t(Key::SimStatusErrorDetail).to_string(),
                        )
                    } else {
                        (
                            BadgeTone::Muted,
                            i18n::t(Key::SimStatusReady),
                            i18n::t(Key::SimStatusIdleDetail).to_string(),
                        )
                    }
                }
                SimStatus::Downloading {
                    file_name,
                    file_index,
                    total_files,
                    bytes_done,
                    bytes_total,
                } => {
                    let pct_part = match bytes_total {
                        Some(tot) if *tot > 0 => {
                            let pct =
                                ((*bytes_done as f64 / *tot as f64) * 100.0).clamp(0.0, 100.0);
                            format!(
                                "{pct:.0}% ({:.1} / {:.1} MB)",
                                *bytes_done as f64 / (1024.0 * 1024.0),
                                *tot as f64 / (1024.0 * 1024.0)
                            )
                        }
                        _ => i18n::sim_mb_downloaded(*bytes_done as f64 / (1024.0 * 1024.0)),
                    };
                    (
                        BadgeTone::Info,
                        i18n::t(Key::SimStatusDownloading),
                        format!("{file_name} ({file_index}/{total_files}) · {pct_part}"),
                    )
                }
                SimStatus::Starting => (
                    BadgeTone::Warn,
                    i18n::t(Key::SimStatusStarting),
                    i18n::t(Key::SimStatusStartingDetail).to_string(),
                ),
                SimStatus::Running {
                    started_at,
                    version,
                    tcp_port,
                    udp_port,
                    lan_clients,
                } => {
                    let elapsed = started_at.elapsed().as_secs();
                    let h = elapsed / 3600;
                    let m = (elapsed % 3600) / 60;
                    let s = elapsed % 60;
                    let ver = version
                        .as_deref()
                        .unwrap_or_else(|| i18n::t(Key::SimStatusUnknownVersion));
                    (
                        BadgeTone::Ok,
                        i18n::t(Key::SimStatusRunning),
                        i18n::sim_running_detail(ver, h, m, s, *tcp_port, *udp_port, *lan_clients),
                    )
                }
                SimStatus::Stopping => (
                    BadgeTone::Warn,
                    i18n::t(Key::SimStatusStopping),
                    i18n::t(Key::SimStatusStoppingDetail).to_string(),
                ),
            };

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::t(Key::SimStatusCardTitle))
                        .font(theme::font_card_title())
                        .color(colors.fg_muted),
                );
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    shared::status_badge(ui, colors, badge_tone, badge_text);
                });
            });
            ui.add_space(6.0);

            ui.label(
                RichText::new(&detail_line)
                    .font(FontId::new(12.5, theme::mono()))
                    .color(colors.fg),
            );

            // Real download progress bar only when total bytes is known
            if let SimStatus::Downloading {
                bytes_done,
                bytes_total: Some(total),
                ..
            } = &snap.status
                && *total > 0
            {
                ui.add_space(6.0);
                let frac = (*bytes_done as f32 / *total as f32).clamp(0.0, 1.0);
                let bar = egui::ProgressBar::new(frac)
                    .desired_width(non_neg(ui.available_width()))
                    .fill(colors.accent);
                ui.add(bar);
            }

            if let Some(err) = &snap.last_error {
                ui.add_space(8.0);
                shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
            }

            ui.add_space(10.0);
            shared::hairline_divider(ui, colors);
            ui.add_space(8.0);

            // 2. Connection strings (local + LAN share chips)
            let active_cfg = snap
                .active_config
                .clone()
                .unwrap_or_else(|| state.config.clone());
            let local_link = gcs_connect_link(&active_cfg);
            let tcp_port = sitl_tcp_port(active_cfg.instance);

            ui.label(
                RichText::new(i18n::t(Key::SimConnAddressesLabel))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                render_copy_chip(ui, colors, state, i18n::t(Key::SimLinkThisGcs), &local_link);
                if !active_cfg.lan_share {
                    let raw_tcp = format!("tcp:127.0.0.1:{tcp_port}");
                    if raw_tcp != local_link {
                        render_copy_chip(ui, colors, state, i18n::t(Key::SimLinkSitlTcp), &raw_tcp);
                    }
                }
            });

            if active_cfg.lan_share {
                ui.add_space(6.0);
                let lan_ips = collect_lan_ipv4_addrs();
                if lan_ips.is_empty() {
                    ui.label(
                        RichText::new(i18n::t(Key::SimNoLanIpFound))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for ip in lan_ips {
                            let uri = format_lan_share_uri(ip, active_cfg.udp_port);
                            render_copy_chip(ui, colors, state, i18n::t(Key::SimLinkLan), &uri);
                        }
                    });
                }
            }

            ui.add_space(10.0);
            shared::hairline_divider(ui, colors);
            ui.add_space(8.0);

            // 3. Log tail header + 200-line mono log viewer
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::t(Key::SimLogTitle))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("{}/200", snap.logs.len()))
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );

                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let has_logs = !snap.logs.is_empty();
                    let copied = state.logs_copied_at.is_some();
                    let lbl = if copied {
                        i18n::t(Key::MessagesCopied)
                    } else {
                        i18n::t(Key::MessagesCopy)
                    };
                    let copy_btn =
                        shared::ghost_button_enabled(ui, colors, icons::COPY, lbl, has_logs);
                    if !has_logs {
                        copy_btn
                            .clone()
                            .on_disabled_hover_text(i18n::t(Key::SimLogEmptyTooltip));
                    }
                    if copy_btn.clicked() && has_logs {
                        ui.ctx().copy_text(snap.logs.join("\n"));
                        state.logs_copied_at = Some(Instant::now());
                    }
                });
            });
            ui.add_space(6.0);

            let log_h = if fill_height {
                non_neg(ui.available_height()).max(120.0)
            } else {
                220.0
            };

            Frame::NONE
                .fill(colors.bg)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    ui.set_height(non_neg(log_h - 18.0));

                    if snap.logs.is_empty() {
                        ui.centered_and_justified(|ui| {
                            ui.label(
                                RichText::new(i18n::t(Key::SimLogEmptyHint))
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            );
                        });
                    } else {
                        ScrollArea::vertical()
                            .id_salt("sim_log_tail_scroll")
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(non_neg(ui.available_width()));
                                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                for line in &snap.logs {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(line)
                                                .font(FontId::new(11.5, theme::mono()))
                                                .color(colors.fg),
                                        )
                                        .wrap()
                                        .selectable(true),
                                    );
                                }
                            });
                    }
                });
        });

    shared::paint_overlay_top_highlight(ui.painter(), frame_resp.response.rect, 10.0, colors);
}

fn render_copy_chip(
    ui: &mut Ui,
    colors: &ThemeColors,
    state: &mut SimulationPageState,
    prefix: &str,
    addr: &str,
) {
    let is_copied = state.copied_chip.as_ref().is_some_and(|(k, _)| k == addr);

    let frame_resp = Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.label(
                    RichText::new(prefix)
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(addr)
                            .font(FontId::new(12.0, theme::mono()))
                            .color(colors.fg),
                    )
                    .selectable(true),
                );
                let icon_text = if is_copied { icons::CHECK } else { icons::COPY };
                let icon_col = if is_copied {
                    colors.ok
                } else {
                    colors.fg_muted
                };
                let btn = egui::Button::new(RichText::new(icon_text).size(13.0).color(icon_col))
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .min_size(vec2(20.0, 20.0));
                if ui
                    .add(btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if is_copied {
                        i18n::t(Key::MessagesCopied)
                    } else {
                        i18n::t(Key::MessagesCopy)
                    })
                    .clicked()
                {
                    ui.ctx().copy_text(addr.to_string());
                    state.copied_chip = Some((addr.to_string(), Instant::now()));
                }
            });
        });
    let _ = frame_resp;
}

struct PickerMapPlugin {
    pin_pos: Position,
    clicked_pos: Arc<Mutex<Option<(f64, f64)>>>,
    colors: ThemeColors,
}

impl Plugin for PickerMapPlugin {
    fn run(
        self: Box<Self>,
        ui: &mut Ui,
        response: &egui::Response,
        projector: &Projector,
        _map_memory: &MapMemory,
    ) {
        let painter = ui.painter();
        let p = projector.project(self.pin_pos).to_pos2();
        painter.circle_filled(p, 11.0, self.colors.accent);
        painter.circle_stroke(p, 11.0, Stroke::new(2.0_f32, self.colors.fg_on_solid));
        painter.circle_filled(p, 3.5, self.colors.fg_on_solid);

        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let unproj = projector.unproject(pos.to_vec2());
            if let Ok(mut guard) = self.clicked_pos.lock() {
                *guard = Some((unproj.y(), unproj.x()));
            }
        }
    }
}

fn render_map_picker_modal(
    ctx: &egui::Context,
    state: &mut SimulationPageState,
    map_state: &mut MapState,
    colors: &ThemeColors,
) {
    keep_tiles_flowing(ctx);

    let spec = ModalSpec {
        id: Id::new("sim_location_picker_modal"),
        title: i18n::t(Key::SimPickerModalTitle),
        width: 620.0,
        tone: ModalTone::Neutral,
        action_label: Some(i18n::t(Key::SimPickerConfirmBtn)),
        action_enabled: true,
        allow_enter_confirm: true,
    };

    let outcome = shared::modal_with(ctx, colors, &spec, |ui| {
        ui.label(
            RichText::new(i18n::t(Key::SimPickerInstructions))
                .font(theme::font_body())
                .color(colors.fg_muted),
        );
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            ui.label(
                RichText::new(i18n::sim_picked_coords(state.picker_lat, state.picker_lon))
                    .font(FontId::new(12.5, theme::mono()))
                    .color(colors.fg),
            );
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if shared::secondary_button(ui, colors, icons::PLUS)
                    .on_hover_text(i18n::t(Key::MapZoomIn))
                    .clicked()
                {
                    let z = (state.picker_map_memory.zoom() + 1.0).clamp(2.0, 17.0);
                    let _ = state.picker_map_memory.set_zoom(z);
                }
                if shared::secondary_button(ui, colors, icons::MINUS)
                    .on_hover_text(i18n::t(Key::MapZoomOut))
                    .clicked()
                {
                    let z = (state.picker_map_memory.zoom() - 1.0).clamp(2.0, 17.0);
                    let _ = state.picker_map_memory.set_zoom(z);
                }
                let layer_lbl = if map_state.is_satellite {
                    i18n::t(Key::SettingsMapLayerStreet)
                } else {
                    i18n::t(Key::SettingsMapLayerSatellite)
                };
                if shared::secondary_button(ui, colors, layer_lbl).clicked() {
                    map_state.is_satellite = !map_state.is_satellite;
                }
            });
        });
        ui.add_space(6.0);

        let clicked = Arc::new(Mutex::new(None));
        let clicked_clone = Arc::clone(&clicked);
        let pin = lat_lon(state.picker_lat, state.picker_lon);
        let plugin = PickerMapPlugin {
            pin_pos: pin,
            clicked_pos: clicked,
            colors: *colors,
        };

        let map_h = (ctx.content_rect().height() - 250.0).clamp(200.0, 340.0);
        let map_w = non_neg(ui.available_width());
        Frame::NONE
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .show(ui, |ui| {
                ui.allocate_ui(Vec2::new(map_w, map_h), |ui| {
                    let tiles = if map_state.is_satellite {
                        &mut map_state.satellite_tiles
                    } else {
                        &mut map_state.street_tiles
                    };
                    let map = Map::new(Some(tiles), &mut state.picker_map_memory, pin)
                        .with_plugin(plugin);
                    let map = crate::widgets::map_view::with_input_prefs(ui, map);
                    ui.add(map);
                });
            });

        if let Ok(mut guard) = clicked_clone.lock()
            && let Some((lat, lon)) = guard.take()
        {
            state.picker_lat = lat;
            state.picker_lon = lon;
        }
    });

    match outcome {
        ModalResult::Confirmed => {
            let mut home = state.config.home;
            home.lat = state.picker_lat;
            home.lon = state.picker_lon;
            state.apply_home(home);
            state.picker_open = false;
        }
        ModalResult::Cancelled => {
            state.picker_open = false;
        }
        ModalResult::Open => {}
    }
}
