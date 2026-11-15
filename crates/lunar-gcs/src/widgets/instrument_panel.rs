//! Flight instrument panel (DESIGN.md §8): attitude indicator, compass with home bearing,
//! and a 2×2 grid of large values. Everything comes from the session snapshot; stale or
//! missing data renders as "—" (never the last value).

use std::time::Instant;

use egui::{
    Align2, CornerRadius, FontFamily, FontId, Frame, Margin, Pos2, Rect, Shape, Stroke, Ui, Vec2,
    vec2,
};
use lunar_app::health::{self, HealthLevel};
use lunar_app::session::SessionSnapshot;

use crate::theme::{self, ThemeColors};

/// Outer width of the panel including its margins (used by the page to place it).
pub const PANEL_WIDTH: f32 = 440.0;
const INNER_WIDTH: f32 = PANEL_WIDTH - 2.0 * 12.0;
const INSTRUMENT_H: f32 = 150.0;
const DASH: &str = "—";

pub fn render_instrument_panel(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    armed_since: Option<Instant>,
    settings: &lunar_app::settings::AppSettings,
    colors: &ThemeColors,
) {
    let age_ms = snapshot
        .telemetry_at
        .map(|t| t.elapsed().as_millis() as u64);
    let t = &snapshot.telemetry;
    let is_fresh = health::fresh(HealthLevel::Ok, age_ms) != HealthLevel::Unknown;

    let (home_lat, home_lon) = match (t.home_lat, t.home_lon) {
        (Some(hlat), Some(hlon)) => (Some(hlat), Some(hlon)),
        _ => snapshot
            .mission_on_vehicle
            .as_ref()
            .and_then(|items| {
                items
                    .iter()
                    .find(|it| it.seq == 0 && (it.x != 0 || it.y != 0))
            })
            .map(|it| (it.x as f64 / 1e7, it.y as f64 / 1e7))
            .unzip(),
    };

    let home = match (t.lat, t.lon, home_lat, home_lon) {
        (Some(lat), Some(lon), Some(hlat), Some(hlon)) if is_fresh => Some((
            haversine(lat, lon, hlat, hlon),
            bearing_deg(lat, lon, hlat, hlon),
        )),
        _ => None,
    };

    let panel_res = Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(Margin::same(12))
        .shadow(egui::Shadow::NONE)
        .show(ui, |ui| {
            ui.set_width(INNER_WIDTH);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // 1. Attitude indicator + compass separated by a 1 px rule (no nested boxes)
            let rule_w = 1.0;
            let att_w = (INNER_WIDTH - rule_w) * 0.56;
            let cmp_w = INNER_WIDTH - rule_w - att_w;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let (att_rect, _) =
                    ui.allocate_exact_size(vec2(att_w, INSTRUMENT_H), egui::Sense::hover());
                let attitude = if is_fresh {
                    t.roll_deg.zip(t.pitch_deg)
                } else {
                    None
                };
                draw_attitude(ui, att_rect, attitude, colors);

                let (rule_rect, _) =
                    ui.allocate_exact_size(vec2(rule_w, INSTRUMENT_H), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rule_rect, CornerRadius::ZERO, colors.border);

                let (cmp_rect, _) =
                    ui.allocate_exact_size(vec2(cmp_w, INSTRUMENT_H), egui::Sense::hover());
                let heading = if is_fresh { t.heading_deg } else { None };
                draw_compass(ui, cmp_rect, heading, home.map(|(_, b)| b), colors);
            });

            ui.add_space(14.0);

            // 2. Large values, 2×2
            let gap = 12.0_f32;
            let col_w = (INNER_WIDTH - gap) / 2.0;
            let (alt_str, alt_unit) = if is_fresh {
                match t.alt_rel_m {
                    Some(alt_m) => {
                        let (val, unit) = match settings.alt_unit {
                            lunar_app::settings::AltUnit::Meters => (alt_m, "m"),
                            lunar_app::settings::AltUnit::Feet => (alt_m * 3.28084, "ft"),
                        };
                        (crate::widgets::shared::format_1dec(val), unit)
                    }
                    None => ("—".to_string(), settings.alt_unit.as_str()),
                }
            } else {
                ("—".to_string(), settings.alt_unit.as_str())
            };
            let (speed_str, speed_unit) = if is_fresh {
                match t.groundspeed_ms {
                    Some(speed_ms) => {
                        let (val, unit) = match settings.speed_unit {
                            lunar_app::settings::SpeedUnit::MetersPerSecond => (speed_ms, "m/s"),
                            lunar_app::settings::SpeedUnit::KilometersPerHour => {
                                (speed_ms * 3.6, "km/h")
                            }
                        };
                        (crate::widgets::shared::format_1dec(val), unit)
                    }
                    None => ("—".to_string(), settings.speed_unit.as_str()),
                }
            } else {
                ("—".to_string(), settings.speed_unit.as_str())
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
                _ if snapshot.status == lunar_app::SessionStatus::Connected && is_fresh => {
                    Some("00:00".to_string())
                }
                _ => None,
            };

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(gap, 0.0);
                metric(
                    ui,
                    col_w,
                    "Bağıl irtifa",
                    Some(alt_str.as_str()),
                    alt_unit,
                    colors,
                );
                metric(
                    ui,
                    col_w,
                    "Yer hızı",
                    Some(speed_str.as_str()),
                    speed_unit,
                    colors,
                );
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(gap, 0.0);
                metric(
                    ui,
                    col_w,
                    "Home mesafesi",
                    dist.as_deref(),
                    dist_unit,
                    colors,
                );
                metric(ui, col_w, "Uçuş süresi", flight_time.as_deref(), "", colors);
            });

            ui.add_space(12.0);
            let (line, _) = ui.allocate_exact_size(vec2(INNER_WIDTH, 1.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(line, CornerRadius::ZERO, colors.border);
            ui.add_space(10.0);

            // 3. Secondary line: climb rate and mode
            let climb = fresh_value(
                is_fresh,
                t.climb_ms
                    .map(|c| format!("{} m/s", crate::widgets::shared::format_signed_1dec(c))),
            );
            let mode = fresh_value(is_fresh, t.mode_name.map(str::to_owned));
            let (row, _) = ui.allocate_exact_size(vec2(INNER_WIDTH, 18.0), egui::Sense::hover());
            small_pair(
                ui,
                row.left_center(),
                Align2::LEFT_CENTER,
                "Tırmanma",
                climb.as_deref(),
                colors,
            );
            small_pair(
                ui,
                row.right_center(),
                Align2::RIGHT_CENTER,
                "Mod",
                mode.as_deref(),
                colors,
            );
        });

    // 1 px top + left border rule
    let rect = panel_res.response.rect;
    ui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0_f32, colors.border),
    );
    ui.painter().line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0_f32, colors.border),
    );
}

fn fresh_value(is_fresh: bool, value: Option<String>) -> Option<String> {
    if is_fresh { value } else { None }
}

/// Label on top, large semibold number with a small muted unit on the same baseline.
fn metric(
    ui: &mut Ui,
    width: f32,
    label: &str,
    value: Option<&str>,
    unit: &str,
    colors: &ThemeColors,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(0.0), 52.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.text(
        rect.left_top(),
        Align2::LEFT_TOP,
        label,
        FontId::new(11.0, FontFamily::Proportional),
        colors.fg_muted,
    );
    let baseline = Pos2::new(rect.left(), rect.bottom());
    match value {
        Some(v) => {
            let number = painter.text(
                baseline,
                Align2::LEFT_BOTTOM,
                v,
                theme::font_instrument(),
                colors.fg,
            );
            if !unit.is_empty() {
                painter.text(
                    Pos2::new(number.right() + 5.0, number.bottom() - 5.0),
                    Align2::LEFT_BOTTOM,
                    unit,
                    FontId::new(12.0, FontFamily::Proportional),
                    colors.fg_muted,
                );
            }
        }
        None => {
            painter.text(
                baseline,
                Align2::LEFT_BOTTOM,
                DASH,
                theme::font_instrument(),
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
    let font_label = FontId::new(11.0, FontFamily::Proportional);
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
    painter.rect_filled(rect, CornerRadius::ZERO, colors.surface2);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "Veri yok",
        theme::font_body(),
        colors.fg_muted,
    );
}

fn draw_attitude(ui: &Ui, rect: Rect, attitude: Option<(f32, f32)>, colors: &ThemeColors) {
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
        let half = if major { 22.0 } else { 10.0 };
        painter.line_segment(
            [c - along * half, c + along * half],
            Stroke::new(1.0_f32, ladder),
        );
        if major {
            painter.text(
                c + along * (half + 10.0),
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
            8.0
        } else {
            5.0
        };
        painter.line_segment(
            [center + dir * arc_r, center + dir * (arc_r - len)],
            Stroke::new(1.0_f32, colors.fg_on_solid.linear_multiply(0.8)),
        );
    }
    let a = (-roll).clamp(-60.0, 60.0).to_radians();
    let dir = vec2(a.sin(), -a.cos());
    let side = vec2(dir.y, -dir.x);
    let tip = center + dir * (arc_r - 9.0);
    painter.add(Shape::convex_polygon(
        vec![
            tip,
            tip - dir * 8.0 + side * 5.0,
            tip - dir * 8.0 - side * 5.0,
        ],
        colors.attitude_symbol,
        Stroke::NONE,
    ));

    // Fixed aircraft symbol.
    let wing = Stroke::new(3.0_f32, colors.attitude_symbol);
    painter.line_segment([center - vec2(44.0, 0.0), center - vec2(14.0, 0.0)], wing);
    painter.line_segment([center - vec2(14.0, 0.0), center - vec2(14.0, -6.0)], wing);
    painter.line_segment([center + vec2(14.0, 0.0), center + vec2(44.0, 0.0)], wing);
    painter.line_segment([center + vec2(14.0, 0.0), center + vec2(14.0, 6.0)], wing);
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
    painter.rect_filled(rect, CornerRadius::ZERO, colors.surface2);

    let center = rect.center() + vec2(0.0, 10.0);
    let radius = (rect.height() * 0.5 - 22.0)
        .min(rect.width() * 0.5 - 12.0)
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
        let len = if cardinal { 7.0 } else { 4.0 };
        painter.line_segment(
            [center + dir * radius, center + dir * (radius - len)],
            Stroke::new(1.0_f32, colors.fg_muted),
        );
        if cardinal {
            let (label, color) = match step {
                0 => ("K", colors.fg),
                3 => ("D", colors.fg_muted),
                6 => ("G", colors.fg_muted),
                _ => ("B", colors.fg_muted),
            };
            painter.text(
                center + dir * (radius - 17.0),
                Align2::CENTER_CENTER,
                label,
                FontId::new(12.0, theme::semibold()),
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
                tip + dir * 9.0 + side * 5.0,
                tip + dir * 9.0 - side * 5.0,
            ],
            colors.info,
            Stroke::NONE,
        ));
    }

    // Fixed aircraft pointer (nose up).
    painter.add(Shape::convex_polygon(
        vec![
            center - vec2(0.0, 13.0),
            center + vec2(8.0, 9.0),
            center + vec2(0.0, 4.0),
            center + vec2(-8.0, 9.0),
        ],
        colors.fg,
        Stroke::NONE,
    ));

    // Heading readout.
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 14.0),
        Align2::CENTER_CENTER,
        format!("{:03.0}°", hdg.rem_euclid(360.0)),
        theme::font_value(),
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
