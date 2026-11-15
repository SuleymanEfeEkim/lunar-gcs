//! Top bar component: connection badge, telemetry indicators, link controls, and message toggle.

use egui::{
    Align, Color32, CornerRadius, Frame, Id, Layout, Margin, Order, Pos2, Rect, RichText, Stroke,
    Ui, UiBuilder, vec2,
};
use lunar_app::health::{self, BatteryParams, HealthLevel};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::{AppSettings, FlyLayoutProfile};
use lunar_app::{Tone, connection_state};

use crate::icons;
use crate::theme::ThemeColors;
use crate::widgets::connection_bar::{ConnectionBarState, render_connection_bar};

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

#[allow(clippy::too_many_arguments)]
pub fn render_top_bar(
    ui: &mut Ui,
    session: &Session,
    snapshot: &SessionSnapshot,
    connection_bar_state: &mut ConnectionBarState,
    settings: &mut AppSettings,
    show_messages: &mut bool,
    active_popup: &mut Option<TopBarPopup>,
    colors: &ThemeColors,
) {
    let avail_w = ui.available_width();
    let density = if avail_w >= 1400.0 {
        BarDensity::Full
    } else if avail_w >= 1100.0 {
        BarDensity::Compact
    } else {
        BarDensity::Tight
    };

    let age_ms = snapshot
        .telemetry_at
        .map(|t| t.elapsed().as_millis() as u64);

    let mut popup_rect = Rect::ZERO;
    let mut clicked_popup = None;

    let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), egui::Sense::hover());

    // 1. Right side controls drawn first using right-to-left layout
    let right_res = ui.scope_builder(
        UiBuilder::new()
            .max_rect(full)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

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
                    RichText::new(icons::USER).size(14.0).color(colors.fg)
                } else {
                    RichText::new(format!("{}  {} · {}", icons::USER, username, role_label))
                        .size(12.0)
                        .color(colors.fg)
                };

                let chip_res = ui.menu_button(chip_text, |ui| {
                    ui.set_min_width(120.0);
                    if ui
                        .button(RichText::new("Çıkış yap").color(colors.fg))
                        .clicked()
                    {
                        session.logout();
                        ui.close();
                    }
                });
                if density == BarDensity::Tight {
                    chip_res
                        .response
                        .on_hover_text(format!("{} · {}", username, role_label));
                }
            }

            // Message log toggle with bell icon and count badge
            let total_count = snapshot.events.len() + snapshot.alerts.len();
            let has_danger = snapshot.danger_alerts_count > 0;
            let label_text = if total_count > 0 {
                format!("{} {total_count}", icons::BELL)
            } else {
                icons::BELL.to_string()
            };

            let btn = if has_danger {
                egui::Button::new(RichText::new(label_text).color(colors.fg_on_solid).strong())
                    .fill(colors.danger_solid)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(2))
            } else {
                egui::Button::new(
                    RichText::new(label_text)
                        .color(colors.fg)
                        .font(crate::theme::font_body()),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(2))
            };

            if ui
                .add(btn)
                .on_hover_text(if has_danger {
                    format!("{} kritik güvenlik uyarısı!", snapshot.danger_alerts_count)
                } else {
                    "Mesajlar ve Güvenlik Uyarıları".to_string()
                })
                .clicked()
            {
                *show_messages = !*show_messages;
            }

            // Layout Profile Pencil Menu
            let current_profile_name = match settings.fly_layout {
                FlyLayoutProfile::Default => "Varsayılan",
                FlyLayoutProfile::Teknofest => "TEKNOFEST",
                FlyLayoutProfile::TestFlight => "Test uçuşu",
            };

            let profile_label = if density == BarDensity::Full {
                RichText::new(format!("{} {}", icons::PENCIL, current_profile_name))
                    .size(12.0)
                    .color(colors.fg)
            } else {
                RichText::new(icons::PENCIL).size(12.0).color(colors.fg)
            };

            let mut combo = egui::ComboBox::from_id_salt("top_bar_layout_profile_combo")
                .selected_text(profile_label);
            if density != BarDensity::Full {
                combo = combo.width(40.0);
            }
            let profile_combo_res = combo.show_ui(ui, |ui| {
                ui.label(
                    RichText::new("Uçuş Ekranı Düzeni")
                        .size(10.0)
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
            });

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
        },
    );

    let right_w = if right_res.response.rect.is_positive() {
        right_res.response.rect.width()
    } else {
        0.0
    };

    // 2. Left group drawn in child ui with clamped width and clip rect
    let left_w = (full.width() - right_w - 12.0).max(0.0);
    let mut left_rect = full;
    left_rect.set_width(left_w);

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(left_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.set_clip_rect(left_rect);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // 1. Connection status at far left: 8x8 square dot in tone color + plain text
            render_connection_status(ui, snapshot, colors);

            // 2. Annunciator strip telemetry cells (MOD, ARM, BAT, GPS, EKF, LİNK)
            render_indicators(
                ui,
                snapshot,
                age_ms,
                &mut clicked_popup,
                &mut popup_rect,
                colors,
            );
        },
    );

    // 1 px border rule at bottom edge of top bar
    let bottom_y = full.max.y - 1.0;
    ui.painter().line_segment(
        [
            Pos2::new(full.min.x, bottom_y),
            Pos2::new(full.max.x, bottom_y),
        ],
        Stroke::new(1.0_f32, colors.border),
    );

    if let Some(p) = clicked_popup {
        if *active_popup == Some(p) {
            *active_popup = None;
        } else {
            *active_popup = Some(p);
        }
    }

    // Render Popup if open
    if let Some(popup) = *active_popup {
        render_topbar_popup_contents(
            ui.ctx(),
            popup,
            popup_rect,
            snapshot,
            age_ms,
            active_popup,
            colors,
        );
    }
}

fn render_connection_status(ui: &mut Ui, snapshot: &SessionSnapshot, colors: &ThemeColors) {
    let state = connection_state(
        snapshot.status,
        snapshot.is_signing,
        snapshot.lost_silent_for_s,
    );

    let tone_color = match state.tone {
        Tone::Ok => colors.ok,
        Tone::Warn => colors.warn,
        Tone::Critical | Tone::Danger => colors.danger,
    };

    let text_font = egui::FontId::new(12.0, egui::FontFamily::Proportional);
    let text_galley = ui
        .painter()
        .layout_no_wrap(state.text.clone(), text_font, colors.fg);
    let text_w = text_galley.size().x;

    let cell_w = 12.0 + 8.0 + 8.0 + text_w + 12.0;
    if ui.available_width() < cell_w {
        return;
    }

    let (rect, resp) = ui.allocate_exact_size(vec2(cell_w, 44.0), egui::Sense::hover());
    resp.on_hover_text(&state.hint);

    let painter = ui.painter();
    // 8x8 square dot in the tone color
    let dot_rect = Rect::from_center_size(
        Pos2::new(rect.min.x + 12.0 + 4.0, rect.center().y),
        vec2(8.0, 8.0),
    );
    painter.rect_filled(dot_rect, CornerRadius::ZERO, tone_color);

    // Plain text
    let text_pos = Pos2::new(
        rect.min.x + 12.0 + 8.0 + 8.0,
        rect.center().y - text_galley.size().y * 0.5,
    );
    painter.galley(text_pos, text_galley, colors.fg);

    // 1 px vertical border rule on the right
    painter.line_segment(
        [
            Pos2::new(rect.max.x, rect.min.y),
            Pos2::new(rect.max.x, rect.max.y),
        ],
        Stroke::new(1.0_f32, colors.border),
    );
}

fn render_indicators(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    age_ms: Option<u64>,
    clicked_popup: &mut Option<TopBarPopup>,
    popup_rect: &mut Rect,
    colors: &ThemeColors,
) {
    let t = &snapshot.telemetry;

    // 1. MOD cell
    let mode_val = t.mode_name.unwrap_or("—");
    let mode_level = if snapshot.status == SessionStatus::Connected {
        HealthLevel::Ok
    } else {
        HealthLevel::Unknown
    };
    if !render_annunciator_cell(
        ui,
        AnnunciatorCell {
            label: "MOD",
            value: mode_val,
            tooltip: "Uçuş modu",
            level: mode_level,
            popup_kind: None,
        },
        clicked_popup,
        popup_rect,
        colors,
    ) {
        return;
    }

    // 2. ARM cell
    let (arm_val, arm_level, arm_hint) = match t.armed {
        Some(true) => (
            "Arm",
            HealthLevel::Warn,
            "Motorlar arm: pervaneler dönebilir",
        ),
        Some(false) => ("Disarm", HealthLevel::Ok, "Arm durumu: disarm"),
        None => ("—", HealthLevel::Unknown, "Arm durumu"),
    };
    if !render_annunciator_cell(
        ui,
        AnnunciatorCell {
            label: "ARM",
            value: arm_val,
            tooltip: arm_hint,
            level: arm_level,
            popup_kind: None,
        },
        clicked_popup,
        popup_rect,
        colors,
    ) {
        return;
    }

    // 3. BAT cell
    let raw_batt_level = health::battery_level(
        t.battery_voltage_v,
        t.battery_remaining_pct,
        &BatteryParams::default(),
    );
    let batt_level = health::fresh(raw_batt_level, age_ms);
    let batt_val = match (t.battery_remaining_pct, t.battery_voltage_v) {
        (Some(pct), Some(v)) => format!("{}% · {}", pct, crate::widgets::shared::format_1dec(v)),
        (Some(pct), None) => format!("{pct}%"),
        (None, Some(v)) => format!("{}V", crate::widgets::shared::format_1dec(v)),
        (None, None) => "—".to_string(),
    };
    if !render_annunciator_cell(
        ui,
        AnnunciatorCell {
            label: "BAT",
            value: &batt_val,
            tooltip: "Batarya durumu",
            level: batt_level,
            popup_kind: Some(TopBarPopup::Battery),
        },
        clicked_popup,
        popup_rect,
        colors,
    ) {
        return;
    }

    // 4. GPS cell
    let fix_short = format_gps_fix_short(t.gps_fix.as_deref());
    let raw_gps_level = health::gps_level(t.gps_fix.as_deref(), t.satellites, t.hdop);
    let gps_level = health::fresh(raw_gps_level, age_ms);
    let gps_val = if let Some(sats) = t.satellites {
        format!("{sats} · {fix_short}")
    } else {
        fix_short.to_string()
    };
    if !render_annunciator_cell(
        ui,
        AnnunciatorCell {
            label: "GPS",
            value: &gps_val,
            tooltip: "GPS konumu",
            level: gps_level,
            popup_kind: Some(TopBarPopup::Gps),
        },
        clicked_popup,
        popup_rect,
        colors,
    ) {
        return;
    }

    // 5. EKF cell
    let raw_ekf_level = health::ekf_level(t.ekf_variance_max, t.ekf_flags);
    let ekf_level = health::fresh(raw_ekf_level, age_ms);
    let ekf_val = match t.ekf_variance_max {
        Some(var) => format!("{var:.2}"),
        None => "—".to_string(),
    };
    if !render_annunciator_cell(
        ui,
        AnnunciatorCell {
            label: "EKF",
            value: &ekf_val,
            tooltip: "EKF varyansı",
            level: ekf_level,
            popup_kind: Some(TopBarPopup::Ekf),
        },
        clicked_popup,
        popup_rect,
        colors,
    ) {
        return;
    }

    // 6. LİNK cell
    let loss_pct = snapshot.link_stats.as_ref().map(|s| s.loss_percent);
    let link_level = health::link_level(snapshot.status, loss_pct, age_ms);
    let link_val = match (snapshot.status, loss_pct) {
        (SessionStatus::Lost, _) => "Kayıp".to_string(),
        (SessionStatus::Connected, Some(loss)) => {
            format!("{:.0}%", (100.0 - loss).clamp(0.0, 100.0))
        }
        _ => "—".to_string(),
    };
    let _ = render_annunciator_cell(
        ui,
        AnnunciatorCell {
            label: "LİNK",
            value: &link_val,
            tooltip: "Telemetri link kalitesi (100 - paket kaybı %)",
            level: link_level,
            popup_kind: Some(TopBarPopup::Link),
        },
        clicked_popup,
        popup_rect,
        colors,
    );
}

struct AnnunciatorCell<'a> {
    label: &'a str,
    value: &'a str,
    tooltip: &'a str,
    level: HealthLevel,
    popup_kind: Option<TopBarPopup>,
}

fn render_annunciator_cell(
    ui: &mut Ui,
    cell: AnnunciatorCell<'_>,
    clicked_popup: &mut Option<TopBarPopup>,
    popup_rect: &mut Rect,
    colors: &ThemeColors,
) -> bool {
    let label_font = egui::FontId::new(11.0, egui::FontFamily::Proportional);
    let value_font = egui::FontId::new(15.0, crate::theme::mono());

    let (bg_fill, value_color) = match cell.level {
        HealthLevel::Crit => (colors.danger_bg, colors.danger),
        HealthLevel::Warn => (colors.warn_bg, colors.warn),
        HealthLevel::Ok => (Color32::TRANSPARENT, colors.fg),
        HealthLevel::Unknown => (Color32::TRANSPARENT, colors.fg_muted),
    };

    let label_galley =
        ui.painter()
            .layout_no_wrap(cell.label.to_string(), label_font, colors.fg_muted);
    let value_galley = ui
        .painter()
        .layout_no_wrap(cell.value.to_string(), value_font, value_color);

    let content_w = label_galley.size().x.max(value_galley.size().x);
    let cell_w = content_w + 24.0; // 12 px padding each side

    if ui.available_width() < cell_w {
        return false;
    }

    let sense = if cell.popup_kind.is_some() {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };

    let (rect, mut resp) = ui.allocate_exact_size(vec2(cell_w, 44.0), sense);
    if !cell.tooltip.is_empty() {
        resp = resp.on_hover_text(cell.tooltip);
    }

    if cell.popup_kind.is_some() && resp.clicked() {
        *clicked_popup = cell.popup_kind;
        *popup_rect = rect;
    }

    let painter = ui.painter();
    // Warning/critical state: the whole cell gets the tone bg fill (no radius)
    if bg_fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::ZERO, bg_fill);
    }

    // Label on top: 11 px proportional, fg_muted, left-aligned, 12 px padding (top+5)
    let label_pos = Pos2::new(rect.min.x + 12.0, rect.min.y + 5.0);
    painter.galley(label_pos, label_galley, colors.fg_muted);

    // Value under it: 15 px mono, left-aligned, 12 px padding, ends ~5 px above bottom
    let value_y = rect.max.y - 5.0 - value_galley.size().y;
    let value_pos = Pos2::new(rect.min.x + 12.0, value_y);
    painter.galley(value_pos, value_galley, value_color);

    // 1 px vertical border rule on the right
    painter.line_segment(
        [
            Pos2::new(rect.max.x, rect.min.y),
            Pos2::new(rect.max.x, rect.max.y),
        ],
        Stroke::new(1.0_f32, colors.border),
    );

    true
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
    let popup_pos = Pos2::new(anchor_rect.min.x.max(8.0), anchor_rect.max.y + 6.0);

    let area = egui::Area::new(Id::new("topbar_detail_popup"))
        .order(Order::Foreground)
        .fixed_pos(popup_pos)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(4))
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
