//! Primary flight display instrument panel: artificial horizon, compass rose,
//! 2x2 large instrument values grid, and climb/mode status line.

use std::time::Instant;

use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Shape, Stroke,
    TextStyle, Ui, vec2,
};
use lunar_app::health::{self, HealthLevel};
use lunar_app::session::SessionSnapshot;

use crate::theme::ThemeColors;

pub fn render_instrument_panel(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    armed_since: Option<Instant>,
    colors: &ThemeColors,
) {
    let age_ms = snapshot
        .telemetry_at
        .map(|t| t.elapsed().as_millis() as u64);
    let t = &snapshot.telemetry;
    let is_fresh = health::fresh(HealthLevel::Ok, age_ms) != HealthLevel::Unknown;

    Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(410.0);

            // 1. Top half: Artificial horizon & Compass rose side-by-side
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 0.0);

                // Artificial Horizon
                let (h_rect, _) = ui.allocate_exact_size(vec2(220.0, 140.0), egui::Sense::hover());
                draw_artificial_horizon(ui, h_rect, t.roll_deg, t.pitch_deg, is_fresh, colors);

                // Compass Rose
                let (c_rect, _) = ui.allocate_exact_size(vec2(170.0, 140.0), egui::Sense::hover());
                draw_compass_rose(ui, c_rect, t.heading_deg, is_fresh, colors);
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);

            // 2. 2x2 Grid of Large Values (instrument font 28 px)
            ui.columns(2, |columns| {
                // Column 1: Bağıl irtifa & Home mesafesi
                columns[0].vertical(|ui| {
                    let alt_val = if is_fresh {
                        t.alt_rel_m
                            .map(|a| format!("{a:.1} m"))
                            .unwrap_or_else(|| "—".to_string())
                    } else {
                        "—".to_string()
                    };
                    render_metric_box(ui, "Bağıl irtifa", &alt_val, colors);

                    ui.add_space(4.0);

                    let dist_val = if is_fresh {
                        match (t.lat, t.lon, t.home_lat, t.home_lon) {
                            (Some(lat), Some(lon), Some(hlat), Some(hlon)) => {
                                let d = haversine(lat, lon, hlat, hlon);
                                if d >= 1000.0 {
                                    format!("{:.2} km", d / 1000.0)
                                } else {
                                    format!("{:.0} m", d)
                                }
                            }
                            _ => "—".to_string(),
                        }
                    } else {
                        "—".to_string()
                    };
                    render_metric_box(ui, "Home mesafesi", &dist_val, colors);
                });

                // Column 2: Yer hızı & Uçuş süresi
                columns[1].vertical(|ui| {
                    let speed_val = if is_fresh {
                        t.groundspeed_ms
                            .map(|s| format!("{s:.1} m/s"))
                            .unwrap_or_else(|| "—".to_string())
                    } else {
                        "—".to_string()
                    };
                    render_metric_box(ui, "Yer hızı", &speed_val, colors);

                    ui.add_space(4.0);

                    let flight_time_val = match (t.armed, armed_since) {
                        (Some(true), Some(since)) => {
                            let secs = since.elapsed().as_secs();
                            format!("{:02}:{:02}", secs / 60, secs % 60)
                        }
                        _ => "—".to_string(),
                    };
                    render_metric_box(ui, "Uçuş süresi", &flight_time_val, colors);
                });
            });

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);

            // 3. Small line: Tırmanma · Mod
            let climb_str = if is_fresh {
                t.climb_ms
                    .map(|c| format!("{c:+0.1} m/s"))
                    .unwrap_or_else(|| "—".to_string())
            } else {
                "—".to_string()
            };
            let mode_str = t.mode_name.unwrap_or("—");
            let status_line = format!("Tırmanma: {climb_str} · Mod: {mode_str}");

            ui.label(RichText::new(status_line).size(12.0).color(colors.fg_muted));
        });
}

fn render_metric_box(ui: &mut Ui, label: &str, value: &str, colors: &ThemeColors) {
    ui.label(RichText::new(label).size(11.0).color(colors.fg_muted));
    ui.label(
        RichText::new(value)
            .text_style(TextStyle::Name("Instrument".into()))
            .strong()
            .color(colors.fg),
    );
}

fn draw_artificial_horizon(
    ui: &mut Ui,
    rect: Rect,
    roll_deg: Option<f32>,
    pitch_deg: Option<f32>,
    is_fresh: bool,
    colors: &ThemeColors,
) {
    let painter = ui.painter().with_clip_rect(rect);

    if !is_fresh || roll_deg.is_none() || pitch_deg.is_none() {
        // Dim background and show "Veri yok"
        painter.rect_filled(rect, CornerRadius::same(4), colors.surface2);
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, colors.border),
            egui::StrokeKind::Outside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Veri yok",
            FontId::new(16.0, egui::FontFamily::Proportional),
            colors.danger,
        );
        return;
    }

    let roll = roll_deg.unwrap_or(0.0);
    let pitch = pitch_deg.unwrap_or(0.0);

    let sky_color = Color32::from_rgb(0x1B, 0x5E, 0x94);
    let ground_color = Color32::from_rgb(0x54, 0x3D, 0x2B);

    // 1. Sky fills the whole horizon rect
    painter.rect_filled(rect, CornerRadius::same(4), sky_color);

    // 2. Compute pitch offset and rotation
    let center = rect.center();
    let roll_rad = roll.to_radians();
    let pitch_scale = 2.0;
    let pitch_offset = pitch.clamp(-45.0, 45.0) * pitch_scale;

    let normal = vec2(-roll_rad.sin(), roll_rad.cos());
    let tangent = vec2(roll_rad.cos(), roll_rad.sin());

    let horizon_mid = center + normal * pitch_offset;

    // Ground polygon
    let big = 400.0;
    let p1 = horizon_mid - tangent * big;
    let p2 = horizon_mid + tangent * big;
    let p3 = p2 + normal * big;
    let p4 = p1 + normal * big;

    painter.add(Shape::convex_polygon(
        vec![p1, p2, p3, p4],
        ground_color,
        Stroke::NONE,
    ));

    // Horizon line
    painter.line_segment(
        [horizon_mid - tangent * big, horizon_mid + tangent * big],
        Stroke::new(2.0_f32, Color32::WHITE),
    );

    // Pitch ladder (±10°, ±20°)
    for &deg in &[-20.0, -10.0, 10.0, 20.0] {
        let rung_center = center + normal * ((pitch - deg) * pitch_scale);
        let rung_half_w = 24.0;
        painter.line_segment(
            [
                rung_center - tangent * rung_half_w,
                rung_center + tangent * rung_half_w,
            ],
            Stroke::new(1.5_f32, Color32::from_white_alpha(180)),
        );
    }

    // Fixed aircraft symbol at center
    let amber = Color32::from_rgb(0xF2, 0xB3, 0x3D);
    let wing_w = 28.0;
    let wing_gap = 12.0;

    // Left wing
    painter.line_segment(
        [
            center - vec2(wing_gap + wing_w, 0.0),
            center - vec2(wing_gap, 0.0),
        ],
        Stroke::new(2.5_f32, amber),
    );
    // Downward pip
    painter.line_segment(
        [center - vec2(wing_gap, 0.0), center - vec2(wing_gap, -5.0)],
        Stroke::new(2.5_f32, amber),
    );

    // Right wing
    painter.line_segment(
        [
            center + vec2(wing_gap, 0.0),
            center + vec2(wing_gap + wing_w, 0.0),
        ],
        Stroke::new(2.5_f32, amber),
    );
    // Downward pip
    painter.line_segment(
        [center + vec2(wing_gap, 0.0), center + vec2(wing_gap, 5.0)],
        Stroke::new(2.5_f32, amber),
    );

    // Center dot
    painter.circle_filled(center, 2.5, amber);

    // Border
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, colors.border),
        egui::StrokeKind::Outside,
    );
}

fn draw_compass_rose(
    ui: &mut Ui,
    rect: Rect,
    heading_deg: Option<f32>,
    is_fresh: bool,
    colors: &ThemeColors,
) {
    let painter = ui.painter().with_clip_rect(rect);
    let center = rect.center();
    let radius = 50.0;

    // Background and outer ring
    painter.rect_filled(rect, CornerRadius::same(4), colors.surface2);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, colors.border),
        egui::StrokeKind::Outside,
    );
    painter.circle_stroke(center, radius, Stroke::new(1.0_f32, colors.border));

    if !is_fresh || heading_deg.is_none() {
        painter.text(
            Pos2::new(center.x, rect.min.y + 18.0),
            Align2::CENTER_CENTER,
            "—°",
            FontId::new(16.0, egui::FontFamily::Proportional),
            colors.fg_muted,
        );
        return;
    }

    let hdg = heading_deg.unwrap_or(0.0);

    // Heading number at top
    painter.text(
        Pos2::new(center.x, rect.min.y + 16.0),
        Align2::CENTER_CENTER,
        format!("{hdg:.0}°"),
        FontId::new(16.0, egui::FontFamily::Proportional),
        colors.fg,
    );

    // Rotating cardinal marks (N, E, S, W)
    let cardinals = [
        (0.0, "N", true),
        (90.0, "E", false),
        (180.0, "S", false),
        (270.0, "W", false),
    ];

    for (card_deg, label, is_north) in cardinals {
        let angle_rad = (card_deg - hdg).to_radians();
        let mark_pos = center + vec2(angle_rad.sin(), -angle_rad.cos()) * (radius - 12.0);

        let mark_color = if is_north {
            colors.danger
        } else {
            colors.fg_muted
        };
        painter.text(
            mark_pos,
            Align2::CENTER_CENTER,
            label,
            FontId::new(12.0, egui::FontFamily::Proportional),
            mark_color,
        );
    }

    // Fixed aircraft needle pointing UP (aircraft nose)
    let needle_color = colors.info;
    let tip = center - vec2(0.0, 10.0);
    let left = center + vec2(-5.0, 6.0);
    let right = center + vec2(5.0, 6.0);

    painter.add(Shape::convex_polygon(
        vec![tip, right, center, left],
        needle_color,
        Stroke::NONE,
    ));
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
