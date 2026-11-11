//! Top bar component: connection badge, telemetry indicators, link controls, and message toggle.

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use lunar_app::health::{self, BatteryParams, HealthLevel};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::{Tone, connection_state};

use crate::theme::ThemeColors;

pub fn render_top_bar(
    ui: &mut Ui,
    session: &Session,
    snapshot: &SessionSnapshot,
    link_input: &mut String,
    show_messages: &mut bool,
    colors: &ThemeColors,
) {
    let age_ms = snapshot
        .telemetry_at
        .map(|t| t.elapsed().as_millis() as u64);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);

        // 1. Connection status badge
        render_connection_badge(ui, snapshot, colors);

        ui.separator();

        // 2. Telemetry indicators
        render_indicators(ui, snapshot, age_ms, colors);

        // 3. Right side controls
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Message log toggle
            let unread_count = snapshot.events.len();
            let msg_text = format!("Mesajlar ({unread_count})");
            if ui.button(msg_text).clicked() {
                *show_messages = !*show_messages;
            }

            // Connect / Disconnect button
            let is_active = matches!(
                snapshot.status,
                SessionStatus::Connected | SessionStatus::Waiting | SessionStatus::Connecting
            );

            if is_active {
                if ui
                    .button(RichText::new("Bağlantıyı kes").color(colors.danger))
                    .clicked()
                {
                    session.disconnect();
                }
            } else if ui
                .button(RichText::new("Bağlan").strong().color(colors.info))
                .clicked()
            {
                session.connect(link_input.trim());
            }

            // Link input field
            ui.add(
                egui::TextEdit::singleline(link_input)
                    .desired_width(170.0)
                    .hint_text("udp:0.0.0.0:14550"),
            );

            // Last error text if any
            if let Some(err) = &snapshot.last_error {
                ui.label(RichText::new(err).size(12.0).color(colors.danger));
            }
        });
    });
}

fn render_connection_badge(ui: &mut Ui, snapshot: &SessionSnapshot, colors: &ThemeColors) {
    let state = connection_state(
        snapshot.status,
        snapshot.is_signing,
        snapshot.lost_silent_for_s,
    );

    let (bg, fg) = match state.tone {
        Tone::Ok => (colors.ok_bg, colors.ok),
        Tone::Warn => (colors.warn_bg, colors.warn),
        Tone::Critical | Tone::Danger => (colors.danger_bg, colors.danger),
    };

    Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, fg))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.label(RichText::new(&state.text).size(13.0).strong().color(fg))
                .on_hover_text(&state.hint);
        });
}

fn render_indicators(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    age_ms: Option<u64>,
    colors: &ThemeColors,
) {
    let t = &snapshot.telemetry;

    // Mod
    let mode_val = t.mode_name.unwrap_or("—");
    let mode_level = if snapshot.status == SessionStatus::Connected && t.mode_name.is_some() {
        HealthLevel::Ok
    } else {
        HealthLevel::Unknown
    };
    render_indicator_item(ui, "MOD", mode_val, mode_level, colors);

    // Arm
    let (arm_val, arm_level) = match t.armed {
        Some(true) => ("ARMED", HealthLevel::Warn),
        Some(false) => ("DISARMED", HealthLevel::Ok),
        None => ("—", HealthLevel::Unknown),
    };
    render_indicator_item(ui, "ARM", arm_val, arm_level, colors);

    // Batarya
    let batt_val = match (t.battery_remaining_pct, t.battery_voltage_v) {
        (Some(pct), Some(v)) => format!("{pct}% · {v:.1}V"),
        (Some(pct), None) => format!("{pct}%"),
        (None, Some(v)) => format!("{v:.1}V"),
        (None, None) => "—".to_string(),
    };
    let raw_batt_level = health::battery_level(
        t.battery_voltage_v,
        t.battery_remaining_pct,
        &BatteryParams::default(),
    );
    let batt_level = health::fresh(raw_batt_level, age_ms);
    render_indicator_item(ui, "BATARYA", &batt_val, batt_level, colors);

    // GPS
    let gps_val = match (t.satellites, t.gps_fix.as_deref()) {
        (Some(sats), Some(fix)) => format!("{sats} · {fix}"),
        (Some(sats), None) => format!("{sats}"),
        (None, Some(fix)) => fix.to_string(),
        (None, None) => "—".to_string(),
    };
    let raw_gps_level = health::gps_level(t.gps_fix.as_deref(), t.satellites, t.hdop);
    let gps_level = health::fresh(raw_gps_level, age_ms);
    render_indicator_item(ui, "GPS", &gps_val, gps_level, colors);

    // EKF
    let ekf_val = match t.ekf_variance_max {
        Some(var) => format!("{var:.2}"),
        None => "—".to_string(),
    };
    let raw_ekf_level = health::ekf_level(t.ekf_variance_max, t.ekf_flags);
    let ekf_level = health::fresh(raw_ekf_level, age_ms);
    render_indicator_item(ui, "EKF", &ekf_val, ekf_level, colors);

    // Link
    let loss_pct = snapshot.link_stats.as_ref().map(|s| s.loss_percent);
    let link_val = match loss_pct {
        Some(loss) => format!("{loss:.0}% kayıp"),
        None => "—".to_string(),
    };
    let link_level = health::link_level(snapshot.status, loss_pct, age_ms);
    render_indicator_item(ui, "LİNK", &link_val, link_level, colors);
}

fn render_indicator_item(
    ui: &mut Ui,
    label: &str,
    value: &str,
    level: HealthLevel,
    colors: &ThemeColors,
) {
    let (bg_color, fg_color, label_color) = match level {
        HealthLevel::Crit => (colors.danger_solid, Color32::WHITE, Color32::WHITE),
        HealthLevel::Warn => (Color32::TRANSPARENT, colors.warn, colors.fg_muted),
        HealthLevel::Ok => (Color32::TRANSPARENT, colors.fg, colors.fg_muted),
        HealthLevel::Unknown => (Color32::TRANSPARENT, colors.fg_muted, colors.fg_muted),
    };

    Frame::NONE
        .fill(bg_color)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                ui.label(RichText::new(label).size(11.0).color(label_color));
                ui.label(RichText::new(value).size(15.0).strong().color(fg_color));
            });
        });
}
