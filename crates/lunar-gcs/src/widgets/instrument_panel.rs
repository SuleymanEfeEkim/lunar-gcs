//! Right-side avionics column for the Fly page (DESIGN.md §8):
//! - "Uçuş Göstergesi": attitude indicator, compass with home bearing, and 2×2 big readouts
//! - "Sistem Sağlığı": EKF, GPS, battery, and link rows with mono values and pill badges
//! - "Mesajlar": last 5 real STATUSTEXT / alert lines with timestamp and tone dot, plus "Tümü" link

use std::time::{Instant, SystemTime};

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke,
    Ui, Vec2, vec2,
};
use lunar_app::alerts::AlertSeverity;
use lunar_app::health::{self, BatteryParams, HealthLevel};
use lunar_app::session::{EventSeverity, SessionSnapshot, SessionStatus};

use crate::i18n::{self, Key};
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, BadgeTone, non_neg};

const DASH: &str = "—";

fn compute_fresh_and_home(snapshot: &SessionSnapshot) -> (Option<u64>, bool, Option<(f64, f32)>) {
    let age_ms = snapshot
        .telemetry_at
        .map(|t| t.elapsed().as_millis() as u64);
    let t = &snapshot.telemetry;
    let is_fresh = health::fresh(HealthLevel::Ok, age_ms) != HealthLevel::Unknown;

    let (home_lat, home_lon) = match (t.home_lat, t.home_lon) {
        (Some(hlat), Some(hlon)) if lunar_app::telemetry::valid_position(hlat, hlon) => {
            (Some(hlat), Some(hlon))
        }
        _ => snapshot
            .mission_on_vehicle
            .as_ref()
            .and_then(|items| {
                items
                    .iter()
                    .find(|it| it.seq == 0 && (it.x != 0 || it.y != 0))
            })
            .map(|it| (it.x as f64 / 1e7, it.y as f64 / 1e7))
            .filter(|&(lat, lon)| lunar_app::telemetry::valid_position(lat, lon))
            .unzip(),
    };

    let home = match (t.lat, t.lon, home_lat, home_lon) {
        (Some(lat), Some(lon), Some(hlat), Some(hlon))
            if is_fresh
                && lunar_app::telemetry::valid_position(lat, lon)
                && lunar_app::telemetry::valid_position(hlat, hlon) =>
        {
            Some((
                haversine(lat, lon, hlat, hlon),
                bearing_deg(lat, lon, hlat, hlon),
            ))
        }
        _ => None,
    };

    (age_ms, is_fresh, home)
}

fn render_card_in_rect(
    ui: &mut Ui,
    rect: Rect,
    scroll_id: &str,
    colors: &ThemeColors,
    body: impl FnOnce(&mut Ui, f32),
) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        let inner_w = non_neg(rect.width() - 26.0);
        let inner_h = non_neg(rect.height() - 26.0);
        let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));
            egui::ScrollArea::vertical()
                .id_salt(scroll_id)
                .max_height(inner_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    body(ui, inner_w);
                });
        });
        shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
    });
}

#[allow(clippy::too_many_arguments)]
pub fn render_flight_values_card(
    ui: &mut Ui,
    rect: Rect,
    snapshot: &SessionSnapshot,
    armed_since: Option<Instant>,
    settings: &lunar_app::settings::AppSettings,
    colors: &ThemeColors,
) {
    let (_, is_fresh, home) = compute_fresh_and_home(snapshot);
    render_card_in_rect(
        ui,
        rect,
        "widget_flight_values_scroll",
        colors,
        |ui, inner_w| {
            render_flight_indicator_body(
                ui,
                inner_w,
                snapshot,
                armed_since,
                settings,
                is_fresh,
                home,
                colors,
            );
        },
    );
}

pub fn render_system_health_card(
    ui: &mut Ui,
    rect: Rect,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let (age_ms, is_fresh, _) = compute_fresh_and_home(snapshot);
    render_card_in_rect(
        ui,
        rect,
        "widget_system_health_scroll",
        colors,
        |ui, inner_w| {
            render_health_body(ui, inner_w, snapshot, age_ms, is_fresh, colors);
        },
    );
}

pub fn render_messages_card_widget(
    ui: &mut Ui,
    rect: Rect,
    snapshot: &SessionSnapshot,
    open_messages: &mut bool,
    colors: &ThemeColors,
) {
    render_card_in_rect(ui, rect, "widget_messages_scroll", colors, |ui, inner_w| {
        render_messages_body(ui, inner_w, snapshot, open_messages, colors);
    });
}

pub fn render_attitude_card(
    ui: &mut Ui,
    rect: Rect,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let (_, is_fresh, _) = compute_fresh_and_home(snapshot);
    let t = &snapshot.telemetry;
    let attitude = if is_fresh {
        t.roll_deg.zip(t.pitch_deg)
    } else {
        None
    };

    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        let inner_w = non_neg(rect.width() - 26.0);
        let inner_h = non_neg(rect.height() - 26.0);
        let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            card_header(ui, i18n::t(Key::InstAttitudeTitle), None, colors);
            ui.add_space(8.0);
            let avail_h = non_neg(ui.available_height());
            let (att_rect, _) = ui.allocate_exact_size(vec2(inner_w, avail_h), Sense::hover());
            draw_attitude(ui, att_rect, attitude, colors);
        });
        shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
    });
}

pub fn render_compass_card(
    ui: &mut Ui,
    rect: Rect,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let (_, is_fresh, home) = compute_fresh_and_home(snapshot);
    let heading = if is_fresh {
        snapshot.telemetry.heading_deg
    } else {
        None
    };

    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        let inner_w = non_neg(rect.width() - 26.0);
        let inner_h = non_neg(rect.height() - 26.0);
        let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            card_header(ui, i18n::t(Key::InstCompassTitle), None, colors);
            ui.add_space(8.0);
            let avail_h = non_neg(ui.available_height());
            let (cmp_rect, _) = ui.allocate_exact_size(vec2(inner_w, avail_h), Sense::hover());
            draw_compass(ui, cmp_rect, heading, home.map(|(_, b)| b), colors);
        });
        shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
    });
}

#[allow(dead_code, clippy::too_many_arguments)]
pub fn render_avionics_column(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    armed_since: Option<Instant>,
    settings: &lunar_app::settings::AppSettings,
    open_messages: &mut bool,
    colors: &ThemeColors,
) {
    let (age_ms, is_fresh, home) = compute_fresh_and_home(snapshot);

    egui::ScrollArea::vertical()
        .id_salt("fly_right_avionics_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let col_w = non_neg(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

            // Card 1: Uçuş Göstergesi
            render_flight_indicator_card(
                ui,
                col_w,
                snapshot,
                armed_since,
                settings,
                is_fresh,
                home,
                colors,
            );

            // Card 2: Sistem Sağlığı
            render_health_card(ui, col_w, snapshot, age_ms, is_fresh, colors);

            // Card 3: Mesajlar
            render_messages_card(ui, col_w, snapshot, open_messages, colors);
        });
}

#[allow(clippy::too_many_arguments)]
fn render_flight_indicator_card(
    ui: &mut Ui,
    col_w: f32,
    snapshot: &SessionSnapshot,
    armed_since: Option<Instant>,
    settings: &lunar_app::settings::AppSettings,
    is_fresh: bool,
    home: Option<(f64, f32)>,
    colors: &ThemeColors,
) {
    let inner_w = (col_w - 26.0).max(0.0);
    let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        render_flight_indicator_body(
            ui,
            inner_w,
            snapshot,
            armed_since,
            settings,
            is_fresh,
            home,
            colors,
        );
    });
    shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
}

#[allow(clippy::too_many_arguments)]
fn render_flight_indicator_body(
    ui: &mut Ui,
    inner_w: f32,
    snapshot: &SessionSnapshot,
    armed_since: Option<Instant>,
    settings: &lunar_app::settings::AppSettings,
    is_fresh: bool,
    home: Option<(f64, f32)>,
    colors: &ThemeColors,
) {
    let t = &snapshot.telemetry;
    let inst_h = if inner_w < 225.0 { 96.0 } else { 112.0 };

    card_header(ui, i18n::t(Key::InstFlightDisplayTitle), None, colors);
    ui.add_space(8.0);

    // Attitude indicator + compass separated by a 1 px rule
    let rule_w = 1.0_f32;
    let att_w = ((inner_w - rule_w) * 0.54).max(0.0);
    let cmp_w = (inner_w - rule_w - att_w).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let (att_rect, _) = ui.allocate_exact_size(vec2(att_w, inst_h), Sense::hover());
        let attitude = if is_fresh {
            t.roll_deg.zip(t.pitch_deg)
        } else {
            None
        };
        draw_attitude(ui, att_rect, attitude, colors);

        let (rule_rect, _) = ui.allocate_exact_size(vec2(rule_w, inst_h), Sense::hover());
        ui.painter()
            .rect_filled(rule_rect, CornerRadius::ZERO, colors.border);

        let (cmp_rect, _) = ui.allocate_exact_size(vec2(cmp_w, inst_h), Sense::hover());
        let heading = if is_fresh { t.heading_deg } else { None };
        draw_compass(ui, cmp_rect, heading, home.map(|(_, b)| b), colors);
    });

    ui.add_space(12.0);

    // 2×2 readouts: primary flight numbers big, secondary numbers smaller
    let gap = 8.0_f32;
    let metric_w = ((inner_w - gap) * 0.5).max(0.0);
    let primary_num_size = if inner_w < 225.0 { 20.0 } else { 22.0 };
    let secondary_num_size = if inner_w < 225.0 { 14.0 } else { 15.0 };

    let (alt_str, alt_unit) = if is_fresh {
        match t.alt_rel_m {
            Some(alt_m) => {
                let (val, unit) = match settings.alt_unit {
                    lunar_app::settings::AltUnit::Meters => (alt_m, "m"),
                    lunar_app::settings::AltUnit::Feet => (alt_m * 3.28084, "ft"),
                };
                (shared::format_1dec(val), unit)
            }
            None => (DASH.to_string(), settings.alt_unit.as_str()),
        }
    } else {
        (DASH.to_string(), settings.alt_unit.as_str())
    };
    let (speed_str, speed_unit) = if is_fresh {
        match t.groundspeed_ms {
            Some(speed_ms) => {
                let (val, unit) = match settings.speed_unit {
                    lunar_app::settings::SpeedUnit::MetersPerSecond => (speed_ms, "m/s"),
                    lunar_app::settings::SpeedUnit::KilometersPerHour => (speed_ms * 3.6, "km/h"),
                };
                (shared::format_1dec(val), unit)
            }
            None => (DASH.to_string(), settings.speed_unit.as_str()),
        }
    } else {
        (DASH.to_string(), settings.speed_unit.as_str())
    };
    let (dist, dist_unit) = match home {
        Some((d, _)) if d >= 1000.0 => (Some(format!("{:.2}", d / 1000.0)), "km"),
        Some((d, _)) => (Some(format!("{d:.0}")), "m"),
        None => (None, "m"),
    };
    let flight_time = match (t.armed, armed_since) {
        (Some(true), Some(since)) if is_fresh => {
            let secs = since.elapsed().as_secs();
            Some(format!("{:02}:{:02}", secs / 60, secs % 60))
        }
        _ if snapshot.status == SessionStatus::Connected && is_fresh => Some("00:00".to_string()),
        _ => None,
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, 0.0);
        metric(
            ui,
            metric_w,
            44.0,
            primary_num_size,
            i18n::t(Key::InstRelAltitude),
            Some(alt_str.as_str()),
            alt_unit,
            colors,
        );
        metric(
            ui,
            metric_w,
            44.0,
            primary_num_size,
            i18n::t(Key::InstGroundspeed),
            Some(speed_str.as_str()),
            speed_unit,
            colors,
        );
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, 0.0);
        metric(
            ui,
            metric_w,
            36.0,
            secondary_num_size,
            i18n::t(Key::InstHomeDistance),
            dist.as_deref(),
            dist_unit,
            colors,
        );
        metric(
            ui,
            metric_w,
            36.0,
            secondary_num_size,
            i18n::t(Key::InstFlightTime),
            flight_time.as_deref(),
            "",
            colors,
        );
    });

    ui.add_space(8.0);
    let (line, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(line, CornerRadius::ZERO, colors.border);
    ui.add_space(8.0);

    // Secondary line: climb rate
    let climb = fresh_value(
        is_fresh,
        t.climb_ms
            .map(|c| format!("{} m/s", shared::format_signed_1dec(c))),
    );
    let (row, _) = ui.allocate_exact_size(vec2(inner_w, 18.0), Sense::hover());
    small_pair(
        ui,
        row.left_center(),
        Align2::LEFT_CENTER,
        i18n::t(Key::InstClimbRate),
        climb.as_deref(),
        colors,
    );
}

fn render_health_card(
    ui: &mut Ui,
    col_w: f32,
    snapshot: &SessionSnapshot,
    age_ms: Option<u64>,
    is_fresh: bool,
    colors: &ThemeColors,
) {
    let inner_w = (col_w - 26.0).max(0.0);
    let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        render_health_body(ui, inner_w, snapshot, age_ms, is_fresh, colors);
    });
    shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
}

fn render_health_body(
    ui: &mut Ui,
    inner_w: f32,
    snapshot: &SessionSnapshot,
    age_ms: Option<u64>,
    is_fresh: bool,
    colors: &ThemeColors,
) {
    let t = &snapshot.telemetry;

    let ekf_lvl = health::fresh(health::ekf_level(t.ekf_variance_max, t.ekf_flags), age_ms);
    let ekf_val = if is_fresh {
        t.ekf_variance_max
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| DASH.to_string())
    } else {
        DASH.to_string()
    };

    let gps_lvl = health::fresh(
        health::gps_level(t.gps_fix.as_deref(), t.satellites, t.hdop),
        age_ms,
    );
    let gps_val = if is_fresh {
        match (t.satellites, t.gps_fix.as_deref()) {
            (Some(s), Some(f)) => format!("{s} · {}", format_gps_fix_short(Some(f))),
            (Some(s), None) => i18n::inst_sats_count(s),
            (None, Some(f)) => format_gps_fix_short(Some(f)).to_string(),
            (None, None) => DASH.to_string(),
        }
    } else {
        DASH.to_string()
    };

    let batt_params = battery_params_from_snapshot(snapshot);
    let batt_lvl = health::fresh(
        health::battery_level(t.battery_voltage_v, t.battery_remaining_pct, &batt_params),
        age_ms,
    );
    let batt_val = if is_fresh {
        match (t.battery_remaining_pct, t.battery_voltage_v) {
            (Some(pct), Some(v)) => format!("{pct}% · {:.1}V", v),
            (Some(pct), None) => format!("{pct}%"),
            (None, Some(v)) => format!("{:.1}V", v),
            (None, None) => DASH.to_string(),
        }
    } else {
        DASH.to_string()
    };

    let loss_pct = snapshot.link_stats.as_ref().map(|s| s.loss_percent);
    let link_lvl = health::link_level(snapshot.status, loss_pct, age_ms);
    let link_val = match (snapshot.status, loss_pct) {
        (SessionStatus::Lost, _) => i18n::t(Key::KpiLinkLost).to_string(),
        (SessionStatus::Connected, Some(loss)) => {
            format!("{:.0}%", (100.0 - loss).clamp(0.0, 100.0))
        }
        _ => DASH.to_string(),
    };

    let worst_lvl = health::worst([ekf_lvl, gps_lvl, batt_lvl, link_lvl]);
    let meta = match worst_lvl {
        HealthLevel::Ok => i18n::t(Key::PopupNormal),
        HealthLevel::Warn => i18n::t(Key::InstStatusWarn),
        HealthLevel::Crit => i18n::t(Key::InstStatusCrit),
        HealthLevel::Unknown => i18n::t(Key::NoData),
    };

    card_header(ui, i18n::t(Key::InstSystemHealthTitle), Some(meta), colors);
    ui.add_space(8.0);

    render_health_row(ui, inner_w, "EKF", &ekf_val, ekf_lvl, colors);
    ui.add_space(8.0);
    render_health_row(ui, inner_w, "GPS", &gps_val, gps_lvl, colors);
    ui.add_space(8.0);
    render_gnss_integrity_row(ui, inner_w, snapshot, is_fresh, colors);
    ui.add_space(8.0);
    render_health_row(
        ui,
        inner_w,
        i18n::t(Key::KpiBattery),
        &batt_val,
        batt_lvl,
        colors,
    );
    ui.add_space(8.0);
    render_health_row(ui, inner_w, "Link", &link_val, link_lvl, colors);
}

fn render_gnss_integrity_row(
    ui: &mut Ui,
    inner_w: f32,
    snapshot: &SessionSnapshot,
    is_fresh: bool,
    colors: &ThemeColors,
) {
    use lunar_core::security::GnssSuspicion;

    let (tone, badge_text) = if !is_fresh || snapshot.status != SessionStatus::Connected {
        (BadgeTone::Muted, i18n::t(Key::NoData))
    } else {
        match snapshot.gnss_suspicion {
            GnssSuspicion::Normal => (BadgeTone::Ok, i18n::t(Key::GnssLevelNormal)),
            GnssSuspicion::Suspicious => (BadgeTone::Warn, i18n::t(Key::GnssLevelSuspicious)),
            GnssSuspicion::High => (BadgeTone::Danger, i18n::t(Key::GnssLevelHigh)),
        }
    };

    let mut tooltip_lines: Vec<String> = Vec::new();
    if is_fresh && snapshot.status == SessionStatus::Connected {
        if snapshot.gnss_reasons.is_empty() {
            tooltip_lines.push(i18n::t(Key::GnssNoReasons).to_string());
        } else {
            for reason in &snapshot.gnss_reasons {
                tooltip_lines.push(format!("• {}", i18n::gnss_reason_text(reason)));
            }
        }
    }
    tooltip_lines.push(i18n::t(Key::GnssDisclaimer).to_string());
    let tooltip = tooltip_lines.join("\n");

    let row_resp = ui.horizontal(|ui| {
        ui.set_width(inner_w);
        ui.label(
            RichText::new(i18n::t(Key::GnssIntegrityLabel))
                .font(theme::font_body())
                .color(colors.fg_muted),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            shared::status_badge(ui, colors, tone, badge_text);
        });
    });
    row_resp.response.on_hover_text(tooltip);
}

fn render_health_row(
    ui: &mut Ui,
    inner_w: f32,
    label: &str,
    value: &str,
    level: HealthLevel,
    colors: &ThemeColors,
) {
    let (tone, status_text) = match level {
        HealthLevel::Ok => (BadgeTone::Ok, i18n::t(Key::PopupNormal)),
        HealthLevel::Warn => (BadgeTone::Warn, i18n::t(Key::InstStatusWarn)),
        HealthLevel::Crit => (BadgeTone::Danger, i18n::t(Key::InstStatusCrit)),
        HealthLevel::Unknown => (BadgeTone::Muted, i18n::t(Key::NoData)),
    };
    let val_color = if level == HealthLevel::Unknown {
        colors.fg_muted
    } else {
        colors.fg
    };

    ui.horizontal(|ui| {
        ui.set_width(inner_w);
        ui.label(
            RichText::new(label)
                .font(theme::font_body())
                .color(colors.fg_muted),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            shared::status_badge(ui, colors, tone, status_text);
            ui.label(
                RichText::new(value)
                    .font(FontId::new(11.5, theme::mono()))
                    .color(val_color),
            );
        });
    });
}

struct RecentMessage {
    time: SystemTime,
    dot_color: Color32,
    text: String,
}

fn render_messages_card(
    ui: &mut Ui,
    col_w: f32,
    snapshot: &SessionSnapshot,
    open_messages: &mut bool,
    colors: &ThemeColors,
) {
    let inner_w = (col_w - 26.0).max(0.0);
    let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        render_messages_body(ui, inner_w, snapshot, open_messages, colors);
    });
    shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
}

fn render_messages_body(
    ui: &mut Ui,
    inner_w: f32,
    snapshot: &SessionSnapshot,
    open_messages: &mut bool,
    colors: &ThemeColors,
) {
    let mut recent: Vec<RecentMessage> = Vec::new();
    for alert in snapshot.alerts.iter().filter(|a| !a.dismissed) {
        let dot_color = match alert.severity {
            AlertSeverity::Danger => colors.danger,
            AlertSeverity::Warn => colors.warn,
            AlertSeverity::Info => colors.info,
        };
        let text = if alert.hint.is_empty() {
            alert.title.clone()
        } else {
            format!("{}: {}", alert.title, alert.hint)
        };
        recent.push(RecentMessage {
            time: alert.last_at,
            dot_color,
            text,
        });
    }
    for ev in &snapshot.events {
        let dot_color = match ev.severity {
            EventSeverity::Emergency | EventSeverity::Alert | EventSeverity::Critical => {
                colors.danger
            }
            EventSeverity::Error | EventSeverity::Warning => colors.warn,
            EventSeverity::Notice | EventSeverity::Info => colors.info,
            EventSeverity::Debug => colors.fg_muted,
        };
        recent.push(RecentMessage {
            time: ev.time,
            dot_color,
            text: ev.text.clone(),
        });
    }

    let total_count = recent.len();
    recent.sort_by_key(|a| std::cmp::Reverse(a.time));
    recent.truncate(5);

    ui.horizontal(|ui| {
        ui.set_width(inner_w);
        ui.label(
            RichText::new(i18n::t(Key::InstMessagesTitle))
                .font(theme::font_card_title())
                .color(colors.fg_muted),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

            let link_resp = ui
                .add(
                    egui::Label::new(
                        RichText::new(i18n::t(Key::MessagesFilterAll))
                            .font(FontId::new(12.0, theme::semibold()))
                            .color(colors.info),
                    )
                    .sense(Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(i18n::t(Key::InstOpenMessagesTooltip));
            if link_resp.clicked() {
                *open_messages = true;
            }

            ui.label(
                RichText::new(format!("{total_count}"))
                    .font(FontId::new(11.5, theme::mono()))
                    .color(colors.fg_muted),
            );
        });
    });

    ui.add_space(8.0);

    if recent.is_empty() {
        ui.label(
            RichText::new(i18n::t(Key::InstNoMessages))
                .font(theme::font_body())
                .color(colors.fg_muted),
        );
    } else {
        for (idx, msg) in recent.iter().enumerate() {
            if idx > 0 {
                ui.add_space(4.0);
            }
            let time_str = format_system_time(msg.time);
            ui.horizontal(|ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                let (dot_rect, _) = ui.allocate_exact_size(vec2(6.0, 16.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 3.0, msg.dot_color);

                ui.label(
                    RichText::new(&time_str)
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );

                ui.add(
                    egui::Label::new(
                        RichText::new(&msg.text)
                            .font(theme::font_body())
                            .color(colors.fg),
                    )
                    .truncate(),
                )
                .on_hover_text(&msg.text);
            });
        }
    }
}

fn card_header(ui: &mut Ui, title: &str, meta: Option<&str>, colors: &ThemeColors) {
    ui.horizontal(|ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.label(
            RichText::new(title)
                .font(theme::font_card_title())
                .color(colors.fg_muted),
        );
        if let Some(m) = meta {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(m)
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );
            });
        }
    });
}

fn battery_params_from_snapshot(snapshot: &SessionSnapshot) -> BatteryParams {
    let find = |name: &str| -> Option<f32> {
        snapshot
            .params
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.raw_f32)
    };
    BatteryParams {
        low_volt: find("BATT_LOW_VOLT"),
        crt_volt: find("BATT_CRT_VOLT"),
        low_mah: find("BATT_LOW_MAH"),
        crt_mah: find("BATT_CRT_MAH"),
        capacity_mah: find("BATT_CAPACITY"),
    }
}

fn format_gps_fix_short(fix: Option<&str>) -> &'static str {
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
        None => DASH,
    }
}

fn format_system_time(time: SystemTime) -> String {
    let duration = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = duration.as_secs();
    let secs = total_secs % 60;
    let mins = (total_secs / 60) % 60;
    let hours = (total_secs / 3600) % 24;
    format!("{hours:02}:{mins:02}:{secs:02}")
}

fn fresh_value(is_fresh: bool, value: Option<String>) -> Option<String> {
    if is_fresh { value } else { None }
}

/// Label on top, large semibold number with a small muted unit on the same baseline.
#[allow(clippy::too_many_arguments)]
fn metric(
    ui: &mut Ui,
    width: f32,
    height: f32,
    num_size: f32,
    label: &str,
    value: Option<&str>,
    unit: &str,
    colors: &ThemeColors,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(0.0), height), Sense::hover());
    let painter = ui.painter();
    painter.text(
        rect.left_top(),
        Align2::LEFT_TOP,
        label,
        theme::font_meta(),
        colors.fg_muted,
    );
    let baseline = Pos2::new(rect.left(), rect.bottom());
    let num_font = FontId::new(num_size, theme::mono());
    match value {
        Some(v) => {
            let number = painter.text(baseline, Align2::LEFT_BOTTOM, v, num_font, colors.fg);
            if !unit.is_empty() {
                painter.text(
                    Pos2::new(number.right() + 4.0, number.bottom() - 3.0),
                    Align2::LEFT_BOTTOM,
                    unit,
                    FontId::new(11.5, FontFamily::Proportional),
                    colors.fg_muted,
                );
            }
        }
        None => {
            painter.text(
                baseline,
                Align2::LEFT_BOTTOM,
                DASH,
                num_font,
                colors.fg_muted,
            );
        }
    }
}

fn small_pair(
    ui: &Ui,
    pos: Pos2,
    anchor: Align2,
    label: &str,
    value: Option<&str>,
    colors: &ThemeColors,
) {
    let painter = ui.painter();
    let value_text = value.unwrap_or(DASH);
    let value_color = if value.is_some() {
        colors.fg
    } else {
        colors.fg_muted
    };
    let font_value = theme::font_value_small();
    let font_label = FontId::new(11.5, FontFamily::Proportional);
    if anchor == Align2::RIGHT_CENTER {
        let v = painter.text(
            pos,
            Align2::RIGHT_CENTER,
            value_text,
            font_value,
            value_color,
        );
        painter.text(
            Pos2::new(v.left() - 6.0, pos.y),
            Align2::RIGHT_CENTER,
            label,
            font_label,
            colors.fg_muted,
        );
    } else {
        let l = painter.text(pos, Align2::LEFT_CENTER, label, font_label, colors.fg_muted);
        painter.text(
            Pos2::new(l.right() + 6.0, pos.y),
            Align2::LEFT_CENTER,
            value_text,
            font_value,
            value_color,
        );
    }
}

fn no_data(ui: &Ui, rect: Rect, colors: &ThemeColors) {
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(6),
        shared::float_sub_fill(colors.surface2),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        i18n::t(Key::NoData),
        theme::font_body(),
        colors.fg_muted,
    );
}

pub fn draw_attitude(ui: &Ui, rect: Rect, attitude: Option<(f32, f32)>, colors: &ThemeColors) {
    let Some((roll, pitch)) = attitude else {
        no_data(ui, rect, colors);
        return;
    };
    let painter = ui.painter().with_clip_rect(rect);
    let center = rect.center();
    let px_per_deg = rect.height() / 60.0; // ±30° visible
    let roll_rad = roll.to_radians();
    // Screen axes of the horizon: `along` runs along the horizon line, `down` points to ground.
    let along = vec2(roll_rad.cos(), -roll_rad.sin());
    let down = vec2(roll_rad.sin(), roll_rad.cos());
    let horizon = center + down * (pitch.clamp(-45.0, 45.0) * px_per_deg);
    let far = rect.width() + rect.height();

    painter.rect_filled(rect, CornerRadius::ZERO, colors.attitude_sky);
    painter.add(Shape::convex_polygon(
        vec![
            horizon - along * far,
            horizon + along * far,
            horizon + along * far + down * far,
            horizon - along * far + down * far,
        ],
        colors.attitude_ground,
        Stroke::NONE,
    ));
    painter.line_segment(
        [horizon - along * far, horizon + along * far],
        Stroke::new(1.5_f32, colors.fg_on_solid),
    );

    // Pitch ladder: every 5° a short rung, every 10° a long rung with its value.
    let ladder = colors.fg_on_solid.linear_multiply(0.85);
    for step in -6_i32..=6 {
        if step == 0 {
            continue;
        }
        let deg = step as f32 * 5.0;
        let c = horizon - down * (deg * px_per_deg);
        if (c - center).length() > rect.height() * 0.42 {
            continue;
        }
        let major = step % 2 == 0;
        let half = if major { 18.0 } else { 8.0 };
        painter.line_segment(
            [c - along * half, c + along * half],
            Stroke::new(1.0_f32, ladder),
        );
        if major {
            painter.text(
                c + along * (half + 9.0),
                Align2::CENTER_CENTER,
                format!("{}", deg.abs() as i32),
                theme::font_meta(),
                ladder,
            );
        }
    }

    // Roll scale (fixed) and pointer (moves with roll).
    let arc_r = (rect.height() * 0.44).max(0.0);
    for mark in [-45.0_f32, -30.0, -20.0, -10.0, 0.0, 10.0, 20.0, 30.0, 45.0] {
        let a = mark.to_radians();
        let dir = vec2(a.sin(), -a.cos());
        let len = if mark == 0.0 || mark.abs() == 30.0 {
            7.0
        } else {
            4.0
        };
        painter.line_segment(
            [center + dir * arc_r, center + dir * (arc_r - len)],
            Stroke::new(1.0_f32, colors.fg_on_solid.linear_multiply(0.8)),
        );
    }
    let a = (-roll).clamp(-60.0, 60.0).to_radians();
    let dir = vec2(a.sin(), -a.cos());
    let side = vec2(dir.y, -dir.x);
    let tip = center + dir * (arc_r - 8.0);
    painter.add(Shape::convex_polygon(
        vec![
            tip,
            tip - dir * 7.0 + side * 4.5,
            tip - dir * 7.0 - side * 4.5,
        ],
        colors.attitude_symbol,
        Stroke::NONE,
    ));

    // Fixed aircraft symbol (scaled safely for 240/272 px column widths).
    let wing_outer = (rect.width() * 0.34).min(40.0);
    let wing_inner = (rect.width() * 0.11).min(12.0);
    let wing = Stroke::new(2.5_f32, colors.attitude_symbol);
    painter.line_segment(
        [
            center - vec2(wing_outer, 0.0),
            center - vec2(wing_inner, 0.0),
        ],
        wing,
    );
    painter.line_segment(
        [
            center - vec2(wing_inner, 0.0),
            center - vec2(wing_inner, -5.0),
        ],
        wing,
    );
    painter.line_segment(
        [
            center + vec2(wing_inner, 0.0),
            center + vec2(wing_outer, 0.0),
        ],
        wing,
    );
    painter.line_segment(
        [
            center + vec2(wing_inner, 0.0),
            center + vec2(wing_inner, 5.0),
        ],
        wing,
    );
    painter.circle_filled(center, 2.5, colors.attitude_symbol);
}

fn draw_compass(
    ui: &Ui,
    rect: Rect,
    heading: Option<f32>,
    home_bearing: Option<f32>,
    colors: &ThemeColors,
) {
    let Some(hdg) = heading else {
        no_data(ui, rect, colors);
        return;
    };
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(
        rect,
        CornerRadius::ZERO,
        shared::float_sub_fill(colors.surface2),
    );

    let center = rect.center() + vec2(0.0, 10.0);
    let radius = (rect.height() * 0.5 - 20.0)
        .min(rect.width() * 0.5 - 10.0)
        .max(0.0);
    let dir_of = |bearing: f32| -> Vec2 {
        let a = (bearing - hdg).to_radians();
        vec2(a.sin(), -a.cos())
    };

    // Rotating card: tick every 30°, letters on the cardinals.
    painter.circle_stroke(center, radius, Stroke::new(1.0_f32, colors.border));
    for step in 0..12 {
        let bearing = step as f32 * 30.0;
        let dir = dir_of(bearing);
        let cardinal = step % 3 == 0;
        let len = if cardinal { 6.0 } else { 3.5 };
        painter.line_segment(
            [center + dir * radius, center + dir * (radius - len)],
            Stroke::new(1.0_f32, colors.fg_muted),
        );
        if cardinal {
            let (label, color) = match step {
                0 => (i18n::t(Key::InstCompassNorth), colors.fg),
                3 => (i18n::t(Key::InstCompassEast), colors.fg_muted),
                6 => (i18n::t(Key::InstCompassSouth), colors.fg_muted),
                _ => (i18n::t(Key::InstCompassWest), colors.fg_muted),
            };
            painter.text(
                center + dir * (radius - 14.0).max(4.0),
                Align2::CENTER_CENTER,
                label,
                FontId::new(11.5, theme::semibold()),
                color,
            );
        }
    }

    // Home bearing marker on the ring.
    if let Some(bearing) = home_bearing {
        let dir = dir_of(bearing);
        let side = vec2(dir.y, -dir.x);
        let tip = center + dir * (radius + 1.0);
        painter.add(Shape::convex_polygon(
            vec![
                tip,
                tip + dir * 7.0 + side * 4.0,
                tip + dir * 7.0 - side * 4.0,
            ],
            colors.info,
            Stroke::NONE,
        ));
    }

    // Fixed aircraft pointer (nose up).
    painter.add(Shape::convex_polygon(
        vec![
            center - vec2(0.0, 10.0),
            center + vec2(6.5, 7.0),
            center + vec2(0.0, 3.0),
            center + vec2(-6.5, 7.0),
        ],
        colors.fg,
        Stroke::NONE,
    ));

    // Heading readout.
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 12.0),
        Align2::CENTER_CENTER,
        format!("{:03.0}°", hdg.rem_euclid(360.0)),
        FontId::new(13.5, theme::mono()),
        colors.fg,
    );
}

pub fn haversine(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const R: f64 = 6_371_000.0;
    let phi1 = lat1.to_radians();
    let phi2 = lat2.to_radians();
    let dphi = (lat2 - lat1).to_radians();
    let dlam = (lon2 - lon1).to_radians();

    let a = (dphi / 2.0).sin().powi(2) + phi1.cos() * phi2.cos() * (dlam / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    R * c
}

/// Initial bearing from point 1 to point 2, degrees clockwise from north (0..360).
pub fn bearing_deg(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f32 {
    let phi1 = lat1.to_radians();
    let phi2 = lat2.to_radians();
    let dlam = (lon2 - lon1).to_radians();
    let y = dlam.sin() * phi2.cos();
    let x = phi1.cos() * phi2.sin() - phi1.sin() * phi2.cos() * dlam.cos();
    (y.atan2(x).to_degrees().rem_euclid(360.0)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearing_cardinals() {
        assert!((bearing_deg(0.0, 0.0, 1.0, 0.0) - 0.0).abs() < 0.01); // north
        assert!((bearing_deg(0.0, 0.0, 0.0, 1.0) - 90.0).abs() < 0.01); // east
        assert!((bearing_deg(1.0, 0.0, 0.0, 0.0) - 180.0).abs() < 0.01); // south
        assert!((bearing_deg(0.0, 1.0, 0.0, 0.0) - 270.0).abs() < 0.01); // west
    }

    #[test]
    fn haversine_one_degree_latitude() {
        let d = haversine(0.0, 0.0, 1.0, 0.0);
        assert!((d - 111_195.0).abs() < 100.0, "{d}");
    }
}
