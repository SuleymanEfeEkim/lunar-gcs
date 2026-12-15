//! Top header bar (brand, centered pill navigation, connection & utility pills),
//! 6-card KPI telemetry strip, and detail popups.

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Order, Pos2, Rect, RichText,
    Sense, Stroke, Ui, UiBuilder, vec2,
};
use lunar_app::health::{self, BatteryParams, HealthLevel};
use lunar_app::layout::KpiKind;
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::{AppSettings, FlyLayoutProfile, ThemeSetting};
use lunar_app::{Tone, connection_state};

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
                "Fix yok"
            }
        }
        None => "—",
    }
}

/// Renders the transparent 44 px header row: brand + link string (left), floating pill
/// navigation (center), and connection/profile/theme/notification pills (right).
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
    colors: &ThemeColors,
) {
    let avail_w = ui.available_width();
    let window_w = avail_w + 20.0;
    let density = if window_w >= 1400.0 {
        BarDensity::Full
    } else if window_w >= 1260.0 {
        BarDensity::Compact
    } else {
        BarDensity::Tight
    };

    let (full, _) = ui.allocate_exact_size(vec2(avail_w, 44.0), Sense::hover());

    // 1. Right side controls drawn first using right-to-left layout
    let right_res = ui.scope_builder(
        UiBuilder::new()
            .max_rect(full)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

            // User chip (only when session.auth_required())
            if session.auth_required() {
                let (username, role_label) = if let Some(user) = session.current_user() {
                    (user.username.clone(), user.role.label())
                } else if let Some((actor, role)) = session.actor() {
                    (actor.to_string(), role.label())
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
                        apply_pill_widget_style(ui, colors);
                        ui.menu_button(chip_text, |ui| {
                            ui.set_min_width(120.0);
                            if ui
                                .button(RichText::new("Çıkış yap").color(colors.fg))
                                .clicked()
                            {
                                session.logout();
                                ui.close();
                            }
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
                format!("{} kritik güvenlik uyarısı!", snapshot.danger_alerts_count)
            } else {
                "Mesajlar ve Güvenlik Uyarıları".to_string()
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
                let font = if has_danger {
                    theme::font_body_semibold()
                } else {
                    theme::font_body()
                };
                let btn = egui::Button::new(RichText::new(label_text).color(text_color).font(font))
                    .fill(fill)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(255))
                    .min_size(vec2(32.0, 32.0));
                ui.add(btn)
            };

            if bell_resp.on_hover_text(bell_tooltip).clicked() {
                *show_messages = !*show_messages;
            }

            // Theme toggle button
            let is_dark = settings.theme == ThemeSetting::Dark;
            let (theme_icon, theme_tooltip) = if is_dark {
                (egui_phosphor::regular::SUN, "Açık temaya geç")
            } else {
                (egui_phosphor::regular::MOON, "Koyu temaya geç")
            };
            if shared::icon_button(ui, colors, theme_icon)
                .on_hover_text(theme_tooltip)
                .clicked()
            {
                settings.theme = if is_dark {
                    ThemeSetting::Light
                } else {
                    ThemeSetting::Dark
                };
                let _ = settings.save();
            }

            // Layout Profile Pencil Menu
            let current_profile_name = match settings.fly_layout {
                FlyLayoutProfile::Default => "Varsayılan",
                FlyLayoutProfile::Teknofest => "TEKNOFEST",
                FlyLayoutProfile::TestFlight => "Test uçuşu",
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
                    apply_pill_widget_style(ui, colors);
                    let mut combo = egui::ComboBox::from_id_salt("top_bar_layout_profile_combo")
                        .selected_text(profile_label);
                    if density != BarDensity::Full {
                        combo = combo.width(44.0);
                    }
                    combo.show_ui(ui, |ui| {
                        ui.label(
                            RichText::new("Uçuş Ekranı Düzeni")
                                .size(11.5)
                                .color(colors.fg_muted),
                        );
                        if ui
                            .selectable_label(
                                settings.fly_layout == FlyLayoutProfile::Default,
                                "Varsayılan",
                            )
                            .clicked()
                        {
                            settings.fly_layout = FlyLayoutProfile::Default;
                            let _ = settings.save();
                        }
                        if ui
                            .selectable_label(
                                settings.fly_layout == FlyLayoutProfile::Teknofest,
                                "TEKNOFEST",
                            )
                            .clicked()
                        {
                            settings.fly_layout = FlyLayoutProfile::Teknofest;
                            let _ = settings.save();
                        }
                        if ui
                            .selectable_label(
                                settings.fly_layout == FlyLayoutProfile::TestFlight,
                                "Test uçuşu",
                            )
                            .clicked()
                        {
                            settings.fly_layout = FlyLayoutProfile::TestFlight;
                            let _ = settings.save();
                        }
                    })
                })
                .inner;

            if density != BarDensity::Full {
                profile_combo_res
                    .response
                    .on_hover_text(format!("Uçuş ekranı düzeni: {current_profile_name}"));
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
            shared::status_badge(ui, colors, badge_tone, &conn_state.text)
                .on_hover_text(&conn_state.hint);
        },
    );

    let right_w = if right_res.response.rect.is_positive() {
        right_res.response.rect.width()
    } else {
        0.0
    };

    // 2. Left brand block: 32x32 accent tile + "LunarUAV GCS" + real link string
    let left_max_w = (full.width() - right_w - 16.0).clamp(0.0, 240.0);
    let left_max_rect = Rect::from_min_size(full.min, vec2(left_max_w, full.height()));
    let link_text =
        format_header_link_string(snapshot, connection_bar_state, settings, cli_connect);

    let left_res = ui.scope_builder(
        UiBuilder::new()
            .max_rect(left_max_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.set_clip_rect(left_max_rect);
            ui.spacing_mut().item_spacing = vec2(10.0, 0.0);

            let (tile_rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
            if ui.is_rect_visible(tile_rect) {
                ui.painter()
                    .rect_filled(tile_rect, CornerRadius::same(8), colors.accent);
                ui.painter().text(
                    tile_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    icons::FLY,
                    FontId::new(17.0, egui::FontFamily::Proportional),
                    colors.accent_fg,
                );
            }

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                ui.label(
                    RichText::new("LunarUAV GCS")
                        .font(FontId::new(14.0, theme::semibold()))
                        .color(colors.fg),
                );
                let link_resp = ui.add(
                    egui::Label::new(
                        RichText::new(&link_text)
                            .font(FontId::new(11.5, theme::mono()))
                            .color(colors.fg_muted),
                    )
                    .truncate(),
                );
                link_resp.on_hover_text(&link_text);
            });
        },
    );

    let left_w = if left_res.response.rect.is_positive() {
        left_res.response.rect.width()
    } else {
        0.0
    };

    // 3. Centered pill navigation (clamped inside the free space between Left and Right)
    let role = session.actor().map(|(_, r)| r);
    let gap_min_x = full.min.x + left_w + 8.0;
    let gap_max_x = full.max.x - right_w - 8.0;
    let gap_w = (gap_max_x - gap_min_x).max(0.0);

    if gap_w > 0.0 {
        let full_nav_w = pill_nav_width(ui, role, false, colors);
        let icons_only = window_w < 1180.0 || gap_w < full_nav_w;
        let nav_w = if icons_only {
            pill_nav_width(ui, role, true, colors)
        } else {
            full_nav_w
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
                render_pill_nav(ui, current_page, role, icons_only, colors);
            },
        );
    }
}

/// Renders the telemetry KPI strip below the header row and any active detail popup.
/// Cards are drawn in the order specified by `kpi_cards`.
/// When `compact` is true (used on all pages except Fly), each card renders on a single ~32 px row.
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
    let show_icons = !compact && window_w >= 1100.0;
    let gap = 8.0_f32;
    let card_w = ((avail_w - gap * (kpi_cards.len().saturating_sub(1) as f32))
        / kpi_cards.len() as f32)
        .max(0.0);

    let age_ms = snapshot
        .telemetry_at
        .map(|t| t.elapsed().as_millis() as u64);
    let is_fresh = health::fresh(HealthLevel::Ok, age_ms) != HealthLevel::Unknown;
    let t = &snapshot.telemetry;

    let mut popup_rect = Rect::ZERO;
    let mut clicked_popup = None;

    ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = vec2(gap, 0.0);

        for &kind in kpi_cards {
            match kind {
                KpiKind::Mode => {
                    let mode_val = t.mode_name.unwrap_or("—");
                    let (arm_text, arm_color, arm_hint) = match t.armed {
                        Some(true) => (
                            "Arm",
                            colors.accent,
                            "Uçuş modu · Motorlar arm: pervaneler dönebilir",
                        ),
                        Some(false) => {
                            ("Disarm", colors.fg_muted, "Uçuş modu · Arm durumu: disarm")
                        }
                        None => ("—", colors.fg_muted, "Uçuş modu"),
                    };

                    let resp = ui
                        .allocate_ui_with_layout(
                            vec2(card_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(card_w);
                                if compact {
                                    render_kpi_card_compact(
                                        ui,
                                        colors,
                                        "Uçuş Modu",
                                        mode_val,
                                        BadgeTone::Muted,
                                    )
                                } else if show_icons && t.armed != Some(true) {
                                    shared::kpi_card(
                                        ui,
                                        colors,
                                        "Uçuş Modu",
                                        mode_val,
                                        Some(arm_text),
                                        BadgeTone::Muted,
                                        icons::COMPASS,
                                        BadgeTone::Muted,
                                    )
                                } else {
                                    let icon_colors = if t.armed == Some(true) {
                                        let bg = Color32::from_rgba_unmultiplied(
                                            colors.accent.r(),
                                            colors.accent.g(),
                                            colors.accent.b(),
                                            38,
                                        );
                                        (colors.accent, bg)
                                    } else {
                                        BadgeTone::Muted.colors(colors)
                                    };
                                    render_kpi_card_custom(
                                        ui,
                                        colors,
                                        "Uçuş Modu",
                                        mode_val,
                                        arm_text,
                                        arm_color,
                                        icons::COMPASS,
                                        icon_colors,
                                        show_icons,
                                    )
                                }
                            },
                        )
                        .inner;
                    resp.on_hover_text(arm_hint);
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
                    let batt_icon = match batt_level {
                        HealthLevel::Crit => icons::BATTERY_CRIT,
                        HealthLevel::Warn => icons::BATTERY_LOW,
                        _ => icons::BATTERY,
                    };

                    render_kpi_slot(
                        ui,
                        card_w,
                        colors,
                        "Batarya",
                        &batt_val,
                        &batt_sub,
                        batt_tone,
                        batt_icon,
                        batt_tone,
                        "Batarya durumu",
                        Some(TopBarPopup::Battery),
                        show_icons,
                        compact,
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

                    render_kpi_slot(
                        ui,
                        card_w,
                        colors,
                        "GPS",
                        &gps_val,
                        &gps_sub,
                        gps_tone,
                        icons::GPS,
                        gps_tone,
                        "GPS konumu",
                        Some(TopBarPopup::Gps),
                        show_icons,
                        compact,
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
                        HealthLevel::Ok => "Normal",
                        HealthLevel::Warn | HealthLevel::Crit => "Eşik üstünde",
                        HealthLevel::Unknown => "—",
                    };

                    render_kpi_slot(
                        ui,
                        card_w,
                        colors,
                        "EKF",
                        &ekf_val,
                        ekf_sub,
                        ekf_tone,
                        icons::EKF,
                        ekf_tone,
                        "EKF varyansı",
                        Some(TopBarPopup::Ekf),
                        show_icons,
                        compact,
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
                        (SessionStatus::Lost, _) => "Kayıp".to_string(),
                        (SessionStatus::Connected, Some(loss)) => {
                            format!("{:.0}%", (100.0 - loss).clamp(0.0, 100.0))
                        }
                        _ => "—".to_string(),
                    };
                    let link_sub = match (snapshot.status, snapshot.link_stats.as_ref()) {
                        (SessionStatus::Connected | SessionStatus::Lost, Some(stats)) => {
                            format!("{} kayıp", stats.lost_packets)
                        }
                        (SessionStatus::Lost, None) => "Bağlantı koptu".to_string(),
                        (SessionStatus::Connecting, _) => "Bağlanıyor".to_string(),
                        (SessionStatus::Waiting, _) => "Bekleniyor".to_string(),
                        _ => "Bağlı değil".to_string(),
                    };

                    render_kpi_slot(
                        ui,
                        card_w,
                        colors,
                        "Link",
                        &link_val,
                        &link_sub,
                        link_tone,
                        icons::LINK,
                        link_tone,
                        "Telemetri link kalitesi (100 - paket kaybı %)",
                        Some(TopBarPopup::Link),
                        show_icons,
                        compact,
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
                                    lunar_app::settings::AltUnit::Feet => (alt_m * 3.28084, "ft"),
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
                    let icon_tone =
                        if is_fresh && (t.alt_rel_m.is_some() || t.groundspeed_ms.is_some()) {
                            BadgeTone::Info
                        } else {
                            BadgeTone::Muted
                        };

                    render_kpi_slot(
                        ui,
                        card_w,
                        colors,
                        "İrtifa · Hız",
                        &alt_val,
                        &speed_sub,
                        BadgeTone::Muted,
                        icons::GAUGE,
                        icon_tone,
                        "Bağıl irtifa ve yer hızı",
                        None,
                        show_icons,
                        compact,
                        active_popup,
                        &mut clicked_popup,
                        &mut popup_rect,
                    );
                }
            }
        }
    });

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
fn render_kpi_slot(
    ui: &mut Ui,
    card_w: f32,
    colors: &ThemeColors,
    label: &str,
    value: &str,
    sub: &str,
    sub_tone: BadgeTone,
    icon: &str,
    icon_tone: BadgeTone,
    tooltip: &str,
    popup_kind: Option<TopBarPopup>,
    show_icons: bool,
    compact: bool,
    active_popup: &Option<TopBarPopup>,
    clicked_popup: &mut Option<TopBarPopup>,
    popup_rect: &mut Rect,
) {
    let mut resp = ui
        .allocate_ui_with_layout(vec2(card_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(card_w);
            if compact {
                render_kpi_card_compact(ui, colors, label, value, sub_tone)
            } else if show_icons {
                shared::kpi_card(
                    ui,
                    colors,
                    label,
                    value,
                    Some(sub),
                    sub_tone,
                    icon,
                    icon_tone,
                )
            } else {
                let (sub_fg, _) = sub_tone.colors(colors);
                render_kpi_card_custom(
                    ui,
                    colors,
                    label,
                    value,
                    sub,
                    sub_fg,
                    icon,
                    icon_tone.colors(colors),
                    false,
                )
            }
        })
        .inner;

    if popup_kind.is_some() {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    if !tooltip.is_empty() {
        resp = resp.on_hover_text(tooltip);
    }
    if popup_kind.is_some() && *active_popup == popup_kind {
        *popup_rect = resp.rect;
    }
    if popup_kind.is_some() && resp.clicked() {
        *clicked_popup = popup_kind;
        *popup_rect = resp.rect;
    }
}

fn render_kpi_card_compact(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    value: &str,
    tone: BadgeTone,
) -> egui::Response {
    let display_value = if value.is_empty() { "—" } else { value };
    let value_color = match tone {
        BadgeTone::Warn => colors.warn,
        BadgeTone::Danger => colors.danger,
        _ => colors.fg,
    };

    let frame_resp = shared::card_frame(colors)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.set_height(20.0);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(label)
                            .color(colors.fg_muted)
                            .font(theme::font_meta()),
                    )
                    .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(display_value)
                                .color(value_color)
                                .font(FontId::new(13.0, theme::mono())),
                        )
                        .truncate(),
                    );
                });
            });
        });

    ui.interact(
        frame_resp.response.rect,
        frame_resp.response.id,
        Sense::click(),
    )
}

#[allow(clippy::too_many_arguments)]
fn render_kpi_card_custom(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    value: &str,
    sub: &str,
    sub_fg: Color32,
    icon: &str,
    icon_colors: (Color32, Color32),
    show_icon: bool,
) -> egui::Response {
    let card_width = ui.available_width();
    let value_size = if card_width >= 180.0 { 20.0 } else { 16.0 };
    let display_value = if value.is_empty() { "—" } else { value };
    let display_sub = if sub.is_empty() { "—" } else { sub };
    let (icon_fg, icon_bg) = icon_colors;

    let frame_resp = shared::card_frame(colors)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.horizontal(|ui| {
                let text_max_w = if show_icon {
                    (ui.available_width() - 40.0).max(0.0)
                } else {
                    ui.available_width().max(0.0)
                };
                ui.allocate_ui_with_layout(
                    vec2(text_max_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(label)
                                    .color(colors.fg_muted)
                                    .font(theme::font_meta()),
                            )
                            .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(display_value)
                                    .color(colors.fg)
                                    .font(FontId::new(value_size, theme::mono())),
                            )
                            .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(display_sub)
                                    .color(sub_fg)
                                    .font(FontId::new(11.5, theme::mono())),
                            )
                            .truncate(),
                        );
                    },
                );

                if show_icon {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (tile_rect, _) =
                            ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                        if ui.is_rect_visible(tile_rect) {
                            ui.painter()
                                .rect_filled(tile_rect, CornerRadius::same(10), icon_bg);
                            if !icon.is_empty() {
                                ui.painter().text(
                                    tile_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    icon,
                                    FontId::new(16.0, egui::FontFamily::Proportional),
                                    icon_fg,
                                );
                            }
                        }
                    });
                }
            });
        });

    ui.interact(
        frame_resp.response.rect,
        frame_resp.response.id,
        Sense::click(),
    )
}

fn health_to_badge_tone(level: HealthLevel) -> BadgeTone {
    match level {
        HealthLevel::Ok => BadgeTone::Ok,
        HealthLevel::Warn => BadgeTone::Warn,
        HealthLevel::Crit => BadgeTone::Danger,
        HealthLevel::Unknown => BadgeTone::Muted,
    }
}

fn apply_pill_widget_style(ui: &mut Ui, colors: &ThemeColors) {
    let pill = CornerRadius::same(255);
    let border = Stroke::new(1.0_f32, colors.border);
    let style = ui.style_mut();
    style.spacing.interact_size.y = 32.0;

    style.visuals.widgets.inactive.corner_radius = pill;
    style.visuals.widgets.inactive.bg_fill = colors.surface;
    style.visuals.widgets.inactive.weak_bg_fill = colors.surface;
    style.visuals.widgets.inactive.bg_stroke = border;

    style.visuals.widgets.hovered.corner_radius = pill;
    style.visuals.widgets.hovered.bg_fill = colors.surface_hover;
    style.visuals.widgets.hovered.weak_bg_fill = colors.surface_hover;
    style.visuals.widgets.hovered.bg_stroke = border;

    style.visuals.widgets.open.corner_radius = pill;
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
        return "Bağlı değil".to_string();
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
            format!("Otomatik · {} · MAVLink2", state.baud)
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
    let t = &snapshot.telemetry;
    #[allow(deprecated)]
    let max_x = (ctx.screen_rect().max.x - 296.0).max(8.0);
    let popup_pos = Pos2::new(anchor_rect.min.x.clamp(8.0, max_x), anchor_rect.max.y + 6.0);

    let area = egui::Area::new(Id::new("topbar_detail_popup"))
        .order(Order::Foreground)
        .fixed_pos(popup_pos)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(12))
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
                                HealthLevel::Ok => ("Normal", colors.ok),
                                HealthLevel::Warn => ("Düşük — dönüşü planlayın", colors.warn),
                                HealthLevel::Crit => {
                                    ("Kritik — hemen inin veya RTL yapın", colors.danger)
                                }
                                HealthLevel::Unknown => ("Veri yok", colors.fg_muted),
                            };

                            render_popup_header(ui, "Batarya", summary_text, summary_color, colors);

                            render_detail_row(
                                ui,
                                "Gerilim",
                                &t.battery_voltage_v
                                    .map(|v| format!("{v:.2} V"))
                                    .unwrap_or_else(|| "—".to_string()),
                                colors,
                            );
                            render_detail_row(
                                ui,
                                "Akım",
                                &t.battery_current_a
                                    .map(|a| format!("{a:.1} A"))
                                    .unwrap_or_else(|| "—".to_string()),
                                colors,
                            );
                            render_detail_row(
                                ui,
                                "Kalan",
                                &t.battery_remaining_pct
                                    .map(|p| format!("{p} %"))
                                    .unwrap_or_else(|| "—".to_string()),
                                colors,
                            );
                            render_detail_row(ui, "Dikkat eşiği", "10.5 V (yedek: %30)", colors);
                            render_detail_row(ui, "Kritik eşik", "10.0 V (yedek: %15)", colors);
                        }
                        TopBarPopup::Gps => {
                            let raw_gps_level =
                                health::gps_level(t.gps_fix.as_deref(), t.satellites, t.hdop);
                            let level = health::fresh(raw_gps_level, age_ms);
                            let (summary_text, summary_color) = match level {
                                HealthLevel::Ok => ("İyi — konum güvenilir", colors.ok),
                                HealthLevel::Warn => ("Zayıf — dikkatli uçun", colors.warn),
                                HealthLevel::Crit => {
                                    ("Güvenilmez — konum modlarında uçmayın", colors.danger)
                                }
                                HealthLevel::Unknown => ("Veri yok", colors.fg_muted),
                            };

                            render_popup_header(ui, "GPS", summary_text, summary_color, colors);

                            render_detail_row(
                                ui,
                                "Fix durumu",
                                format_gps_fix_short(t.gps_fix.as_deref()),
                                colors,
                            );
                            render_detail_row(
                                ui,
                                "Uydu sayısı",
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
                                RichText::new("İyi: 3D fix, en az 8 uydu, HDOP en fazla 1.4")
                                    .size(11.0)
                                    .color(colors.fg_muted),
                            );
                        }
                        TopBarPopup::Ekf => {
                            let raw_ekf_level = health::ekf_level(t.ekf_variance_max, t.ekf_flags);
                            let level = health::fresh(raw_ekf_level, age_ms);
                            let (summary_text, summary_color) = match level {
                                HealthLevel::Ok => ("Normal — konum kestirimi sağlıklı", colors.ok),
                                HealthLevel::Warn => ("Dikkat — kestirim zayıflıyor", colors.warn),
                                HealthLevel::Crit => {
                                    ("Güvenilmez — konum modlarında uçmayın", colors.danger)
                                }
                                HealthLevel::Unknown => ("Veri yok", colors.fg_muted),
                            };

                            render_popup_header(
                                ui,
                                "EKF (Konum Kestirimi)",
                                summary_text,
                                summary_color,
                                colors,
                            );

                            render_detail_row(
                                ui,
                                "En kötü varyans",
                                &t.ekf_variance_max
                                    .map(|v| format!("{v:.2}"))
                                    .unwrap_or_else(|| "—".to_string()),
                                colors,
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("0.5 üstü dikkat, 0.8 üstü kritik.")
                                    .size(11.0)
                                    .color(colors.fg_muted),
                            );
                        }
                        TopBarPopup::Link => {
                            let loss_pct = snapshot.link_stats.as_ref().map(|s| s.loss_percent);
                            let level = health::link_level(snapshot.status, loss_pct, age_ms);
                            let (summary_text, summary_color) = match level {
                                HealthLevel::Ok => ("İyi", colors.ok),
                                HealthLevel::Warn => {
                                    ("Zayıf — paket kaybı var, menzile dikkat", colors.warn)
                                }
                                HealthLevel::Crit => {
                                    ("Kritik — bağlantı kopuyor veya koptu", colors.danger)
                                }
                                HealthLevel::Unknown => ("Bağlı değil", colors.fg_muted),
                            };

                            render_popup_header(
                                ui,
                                "Telemetri Bağlantısı",
                                summary_text,
                                summary_color,
                                colors,
                            );

                            if let Some(stats) = &snapshot.link_stats {
                                render_detail_row(
                                    ui,
                                    "Paket kaybı",
                                    &format!("{:.1} %", stats.loss_percent),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    "Alınan paket",
                                    &stats.rx_packets.to_string(),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    "Gönderilen paket",
                                    &stats.tx_packets.to_string(),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    "Kayıp paket",
                                    &stats.lost_packets.to_string(),
                                    colors,
                                );
                                render_detail_row(
                                    ui,
                                    "Veri hızı",
                                    &format!("{:.1} kB/s", stats.rx_bytes_per_sec / 1000.0),
                                    colors,
                                );
                            } else {
                                ui.label(
                                    RichText::new("Bağlantı istatistiği yok")
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                );
                            }
                        }
                    }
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
    ui.label(RichText::new(title).size(15.0).strong().color(colors.fg));
    ui.add_space(2.0);
    ui.label(
        RichText::new(summary)
            .size(13.0)
            .strong()
            .color(summary_color),
    );
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);
}

fn render_detail_row(ui: &mut Ui, label: &str, value: &str, colors: &ThemeColors) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(colors.fg_muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).size(12.0).strong().color(colors.fg));
        });
    });
}
