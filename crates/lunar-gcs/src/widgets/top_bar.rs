//! Top header bar (brand, centered pill navigation, connection & utility controls),
//! single-bar telemetry instrument strip, and detail popups.

use egui::{
    Align, Align2, Color32, CornerRadius, FontFamily, FontId, Id, Layout, Margin, Order, Pos2,
    Rect, RichText, Sense, Stroke, Ui, UiBuilder, vec2,
};
use lunar_app::health::{self, BatteryParams, HealthLevel};
use lunar_app::layout::KpiKind;
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::{AppSettings, FlyLayoutProfile, ShareMode, ThemeSetting};
use lunar_app::telemetry::RtkFixStatus;
use lunar_app::{Tone, connection_state};
use lunar_core::rtk::RtkState;

use crate::i18n::{self, Key};
use crate::icons;
use crate::pages::Page;
use crate::theme::{self, ThemeColors};
use crate::widgets::connection_bar::{ConnectionBarState, render_connection_bar};
use crate::widgets::nav_rail::{pill_nav_width, render_pill_nav};
use crate::widgets::shared::{self, BadgeTone, non_neg};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BarDensity {
    Full,
    Compact,
    Tight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopBarPopup {
    Battery,
    Gps,
    Ekf,
    Link,
}

pub fn format_gps_fix_short(fix: Option<&str>) -> &'static str {
    match fix {
        Some(s) => {
            let upper = s.to_ascii_uppercase();
            if upper.contains("RTK_FIXED") || upper == "RTK" {
                "RTK"
            } else if upper.contains("RTK_FLOAT") || upper == "FLOAT" {
                "Float"
            } else if upper.contains("3D") {
                "3D"
            } else if upper.contains("2D") {
                "2D"
            } else if upper.contains("DGPS") {
                "DGPS"
            } else {
                i18n::t(Key::GpsNoFix)
            }
        }
        None => "—",
    }
}

/// Renders the transparent 44 px header row: brand + link string (left), floating pill
/// navigation (center), and connection/profile/theme/notification/window-control pills (right).
/// Returns `true` if the window close button was clicked.
#[allow(clippy::too_many_arguments)]
pub fn render_top_bar(
    ui: &mut Ui,
    session: &Session,
    snapshot: &SessionSnapshot,
    connection_bar_state: &mut ConnectionBarState,
    settings: &mut AppSettings,
    current_page: &mut Page,
    show_messages: &mut bool,
    cli_connect: Option<&str>,
    is_maximized: bool,
    colors: &ThemeColors,
) -> bool {
    let avail_w = ui.available_width();
    let window_w = avail_w + 20.0;
    let density = if window_w >= 1400.0 {
        BarDensity::Full
    } else if window_w >= 1260.0 {
        BarDensity::Compact
    } else {
        BarDensity::Tight
    };

    let (full, header_bg_resp) = ui.allocate_exact_size(vec2(avail_w, 44.0), Sense::click());
    let mut close_clicked = false;

    // 1. Right side controls drawn first using right-to-left layout
    let right_res = ui.scope_builder(
        UiBuilder::new()
            .max_rect(full)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            let item_gap = if density == BarDensity::Tight {
                4.0
            } else {
                8.0
            };
            ui.spacing_mut().item_spacing = vec2(item_gap, 0.0);

            if render_window_controls(ui, is_maximized, colors) {
                close_clicked = true;
            }

            // Thin 1 px vertical divider before window controls (none on Android: no window buttons)
            let (div_rect, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
            if !cfg!(target_os = "android") && ui.is_rect_visible(div_rect) {
                ui.painter().vline(
                    div_rect.center().x,
                    div_rect.y_range(),
                    Stroke::new(1.0_f32, colors.border),
                );
            }

            // User chip (only when session.auth_required())
            if session.auth_required() {
                let (username, role_label) = if let Some(user) = session.current_user() {
                    (user.username.clone(), i18n::role_label(user.role))
                } else if let Some((actor, role)) = session.actor() {
                    (actor.to_string(), i18n::role_label(role))
                } else {
                    ("—".to_string(), "—")
                };

                let chip_text = if density == BarDensity::Tight {
                    RichText::new(icons::USER).size(15.0).color(colors.fg)
                } else {
                    RichText::new(format!("{}  {} · {}", icons::USER, username, role_label))
                        .font(theme::font_meta())
                        .color(colors.fg)
                };

                let chip_res = ui
                    .scope(|ui| {
                        apply_control_widget_style(ui, colors);
                        ui.menu_button(chip_text, |ui| {
                            shared::animate_combo_open(
                                ui,
                                Id::new("top_bar_user_menu_anim"),
                                |ui| {
                                    ui.set_min_width(130.0);
                                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                    if shared::popup_menu_item(
                                        ui,
                                        colors,
                                        i18n::t(Key::SignOut),
                                        false,
                                    )
                                    .clicked()
                                    {
                                        session.logout();
                                        ui.close();
                                    }
                                },
                            );
                        })
                    })
                    .inner;
                if density == BarDensity::Tight {
                    chip_res
                        .response
                        .on_hover_text(format!("{} · {}", username, role_label));
                }
            }

            // Notifications bell with count
            let total_count = snapshot.events.len() + snapshot.alerts.len();
            let has_danger = snapshot.danger_alerts_count > 0;
            let bell_tooltip = if has_danger {
                i18n::critical_alerts_tooltip(snapshot.danger_alerts_count)
            } else {
                i18n::t(Key::MessagesAndAlerts).to_string()
            };

            let bell_resp = if total_count == 0 && !has_danger {
                shared::icon_button(ui, colors, icons::BELL)
            } else {
                let label_text = if total_count > 0 {
                    format!("{} {total_count}", icons::BELL)
                } else {
                    icons::BELL.to_string()
                };
                let (fill, text_color) = if has_danger {
                    (colors.danger_bg, colors.danger)
                } else {
                    (colors.surface, colors.fg)
                };
                let hover_fill = if has_danger {
                    theme::lerp_color(colors.danger_bg, colors.danger, 0.10)
                } else {
                    colors.surface_hover
                };
                let font = if has_danger {
                    theme::font_body_semibold()
                } else {
                    theme::font_body()
                };
                let hover_border = theme::lerp_color(colors.border, colors.fg_muted, 0.35);
                shared::animated_button(
                    ui,
                    label_text,
                    shared::AnimatedButtonStyle {
                        fill,
                        hover_fill,
                        stroke: Stroke::new(1.0_f32, colors.border),
                        hover_stroke: Stroke::new(1.0_f32, hover_border),
                        fg: text_color,
                        hover_fg: text_color,
                        ripple_color: text_color,
                        font,
                        corner_radius_px: 6.0,
                        min_size: vec2(32.0, 32.0),
                        padding: ui.spacing().button_padding,
                        enabled: true,
                    },
                )
            };

            if bell_resp.on_hover_text(bell_tooltip).clicked() {
                *show_messages = !*show_messages;
            }

            // Alarm sound mute (session only). Muted state is drawn in warning colors so it
            // is never forgotten.
            let sound = session.sound();
            let muted = sound.is_muted();
            let mute_resp = if muted {
                let hover_border = theme::lerp_color(colors.warn, colors.fg, 0.2);
                shared::animated_button(
                    ui,
                    icons::SOUND_OFF.to_string(),
                    shared::AnimatedButtonStyle {
                        fill: colors.warn_bg,
                        hover_fill: theme::lerp_color(colors.warn_bg, colors.warn, 0.12),
                        stroke: Stroke::new(1.0_f32, colors.warn),
                        hover_stroke: Stroke::new(1.0_f32, hover_border),
                        fg: colors.warn,
                        hover_fg: colors.warn,
                        ripple_color: colors.warn,
                        font: theme::font_body_semibold(),
                        corner_radius_px: 6.0,
                        min_size: vec2(32.0, 32.0),
                        padding: ui.spacing().button_padding,
                        enabled: true,
                    },
                )
                .on_hover_text(i18n::t(Key::AlarmSoundsMutedTooltip))
            } else {
                shared::icon_button(ui, colors, icons::SOUND_ON)
                    .on_hover_text(i18n::t(Key::AlarmSoundsOnTooltip))
            };
            if mute_resp.clicked() {
                sound.set_muted(!muted);
            }

            // Theme toggle button
            let is_dark = settings.theme == ThemeSetting::Dark;
            let (theme_icon, theme_tooltip) = if is_dark {
                (
                    egui_phosphor::regular::SUN,
                    i18n::t(Key::SwitchToLightTheme),
                )
            } else {
                (
                    egui_phosphor::regular::MOON,
                    i18n::t(Key::SwitchToDarkTheme),
                )
            };
            let theme_resp =
                shared::icon_button(ui, colors, theme_icon).on_hover_text(theme_tooltip);
            crate::demo::mark(ui.ctx(), "topbar.theme", theme_resp.rect);
            if theme_resp.clicked() {
                settings.theme = if is_dark {
                    ThemeSetting::Light
                } else {
                    ThemeSetting::Dark
                };
                let _ = settings.save();
            }

            // Layout Profile Pencil Menu
            let current_profile_name = match settings.fly_layout {
                FlyLayoutProfile::Default => i18n::t(Key::LayoutDefault),
                FlyLayoutProfile::Teknofest => "TEKNOFEST",
                FlyLayoutProfile::TestFlight => i18n::t(Key::LayoutTestFlight),
            };

            let profile_label = if density == BarDensity::Full {
                RichText::new(format!("{} {}", icons::PENCIL, current_profile_name))
                    .font(theme::font_meta())
                    .color(colors.fg)
            } else {
                RichText::new(icons::PENCIL).size(14.0).color(colors.fg)
            };

            let profile_combo_res = ui
                .scope(|ui| {
                    apply_control_widget_style(ui, colors);
                    let mut combo = egui::ComboBox::from_id_salt("top_bar_layout_profile_combo")
                        .selected_text(profile_label);
                    if density != BarDensity::Full {
                        combo = combo.width(44.0);
                    }
                    combo.show_ui(ui, |ui| {
                        shared::animate_combo_open(
                            ui,
                            Id::new("top_bar_layout_profile_combo_anim"),
                            |ui| {
                                ui.set_min_width(170.0);
                                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                ui.label(
                                    RichText::new(i18n::t(Key::FlyLayoutTitle))
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                );
                                if shared::popup_menu_item(
                                    ui,
                                    colors,
                                    i18n::t(Key::LayoutDefault),
                                    settings.fly_layout == FlyLayoutProfile::Default,
                                )
                                .clicked()
                                {
                                    settings.fly_layout = FlyLayoutProfile::Default;
                                    let _ = settings.save();
                                    ui.close();
                                }
                                if shared::popup_menu_item(
                                    ui,
                                    colors,
                                    "TEKNOFEST",
                                    settings.fly_layout == FlyLayoutProfile::Teknofest,
                                )
                                .clicked()
                                {
                                    settings.fly_layout = FlyLayoutProfile::Teknofest;
                                    let _ = settings.save();
                                    ui.close();
                                }
                                if shared::popup_menu_item(
                                    ui,
                                    colors,
                                    i18n::t(Key::LayoutTestFlight),
                                    settings.fly_layout == FlyLayoutProfile::TestFlight,
                                )
                                .clicked()
                                {
                                    settings.fly_layout = FlyLayoutProfile::TestFlight;
                                    let _ = settings.save();
                                    ui.close();
                                }
                            },
                        );
                    })
                })
                .inner;

            if density != BarDensity::Full {
                profile_combo_res
                    .response
                    .on_hover_text(i18n::fly_layout_tooltip(current_profile_name));
            }

            // Connection Bar (lays out right-to-left with its parent)
            render_connection_bar(
                ui,
                connection_bar_state,
                session,
                snapshot,
                settings,
                colors,
                density,
            );

            // Connection status pill (leftmost of the right group)
            let conn_state = connection_state(
                snapshot.status,
                snapshot.is_signing,
                snapshot.lost_silent_for_s,
            );
            let badge_tone = match conn_state.tone {
                Tone::Ok => BadgeTone::Ok,
                Tone::Warn => BadgeTone::Warn,
                Tone::Danger | Tone::Critical => BadgeTone::Danger,
            };
            let (conn_text, conn_hint) = i18n::connection_badge(
                snapshot.status,
                snapshot.is_signing,
                snapshot.lost_silent_for_s,
            );
            shared::status_badge_h(ui, colors, badge_tone, &conn_text, 32.0)
                .on_hover_text(conn_hint);

            if snapshot.vehicles.len() > 1 {
                let active_id = snapshot
                    .active_vehicle_id
                    .or_else(|| snapshot.vehicles.first().map(|v| v.system_id))
                    .unwrap_or(1);
                let chip_label = RichText::new(format!("#{active_id} {}", icons::CARET_DOWN))
                    .font(theme::font_body_semibold())
                    .color(colors.fg);
                let chip_res = ui
                    .scope(|ui| {
                        apply_control_widget_style(ui, colors);
                        ui.menu_button(chip_label, |ui| {
                            shared::animate_combo_open(
                                ui,
                                Id::new("top_bar_vehicle_switcher_anim"),
                                |ui| {
                                    ui.set_min_width(210.0);
                                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                    ui.label(
                                        RichText::new(i18n::t(Key::MultiVehicleHeader))
                                            .font(theme::font_meta())
                                            .color(colors.fg_muted),
                                    );
                                    for v in &snapshot.vehicles {
                                        let is_active =
                                            Some(v.system_id) == snapshot.active_vehicle_id;
                                        let mode = v.mode_name.unwrap_or("—");
                                        let row = i18n::vehicle_menu_row(
                                            v.system_id,
                                            mode,
                                            v.battery_pct,
                                            v.armed,
                                        );
                                        if shared::popup_menu_item(ui, colors, &row, is_active)
                                            .clicked()
                                        {
                                            if !is_active {
                                                match session.select_vehicle(v.system_id) {
                                                    Ok(()) => {
                                                        shared::push_pending_toast(
                                                            ui.ctx(),
                                                            false,
                                                            i18n::active_vehicle_toast(v.system_id),
                                                        );
                                                    }
                                                    Err(err) => {
                                                        shared::push_pending_toast(
                                                            ui.ctx(),
                                                            true,
                                                            err,
                                                        );
                                                    }
                                                }
                                            }
                                            ui.close();
                                        }
                                    }
                                },
                            );
                        })
                    })
                    .inner;
                chip_res
                    .response
                    .on_hover_text(i18n::t(Key::MultiVehicleChipTooltip));
            }

            if snapshot.manual_control_active {
                shared::status_badge_h(ui, colors, BadgeTone::Ok, "JOYSTICK", 32.0)
                    .on_hover_text(i18n::t(Key::JoystickActiveBadgeTooltip));
            }

            if snapshot.share.running {
                let is_full = snapshot.share.mode == ShareMode::FullControl;
                let tone = if is_full {
                    BadgeTone::Danger
                } else {
                    BadgeTone::Info
                };
                let badge_text = i18n::share_top_bar_badge(snapshot.share.clients.len());
                let port = snapshot.share.bound_port.unwrap_or(settings.share.port);
                let tip = i18n::share_top_bar_tooltip(port, is_full, snapshot.share.clients.len());
                shared::status_badge_h(ui, colors, tone, &badge_text, 32.0).on_hover_text(tip);
            }

            if snapshot.rtk_active {
                let (rtk_tone, state_text, err_opt) = match &snapshot.rtk_status.state {
                    RtkState::Error(err) => (
                        BadgeTone::Danger,
                        i18n::t(Key::RtkStateError),
                        Some(err.as_str()),
                    ),
                    RtkState::Streaming => {
                        let tone = if snapshot.telemetry.rtk_fix_status() == RtkFixStatus::Fixed {
                            BadgeTone::Ok
                        } else {
                            BadgeTone::Warn
                        };
                        (tone, i18n::t(Key::RtkStateStreaming), None)
                    }
                    RtkState::Connecting => {
                        (BadgeTone::Warn, i18n::t(Key::RtkStateConnecting), None)
                    }
                    RtkState::Stopped => (BadgeTone::Muted, i18n::t(Key::RtkStateStopped), None),
                };
                let fix_text = match snapshot.telemetry.rtk_fix_status() {
                    RtkFixStatus::Fixed => i18n::t(Key::RtkFixFixed),
                    RtkFixStatus::Float => i18n::t(Key::RtkFixFloat),
                    RtkFixStatus::NoRtk => i18n::t(Key::RtkFixNoRtk),
                    RtkFixStatus::NoData => i18n::t(Key::NoData),
                };
                let rate_text = i18n::format_rtk_rate(snapshot.rtk_status.bytes_per_s);
                let tooltip = i18n::rtk_top_bar_tooltip(state_text, &rate_text, fix_text, err_opt);
                shared::status_badge_h(ui, colors, rtk_tone, "RTK", 32.0).on_hover_text(tooltip);
            }

            if let Some(tlog_path) = &snapshot.recording_tlog {
                render_recording_chip(ui, colors, tlog_path, density == BarDensity::Full);
            }
        },
    );

    let right_w = if right_res.response.rect.is_positive() {
        right_res.response.rect.width()
    } else {
        0.0
    };

    // 2. Left brand block: 28x28 brand mark + "Lunar GCS" + real link string
    let role = session.actor().map(|(_, r)| r);
    // Smallest nav the header can fall back to (icons only, tight padding).
    let min_nav_w = pill_nav_width(ui, role, true, 6.0, colors);
    let left_max_w = (full.width() - right_w - min_nav_w - 24.0).clamp(32.0, 240.0);
    let show_brand_text = left_max_w >= 110.0;
    let left_max_rect = Rect::from_min_size(full.min, vec2(left_max_w, full.height()));
    let link_text =
        format_header_link_string(snapshot, connection_bar_state, settings, cli_connect);

    let left_res = ui.scope_builder(
        UiBuilder::new()
            .max_rect(left_max_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.set_clip_rect(left_max_rect);
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

            let (tile_rect, tile_resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
            if ui.is_rect_visible(tile_rect) {
                crate::widgets::illustrations::draw_lunar_mark(ui, tile_rect, colors);
            }

            if show_brand_text {
                // `ui.vertical` would take the full row height and start at the top, leaving the
                // text above the centered mark; allocate exactly the two text rows instead so the
                // centered row layout aligns the block with the mark.
                let title_font = FontId::new(14.0, theme::semibold());
                let link_font = FontId::new(11.5, theme::mono());
                let text_h =
                    ui.fonts_mut(|f| f.row_height(&title_font) + f.row_height(&link_font)) + 1.0;
                let text_w = (ui.available_width()).max(0.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, text_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                        ui.label(RichText::new("Lunar GCS").font(title_font).color(colors.fg));
                        let link_resp = ui.add(
                            egui::Label::new(
                                RichText::new(&link_text)
                                    .font(link_font)
                                    .color(colors.fg_muted),
                            )
                            .truncate(),
                        );
                        link_resp.on_hover_text(&link_text);
                    },
                );
            } else {
                tile_resp.on_hover_text(format!("Lunar GCS\n{link_text}"));
            }
        },
    );

    let left_w = if left_res.response.rect.is_positive() {
        left_res.response.rect.width()
    } else {
        0.0
    };

    // 3. Centered pill navigation (clamped inside the free space between Left and Right)
    let gap_min_x = full.min.x + left_w + 8.0;
    let gap_max_x = full.max.x - right_w - 8.0;
    let gap_w = (gap_max_x - gap_min_x).max(0.0);

    if gap_w > 0.0 {
        let full_nav_w = pill_nav_width(ui, role, false, 12.0, colors);
        let icons_only = window_w < 1180.0 || gap_w < full_nav_w;
        // Icon-only tabs tighten their padding before the pill would be clipped (e.g. 1024 px
        // wide while disconnected, when the connection controls take more room).
        let (nav_pad, nav_w) = if icons_only {
            [12.0_f32, 9.0, 6.0]
                .iter()
                .map(|&pad| (pad, pill_nav_width(ui, role, true, pad, colors)))
                .find(|&(_, w)| w <= gap_w)
                .unwrap_or((6.0, pill_nav_width(ui, role, true, 6.0, colors)))
        } else {
            (12.0, full_nav_w)
        };
        let ideal_x = full.center().x - nav_w * 0.5;
        let nav_x = ideal_x.clamp(gap_min_x, (gap_max_x - nav_w).max(gap_min_x));
        let nav_rect = Rect::from_min_size(
            Pos2::new(nav_x, full.min.y),
            vec2(nav_w.min(gap_w), full.height()),
        );

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(nav_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.set_clip_rect(nav_rect);
                render_pill_nav(ui, current_page, role, icons_only, nav_pad, colors);
            },
        );
    }

    // 4. Empty header area acts as title bar: drag moves window, double-click toggles maximized.
    // The background senses clicks only. Buttons sit on top of it, so it is "hovered" only
    // when the pointer is over a real gap. (If it sensed drags, egui would route a
    // press-and-drag that starts on a click-only button to the background and move the window.)
    // A drag is armed only when the press itself lands on a gap, and starts once the pointer
    // has clearly moved, so a click on a control can never move or maximize the window.
    {
        let ctx = ui.ctx().clone();
        let armed_id = Id::new("lunar_header_drag_armed");
        let (pressed, down, dragging) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.is_decidedly_dragging(),
            )
        });
        if pressed {
            let on_gap = header_bg_resp.hovered();
            ctx.data_mut(|d| d.insert_temp(armed_id, on_gap));
        }
        let armed = ctx.data(|d| d.get_temp::<bool>(armed_id)).unwrap_or(false);

        if header_bg_resp.double_clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
        } else if armed && down && dragging {
            ctx.data_mut(|d| d.insert_temp(armed_id, false));
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if !down && armed {
            ctx.data_mut(|d| d.insert_temp(armed_id, false));
        }
    }

    close_clicked
}

fn render_recording_chip(
    ui: &mut Ui,
    colors: &ThemeColors,
    path: &std::path::Path,
    show_text: bool,
) {
    let tip = path.display().to_string();
    if show_text {
        shared::status_badge_h(ui, colors, BadgeTone::Danger, "REC", 32.0).on_hover_text(tip);
    } else {
        let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
        if ui.is_rect_visible(rect) {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(255), colors.danger_bg);
            ui.painter()
                .circle_filled(rect.center(), 3.5, colors.danger);
        }
        resp.on_hover_text(tip);
    }
}

/// Renders the three 32x32 ghost window control buttons (minimize, maximize/restore, close)
/// in right-to-left order. Returns `true` when the close button is clicked.
pub fn render_window_controls(ui: &mut Ui, is_maximized: bool, colors: &ThemeColors) -> bool {
    let mut close_clicked = false;
    // Android apps are full screen and closed by the system; there is no window to manage.
    if cfg!(target_os = "android") {
        return close_clicked;
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);

        if ghost_window_btn(ui, colors, icons::WIN_CLOSE, true)
            .on_hover_text(i18n::t(Key::Close))
            .clicked()
        {
            close_clicked = true;
        }

        let (max_icon, max_tooltip) = if is_maximized {
            (icons::WIN_RESTORE, i18n::t(Key::WindowRestore))
        } else {
            (icons::WIN_MAXIMIZE, i18n::t(Key::WindowMaximize))
        };
        if ghost_window_btn(ui, colors, max_icon, false)
            .on_hover_text(max_tooltip)
            .clicked()
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
        }

        if ghost_window_btn(ui, colors, icons::WIN_MINIMIZE, false)
            .on_hover_text(i18n::t(Key::WindowMinimize))
            .clicked()
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    });
    close_clicked
}

fn ghost_window_btn(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    is_close: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let motion = shared::button_motion(ui, &response, true);
        let (target_bg, target_fg) = if is_close {
            (colors.danger_solid, colors.fg_on_solid)
        } else {
            (colors.surface2, colors.fg)
        };
        let mut bg = target_bg.gamma_multiply(motion.hover_t);
        if motion.press_t > 0.001 {
            bg = theme::lerp_color(bg, theme::adjust_fill_press(target_bg), motion.press_t);
        }
        let fg = theme::lerp_color(colors.fg, target_fg, motion.hover_t);
        let ripple_c = if is_close {
            colors.fg_on_solid
        } else {
            colors.fg
        };

        shared::paint_with_scale(ui, rect.center(), motion.scale, |ui| {
            if bg.a() > 0 {
                ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
            }
            shared::press_feedback(ui, &response, rect, 6.0, ripple_c, true);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                icon,
                FontId::new(15.0, egui::FontFamily::Proportional),
                fg,
            );
        });
    }
    response
}

/// Renders the telemetry KPI strip as a single `surface` instrument bar with 1 px dividers
/// and any active detail popup.
/// When `compact` is true (used on all pages except Fly), the bar renders as a single 32 px row.
pub fn render_kpi_strip(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    kpi_cards: &[KpiKind],
    active_popup: &mut Option<TopBarPopup>,
    compact: bool,
    colors: &ThemeColors,
) {
    if kpi_cards.is_empty() {
        *active_popup = None;
        return;
    }

    let avail_w = ui.available_width();
    let window_w = avail_w + 20.0;
    let n = kpi_cards.len();
    let dividers_w = n.saturating_sub(1) as f32;
    let bar_inner_w = non_neg(avail_w - 2.0);
    let cell_w = non_neg((bar_inner_w - dividers_w) / n as f32);
    let cell_h = if compact { 32.0 } else { 48.0 };

    let age_ms = snapshot
        .telemetry_at
        .map(|t| t.elapsed().as_millis() as u64);
    let is_fresh = health::fresh(HealthLevel::Ok, age_ms) != HealthLevel::Unknown;
    let t = &snapshot.telemetry;

    let mut popup_rect = Rect::ZERO;
    let mut clicked_popup = None;

    let strip_resp = egui::Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(bar_inner_w);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                for (idx, &kind) in kpi_cards.iter().enumerate() {
                    if idx > 0 {
                        let (div_rect, _) =
                            ui.allocate_exact_size(vec2(1.0, cell_h), Sense::hover());
                        if ui.is_rect_visible(div_rect) {
                            let x = div_rect.center().x;
                            ui.painter().vline(
                                x,
                                div_rect.y_range(),
                                Stroke::new(1.0_f32, colors.border),
                            );
                            let tip_h = (cell_h * 0.25).min(10.0);
                            let tip_col = Color32::from_rgba_unmultiplied(
                                colors.moon.r(),
                                colors.moon.g(),
                                colors.moon.b(),
                                64,
                            );
                            ui.painter().vline(
                                x,
                                egui::Rangef::new(
                                    div_rect.min.y + 1.0,
                                    div_rect.min.y + 1.0 + tip_h,
                                ),
                                Stroke::new(1.0_f32, tip_col),
                            );
                        }
                    }

                    let is_first = idx == 0;
                    let is_last = idx + 1 == n;

                    match kind {
                        KpiKind::Mode => {
                            let mode_val = t.mode_name.unwrap_or("—");
                            let (arm_text, arm_hint) = match t.armed {
                                Some(true) => {
                                    (i18n::t(Key::KpiArmedText), i18n::t(Key::KpiArmedHint))
                                }
                                Some(false) => {
                                    (i18n::t(Key::KpiDisarmedText), i18n::t(Key::KpiDisarmedHint))
                                }
                                None => ("—", i18n::t(Key::KpiModeHint)),
                            };
                            render_instrument_cell(
                                ui,
                                cell_w,
                                cell_h,
                                window_w,
                                is_first,
                                is_last,
                                compact,
                                colors,
                                i18n::t(Key::KpiFlightMode),
                                mode_val,
                                arm_text,
                                BadgeTone::Muted,
                                arm_hint,
                                None,
                                active_popup,
                                &mut clicked_popup,
                                &mut popup_rect,
                            );
                        }
                        KpiKind::Battery => {
                            let raw_batt_level = health::battery_level(
                                t.battery_voltage_v,
                                t.battery_remaining_pct,
                                &BatteryParams::default(),
                            );
                            let batt_level = health::fresh(raw_batt_level, age_ms);
                            let batt_tone = health_to_badge_tone(batt_level);
                            let batt_val = t
                                .battery_remaining_pct
                                .map(|p| format!("{p}%"))
                                .unwrap_or_else(|| "—".to_string());
                            let batt_sub = match (t.battery_voltage_v, t.battery_current_a) {
                                (Some(v), Some(a)) => {
                                    format!(
                                        "{} V · {} A",
                                        shared::format_1dec(v),
                                        shared::format_1dec(a)
                                    )
                                }
                                (Some(v), None) => format!("{} V", shared::format_1dec(v)),
                                (None, Some(a)) => format!("{} A", shared::format_1dec(a)),
                                (None, None) => "—".to_string(),
                            };

                            render_instrument_cell(
                                ui,
                                cell_w,
                                cell_h,
                                window_w,
                                is_first,
                                is_last,
                                compact,
                                colors,
                                i18n::t(Key::KpiBattery),
                                &batt_val,
                                &batt_sub,
                                batt_tone,
                                i18n::t(Key::KpiBatteryHint),
                                Some(TopBarPopup::Battery),
                                active_popup,
                                &mut clicked_popup,
                                &mut popup_rect,
                            );
                        }
                        KpiKind::Gps => {
                            let fix_short = format_gps_fix_short(t.gps_fix.as_deref());
                            let raw_gps_level =
                                health::gps_level(t.gps_fix.as_deref(), t.satellites, t.hdop);
                            let gps_level = health::fresh(raw_gps_level, age_ms);
                            let gps_tone = health_to_badge_tone(gps_level);
                            let gps_val = if let Some(sats) = t.satellites {
                                format!("{sats} · {fix_short}")
                            } else {
                                fix_short.to_string()
                            };
                            let gps_sub = t
                                .hdop
                                .map(|h| format!("HDOP {}", shared::format_1dec(h)))
                                .unwrap_or_else(|| "—".to_string());

                            render_instrument_cell(
                                ui,
                                cell_w,
                                cell_h,
                                window_w,
                                is_first,
                                is_last,
                                compact,
                                colors,
                                "GPS",
                                &gps_val,
                                &gps_sub,
                                gps_tone,
                                i18n::t(Key::KpiGpsHint),
                                Some(TopBarPopup::Gps),
                                active_popup,
                                &mut clicked_popup,
                                &mut popup_rect,
                            );
                        }
                        KpiKind::Ekf => {
                            let raw_ekf_level = health::ekf_level(t.ekf_variance_max, t.ekf_flags);
                            let ekf_level = health::fresh(raw_ekf_level, age_ms);
                            let ekf_tone = health_to_badge_tone(ekf_level);
                            let ekf_val = t
                                .ekf_variance_max
                                .map(|var| format!("{var:.2}"))
                                .unwrap_or_else(|| "—".to_string());
                            let ekf_sub = match ekf_level {
                                HealthLevel::Ok => i18n::t(Key::KpiEkfNormal),
                                HealthLevel::Warn | HealthLevel::Crit => {
                                    i18n::t(Key::KpiEkfAboveThreshold)
                                }
                                HealthLevel::Unknown => "—",
                            };

                            render_instrument_cell(
                                ui,
                                cell_w,
                                cell_h,
                                window_w,
                                is_first,
                                is_last,
                                compact,
                                colors,
                                "EKF",
                                &ekf_val,
                                ekf_sub,
                                ekf_tone,
                                i18n::t(Key::KpiEkfHint),
                                Some(TopBarPopup::Ekf),
                                active_popup,
                                &mut clicked_popup,
                                &mut popup_rect,
                            );
                        }
                        KpiKind::Link => {
                            let loss_pct = snapshot.link_stats.as_ref().map(|s| s.loss_percent);
                            let link_level = health::link_level(snapshot.status, loss_pct, age_ms);
                            let link_tone = health_to_badge_tone(link_level);
                            let link_val = match (snapshot.status, loss_pct) {
                                (SessionStatus::Lost, _) => i18n::t(Key::KpiLinkLost).to_string(),
                                (SessionStatus::Connected, Some(loss)) => {
                                    format!("{:.0}%", (100.0 - loss).clamp(0.0, 100.0))
                                }
                                _ => "—".to_string(),
                            };
                            let link_sub = match (snapshot.status, snapshot.link_stats.as_ref()) {
                                (SessionStatus::Connected | SessionStatus::Lost, Some(stats)) => {
                                    i18n::kpi_link_lost_packets(stats.lost_packets)
                                }
                                (SessionStatus::Lost, None) => {
                                    i18n::t(Key::KpiLinkConnLost).to_string()
                                }
                                (SessionStatus::Connecting, _) => {
                                    i18n::t(Key::KpiLinkConnecting).to_string()
                                }
                                (SessionStatus::Waiting, _) => {
                                    i18n::t(Key::KpiLinkWaiting).to_string()
                                }
                                _ => i18n::t(Key::Disconnected).to_string(),
                            };

                            render_instrument_cell(
                                ui,
                                cell_w,
                                cell_h,
                                window_w,
                                is_first,
                                is_last,
                                compact,
                                colors,
                                "Link",
                                &link_val,
                                &link_sub,
                                link_tone,
                                i18n::t(Key::KpiLinkHint),
                                Some(TopBarPopup::Link),
                                active_popup,
                                &mut clicked_popup,
                                &mut popup_rect,
                            );
                        }
                        KpiKind::AltSpeed => {
                            let alt_val = if is_fresh {
                                match t.alt_rel_m {
                                    Some(alt_m) => {
                                        let (val, unit) = match settings.alt_unit {
                                            lunar_app::settings::AltUnit::Meters => (alt_m, "m"),
                                            lunar_app::settings::AltUnit::Feet => {
                                                (alt_m * 3.28084, "ft")
                                            }
                                        };
                                        format!("{} {unit}", shared::format_1dec(val))
                                    }
                                    None => "—".to_string(),
                                }
                            } else {
                                "—".to_string()
                            };
                            let speed_sub = if is_fresh {
                                match t.groundspeed_ms {
                                    Some(speed_ms) => {
                                        let (val, unit) = match settings.speed_unit {
                                            lunar_app::settings::SpeedUnit::MetersPerSecond => {
                                                (speed_ms, "m/s")
                                            }
                                            lunar_app::settings::SpeedUnit::KilometersPerHour => {
                                                (speed_ms * 3.6, "km/h")
                                            }
                                        };
                                        format!("{} {unit}", shared::format_1dec(val))
                                    }
                                    None => "—".to_string(),
                                }
                            } else {
                                "—".to_string()
                            };

                            render_instrument_cell(
                                ui,
                                cell_w,
                                cell_h,
                                window_w,
                                is_first,
                                is_last,
                                compact,
                                colors,
                                i18n::t(Key::KpiAltSpeed),
                                &alt_val,
                                &speed_sub,
                                BadgeTone::Muted,
                                i18n::t(Key::KpiAltSpeedHint),
                                None,
                                active_popup,
                                &mut clicked_popup,
                                &mut popup_rect,
                            );
                        }
                    }
                }
            });
        });

    shared::paint_overlay_top_highlight(ui.painter(), strip_resp.response.rect, 10.0, colors);

    shared::set_header_bottom(ui.ctx(), strip_resp.response.rect.max.y + 8.0);

    if let Some(p) = clicked_popup {
        if *active_popup == Some(p) {
            *active_popup = None;
        } else {
            *active_popup = Some(p);
        }
    }

    if let Some(popup) = *active_popup {
        if popup_rect != Rect::ZERO {
            render_topbar_popup_contents(
                ui.ctx(),
                popup,
                popup_rect,
                snapshot,
                age_ms,
                active_popup,
                colors,
            );
        } else {
            *active_popup = None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_instrument_cell(
    ui: &mut Ui,
    cell_w: f32,
    cell_h: f32,
    window_w: f32,
    is_first: bool,
    is_last: bool,
    compact: bool,
    colors: &ThemeColors,
    label: &str,
    value: &str,
    sub: &str,
    tone: BadgeTone,
    tooltip: &str,
    popup_kind: Option<TopBarPopup>,
    active_popup: &Option<TopBarPopup>,
    clicked_popup: &mut Option<TopBarPopup>,
    popup_rect: &mut Rect,
) {
    let sense = if popup_kind.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(cell_w, cell_h), sense);
    if popup_kind.is_some() {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    if !tooltip.is_empty() {
        resp = resp.on_hover_text(tooltip);
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);

        if popup_kind.is_some() {
            let is_active = *active_popup == popup_kind;
            let motion = shared::button_motion(ui, &resp, true);
            let bg_t = if is_active { 1.0 } else { motion.hover_t };
            if bg_t > 0.001 || motion.press_t > 0.001 {
                let r = 9_u8;
                let rounding = CornerRadius {
                    nw: if is_first { r } else { 0 },
                    sw: if is_first { r } else { 0 },
                    ne: if is_last { r } else { 0 },
                    se: if is_last { r } else { 0 },
                };
                let mut fill = colors.surface_hover.gamma_multiply(bg_t);
                if motion.press_t > 0.001 {
                    fill = theme::lerp_color(
                        fill,
                        theme::adjust_fill_press(colors.surface_hover),
                        motion.press_t,
                    );
                }
                painter.rect_filled(rect, rounding, fill);
            }
            shared::press_feedback(ui, &resp, rect, 6.0, colors.fg, true);
        }

        let has_tick = matches!(tone, BadgeTone::Warn | BadgeTone::Danger);
        if has_tick {
            let tick_color = if tone == BadgeTone::Warn {
                colors.warn
            } else {
                colors.danger
            };
            let tick_x = rect.min.x + if is_first { 3.0 } else { 0.0 };
            let tick_rect = Rect::from_min_max(
                Pos2::new(tick_x, rect.min.y + 6.0),
                Pos2::new(tick_x + 3.0, rect.max.y - 6.0),
            );
            painter.rect_filled(tick_rect, CornerRadius::same(1), tick_color);
        }

        let pad_x = if window_w < 1120.0 { 8.0 } else { 12.0 };
        let tick_pad = if has_tick {
            if is_first { 8.0 } else { 4.0 }
        } else {
            0.0
        };
        let left_x = rect.min.x + pad_x + tick_pad;
        let right_x = (rect.max.x - pad_x).max(left_x);
        let content_rect = Rect::from_min_max(
            Pos2::new(left_x, rect.min.y),
            Pos2::new(right_x, rect.max.y),
        );
        let text_painter = painter.with_clip_rect(content_rect);

        let display_value = if value.is_empty() { "—" } else { value };
        let value_color = if display_value == "—" {
            colors.fg_muted
        } else {
            match tone {
                BadgeTone::Ok => colors.ok,
                BadgeTone::Warn => colors.warn,
                BadgeTone::Danger => colors.danger,
                BadgeTone::Info => colors.info,
                BadgeTone::Muted => colors.fg,
            }
        };

        let label_font = FontId::new(11.0, FontFamily::Proportional);

        if compact {
            let val_font = FontId::new(13.0, theme::mono());
            let val_galley =
                text_painter.layout_no_wrap(display_value.to_string(), val_font, value_color);
            let val_w = val_galley.size().x;
            let val_pos = Pos2::new(
                content_rect.max.x - val_w,
                content_rect.center().y - val_galley.size().y * 0.5,
            );

            let label_max_w = (content_rect.width() - val_w - 8.0).max(0.0);
            if label_max_w > 8.0 {
                let lbl_galley =
                    text_painter.layout_no_wrap(label.to_string(), label_font, colors.fg_muted);
                let lbl_pos = Pos2::new(
                    content_rect.min.x,
                    content_rect.center().y - lbl_galley.size().y * 0.5,
                );
                text_painter
                    .with_clip_rect(Rect::from_min_max(
                        content_rect.min,
                        Pos2::new(content_rect.min.x + label_max_w, content_rect.max.y),
                    ))
                    .galley(lbl_pos, lbl_galley, colors.fg_muted);
            }
            text_painter.galley(val_pos, val_galley, value_color);
        } else {
            // Label 11 fg_muted above
            text_painter.text(
                Pos2::new(content_rect.min.x, content_rect.min.y + 6.0),
                Align2::LEFT_TOP,
                label,
                label_font,
                colors.fg_muted,
            );

            // Mono value + inline muted sub on bottom baseline
            let val_size = if cell_w < 170.0 { 14.5 } else { 16.0 };
            let val_font = FontId::new(val_size, theme::mono());
            let baseline_y = content_rect.max.y - 6.0;
            let val_rect = text_painter.text(
                Pos2::new(content_rect.min.x, baseline_y),
                Align2::LEFT_BOTTOM,
                display_value,
                val_font,
                value_color,
            );

            let sub_x = val_rect.right() + 8.0;
            if !sub.is_empty() && sub_x < content_rect.max.x - 4.0 {
                text_painter.text(
                    Pos2::new(sub_x, baseline_y - 1.0),
                    Align2::LEFT_BOTTOM,
                    sub,
                    FontId::new(11.0, theme::mono()),
                    colors.fg_muted,
                );
            }
        }
    }

    if popup_kind.is_some() && *active_popup == popup_kind {
        *popup_rect = resp.rect;
    }
    if popup_kind.is_some() && resp.clicked() {
        *clicked_popup = popup_kind;
        *popup_rect = resp.rect;
    }
}

fn health_to_badge_tone(level: HealthLevel) -> BadgeTone {
    match level {
        HealthLevel::Ok => BadgeTone::Ok,
        HealthLevel::Warn => BadgeTone::Warn,
        HealthLevel::Crit => BadgeTone::Danger,
        HealthLevel::Unknown => BadgeTone::Muted,
    }
}

fn apply_control_widget_style(ui: &mut Ui, colors: &ThemeColors) {
    let radius = CornerRadius::same(6);
    let border = Stroke::new(1.0_f32, colors.border);
    let style = ui.style_mut();
    style.spacing.interact_size.y = 32.0;

    style.visuals.widgets.inactive.corner_radius = radius;
    style.visuals.widgets.inactive.bg_fill = colors.surface;
    style.visuals.widgets.inactive.weak_bg_fill = colors.surface;
    style.visuals.widgets.inactive.bg_stroke = border;

    style.visuals.widgets.hovered.corner_radius = radius;
    style.visuals.widgets.hovered.bg_fill = colors.surface_hover;
    style.visuals.widgets.hovered.weak_bg_fill = colors.surface_hover;
    style.visuals.widgets.hovered.bg_stroke = border;

    style.visuals.widgets.open.corner_radius = radius;
    style.visuals.widgets.open.bg_fill = colors.surface_hover;
    style.visuals.widgets.open.weak_bg_fill = colors.surface_hover;
    style.visuals.widgets.open.bg_stroke = border;
}

fn format_header_link_string(
    snapshot: &SessionSnapshot,
    state: &ConnectionBarState,
    settings: &AppSettings,
    cli_connect: Option<&str>,
) -> String {
    if snapshot.status == SessionStatus::Idle {
        return i18n::t(Key::Disconnected).to_string();
    }

    if let Some(link) = cli_connect
        && state.selected_port_key == "auto"
    {
        return format_cli_link(link);
    }

    if state.selected_port_key == "auto" {
        if snapshot.is_usb_link {
            format!("USB · {} · MAVLink2", state.baud)
        } else {
            i18n::header_link_auto(state.baud)
        }
    } else if state.selected_port_key == "udp" {
        format!("UDP {} · MAVLink2", state.network_address)
    } else if state.selected_port_key == "udpout" {
        format!("UDP Out {} · MAVLink2", state.network_address)
    } else if state.selected_port_key == "tcp" {
        format!("TCP {} · MAVLink2", state.network_address)
    } else if let Some(stripped) = state.selected_port_key.strip_prefix("profile:") {
        if let Some(prof) = settings
            .connection_profiles
            .iter()
            .find(|p| p.id == stripped)
        {
            let kind = prof.kind.to_lowercase();
            if kind == "serial" {
                format!(
                    "{} · {} · MAVLink2",
                    prof.address,
                    prof.baud.unwrap_or(state.baud)
                )
            } else {
                format!(
                    "{} {} · MAVLink2",
                    prof.kind.to_ascii_uppercase(),
                    prof.address
                )
            }
        } else {
            format!("{} · MAVLink2", state.network_address)
        }
    } else {
        format!("{} · {} · MAVLink2", state.selected_port_key, state.baud)
    }
}

fn format_cli_link(link: &str) -> String {
    if let Some(addr) = link.strip_prefix("udp:") {
        format!("UDP {addr} · MAVLink2")
    } else if let Some(addr) = link.strip_prefix("udpout:") {
        format!("UDP Out {addr} · MAVLink2")
    } else if let Some(addr) = link.strip_prefix("tcp:") {
        format!("TCP {addr} · MAVLink2")
    } else if let Some(rest) = link.strip_prefix("serial:") {
        if let Some((port, baud)) = rest.rsplit_once(':') {
            format!("{port} · {baud} · MAVLink2")
        } else {
            format!("{rest} · MAVLink2")
        }
    } else {
        format!("{link} · MAVLink2")
    }
}

fn render_topbar_popup_contents(
    ctx: &egui::Context,
    popup: TopBarPopup,
    anchor_rect: Rect,
    snapshot: &SessionSnapshot,
    age_ms: Option<u64>,
    active_popup: &mut Option<TopBarPopup>,
    colors: &ThemeColors,
) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *active_popup = None;
        return;
    }

    let t = &snapshot.telemetry;
    let screen_rect = ctx.content_rect();
    let max_x = (screen_rect.max.x - 304.0).max(screen_rect.min.x + 8.0);
    let popup_pos = Pos2::new(
        anchor_rect.min.x.clamp(screen_rect.min.x + 8.0, max_x),
        (anchor_rect.max.y + 6.0).min((screen_rect.max.y - 220.0).max(screen_rect.min.y + 8.0)),
    );

    let popup_anim_id = Id::new((
        "topbar_detail_popup_anim",
        match popup {
            TopBarPopup::Battery => 0_u8,
            TopBarPopup::Gps => 1,
            TopBarPopup::Ekf => 2,
            TopBarPopup::Link => 3,
        },
    ));
    let area = egui::Area::new(Id::new("topbar_detail_popup"))
        .order(Order::Foreground)
        .fixed_pos(popup_pos)
        .show(ctx, |ui| {
            shared::animate_popup_open(ui, popup_anim_id, |ui| {
                shared::popup_frame(colors)
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(280.0);

                        match popup {
                            TopBarPopup::Battery => {
                                let raw_batt_level = health::battery_level(
                                    t.battery_voltage_v,
                                    t.battery_remaining_pct,
                                    &BatteryParams::default(),
                                );
                                let level = health::fresh(raw_batt_level, age_ms);
                                let (summary_text, summary_color) = match level {
                                    HealthLevel::Ok => (i18n::t(Key::PopupNormal), colors.ok),
                                    HealthLevel::Warn => (i18n::t(Key::PopupBattLow), colors.warn),
                                    HealthLevel::Crit => {
                                        (i18n::t(Key::PopupBattCrit), colors.danger)
                                    }
                                    HealthLevel::Unknown => (i18n::t(Key::NoData), colors.fg_muted),
                                };

                                render_popup_header(
                                    ui,
                                    i18n::t(Key::KpiBattery),
                                    summary_text,
                                    summary_color,
                                    colors,
                                );

                                render_detail_row(
                                    ui,
                                    i18n::t(Key::PopupBattVoltage),
                                    &t.battery_voltage_v
                                        .map(|v| format!("{v:.2} V"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    i18n::t(Key::PopupBattCurrent),
                                    &t.battery_current_a
                                        .map(|a| format!("{a:.1} A"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    i18n::t(Key::PopupBattRemaining),
                                    &t.battery_remaining_pct
                                        .map(|p| format!("{p} %"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    i18n::t(Key::PopupBattWarnThreshold),
                                    i18n::t(Key::PopupBattWarnThresholdVal),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    i18n::t(Key::PopupBattCritThreshold),
                                    i18n::t(Key::PopupBattCritThresholdVal),
                                    colors,
                                );
                            }
                            TopBarPopup::Gps => {
                                let raw_gps_level =
                                    health::gps_level(t.gps_fix.as_deref(), t.satellites, t.hdop);
                                let level = health::fresh(raw_gps_level, age_ms);
                                let (summary_text, summary_color) = match level {
                                    HealthLevel::Ok => (i18n::t(Key::PopupGpsGood), colors.ok),
                                    HealthLevel::Warn => (i18n::t(Key::PopupGpsWarn), colors.warn),
                                    HealthLevel::Crit => {
                                        (i18n::t(Key::PopupPosUnreliable), colors.danger)
                                    }
                                    HealthLevel::Unknown => (i18n::t(Key::NoData), colors.fg_muted),
                                };

                                render_popup_header(ui, "GPS", summary_text, summary_color, colors);

                                render_detail_row(
                                    ui,
                                    i18n::t(Key::PopupGpsFixStatus),
                                    format_gps_fix_short(t.gps_fix.as_deref()),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    i18n::t(Key::PopupGpsSatellites),
                                    &t.satellites
                                        .map(|s| s.to_string())
                                        .unwrap_or_else(|| "—".to_string()),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    "HDOP",
                                    &t.hdop
                                        .map(|h| format!("{h:.2}"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    colors,
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(i18n::t(Key::PopupGpsCriteria))
                                        .size(11.0)
                                        .color(colors.fg_muted),
                                );
                            }
                            TopBarPopup::Ekf => {
                                let raw_ekf_level =
                                    health::ekf_level(t.ekf_variance_max, t.ekf_flags);
                                let level = health::fresh(raw_ekf_level, age_ms);
                                let (summary_text, summary_color) = match level {
                                    HealthLevel::Ok => (i18n::t(Key::PopupEkfGood), colors.ok),
                                    HealthLevel::Warn => (i18n::t(Key::PopupEkfWarn), colors.warn),
                                    HealthLevel::Crit => {
                                        (i18n::t(Key::PopupPosUnreliable), colors.danger)
                                    }
                                    HealthLevel::Unknown => (i18n::t(Key::NoData), colors.fg_muted),
                                };

                                render_popup_header(
                                    ui,
                                    i18n::t(Key::PopupEkfTitle),
                                    summary_text,
                                    summary_color,
                                    colors,
                                );

                                render_detail_row(
                                    ui,
                                    i18n::t(Key::PopupEkfWorstVariance),
                                    &t.ekf_variance_max
                                        .map(|v| format!("{v:.2}"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    colors,
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(i18n::t(Key::PopupEkfCriteria))
                                        .size(11.0)
                                        .color(colors.fg_muted),
                                );
                            }
                            TopBarPopup::Link => {
                                let loss_pct = snapshot.link_stats.as_ref().map(|s| s.loss_percent);
                                let level = health::link_level(snapshot.status, loss_pct, age_ms);
                                let (summary_text, summary_color) = match level {
                                    HealthLevel::Ok => (i18n::t(Key::PopupLinkGood), colors.ok),
                                    HealthLevel::Warn => (i18n::t(Key::PopupLinkWarn), colors.warn),
                                    HealthLevel::Crit => {
                                        (i18n::t(Key::PopupLinkCrit), colors.danger)
                                    }
                                    HealthLevel::Unknown => {
                                        (i18n::t(Key::Disconnected), colors.fg_muted)
                                    }
                                };

                                render_popup_header(
                                    ui,
                                    i18n::t(Key::PopupLinkTitle),
                                    summary_text,
                                    summary_color,
                                    colors,
                                );

                                if let Some(stats) = &snapshot.link_stats {
                                    render_detail_row(
                                        ui,
                                        i18n::t(Key::PopupLinkPacketLoss),
                                        &format!("{:.1} %", stats.loss_percent),
                                        colors,
                                    );
                                    render_detail_row(
                                        ui,
                                        i18n::t(Key::PopupLinkRxPackets),
                                        &stats.rx_packets.to_string(),
                                        colors,
                                    );
                                    render_detail_row(
                                        ui,
                                        i18n::t(Key::PopupLinkTxPackets),
                                        &stats.tx_packets.to_string(),
                                        colors,
                                    );
                                    render_detail_row(
                                        ui,
                                        i18n::t(Key::PopupLinkLostPackets),
                                        &stats.lost_packets.to_string(),
                                        colors,
                                    );
                                    render_detail_row(
                                        ui,
                                        i18n::t(Key::PopupLinkDataRate),
                                        &format!("{:.1} kB/s", stats.rx_bytes_per_sec / 1000.0),
                                        colors,
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(i18n::t(Key::PopupLinkNoStats))
                                            .size(12.0)
                                            .color(colors.fg_muted),
                                    );
                                }
                            }
                        }
                    });
            });
        });

    if ctx.input(|i| i.pointer.any_pressed())
        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
        && !area.response.rect.contains(pos)
        && !anchor_rect.contains(pos)
    {
        *active_popup = None;
    }
}

fn render_popup_header(
    ui: &mut Ui,
    title: &str,
    summary: &str,
    summary_color: Color32,
    colors: &ThemeColors,
) {
    ui.label(
        RichText::new(title)
            .font(FontId::new(15.0, theme::semibold()))
            .color(colors.fg),
    );
    ui.add_space(2.0);
    ui.label(
        RichText::new(summary)
            .font(theme::font_body_semibold())
            .color(summary_color),
    );
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);
}

fn render_detail_row(ui: &mut Ui, label: &str, value: &str, colors: &ThemeColors) {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label(
            RichText::new(label)
                .font(theme::font_body())
                .color(colors.fg_muted),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .font(theme::font_body_semibold())
                    .color(colors.fg),
            );
        });
    });
}
