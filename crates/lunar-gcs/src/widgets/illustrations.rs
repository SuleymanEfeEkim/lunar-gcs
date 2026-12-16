//! Vector setup illustrations drawn with egui `Painter` using theme tokens only.
//!
//! All illustrations reflect real vehicle/session state; when live data is missing,
//! they render a neutral state with no fake values or fake progress.

use std::f32::consts::PI;

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Response, Sense, Shape, Stroke,
    Ui, Vec2, vec2,
};
use lunar_app::{CalibStatus, CompassCalUiStatus};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::non_neg;

// ---------------------------------------------------------------------------
// Shared Painter Primitives
// ---------------------------------------------------------------------------

#[inline]
fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

fn draw_arrow_head(painter: &egui::Painter, tip: Pos2, dir: Vec2, size: f32, color: Color32) {
    let len = dir.length();
    if len < 1e-4 {
        return;
    }
    let u = dir / len;
    let perp = vec2(-u.y, u.x);
    let p1 = tip - u * size + perp * (size * 0.58);
    let p2 = tip - u * size - perp * (size * 0.58);
    painter.add(Shape::convex_polygon(
        vec![tip, p1, p2],
        color,
        Stroke::NONE,
    ));
}

fn draw_vector_arrow(
    painter: &egui::Painter,
    from: Pos2,
    to: Pos2,
    stroke: Stroke,
    head_size: f32,
) {
    painter.line_segment([from, to], stroke);
    draw_arrow_head(painter, to, to - from, head_size, stroke.color);
}

fn draw_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    segments: usize,
    stroke: Stroke,
) {
    if radius <= 0.5 || segments == 0 {
        return;
    }
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let a = start_angle + (end_angle - start_angle) * t;
        pts.push(Pos2::new(
            center.x + a.cos() * radius,
            center.y + a.sin() * radius,
        ));
    }
    painter.add(Shape::line(pts, stroke));
}

fn draw_dashed_line(
    painter: &egui::Painter,
    from: Pos2,
    to: Pos2,
    dash_len: f32,
    gap_len: f32,
    stroke: Stroke,
) {
    let delta = to - from;
    let total = delta.length();
    if total < 1e-3 || dash_len <= 0.0 {
        return;
    }
    let dir = delta / total;
    let step = dash_len + gap_len.max(1.0);
    let mut d = 0.0_f32;
    while d < total {
        let end = (d + dash_len).min(total);
        painter.line_segment([from + dir * d, from + dir * end], stroke);
        d += step;
    }
}

fn draw_dashed_polyline(
    painter: &egui::Painter,
    pts: &[Pos2],
    closed: bool,
    dash_len: f32,
    gap_len: f32,
    stroke: Stroke,
) {
    if pts.len() < 2 {
        return;
    }
    for win in pts.windows(2) {
        draw_dashed_line(painter, win[0], win[1], dash_len, gap_len, stroke);
    }
    if closed && let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
        draw_dashed_line(painter, last, first, dash_len, gap_len, stroke);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_leader_callout(
    painter: &egui::Painter,
    anchor: Pos2,
    elbow: Pos2,
    text_end: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    text_col: Color32,
    line_col: Color32,
) {
    painter.circle_filled(anchor, 2.0, line_col);
    painter.add(Shape::line(
        vec![anchor, elbow, text_end],
        stroke(1.0, line_col),
    ));
    let pad = match align {
        Align2::LEFT_CENTER | Align2::LEFT_TOP | Align2::LEFT_BOTTOM => 3.0,
        Align2::RIGHT_CENTER | Align2::RIGHT_TOP | Align2::RIGHT_BOTTOM => -3.0,
        _ => 0.0,
    };
    painter.text(
        Pos2::new(text_end.x + pad, text_end.y),
        align,
        text,
        font,
        text_col,
    );
}

fn draw_dimension_line(
    painter: &egui::Painter,
    from: Pos2,
    to: Pos2,
    tick_dir: Vec2,
    stroke: Stroke,
) {
    let tick_half = tick_dir * 4.5;
    painter.line_segment([from - tick_half, from + tick_half], stroke);
    painter.line_segment([to - tick_half, to + tick_half], stroke);
    painter.line_segment([from, to], stroke);
    let delta = to - from;
    if delta.length() > 14.0 {
        draw_arrow_head(painter, to, delta, 4.0, stroke.color);
        draw_arrow_head(painter, from, -delta, 4.0, stroke.color);
    }
}

fn allocate_canvas(ui: &mut Ui, size: Vec2) -> (Rect, Response) {
    let safe = vec2(non_neg(size.x).max(60.0), non_neg(size.y).max(60.0));
    ui.allocate_exact_size(safe, Sense::hover())
}

// ---------------------------------------------------------------------------
// 1. Airframe & Motor Order Diagram
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameDiagramState {
    pub frame_class: i32,
    pub frame_type: i32,
    pub highlight_motor: Option<u8>,
    pub highlight_frame: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotorSpec {
    /// Normalized position; `+x` is right, `-y` is the nose (forward).
    pub x: f32,
    pub y: f32,
    /// ArduPilot motor number (servo function MotorN), as printed on the frame diagram.
    pub num: u8,
    pub is_ccw: bool,
    /// 0 = single, 1 = upper of a coaxial pair, -1 = lower of a coaxial pair.
    pub coaxial_layer: i8,
    /// ArduPilot motor-test sequence (1 = first motor clockwise from the nose).
    /// `MAV_CMD_DO_MOTOR_TEST` param1 addresses motors by this number, not by `num`.
    pub test_seq: u8,
}

// Motor layout tables adapted from ArduPilot `libraries/AP_Motors/AP_MotorsMatrix.cpp`
// (Copter-4.5, GPL-3.0-or-later). Each entry is listed in motor-number order (index 0 =
// Motor 1) exactly as ArduPilot defines it: (position, spins CCW, test order).
// `A(deg)` is an arm angle clockwise from the nose; `R(roll, pitch)` is a raw factor pair
// (`roll = -sin(angle)`, `pitch = cos(angle)`).
#[derive(Clone, Copy)]
enum P {
    A(f32),
    R(f32, f32),
}
use P::{A, R};

const CCW: bool = true;
const CW: bool = false;

type Def = (P, bool, u8);

const QUAD_PLUS: &[Def] = &[
    (A(90.0), CCW, 2),
    (A(-90.0), CCW, 4),
    (A(0.0), CW, 1),
    (A(180.0), CW, 3),
];
const QUAD_X: &[Def] = &[
    (A(45.0), CCW, 1),
    (A(-135.0), CCW, 3),
    (A(-45.0), CW, 4),
    (A(135.0), CW, 2),
];
// Quad V: same arm angles as X; the yaw factors (0.7981 / 1.0) keep their sign = spin dir.
const QUAD_V: &[Def] = QUAD_X;
const QUAD_H: &[Def] = &[
    (A(45.0), CW, 1),
    (A(-135.0), CW, 3),
    (A(-45.0), CCW, 4),
    (A(135.0), CCW, 2),
];
const QUAD_PLUSREV: &[Def] = &[
    (A(90.0), CW, 2),
    (A(-90.0), CW, 4),
    (A(0.0), CCW, 1),
    (A(180.0), CCW, 3),
];
const QUAD_BF_X: &[Def] = &[
    (A(135.0), CW, 2),
    (A(45.0), CCW, 1),
    (A(-135.0), CCW, 3),
    (A(-45.0), CW, 4),
];
const QUAD_BF_X_REV: &[Def] = &[
    (A(135.0), CCW, 2),
    (A(45.0), CW, 1),
    (A(-135.0), CW, 3),
    (A(-45.0), CCW, 4),
];
const QUAD_DJI_X: &[Def] = &[
    (A(45.0), CCW, 1),
    (A(-45.0), CW, 4),
    (A(-135.0), CCW, 3),
    (A(135.0), CW, 2),
];
const QUAD_CW_X: &[Def] = &[
    (A(45.0), CCW, 1),
    (A(135.0), CW, 2),
    (A(-135.0), CCW, 3),
    (A(-45.0), CW, 4),
];
const QUAD_Y4: &[Def] = &[
    (R(-1.0, 1.0), CCW, 1),
    (R(0.0, -1.0), CW, 2),
    (R(0.0, -1.0), CCW, 3),
    (R(1.0, 1.0), CW, 4),
];

const HEXA_PLUS: &[Def] = &[
    (A(0.0), CW, 1),
    (A(180.0), CCW, 4),
    (A(-120.0), CW, 5),
    (A(60.0), CCW, 2),
    (A(-60.0), CCW, 6),
    (A(120.0), CW, 3),
];
const HEXA_X: &[Def] = &[
    (A(90.0), CW, 2),
    (A(-90.0), CCW, 5),
    (A(-30.0), CW, 6),
    (A(150.0), CCW, 3),
    (A(30.0), CCW, 1),
    (A(-150.0), CW, 4),
];
const HEXA_H: &[Def] = &[
    (R(-1.0, 0.0), CW, 2),
    (R(1.0, 0.0), CCW, 5),
    (R(1.0, 1.0), CW, 6),
    (R(-1.0, -1.0), CCW, 3),
    (R(-1.0, 1.0), CCW, 1),
    (R(1.0, -1.0), CW, 4),
];
const HEXA_DJI_X: &[Def] = &[
    (A(30.0), CCW, 1),
    (A(-30.0), CW, 6),
    (A(-90.0), CCW, 5),
    (A(-150.0), CW, 4),
    (A(150.0), CCW, 3),
    (A(90.0), CW, 2),
];
const HEXA_CW_X: &[Def] = &[
    (A(30.0), CCW, 1),
    (A(90.0), CW, 2),
    (A(150.0), CCW, 3),
    (A(-150.0), CW, 4),
    (A(-90.0), CCW, 5),
    (A(-30.0), CW, 6),
];

const OCTA_PLUS: &[Def] = &[
    (A(0.0), CW, 1),
    (A(180.0), CW, 5),
    (A(45.0), CCW, 2),
    (A(135.0), CCW, 4),
    (A(-45.0), CCW, 8),
    (A(-135.0), CCW, 6),
    (A(-90.0), CW, 7),
    (A(90.0), CW, 3),
];
const OCTA_X: &[Def] = &[
    (A(22.5), CW, 1),
    (A(-157.5), CW, 5),
    (A(67.5), CCW, 2),
    (A(157.5), CCW, 4),
    (A(-22.5), CCW, 8),
    (A(-112.5), CCW, 6),
    (A(-67.5), CW, 7),
    (A(112.5), CW, 3),
];
const OCTA_V: &[Def] = &[
    (R(0.83, 0.34), CW, 7),
    (R(-0.67, -0.32), CW, 3),
    (R(0.67, -0.32), CCW, 6),
    (R(-0.50, -1.00), CCW, 4),
    (R(1.00, 1.00), CCW, 8),
    (R(-0.83, 0.34), CCW, 2),
    (R(-1.00, 1.00), CW, 1),
    (R(0.50, -1.00), CW, 5),
];
const OCTA_H: &[Def] = &[
    (R(-1.0, 1.0), CW, 1),
    (R(1.0, -1.0), CW, 5),
    (R(-1.0, 0.333), CCW, 2),
    (R(-1.0, -1.0), CCW, 4),
    (R(1.0, 1.0), CCW, 8),
    (R(1.0, -0.333), CCW, 6),
    (R(1.0, 0.333), CW, 7),
    (R(-1.0, -0.333), CW, 3),
];
const OCTA_I: &[Def] = &[
    (R(0.333, -1.0), CW, 5),
    (R(-0.333, 1.0), CW, 1),
    (R(1.0, -1.0), CCW, 6),
    (R(0.333, 1.0), CCW, 8),
    (R(-0.333, -1.0), CCW, 4),
    (R(-1.0, 1.0), CCW, 2),
    (R(-1.0, -1.0), CW, 3),
    (R(1.0, 1.0), CW, 7),
];
const OCTA_DJI_X: &[Def] = &[
    (A(22.5), CCW, 1),
    (A(-22.5), CW, 8),
    (A(-67.5), CCW, 7),
    (A(-112.5), CW, 6),
    (A(-157.5), CCW, 5),
    (A(157.5), CW, 4),
    (A(112.5), CCW, 3),
    (A(67.5), CW, 2),
];
const OCTA_CW_X: &[Def] = &[
    (A(22.5), CCW, 1),
    (A(67.5), CW, 2),
    (A(112.5), CCW, 3),
    (A(157.5), CW, 4),
    (A(-157.5), CCW, 5),
    (A(-112.5), CW, 6),
    (A(-67.5), CCW, 7),
    (A(-22.5), CW, 8),
];

const OCTAQUAD_PLUS: &[Def] = &[
    (A(0.0), CCW, 1),
    (A(-90.0), CW, 7),
    (A(180.0), CCW, 5),
    (A(90.0), CW, 3),
    (A(-90.0), CCW, 8),
    (A(0.0), CW, 2),
    (A(90.0), CCW, 4),
    (A(180.0), CW, 6),
];
const OCTAQUAD_X: &[Def] = &[
    (A(45.0), CCW, 1),
    (A(-45.0), CW, 7),
    (A(-135.0), CCW, 5),
    (A(135.0), CW, 3),
    (A(-45.0), CCW, 8),
    (A(45.0), CW, 2),
    (A(135.0), CCW, 4),
    (A(-135.0), CW, 6),
];
// OctaQuad V: X arm angles; yaw-factor signs give the spin direction.
const OCTAQUAD_V: &[Def] = OCTAQUAD_X;
const OCTAQUAD_H: &[Def] = &[
    (A(45.0), CW, 1),
    (A(-45.0), CCW, 7),
    (A(-135.0), CW, 5),
    (A(135.0), CCW, 3),
    (A(-45.0), CW, 8),
    (A(45.0), CCW, 2),
    (A(135.0), CW, 4),
    (A(-135.0), CCW, 6),
];
const OCTAQUAD_CW_X: &[Def] = &[
    (A(45.0), CCW, 1),
    (A(45.0), CW, 2),
    (A(135.0), CW, 3),
    (A(135.0), CCW, 4),
    (A(-135.0), CCW, 5),
    (A(-135.0), CW, 6),
    (A(-45.0), CW, 7),
    (A(-45.0), CCW, 8),
];
const OCTAQUAD_BF_X: &[Def] = &[
    (A(135.0), CW, 3),
    (A(45.0), CCW, 1),
    (A(-135.0), CCW, 5),
    (A(-45.0), CW, 7),
    (A(135.0), CCW, 4),
    (A(45.0), CW, 2),
    (A(-135.0), CW, 6),
    (A(-45.0), CCW, 8),
];
const OCTAQUAD_BF_X_REV: &[Def] = &[
    (A(135.0), CCW, 3),
    (A(45.0), CW, 1),
    (A(-135.0), CW, 5),
    (A(-45.0), CCW, 7),
    (A(135.0), CW, 4),
    (A(45.0), CCW, 2),
    (A(-135.0), CCW, 6),
    (A(-45.0), CW, 8),
];

const Y6_DEFAULT: &[Def] = &[
    (R(-1.0, 0.666), CCW, 2),
    (R(1.0, 0.666), CW, 5),
    (R(1.0, 0.666), CCW, 6),
    (R(0.0, -1.333), CW, 4),
    (R(-1.0, 0.666), CW, 1),
    (R(0.0, -1.333), CCW, 3),
];
const Y6_B: &[Def] = &[
    (R(-1.0, 0.5), CW, 1),
    (R(-1.0, 0.5), CCW, 2),
    (R(0.0, -1.0), CW, 3),
    (R(0.0, -1.0), CCW, 4),
    (R(1.0, 0.5), CW, 5),
    (R(1.0, 0.5), CCW, 6),
];
const Y6_F: &[Def] = &[
    (R(0.0, -1.0), CCW, 3),
    (R(-1.0, 0.5), CCW, 1),
    (R(1.0, 0.5), CCW, 5),
    (R(0.0, -1.0), CW, 4),
    (R(-1.0, 0.5), CW, 2),
    (R(1.0, 0.5), CW, 6),
];

const DODECA_PLUS: &[Def] = &[
    (A(0.0), CCW, 1),
    (A(0.0), CW, 2),
    (A(60.0), CW, 3),
    (A(60.0), CCW, 4),
    (A(120.0), CCW, 5),
    (A(120.0), CW, 6),
    (A(180.0), CW, 7),
    (A(180.0), CCW, 8),
    (A(-120.0), CCW, 9),
    (A(-120.0), CW, 10),
    (A(-60.0), CW, 11),
    (A(-60.0), CCW, 12),
];
const DODECA_X: &[Def] = &[
    (A(30.0), CCW, 1),
    (A(30.0), CW, 2),
    (A(90.0), CW, 3),
    (A(90.0), CCW, 4),
    (A(150.0), CCW, 5),
    (A(150.0), CW, 6),
    (A(-150.0), CW, 7),
    (A(-150.0), CCW, 8),
    (A(-90.0), CCW, 9),
    (A(-90.0), CW, 10),
    (A(-30.0), CW, 11),
    (A(-30.0), CCW, 12),
];

const DECA_PLUS: &[Def] = &[
    (A(0.0), CCW, 1),
    (A(36.0), CW, 2),
    (A(72.0), CCW, 3),
    (A(108.0), CW, 4),
    (A(144.0), CCW, 5),
    (A(180.0), CW, 6),
    (A(-144.0), CCW, 7),
    (A(-108.0), CW, 8),
    (A(-72.0), CCW, 9),
    (A(-36.0), CW, 10),
];
const DECA_X: &[Def] = &[
    (A(18.0), CCW, 1),
    (A(54.0), CW, 2),
    (A(90.0), CCW, 3),
    (A(126.0), CW, 4),
    (A(162.0), CCW, 5),
    (A(-162.0), CW, 6),
    (A(-126.0), CCW, 7),
    (A(-90.0), CW, 8),
    (A(-54.0), CCW, 9),
    (A(-18.0), CW, 10),
];

/// ArduPilot frame definition for `FRAME_CLASS` / `FRAME_TYPE`, with a display name.
/// Returns `None` for frames ArduCopter does not build as a motor matrix (heli, tri,
/// single, coax, scripting...) or class/type pairs ArduPilot itself rejects.
fn frame_def(frame_class: i32, frame_type: i32) -> Option<(&'static str, &'static [Def])> {
    Some(match (frame_class, frame_type) {
        (1, 0) => ("Quad +", QUAD_PLUS),
        (1, 1) => ("Quad X", QUAD_X),
        (1, 2) => ("Quad V", QUAD_V),
        (1, 3) => ("Quad H", QUAD_H),
        (1, 6) => ("Quad + (rev)", QUAD_PLUSREV),
        (1, 12) => ("Quad X (BF)", QUAD_BF_X),
        (1, 13) => ("Quad X (DJI)", QUAD_DJI_X),
        (1, 14) => ("Quad X (CW)", QUAD_CW_X),
        (1, 18) => ("Quad X (BF rev)", QUAD_BF_X_REV),
        (1, 19) => ("Quad Y4", QUAD_Y4),
        (2, 0) => ("Hexa +", HEXA_PLUS),
        (2, 1) => ("Hexa X", HEXA_X),
        (2, 3) => ("Hexa H", HEXA_H),
        (2, 13) => ("Hexa X (DJI)", HEXA_DJI_X),
        (2, 14) => ("Hexa X (CW)", HEXA_CW_X),
        (3, 0) => ("Octa +", OCTA_PLUS),
        (3, 1) => ("Octa X", OCTA_X),
        (3, 2) => ("Octa V", OCTA_V),
        (3, 3) => ("Octa H", OCTA_H),
        (3, 13) => ("Octa X (DJI)", OCTA_DJI_X),
        (3, 14) => ("Octa X (CW)", OCTA_CW_X),
        (3, 15) => ("Octa I", OCTA_I),
        (4, 0) => ("OctaQuad +", OCTAQUAD_PLUS),
        (4, 1) => ("OctaQuad X", OCTAQUAD_X),
        (4, 2) => ("OctaQuad V", OCTAQUAD_V),
        (4, 3) => ("OctaQuad H", OCTAQUAD_H),
        (4, 12) => ("OctaQuad X (BF)", OCTAQUAD_BF_X),
        (4, 14) => ("OctaQuad X (CW)", OCTAQUAD_CW_X),
        (4, 18) => ("OctaQuad X (BF rev)", OCTAQUAD_BF_X_REV),
        (5, 10) => ("Y6B", Y6_B),
        (5, 11) => ("Y6F", Y6_F),
        (5, _) => ("Y6", Y6_DEFAULT),
        (12, 0) => ("DodecaHexa +", DODECA_PLUS),
        (12, 1) => ("DodecaHexa X", DODECA_X),
        (14, 0) => ("Deca +", DECA_PLUS),
        (14, 1) | (14, 14) => ("Deca X", DECA_X),
        _ => return None,
    })
}

/// Returns ArduPilot motor positions, spin directions and test order for the given
/// `FRAME_CLASS` / `FRAME_TYPE`. Coordinates are normalized so the farthest motor sits on
/// the unit circle, with `-y` pointing forward (nose). Empty for unsupported frames.
pub fn frame_motors(frame_class: i32, frame_type: i32) -> Vec<MotorSpec> {
    let Some((_, defs)) = frame_def(frame_class, frame_type) else {
        return Vec::new();
    };
    let raw: Vec<(f32, f32)> = defs
        .iter()
        .map(|(p, _, _)| match *p {
            A(deg) => {
                let r = deg.to_radians();
                (r.sin(), -r.cos())
            }
            R(roll, pitch) => (-roll, -pitch),
        })
        .collect();
    let max_r = raw
        .iter()
        .map(|(x, y)| (x * x + y * y).sqrt())
        .fold(0.0_f32, f32::max);
    let scale = if max_r > f32::EPSILON {
        1.0 / max_r
    } else {
        1.0
    };

    let mut out: Vec<MotorSpec> = defs
        .iter()
        .zip(raw.iter())
        .enumerate()
        .map(|(i, ((_, is_ccw, seq), (x, y)))| MotorSpec {
            x: x * scale,
            y: y * scale,
            num: (i + 1) as u8,
            is_ccw: *is_ccw,
            coaxial_layer: 0,
            test_seq: *seq,
        })
        .collect();

    // Coaxial pairs share a position: the lower motor number is drawn as the upper rotor.
    let n = out.len();
    for i in 0..n {
        for j in (i + 1)..n {
            let dx = out[i].x - out[j].x;
            let dy = out[i].y - out[j].y;
            if dx * dx + dy * dy < 1e-4 {
                out[i].coaxial_layer = 1;
                out[j].coaxial_layer = -1;
            }
        }
    }
    // Draw lower rotors first so upper rotors render on top.
    out.sort_by_key(|m| (m.coaxial_layer != -1, m.num));
    out
}

/// Short display name of an ArduPilot frame, or `None` if it has no motor-matrix diagram.
pub fn frame_name(frame_class: i32, frame_type: i32) -> Option<&'static str> {
    frame_def(frame_class, frame_type).map(|(name, _)| name)
}

pub fn frame_short_label(frame_class: i32, frame_type: i32) -> &'static str {
    frame_name(frame_class, frame_type).unwrap_or("?")
}

/// ArduPilot motor-test sequence number for motor `num` on the given frame.
pub fn motor_test_seq(frame_class: i32, frame_type: i32, num: u8) -> Option<u8> {
    frame_def(frame_class, frame_type)
        .and_then(|(_, defs)| defs.get(usize::from(num).checked_sub(1)?))
        .map(|(_, _, seq)| *seq)
}

/// Inverse of [`motor_test_seq`]: motor number for a test sequence number.
pub fn motor_num_for_test_seq(frame_class: i32, frame_type: i32, seq: u8) -> Option<u8> {
    frame_def(frame_class, frame_type).and_then(|(_, defs)| {
        defs.iter()
            .position(|(_, _, s)| *s == seq)
            .map(|i| (i + 1) as u8)
    })
}

/// Top-down airframe diagram showing arms, prop discs, numbered ArduPilot motors,
/// outward CW/CCW rotation captions, and a nose notch arrow above the hub.
pub fn draw_frame_diagram(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    state: &FrameDiagramState,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let center = Pos2::new(rect.center().x, rect.center().y + 8.0);
    let min_dim = rect.width().min(rect.height() - 32.0).max(60.0);
    let arm_r = min_dim * 0.30;
    let motors = frame_motors(state.frame_class, state.frame_type);
    if motors.is_empty() {
        // Never draw a guessed layout: a wrong diagram leads to wrong motor wiring.
        painter.text(
            center,
            Align2::CENTER_CENTER,
            i18n::t(Key::SetupIllNoDiagram),
            FontId::new(12.0, theme::semibold()),
            colors.fg_muted,
        );
        painter.text(
            Pos2::new(center.x, center.y + 18.0),
            Align2::CENTER_CENTER,
            format!(
                "FRAME_CLASS {} · FRAME_TYPE {}",
                state.frame_class, state.frame_type
            ),
            FontId::new(11.0, theme::mono()),
            colors.fg_muted,
        );
        return response;
    }

    let is_octo = motors.iter().filter(|m| m.coaxial_layer != -1).count() >= 8;
    let motor_r = if is_octo { 9.5 } else { 11.0 };
    let prop_r = (arm_r * 0.37).clamp(motor_r + 3.5, 22.0);
    let frame_col = colors.fg_muted;

    // Faint outer geometric reference circle
    painter.circle_stroke(
        center,
        arm_r + prop_r + 2.0,
        stroke(0.75, colors.border.gamma_multiply(0.75)),
    );

    // Draw arms first (hairline construction; selected motor arm emphasized in accent)
    if state.frame_class == 1 && state.frame_type == 3 {
        let rail_x = std::f32::consts::FRAC_1_SQRT_2 * arm_r;
        let rail_y = std::f32::consts::FRAC_1_SQRT_2 * arm_r;
        painter.line_segment(
            [
                Pos2::new(center.x - rail_x, center.y),
                Pos2::new(center.x + rail_x, center.y),
            ],
            stroke(1.5, frame_col),
        );
        painter.line_segment(
            [
                Pos2::new(center.x - rail_x, center.y - rail_y),
                Pos2::new(center.x - rail_x, center.y + rail_y),
            ],
            stroke(1.5, frame_col),
        );
        painter.line_segment(
            [
                Pos2::new(center.x + rail_x, center.y - rail_y),
                Pos2::new(center.x + rail_x, center.y + rail_y),
            ],
            stroke(1.5, frame_col),
        );
    } else {
        for m in &motors {
            if m.coaxial_layer == -1 {
                continue;
            }
            let pos = Pos2::new(center.x + m.x * arm_r, center.y + m.y * arm_r);
            let is_hl = state.highlight_motor == Some(m.num);
            let arm_col = if is_hl { colors.accent } else { frame_col };
            painter.line_segment([center, pos], stroke(1.5, arm_col));
        }
    }

    // Center hub plate (clean hairline engineering rectangle)
    let hub_col = if state.highlight_frame {
        colors.accent
    } else {
        frame_col
    };
    let hub_rect = Rect::from_center_size(center, vec2(22.0, 26.0));
    painter.rect(
        hub_rect,
        CornerRadius::same(6),
        colors.surface,
        stroke(1.25, hub_col),
        egui::StrokeKind::Inside,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - 4.0, center.y),
            Pos2::new(center.x + 4.0, center.y),
        ],
        stroke(1.0, colors.border),
    );
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - 4.0),
            Pos2::new(center.x, center.y + 4.0),
        ],
        stroke(1.0, colors.border),
    );

    // Nose "Ön / Front" label sitting directly above the hub inside a small notch arrow,
    // positioned outside the prop-disc envelope so it never overlaps any arm or motor.
    let front_label = i18n::t(Key::SetupIllFront);
    let front_font = FontId::new(9.5, theme::semibold());
    let front_galley =
        painter.layout_no_wrap(front_label.to_string(), front_font.clone(), colors.fg);
    let notch_w = (front_galley.size().x + 12.0).max(28.0);
    let notch_body_h = 13.0_f32;
    let notch_tip_h = 5.0_f32;
    let notch_bottom =
        (center.y - arm_r - prop_r - 3.0).max(rect.min.y + notch_body_h + notch_tip_h + 2.0);
    let notch_top = notch_bottom - notch_body_h - notch_tip_h;
    let notch_shoulder = notch_top + notch_tip_h;
    let notch_col = if state.highlight_frame {
        colors.accent
    } else {
        colors.fg_muted
    };
    let notch_pts = vec![
        Pos2::new(center.x, notch_top),
        Pos2::new(center.x + notch_w * 0.5, notch_shoulder),
        Pos2::new(center.x + notch_w * 0.5, notch_bottom),
        Pos2::new(center.x - notch_w * 0.5, notch_bottom),
        Pos2::new(center.x - notch_w * 0.5, notch_shoulder),
    ];
    painter.add(Shape::convex_polygon(
        notch_pts,
        colors.surface,
        stroke(1.25, notch_col),
    ));
    painter.text(
        Pos2::new(center.x, (notch_shoulder + notch_bottom) * 0.5),
        Align2::CENTER_CENTER,
        front_label,
        front_font,
        notch_col,
    );

    // Draw motors, prop discs, and outward CW/CCW rotation indicators
    for m in &motors {
        let coaxial_shift = match m.coaxial_layer {
            1 => vec2(-5.5, -5.5),
            -1 => vec2(6.5, 6.5),
            _ => Vec2::ZERO,
        };
        let base_pos = Pos2::new(center.x + m.x * arm_r, center.y + m.y * arm_r);
        let pos = base_pos + coaxial_shift;
        let is_selected = state.highlight_motor == Some(m.num);

        // Translucent prop disc
        let disc_r = if m.coaxial_layer == -1 {
            prop_r * 0.88
        } else {
            prop_r
        };
        let disc_fill = if is_selected {
            colors.accent.gamma_multiply(0.08)
        } else {
            colors.fg_muted.gamma_multiply(0.05)
        };
        let disc_stroke = if is_selected {
            colors.accent.gamma_multiply(0.45)
        } else {
            colors.fg_muted.gamma_multiply(0.28)
        };
        painter.circle_filled(pos, disc_r, disc_fill);
        painter.circle_stroke(pos, disc_r, stroke(0.75, disc_stroke));

        // Motor circle: selected = filled accent + accent_fg; others = surface + hairline fg_muted
        if is_selected {
            painter.circle_filled(pos, motor_r, colors.accent);
        } else {
            painter.circle_filled(pos, motor_r, colors.surface);
            painter.circle_stroke(pos, motor_r, stroke(1.25, colors.fg_muted));
        }

        let num_col = if is_selected {
            colors.accent_fg
        } else {
            colors.fg
        };
        painter.text(
            pos,
            Align2::CENTER_CENTER,
            format!("{}", m.num),
            FontId::new(10.5, theme::mono()),
            num_col,
        );

        // Outward curved rotation arrow + tiny CW/CCW caption
        let raw_dir = vec2(m.x, m.y);
        let dir = if raw_dir.length_sq() > 1e-4 {
            raw_dir.normalized()
        } else {
            vec2(0.0, -1.0)
        };
        let perp = vec2(-dir.y, dir.x);
        let out_angle = dir.y.atan2(dir.x);

        let arc_r = motor_r + 3.5;
        let half_span = 0.92_f32;
        // Screen coords (+x right, +y down): increasing angle is CW, decreasing angle is CCW.
        let (a_start, a_end) = if m.is_ccw {
            (out_angle + half_span, out_angle - half_span)
        } else {
            (out_angle - half_span, out_angle + half_span)
        };
        let arrow_col = if is_selected {
            colors.accent
        } else {
            colors.fg_muted
        };
        draw_arc(
            &painter,
            pos,
            arc_r,
            a_start,
            a_end,
            12,
            stroke(1.25, arrow_col),
        );
        let tip = Pos2::new(pos.x + a_end.cos() * arc_r, pos.y + a_end.sin() * arc_r);
        let tangent = if m.is_ccw {
            vec2(a_end.sin(), -a_end.cos())
        } else {
            vec2(-a_end.sin(), a_end.cos())
        };
        draw_arrow_head(&painter, tip, tangent, 3.8, arrow_col);

        let dir_txt = if m.is_ccw { "CCW" } else { "CW" };
        let raw_cap_pos = match m.coaxial_layer {
            1 => base_pos + dir * (motor_r + 13.0) - perp * 13.0,
            -1 => base_pos + dir * (motor_r + 13.0) + perp * 13.0,
            _ => {
                // Keep 12 o'clock motor caption clear of the nose notch arrow.
                if m.x.abs() < 0.25 && m.y < -0.5 {
                    pos + dir * (motor_r + 10.5) + vec2(22.0, 2.0)
                } else {
                    // Push the caption out by its own half extent along the arm so a
                    // sideways "CCW" never touches the rotation arc.
                    pos + dir * (motor_r + 9.0 + 10.0 * dir.x.abs() + 4.0 * dir.y.abs())
                }
            }
        };
        let cap_pos = Pos2::new(
            raw_cap_pos.x.clamp(rect.min.x + 14.0, rect.max.x - 14.0),
            raw_cap_pos.y.clamp(rect.min.y + 8.0, rect.max.y - 8.0),
        );
        painter.text(
            cap_pos,
            Align2::CENTER_CENTER,
            dir_txt,
            FontId::new(8.5, theme::mono()),
            arrow_col,
        );
    }

    // Top-left frame label
    painter.text(
        Pos2::new(rect.min.x + 6.0, rect.min.y + 4.0),
        Align2::LEFT_TOP,
        frame_short_label(state.frame_class, state.frame_type),
        FontId::new(11.5, theme::semibold()),
        colors.fg_muted,
    );

    response
}

// ---------------------------------------------------------------------------
// 2. Accel 6-Pose Illustrations
// ---------------------------------------------------------------------------

pub fn accel_pose_info(pose: u32) -> (&'static str, &'static str) {
    match pose {
        1 => (
            i18n::t(Key::SetupIllPoseLevelTitle),
            i18n::t(Key::SetupIllPoseLevelHint),
        ),
        2 => (
            i18n::t(Key::SetupIllPoseLeftTitle),
            i18n::t(Key::SetupIllPoseLeftHint),
        ),
        3 => (
            i18n::t(Key::SetupIllPoseRightTitle),
            i18n::t(Key::SetupIllPoseRightHint),
        ),
        4 => (
            i18n::t(Key::SetupIllPoseNoseDownTitle),
            i18n::t(Key::SetupIllPoseNoseDownHint),
        ),
        5 => (
            i18n::t(Key::SetupIllPoseNoseUpTitle),
            i18n::t(Key::SetupIllPoseNoseUpHint),
        ),
        6 => (
            i18n::t(Key::SetupIllPoseBackTitle),
            i18n::t(Key::SetupIllPoseBackHint),
        ),
        _ => (i18n::t(Key::SetupIllPoseFallbackTitle), ""),
    }
}

fn draw_drone_pose_glyph(
    painter: &egui::Painter,
    rect: Rect,
    pose: u32,
    stroke_col: Color32,
    nose_col: Color32,
    ground_col: Color32,
    surface_col: Color32,
) {
    let c = rect.center();
    let s = (rect.width().min(rect.height()) * 0.34).max(9.0);
    let sw = if s > 18.0 { 1.35 } else { 1.15 };

    // Ground reference line near bottom
    let ground_y = rect.max.y - 3.0;
    painter.line_segment(
        [
            Pos2::new(rect.min.x + 6.0, ground_y),
            Pos2::new(rect.max.x - 6.0, ground_y),
        ],
        stroke(1.0, ground_col),
    );

    let draw_fuselage = |center_pt: Pos2, sz: Vec2| {
        painter.rect(
            Rect::from_center_size(center_pt, sz),
            CornerRadius::same(2),
            surface_col,
            stroke(sw, stroke_col),
            egui::StrokeKind::Inside,
        );
    };

    match pose {
        // 1: Level (side view resting on skids)
        1 => {
            let cy = c.y - 1.0;
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.48, cy + s * 0.44),
                    Pos2::new(c.x + s * 0.48, cy + s * 0.44),
                ],
                stroke(sw, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.28, cy + s * 0.12),
                    Pos2::new(c.x - s * 0.36, cy + s * 0.44),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.28, cy + s * 0.12),
                    Pos2::new(c.x + s * 0.36, cy + s * 0.44),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [Pos2::new(c.x - s, cy), Pos2::new(c.x + s, cy)],
                stroke(sw, stroke_col),
            );
            for rx in [-s, s] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + rx - s * 0.28, cy - s * 0.20),
                        Pos2::new(c.x + rx + s * 0.28, cy - s * 0.20),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [Pos2::new(c.x + rx, cy), Pos2::new(c.x + rx, cy - s * 0.20)],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            draw_fuselage(Pos2::new(c.x, cy), vec2(s * 0.66, s * 0.24));
            draw_arrow_head(
                painter,
                Pos2::new(c.x + s * 0.56, cy),
                vec2(1.0, 0.0),
                4.0,
                nose_col,
            );
        }
        // 2: Left side (rolled 90 deg onto left arms)
        2 => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - s * 0.88),
                    Pos2::new(c.x, c.y + s * 0.88),
                ],
                stroke(sw, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.12, c.y - s * 0.28),
                    Pos2::new(c.x + s * 0.44, c.y - s * 0.36),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.12, c.y + s * 0.28),
                    Pos2::new(c.x + s * 0.44, c.y + s * 0.36),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.44, c.y - s * 0.44),
                    Pos2::new(c.x + s * 0.44, c.y + s * 0.44),
                ],
                stroke(sw, stroke_col),
            );
            for ry in [-s * 0.86, s * 0.86] {
                painter.line_segment(
                    [
                        Pos2::new(c.x - s * 0.20, c.y + ry - s * 0.22),
                        Pos2::new(c.x - s * 0.20, c.y + ry + s * 0.22),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x, c.y + ry),
                        Pos2::new(c.x - s * 0.20, c.y + ry),
                    ],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            draw_fuselage(c, vec2(s * 0.24, s * 0.62));
            draw_arrow_head(
                painter,
                Pos2::new(c.x - s * 0.48, c.y),
                vec2(-1.0, 0.0),
                4.0,
                nose_col,
            );
        }
        // 3: Right side (rolled 90 deg onto right arms)
        3 => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - s * 0.88),
                    Pos2::new(c.x, c.y + s * 0.88),
                ],
                stroke(sw, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.12, c.y - s * 0.28),
                    Pos2::new(c.x - s * 0.44, c.y - s * 0.36),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.12, c.y + s * 0.28),
                    Pos2::new(c.x - s * 0.44, c.y + s * 0.36),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.44, c.y - s * 0.44),
                    Pos2::new(c.x - s * 0.44, c.y + s * 0.44),
                ],
                stroke(sw, stroke_col),
            );
            for ry in [-s * 0.86, s * 0.86] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + s * 0.20, c.y + ry - s * 0.22),
                        Pos2::new(c.x + s * 0.20, c.y + ry + s * 0.22),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x, c.y + ry),
                        Pos2::new(c.x + s * 0.20, c.y + ry),
                    ],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            draw_fuselage(c, vec2(s * 0.24, s * 0.62));
            draw_arrow_head(
                painter,
                Pos2::new(c.x + s * 0.48, c.y),
                vec2(1.0, 0.0),
                4.0,
                nose_col,
            );
        }
        // 4: Nose down
        4 => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - s * 0.82),
                    Pos2::new(c.x, c.y + s * 0.65),
                ],
                stroke(sw, stroke_col),
            );
            for ry in [-s * 0.76, s * 0.56] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + s * 0.20, c.y + ry - s * 0.20),
                        Pos2::new(c.x + s * 0.20, c.y + ry + s * 0.20),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x, c.y + ry),
                        Pos2::new(c.x + s * 0.20, c.y + ry),
                    ],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            draw_fuselage(Pos2::new(c.x, c.y - s * 0.08), vec2(s * 0.24, s * 0.56));
            draw_vector_arrow(
                painter,
                Pos2::new(c.x - s * 0.42, c.y - s * 0.42),
                Pos2::new(c.x - s * 0.42, c.y + s * 0.52),
                stroke(sw, nose_col),
                4.2,
            );
        }
        // 5: Nose up
        5 => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - s * 0.65),
                    Pos2::new(c.x, c.y + s * 0.82),
                ],
                stroke(sw, stroke_col),
            );
            for ry in [-s * 0.56, s * 0.76] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + s * 0.20, c.y + ry - s * 0.20),
                        Pos2::new(c.x + s * 0.20, c.y + ry + s * 0.20),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x, c.y + ry),
                        Pos2::new(c.x + s * 0.20, c.y + ry),
                    ],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            draw_fuselage(Pos2::new(c.x, c.y + s * 0.08), vec2(s * 0.24, s * 0.56));
            draw_vector_arrow(
                painter,
                Pos2::new(c.x - s * 0.42, c.y + s * 0.52),
                Pos2::new(c.x - s * 0.42, c.y - s * 0.42),
                stroke(sw, nose_col),
                4.2,
            );
        }
        // 6: On its back (inverted)
        _ => {
            let cy = c.y + 1.0;
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.48, cy - s * 0.44),
                    Pos2::new(c.x + s * 0.48, cy - s * 0.44),
                ],
                stroke(sw, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.28, cy - s * 0.12),
                    Pos2::new(c.x - s * 0.36, cy - s * 0.44),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.28, cy - s * 0.12),
                    Pos2::new(c.x + s * 0.36, cy - s * 0.44),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [Pos2::new(c.x - s, cy), Pos2::new(c.x + s, cy)],
                stroke(sw, stroke_col),
            );
            for rx in [-s, s] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + rx - s * 0.28, cy + s * 0.20),
                        Pos2::new(c.x + rx + s * 0.28, cy + s * 0.20),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [Pos2::new(c.x + rx, cy), Pos2::new(c.x + rx, cy + s * 0.20)],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            draw_fuselage(Pos2::new(c.x, cy), vec2(s * 0.66, s * 0.24));
        }
    }
}

/// Draws one small accel pose tile (hairline side-view vehicle + pose number + done check).
pub fn draw_accel_pose(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    pose: u32,
    active: bool,
    done: bool,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter_at(rect);

    let (fill, border_stroke, stroke_col) = if active {
        (
            colors.accent.gamma_multiply(0.08),
            stroke(1.25, colors.accent),
            colors.accent,
        )
    } else if done {
        (colors.surface, stroke(1.0, colors.ok), colors.ok)
    } else {
        (colors.surface, stroke(1.0, colors.border), colors.fg_muted)
    };

    painter.rect(
        rect,
        CornerRadius::same(6),
        fill,
        border_stroke,
        egui::StrokeKind::Inside,
    );

    painter.text(
        Pos2::new(rect.min.x + 5.0, rect.min.y + 3.0),
        Align2::LEFT_TOP,
        format!("{pose}"),
        FontId::new(9.5, theme::mono()),
        if active {
            colors.accent
        } else if done {
            colors.ok
        } else {
            colors.fg_muted
        },
    );
    if done {
        painter.text(
            Pos2::new(rect.max.x - 5.0, rect.min.y + 3.0),
            Align2::RIGHT_TOP,
            icons::CHECK,
            FontId::proportional(10.0),
            colors.ok,
        );
    }

    let glyph_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 2.0, rect.min.y + 13.0),
        Pos2::new(rect.max.x - 2.0, rect.max.y - 2.0),
    );
    let nose_col = if active { colors.accent } else { stroke_col };
    draw_drone_pose_glyph(
        &painter,
        glyph_rect,
        pose,
        stroke_col,
        nose_col,
        colors.border,
        colors.surface,
    );

    response
}

/// Renders the accel illustration panel: side-view vehicle preview with gravity vector "g"
/// on top + a 3x2 strip of the six calibration poses below.
pub fn draw_accel_poses_overview(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    accel_pos: Option<u32>,
    accel_status: CalibStatus,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let is_running = accel_status == CalibStatus::Running;
    let all_done = accel_status == CalibStatus::Success;
    let active_pose = if is_running {
        accel_pos.unwrap_or(1).clamp(1, 6)
    } else {
        1
    };

    let painter = ui.painter_at(rect);
    let strip_h = (rect.height() * 0.44).clamp(64.0, 86.0);
    let top_h = (rect.height() - strip_h - 6.0).max(52.0);
    let preview_rect = Rect::from_min_size(rect.min, vec2(rect.width(), top_h));
    let (pose_title, pose_hint) = accel_pose_info(active_pose);

    let title_col = if is_running {
        colors.accent
    } else if all_done {
        colors.ok
    } else {
        colors.fg
    };
    let header_txt = if all_done {
        i18n::t(Key::SetupIllCalibDone).to_string()
    } else {
        format!("{active_pose}. {pose_title}")
    };
    painter.text(
        Pos2::new(preview_rect.center().x, preview_rect.min.y + 2.0),
        Align2::CENTER_TOP,
        header_txt,
        FontId::new(12.5, theme::semibold()),
        title_col,
    );
    if !all_done && preview_rect.height() >= 80.0 {
        painter.text(
            Pos2::new(preview_rect.center().x, preview_rect.min.y + 18.0),
            Align2::CENTER_TOP,
            pose_hint,
            FontId::new(11.0, FontFamily::Proportional),
            colors.fg_muted,
        );
    }

    let glyph_top = if !all_done && preview_rect.height() >= 80.0 {
        preview_rect.min.y + 33.0
    } else {
        preview_rect.min.y + 20.0
    };
    let big_glyph_rect = Rect::from_min_max(
        Pos2::new(preview_rect.min.x + 12.0, glyph_top),
        Pos2::new(preview_rect.max.x - 42.0, preview_rect.max.y - 2.0),
    );
    let big_col = if is_running {
        colors.accent
    } else if all_done {
        colors.ok
    } else {
        colors.fg_muted
    };
    draw_drone_pose_glyph(
        &painter,
        big_glyph_rect,
        active_pose,
        big_col,
        if is_running { colors.accent } else { colors.fg },
        colors.border,
        colors.surface,
    );

    // Downward gravity vector "g" on the right side of the preview
    let gx = preview_rect.max.x - 22.0;
    let gy0 = (glyph_top + 6.0).min(preview_rect.max.y - 26.0);
    let gy1 = (preview_rect.max.y - 8.0).max(gy0 + 18.0);
    draw_vector_arrow(
        &painter,
        Pos2::new(gx, gy0),
        Pos2::new(gx, gy1),
        stroke(1.25, colors.fg_muted),
        4.5,
    );
    painter.text(
        Pos2::new(gx + 8.0, (gy0 + gy1) * 0.5),
        Align2::LEFT_CENTER,
        "g",
        FontId::new(11.0, theme::mono()),
        colors.fg_muted,
    );

    // Bottom 3x2 strip of the six poses
    let cols = 3_usize;
    let rows = 2_usize;
    let gap = 4.0_f32;
    let tile_w = ((rect.width() - gap * (cols as f32 - 1.0)) / cols as f32).max(36.0);
    let tile_h = ((strip_h - gap) / rows as f32).max(28.0);
    let strip_y = rect.max.y - (tile_h * 2.0 + gap);

    for pos in 1..=6_u32 {
        let i = (pos - 1) as usize;
        let col = i % cols;
        let row = i / cols;
        let is_active = is_running && accel_pos == Some(pos);
        let is_done = all_done || (is_running && accel_pos.is_some_and(|p| p > pos));
        let tx = rect.min.x + col as f32 * (tile_w + gap);
        let ty = strip_y + row as f32 * (tile_h + gap);
        let tile_rect = Rect::from_min_size(Pos2::new(tx, ty), vec2(tile_w, tile_h));

        ui.scope_builder(egui::UiBuilder::new().max_rect(tile_rect), |ui| {
            draw_accel_pose(ui, tile_rect.size(), colors, pos, is_active, is_done);
        });
    }

    response
}

// ---------------------------------------------------------------------------
// 3. Compass Dance Illustration
// ---------------------------------------------------------------------------

/// Draws the compass calibration diagram: top-view vehicle at centre, three rotation
/// axes as dashed ellipses, and a live progress arc per compass from real vehicle data.
pub fn draw_compass_dance(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    compasses: &[(u8, u8)],
    status: CompassCalUiStatus,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let has_legend = !compasses.is_empty();
    let dial_cx = if has_legend {
        rect.min.x + rect.width() * 0.42
    } else {
        rect.center().x
    };
    let center = Pos2::new(dial_cx, rect.center().y);
    let max_r = (rect.width() * if has_legend { 0.36 } else { 0.42 })
        .min(rect.height() * 0.44)
        .max(28.0);
    let axis_r = max_r * 0.72;

    let is_running = status == CompassCalUiStatus::Running;
    let is_done = matches!(
        status,
        CompassCalUiStatus::Success | CompassCalUiStatus::WaitingAccept
    );
    let is_failed = status == CompassCalUiStatus::Failed;

    let axis_col = if is_done {
        colors.ok
    } else if is_running {
        colors.accent
    } else {
        colors.fg_muted
    };

    // Three rotation axes as dashed ellipses (Yaw horizontal, Roll vertical, Pitch diagonal 45 deg)
    let draw_tilted_dashed_ellipse = |rx: f32, ry: f32, tilt: f32, start_a: f32, span: f32| {
        let steps = 28_usize;
        let mut pts = Vec::with_capacity(steps + 1);
        let (ct, st) = (tilt.cos(), tilt.sin());
        for i in 0..=steps {
            let a = start_a + (i as f32 / steps as f32) * span;
            let lx = a.cos() * rx;
            let ly = a.sin() * ry;
            pts.push(Pos2::new(
                center.x + lx * ct - ly * st,
                center.y + lx * st + ly * ct,
            ));
        }
        draw_dashed_polyline(&painter, &pts, false, 4.0, 3.0, stroke(1.15, axis_col));
        if let (Some(&p_prev), Some(&p_last)) = (pts.get(pts.len().saturating_sub(2)), pts.last()) {
            draw_arrow_head(&painter, p_last, p_last - p_prev, 4.0, axis_col);
        }
    };

    draw_tilted_dashed_ellipse(axis_r * 0.95, axis_r * 0.34, 0.0, -0.15 * PI, 1.82 * PI);
    draw_tilted_dashed_ellipse(axis_r * 0.34, axis_r * 0.95, 0.0, 0.25 * PI, 1.82 * PI);
    draw_tilted_dashed_ellipse(
        axis_r * 0.90,
        axis_r * 0.32,
        -0.25 * PI,
        0.10 * PI,
        1.82 * PI,
    );

    // Center top-view quadrotor silhouette (hairline construction)
    let drone_col = if is_done {
        colors.ok
    } else if is_running {
        colors.fg
    } else {
        colors.fg_muted
    };
    let arm = axis_r * 0.44;
    for (dx, dy) in [(-0.71, -0.71), (0.71, -0.71), (-0.71, 0.71), (0.71, 0.71)] {
        let tip = Pos2::new(center.x + dx * arm, center.y + dy * arm);
        painter.line_segment([center, tip], stroke(1.5, drone_col));
        painter.circle_stroke(tip, 5.5, stroke(1.0, drone_col));
    }
    painter.rect(
        Rect::from_center_size(center, vec2(12.0, 16.0)),
        CornerRadius::same(3),
        colors.surface,
        stroke(1.25, drone_col),
        egui::StrokeKind::Inside,
    );
    draw_arrow_head(
        &painter,
        Pos2::new(center.x, center.y - 12.0),
        vec2(0.0, -1.0),
        4.0,
        if is_running { colors.accent } else { drone_col },
    );

    // Live progress arc per compass (only when real compass data exists)
    for (idx, &(_, pct)) in compasses.iter().take(4).enumerate() {
        let ring_r = axis_r + 6.0 + idx as f32 * 5.5;
        let frac = (pct as f32 / 100.0).clamp(0.0, 1.0);
        painter.circle_stroke(center, ring_r, stroke(2.0, colors.border));
        if frac > 0.0 {
            let ring_col = if is_done || pct >= 100 {
                colors.ok
            } else if is_failed {
                colors.danger
            } else {
                colors.accent
            };
            let start = -PI * 0.5;
            let end = start + frac * 2.0 * PI;
            draw_arc(
                &painter,
                center,
                ring_r,
                start,
                end,
                44,
                stroke(2.5, ring_col),
            );
        }
    }

    // Per-compass mono readout on the right when live data is present; "—" when idle with no data
    if has_legend {
        let rx = rect.max.x - 8.0;
        let count = compasses.len().min(4);
        let row_h = 16.0_f32;
        let start_y = rect.center().y - (count as f32 - 1.0) * row_h * 0.5;
        for (idx, &(id, pct)) in compasses.iter().take(4).enumerate() {
            let ry = start_y + idx as f32 * row_h;
            let col = if is_done || pct >= 100 {
                colors.ok
            } else if is_failed {
                colors.danger
            } else {
                colors.accent
            };
            painter.circle_filled(Pos2::new(rx - 52.0, ry), 3.0, col);
            painter.text(
                Pos2::new(rx, ry),
                Align2::RIGHT_CENTER,
                format!("#{id} {pct:>3}%"),
                FontId::new(11.0, theme::mono()),
                colors.fg,
            );
        }
    } else {
        painter.text(
            Pos2::new(rect.max.x - 8.0, rect.min.y + 6.0),
            Align2::RIGHT_TOP,
            "—",
            FontId::new(11.0, theme::mono()),
            colors.fg_muted,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 4. RC Gimbal Sticks Illustration
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RcSticksState {
    pub live: bool,
    pub throttle: u16,
    pub yaw: u16,
    pub pitch: u16,
    pub roll: u16,
    pub throttle_range: Option<(u16, u16)>,
    pub yaw_range: Option<(u16, u16)>,
    pub pitch_range: Option<(u16, u16)>,
    pub roll_range: Option<(u16, u16)>,
    pub throttle_trim: Option<u16>,
    pub yaw_trim: Option<u16>,
    pub pitch_trim: Option<u16>,
    pub roll_trim: Option<u16>,
}

/// Normalizes a PWM value (`1000..=2000`) to `0.0..=1.0`.
pub fn pwm_to_unit(pwm: u16) -> f32 {
    (((pwm as f32) - 1000.0) / 1000.0).clamp(0.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_single_gimbal(
    painter: &egui::Painter,
    box_rect: Rect,
    colors: &ThemeColors,
    live: bool,
    x_pwm: u16,
    y_pwm: u16,
    x_range: Option<(u16, u16)>,
    y_range: Option<(u16, u16)>,
    x_trim: Option<u16>,
    y_trim: Option<u16>,
) {
    painter.rect(
        box_rect,
        CornerRadius::same(4),
        colors.surface,
        stroke(1.25, colors.fg_muted),
        egui::StrokeKind::Inside,
    );

    let pad = 8.0;
    let inner = box_rect.shrink(pad);
    let c = inner.center();

    // Precision crosshair
    painter.line_segment(
        [Pos2::new(inner.min.x, c.y), Pos2::new(inner.max.x, c.y)],
        stroke(1.0, colors.border),
    );
    painter.line_segment(
        [Pos2::new(c.x, inner.min.y), Pos2::new(c.x, inner.max.y)],
        stroke(1.0, colors.border),
    );

    // Min / Trim / Max edge ticks in mono (horizontal bottom edge & vertical left edge)
    let draw_h_tick = |pwm: u16, col: Color32, len: f32| {
        let tx = inner.min.x + pwm_to_unit(pwm) * inner.width();
        painter.line_segment(
            [
                Pos2::new(tx, box_rect.max.y - len),
                Pos2::new(tx, box_rect.max.y),
            ],
            stroke(1.25, col),
        );
    };
    let draw_v_tick = |pwm: u16, col: Color32, len: f32| {
        let ty = inner.max.y - pwm_to_unit(pwm) * inner.height();
        painter.line_segment(
            [
                Pos2::new(box_rect.min.x, ty),
                Pos2::new(box_rect.min.x + len, ty),
            ],
            stroke(1.25, col),
        );
    };

    // Reference 1000 / 1500 / 2000 ticks
    for ref_pwm in [1000_u16, 1500, 2000] {
        draw_h_tick(ref_pwm, colors.border, 3.0);
        draw_v_tick(ref_pwm, colors.border, 3.0);
    }
    if let Some((xmin, xmax)) = x_range {
        draw_h_tick(xmin, colors.info, 5.0);
        draw_h_tick(xmax, colors.info, 5.0);
    }
    if let Some((ymin, ymax)) = y_range {
        draw_v_tick(ymin, colors.info, 5.0);
        draw_v_tick(ymax, colors.info, 5.0);
    }
    if let Some(xt) = x_trim {
        draw_h_tick(xt, colors.accent, 5.5);
    }
    if let Some(yt) = y_trim {
        draw_v_tick(yt, colors.accent, 5.5);
    }

    // Min/max calibrated envelope outline
    if let (Some((xmin, xmax)), Some((ymin, ymax))) = (x_range, y_range)
        && xmax > xmin
        && ymax > ymin
    {
        let x0 = inner.min.x + pwm_to_unit(xmin) * inner.width();
        let x1 = inner.min.x + pwm_to_unit(xmax) * inner.width();
        let y0 = inner.max.y - pwm_to_unit(ymax) * inner.height();
        let y1 = inner.max.y - pwm_to_unit(ymin) * inner.height();
        let range_rect = Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
        painter.rect(
            range_rect,
            CornerRadius::same(2),
            Color32::TRANSPARENT,
            stroke(1.0, colors.info),
            egui::StrokeKind::Inside,
        );
    }

    let (ux, uy) = if live {
        (pwm_to_unit(x_pwm), pwm_to_unit(y_pwm))
    } else {
        (0.5, 0.5)
    };
    let stick_pos = Pos2::new(
        inner.min.x + ux * inner.width(),
        inner.max.y - uy * inner.height(),
    );

    let dot_col = if live { colors.accent } else { colors.fg_muted };
    draw_dashed_line(
        painter,
        Pos2::new(stick_pos.x, inner.min.y),
        Pos2::new(stick_pos.x, inner.max.y),
        2.5,
        2.5,
        stroke(0.85, dot_col.gamma_multiply(0.45)),
    );
    draw_dashed_line(
        painter,
        Pos2::new(inner.min.x, stick_pos.y),
        Pos2::new(inner.max.x, stick_pos.y),
        2.5,
        2.5,
        stroke(0.85, dot_col.gamma_multiply(0.45)),
    );
    painter.circle_filled(stick_pos, 5.0, dot_col);
    painter.circle_stroke(stick_pos, 5.0, stroke(1.25, colors.surface));
}

/// Two RC gimbal squares with crosshair, live stick dot, and min/trim/max edge ticks in mono.
pub fn draw_rc_sticks(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    state: &RcSticksState,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let gap = 28.0_f32;
    let label_h = 34.0_f32;
    let top_pad = 12.0_f32;
    let max_box_w = ((rect.width() - gap - 28.0) * 0.5).max(40.0);
    let max_box_h = (rect.height() - label_h - top_pad).max(40.0);
    let box_side = max_box_w.min(max_box_h);

    let total_w = box_side * 2.0 + gap;
    let start_x = rect.center().x - total_w * 0.5 + 6.0;
    let start_y =
        rect.min.y + top_pad + ((rect.height() - top_pad - label_h - box_side) * 0.5).max(0.0);

    let left_rect = Rect::from_min_size(Pos2::new(start_x, start_y), vec2(box_side, box_side));
    let right_rect = Rect::from_min_size(
        Pos2::new(start_x + box_side + gap, start_y),
        vec2(box_side, box_side),
    );

    draw_single_gimbal(
        &painter,
        left_rect,
        colors,
        state.live,
        state.yaw,
        state.throttle,
        state.yaw_range,
        state.throttle_range,
        state.yaw_trim,
        state.throttle_trim,
    );
    draw_single_gimbal(
        &painter,
        right_rect,
        colors,
        state.live,
        state.roll,
        state.pitch,
        state.roll_range,
        state.pitch_range,
        state.roll_trim,
        state.pitch_trim,
    );

    // Edge mono ticks legend (min / trim / max on left vertical edge of left gimbal)
    let (y_min_txt, y_max_txt) = match state.throttle_range {
        Some((mi, ma)) => (format!("{mi}"), format!("{ma}")),
        None => ("—".to_string(), "—".to_string()),
    };
    let y_trim_txt = state
        .throttle_trim
        .map(|t| format!("{t}"))
        .unwrap_or_else(|| "—".to_string());
    painter.text(
        Pos2::new(left_rect.min.x - 3.0, left_rect.min.y + 4.0),
        Align2::RIGHT_TOP,
        y_max_txt,
        FontId::new(8.5, theme::mono()),
        colors.fg_muted,
    );
    painter.text(
        Pos2::new(left_rect.min.x - 3.0, left_rect.center().y),
        Align2::RIGHT_CENTER,
        y_trim_txt,
        FontId::new(8.5, theme::mono()),
        if state.throttle_trim.is_some() {
            colors.accent
        } else {
            colors.fg_muted
        },
    );
    painter.text(
        Pos2::new(left_rect.min.x - 3.0, left_rect.max.y - 4.0),
        Align2::RIGHT_BOTTOM,
        y_min_txt,
        FontId::new(8.5, theme::mono()),
        colors.fg_muted,
    );

    // Gimbal titles + mono live values ("—" when not live)
    painter.text(
        Pos2::new(left_rect.center().x, left_rect.max.y + 5.0),
        Align2::CENTER_TOP,
        i18n::t(Key::SetupIllThrottleYaw),
        FontId::new(11.0, theme::semibold()),
        colors.fg,
    );
    painter.text(
        Pos2::new(right_rect.center().x, right_rect.max.y + 5.0),
        Align2::CENTER_TOP,
        "Pitch / Roll",
        FontId::new(11.0, theme::semibold()),
        colors.fg,
    );

    if state.live {
        painter.text(
            Pos2::new(left_rect.center().x, left_rect.max.y + 19.0),
            Align2::CENTER_TOP,
            format!("{} / {}", state.throttle, state.yaw),
            FontId::new(10.5, theme::mono()),
            colors.accent,
        );
        painter.text(
            Pos2::new(right_rect.center().x, right_rect.max.y + 19.0),
            Align2::CENTER_TOP,
            format!("{} / {}", state.pitch, state.roll),
            FontId::new(10.5, theme::mono()),
            colors.accent,
        );
    } else {
        painter.text(
            Pos2::new(left_rect.center().x, left_rect.max.y + 19.0),
            Align2::CENTER_TOP,
            "— / —",
            FontId::new(10.5, theme::mono()),
            colors.fg_muted,
        );
        painter.text(
            Pos2::new(right_rect.center().x, right_rect.max.y + 19.0),
            Align2::CENTER_TOP,
            "— / —",
            FontId::new(10.5, theme::mono()),
            colors.fg_muted,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 5. Level Board & Spirit Level Instrument
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevelBoardState {
    pub roll_deg: Option<f32>,
    pub pitch_deg: Option<f32>,
    pub level_status: CalibStatus,
    pub gyro_status: CalibStatus,
    pub baro_status: CalibStatus,
}

fn calib_status_color(status: CalibStatus, colors: &ThemeColors) -> Color32 {
    match status {
        CalibStatus::Success => colors.ok,
        CalibStatus::Failed => colors.danger,
        CalibStatus::Running => colors.accent,
        CalibStatus::Idle => colors.fg_muted,
    }
}

/// Bullseye bubble level (spirit level) instrument with live roll/pitch callouts
/// and sensor calibration status indicators.
pub fn draw_level_board(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    state: &LevelBoardState,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let dial_r = (rect.height() * 0.34)
        .min(rect.width() * 0.24)
        .clamp(32.0, 56.0);
    let dial_center = Pos2::new(rect.min.x + rect.width() * 0.34, rect.min.y + dial_r + 12.0);

    // Outer instrument bezel
    painter.circle_filled(dial_center, dial_r, colors.surface);
    painter.circle_stroke(dial_center, dial_r, stroke(1.35, colors.fg_muted));

    // Degree bezel ticks every 45 deg
    for step in 0..8 {
        let a = step as f32 * (PI * 0.25);
        let tick_len = if step % 2 == 0 { 6.0 } else { 3.5 };
        let p0 = Pos2::new(
            dial_center.x + a.cos() * (dial_r - tick_len),
            dial_center.y + a.sin() * (dial_r - tick_len),
        );
        let p1 = Pos2::new(
            dial_center.x + a.cos() * dial_r,
            dial_center.y + a.sin() * dial_r,
        );
        painter.line_segment([p0, p1], stroke(1.0, colors.border));
    }

    // Inner crosshair & +/- 2 deg level tolerance circle
    painter.line_segment(
        [
            Pos2::new(dial_center.x - dial_r + 6.0, dial_center.y),
            Pos2::new(dial_center.x + dial_r - 6.0, dial_center.y),
        ],
        stroke(1.0, colors.border),
    );
    painter.line_segment(
        [
            Pos2::new(dial_center.x, dial_center.y - dial_r + 6.0),
            Pos2::new(dial_center.x, dial_center.y + dial_r - 6.0),
        ],
        stroke(1.0, colors.border),
    );
    let tol_r = (dial_r * 0.28).max(9.0);
    let within_tol = match (state.roll_deg, state.pitch_deg) {
        (Some(r), Some(p)) if r.is_finite() && p.is_finite() => r.abs() < 2.0 && p.abs() < 2.0,
        (Some(r), None) if r.is_finite() => r.abs() < 2.0,
        _ => false,
    };
    let tol_col = if state.level_status == CalibStatus::Success || within_tol {
        colors.ok
    } else {
        colors.fg_muted
    };
    painter.circle_stroke(dial_center, tol_r, stroke(1.1, tol_col));

    // Spirit bubble driven by live roll & pitch
    let max_tilt = 20.0_f32;
    let max_offset = dial_r - 10.0;
    let dx = state
        .roll_deg
        .filter(|v| v.is_finite())
        .map(|d| (d.clamp(-max_tilt, max_tilt) / max_tilt) * max_offset)
        .unwrap_or(0.0);
    let dy = state
        .pitch_deg
        .filter(|v| v.is_finite())
        .map(|d| (-d.clamp(-max_tilt, max_tilt) / max_tilt) * max_offset)
        .unwrap_or(0.0);
    let offset = vec2(dx, dy);
    let clamped_offset = if offset.length() > max_offset && offset.length() > 1e-4 {
        offset.normalized() * max_offset
    } else {
        offset
    };
    let bubble_pos = dial_center + clamped_offset;
    let has_attitude = state.roll_deg.is_some() || state.pitch_deg.is_some();
    let bubble_col = if state.level_status == CalibStatus::Success {
        colors.ok
    } else if !has_attitude {
        colors.fg_muted
    } else if within_tol {
        colors.ok
    } else {
        colors.accent
    };
    let bubble_r = (dial_r * 0.18).clamp(5.5, 8.5);
    painter.circle_filled(bubble_pos, bubble_r, bubble_col.gamma_multiply(0.28));
    painter.circle_stroke(bubble_pos, bubble_r, stroke(1.5, bubble_col));
    painter.circle_filled(bubble_pos, 2.0, bubble_col);

    // Roll & Pitch callouts on right with hairline ticks
    let readout_x = dial_center.x + dial_r + 18.0;
    let roll_y = dial_center.y - 16.0;
    let pitch_y = dial_center.y + 16.0;

    let roll_val = state
        .roll_deg
        .filter(|v| v.is_finite())
        .map(|v| format!("{v:+.1}°"))
        .unwrap_or_else(|| "—".to_string());
    let pitch_val = state
        .pitch_deg
        .filter(|v| v.is_finite())
        .map(|v| format!("{v:+.1}°"))
        .unwrap_or_else(|| "—".to_string());

    for (ry, lbl, val, live) in [
        (
            roll_y,
            i18n::t(Key::SetupIllRoll),
            roll_val,
            state.roll_deg.is_some(),
        ),
        (
            pitch_y,
            i18n::t(Key::SetupIllPitch),
            pitch_val,
            state.pitch_deg.is_some(),
        ),
    ] {
        painter.text(
            Pos2::new(readout_x, ry - 7.0),
            Align2::LEFT_CENTER,
            lbl,
            FontId::new(10.5, FontFamily::Proportional),
            colors.fg_muted,
        );
        painter.text(
            Pos2::new(readout_x, ry + 7.0),
            Align2::LEFT_CENTER,
            val,
            FontId::new(13.0, theme::mono()),
            if live { colors.fg } else { colors.fg_muted },
        );
    }

    // Divider line + 3 sensor status indicators at bottom
    let chip_y = rect.max.y - 13.0;
    painter.line_segment(
        [
            Pos2::new(rect.min.x + 12.0, chip_y - 14.0),
            Pos2::new(rect.max.x - 12.0, chip_y - 14.0),
        ],
        stroke(1.0, colors.border),
    );
    let chips = [
        (i18n::t(Key::SetupIllLevel), state.level_status),
        ("Gyro", state.gyro_status),
        ("Baro", state.baro_status),
    ];
    let spacing = (rect.width() / 3.0).min(88.0);
    for (idx, (lbl, st)) in chips.into_iter().enumerate() {
        let chip_x = rect.center().x + (idx as f32 - 1.0) * spacing;
        let col = calib_status_color(st, colors);
        painter.circle_filled(Pos2::new(chip_x - 20.0, chip_y), 3.5, col);
        painter.text(
            Pos2::new(chip_x - 12.0, chip_y),
            Align2::LEFT_CENTER,
            lbl,
            FontId::new(11.0, FontFamily::Proportional),
            if st == CalibStatus::Idle {
                colors.fg_muted
            } else {
                colors.fg
            },
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 6. Battery -> XT60 -> Power Module -> 6-pin Cable -> Flight Controller
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatteryMonitorState {
    pub monitor_type: i32,
    pub voltage_v: Option<f32>,
    pub current_a: Option<f32>,
}

/// Engineering side-view diagram: LiPo pack with balance lead -> XT60 -> power-module PCB
/// -> 6-pin cable -> FC, with measured V and A callouts and leader lines on the power module.
pub fn draw_battery_monitor(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    state: &BatteryMonitorState,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let cy = rect.center().y + 12.0;
    let active = state.monitor_type != 0;
    let emph_col = if active {
        colors.accent
    } else {
        colors.fg_muted
    };

    let margin_x = 12.0;
    let usable_w = (rect.width() - margin_x * 2.0).max(180.0);

    // 1. LiPo Pack (side view, hairline outline + cell wrap seams, NO green blocks)
    let batt_w = (usable_w * 0.24).clamp(48.0, 66.0);
    let batt_h = 40.0_f32;
    let batt_rect = Rect::from_min_size(
        Pos2::new(rect.min.x + margin_x, cy - batt_h * 0.5),
        vec2(batt_w, batt_h),
    );
    painter.rect(
        batt_rect,
        CornerRadius::same(3),
        colors.surface,
        stroke(1.25, colors.fg_muted),
        egui::StrokeKind::Inside,
    );
    // Subtle cell-stack seam lines (horizontal pack layers)
    for row in 1..=2 {
        let sy = batt_rect.min.y + batt_h * (row as f32 / 3.0);
        painter.line_segment(
            [
                Pos2::new(batt_rect.min.x + 4.0, sy),
                Pos2::new(batt_rect.max.x - 4.0, sy),
            ],
            stroke(0.75, colors.border),
        );
    }

    // Balance lead emerging from the top-left of the LiPo pack + JST-XH plug (kept clear of the
    // voltage callout, which sits above the right side of the pack)
    let bal_start = Pos2::new(batt_rect.min.x + 8.0, batt_rect.min.y);
    let bal_elbow = Pos2::new(batt_rect.min.x + 20.0, batt_rect.min.y - 14.0);
    let bal_plug = Rect::from_min_size(Pos2::new(bal_elbow.x, bal_elbow.y - 5.0), vec2(12.0, 10.0));
    painter.add(Shape::line(
        vec![bal_start, Pos2::new(bal_start.x, bal_elbow.y), bal_elbow],
        stroke(1.0, colors.fg_muted),
    ));
    painter.rect(
        bal_plug,
        CornerRadius::same(2),
        colors.surface,
        stroke(1.0, colors.fg_muted),
        egui::StrokeKind::Inside,
    );

    // 2. XT60 connector between LiPo and Power Module
    let xt60_x = batt_rect.max.x + (usable_w * 0.10).clamp(14.0, 26.0);
    let xt60_rect = Rect::from_center_size(Pos2::new(xt60_x, cy), vec2(16.0, 16.0));
    // Twin power leads LiPo -> XT60
    for dy in [-4.0_f32, 4.0] {
        let wire_col = if dy < 0.0 && active {
            colors.accent
        } else {
            colors.fg_muted
        };
        painter.line_segment(
            [
                Pos2::new(batt_rect.max.x, cy + dy),
                Pos2::new(xt60_rect.min.x, cy + dy),
            ],
            stroke(1.5, wire_col),
        );
    }
    painter.rect(
        xt60_rect,
        CornerRadius::same(2),
        colors.surface,
        stroke(1.25, emph_col),
        egui::StrokeKind::Inside,
    );
    painter.vline(
        xt60_rect.center().x,
        xt60_rect.y_range(),
        stroke(1.0, emph_col),
    );
    painter.text(
        Pos2::new(xt60_rect.center().x, xt60_rect.max.y + 6.0),
        Align2::CENTER_TOP,
        "XT60",
        FontId::new(8.5, theme::mono()),
        colors.fg_muted,
    );

    // 3. Power-Module PCB
    let pm_w = (usable_w * 0.22).clamp(44.0, 62.0);
    let pm_h = 28.0_f32;
    let pm_x = xt60_rect.max.x + (usable_w * 0.08).clamp(12.0, 22.0);
    let pm_rect = Rect::from_min_size(Pos2::new(pm_x, cy - pm_h * 0.5), vec2(pm_w, pm_h));
    // Power leads XT60 -> Power Module
    for dy in [-4.0_f32, 4.0] {
        let wire_col = if dy < 0.0 && active {
            colors.accent
        } else {
            colors.fg_muted
        };
        painter.line_segment(
            [
                Pos2::new(xt60_rect.max.x, cy + dy),
                Pos2::new(pm_rect.min.x, cy + dy),
            ],
            stroke(1.5, wire_col),
        );
    }
    painter.rect(
        pm_rect,
        CornerRadius::same(3),
        colors.surface,
        stroke(1.35, emph_col),
        egui::StrokeKind::Inside,
    );
    // Shunt resistor + sense IC details on Power Module PCB
    let shunt_rect = Rect::from_center_size(
        Pos2::new(pm_rect.center().x - pm_w * 0.16, cy),
        vec2(12.0, 8.0),
    );
    let ic_rect = Rect::from_center_size(
        Pos2::new(pm_rect.center().x + pm_w * 0.18, cy),
        vec2(9.0, 9.0),
    );
    painter.rect(
        shunt_rect,
        CornerRadius::same(1),
        colors.surface2,
        stroke(1.0, colors.fg_muted),
        egui::StrokeKind::Inside,
    );
    painter.rect(
        ic_rect,
        CornerRadius::same(1),
        colors.surface2,
        stroke(1.0, emph_col),
        egui::StrokeKind::Inside,
    );

    // 4. Flight Controller (FC) on right + 6-pin cable
    let fc_w = (usable_w * 0.20).clamp(42.0, 58.0);
    let fc_h = 40.0_f32;
    let fc_rect = Rect::from_min_size(
        Pos2::new(rect.max.x - margin_x - fc_w, cy - fc_h * 0.5),
        vec2(fc_w, fc_h),
    );
    // 6-pin cable (parallel fine conductors + header plugs)
    let cable_col = if active {
        colors.accent
    } else {
        colors.fg_muted
    };
    for i in 0..6 {
        let wy = cy - 7.5 + i as f32 * 3.0;
        painter.line_segment(
            [Pos2::new(pm_rect.max.x, wy), Pos2::new(fc_rect.min.x, wy)],
            stroke(0.9, cable_col),
        );
    }
    painter.text(
        Pos2::new((pm_rect.max.x + fc_rect.min.x) * 0.5, cy - 13.0),
        Align2::CENTER_BOTTOM,
        "6-pin",
        FontId::new(8.5, theme::mono()),
        colors.fg_muted,
    );

    painter.rect(
        fc_rect,
        CornerRadius::same(4),
        colors.surface,
        stroke(1.25, colors.fg_muted),
        egui::StrokeKind::Inside,
    );
    painter.text(
        fc_rect.center(),
        Align2::CENTER_CENTER,
        "FC",
        FontId::new(11.0, theme::semibold()),
        colors.fg,
    );

    // Measured V and A callouts on the Power Module with thin leader lines
    let v_str = state
        .voltage_v
        .filter(|v| v.is_finite())
        .map(|v| format!("{v:.2} V"))
        .unwrap_or_else(|| "— V".to_string());
    let a_str = state
        .current_a
        .filter(|a| a.is_finite())
        .map(|a| format!("{a:.2} A"))
        .unwrap_or_else(|| "— A".to_string());
    let v_col = if state.voltage_v.is_some() {
        colors.ok
    } else {
        colors.fg_muted
    };
    let a_col = if state.current_a.is_some() {
        colors.ok
    } else {
        colors.fg_muted
    };
    let callout_y = (pm_rect.min.y - 26.0).max(rect.min.y + 12.0);
    draw_leader_callout(
        &painter,
        Pos2::new(shunt_rect.center().x, pm_rect.min.y + 3.0),
        Pos2::new(pm_rect.min.x - 2.0, callout_y),
        Pos2::new(pm_rect.min.x - 10.0, callout_y),
        Align2::RIGHT_CENTER,
        &v_str,
        FontId::new(11.5, theme::mono()),
        v_col,
        colors.fg_muted,
    );
    draw_leader_callout(
        &painter,
        Pos2::new(ic_rect.center().x, pm_rect.min.y + 3.0),
        Pos2::new(pm_rect.max.x + 2.0, callout_y),
        Pos2::new(pm_rect.max.x + 10.0, callout_y),
        Align2::LEFT_CENTER,
        &a_str,
        FontId::new(11.5, theme::mono()),
        a_col,
        colors.fg_muted,
    );

    // Bottom labels
    for (cx, lbl) in [
        (batt_rect.center().x, i18n::t(Key::SetupIllBattPack)),
        (pm_rect.center().x, i18n::t(Key::SetupIllPowerModule)),
        (fc_rect.center().x, i18n::t(Key::ConnPortAutopilot)),
    ] {
        painter.text(
            Pos2::new(cx, rect.max.y - 6.0),
            Align2::CENTER_BOTTOM,
            lbl,
            FontId::new(10.5, FontFamily::Proportional),
            colors.fg_muted,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 7. Failsafe Trigger Rail
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FailsafeFlowState {
    pub params_loaded: bool,
    pub thr_enabled: bool,
    pub gcs_enabled: bool,
    pub batt_enabled: bool,
    pub fence_enabled: bool,
    pub thr_value: i32,
    pub gcs_enable: i32,
    pub batt_low_volt: f32,
    pub batt_crt_volt: f32,
    pub fence_alt_max: i32,
    pub thr_action_label: &'static str,
    pub gcs_action_label: &'static str,
    pub batt_action_label: &'static str,
    pub fence_action_label: &'static str,
}

/// Trigger-rail view: one row per failsafe trigger (RC loss, GCS loss, battery, geofence),
/// thin rail with real threshold parameter in mono, and configured action as plain text + icon.
pub fn draw_failsafe_flow(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    state: &FailsafeFlowState,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);

    let thr_txt = if state.params_loaded {
        format!("FS_THR_VALUE {} µs", state.thr_value)
    } else {
        "FS_THR_VALUE —".to_string()
    };
    let gcs_txt = if state.params_loaded {
        format!("FS_GCS_ENABLE {}", state.gcs_enable)
    } else {
        "FS_GCS_ENABLE —".to_string()
    };
    let batt_txt = if state.params_loaded {
        format!(
            "{:.1} V / {:.1} V",
            state.batt_low_volt, state.batt_crt_volt
        )
    } else {
        "— V / — V".to_string()
    };
    let fence_txt = if state.params_loaded {
        format!("FENCE_ALT_MAX {} m", state.fence_alt_max)
    } else {
        "FENCE_ALT_MAX —".to_string()
    };

    let rows = [
        (
            i18n::t(Key::SetupIllFsRcLoss),
            state.thr_enabled,
            thr_txt,
            state.thr_action_label,
            icons::HOME,
        ),
        (
            i18n::t(Key::SetupIllFsGcsLoss),
            state.gcs_enabled,
            gcs_txt,
            state.gcs_action_label,
            icons::HOME,
        ),
        (
            i18n::t(Key::KpiLabelBattery),
            state.batt_enabled,
            batt_txt,
            state.batt_action_label,
            icons::ARROW_DOWN,
        ),
        (
            i18n::t(Key::SetupIllFsGeofence),
            state.fence_enabled,
            fence_txt,
            state.fence_action_label,
            icons::SHIELD_CHECK,
        ),
    ];

    let row_count = rows.len() as f32;
    let row_step = ((rect.height() - 16.0) / row_count).clamp(32.0, 48.0);
    let total_h = (row_count - 1.0) * row_step;
    let first_y = rect.center().y - total_h * 0.5;

    let left_x = rect.min.x + 8.0;
    let right_x = rect.max.x - 8.0;
    let name_w = (rect.width() * 0.28).clamp(68.0, 88.0);
    let action_w = (rect.width() * 0.25).clamp(62.0, 84.0);
    let rail_x0 = left_x + name_w + 6.0;
    let rail_x1 = (right_x - action_w - 6.0).max(rail_x0 + 40.0);

    for (idx, (name, enabled, param_txt, action_txt, icon)) in rows.into_iter().enumerate() {
        let ry = first_y + idx as f32 * row_step;
        let dot_col = if enabled {
            colors.accent
        } else {
            colors.border
        };
        let label_col = if enabled { colors.fg } else { colors.fg_muted };
        let rail_col = if enabled {
            colors.fg_muted
        } else {
            colors.border
        };

        // Left: status dot + trigger name
        painter.circle_filled(Pos2::new(left_x + 3.0, ry), 3.0, dot_col);
        painter.text(
            Pos2::new(left_x + 11.0, ry),
            Align2::LEFT_CENTER,
            name,
            FontId::new(11.5, FontFamily::Proportional),
            label_col,
        );

        // Middle: thin trigger rail + mono threshold value
        let rail_y = ry + 6.0;
        painter.line_segment(
            [Pos2::new(rail_x0, rail_y), Pos2::new(rail_x1, rail_y)],
            stroke(1.0, rail_col),
        );
        painter.line_segment(
            [
                Pos2::new(rail_x0, rail_y - 3.0),
                Pos2::new(rail_x0, rail_y + 3.0),
            ],
            stroke(1.0, rail_col),
        );
        draw_arrow_head(
            &painter,
            Pos2::new(rail_x1, rail_y),
            vec2(1.0, 0.0),
            3.5,
            rail_col,
        );
        painter.text(
            Pos2::new((rail_x0 + rail_x1) * 0.5, rail_y - 3.0),
            Align2::CENTER_BOTTOM,
            param_txt,
            FontId::new(9.5, theme::mono()),
            if enabled { colors.fg } else { colors.fg_muted },
        );

        // Right: small icon + plain text action (muted with "kapalı/off" when disabled)
        let action_col = if enabled { colors.ok } else { colors.fg_muted };
        let action_icon = if enabled { icon } else { icons::MINUS };
        painter.text(
            Pos2::new(right_x, ry),
            Align2::RIGHT_CENTER,
            format!("{action_icon} {action_txt}"),
            FontId::new(11.0, FontFamily::Proportional),
            action_col,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 8. Firmware Board + USB Cable + Laptop Illustration
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FirmwareBoardState<'a> {
    pub board_detected: bool,
    pub is_bootloader: bool,
    pub is_flashing: bool,
    pub flash_fraction: Option<f32>,
    pub board_name: Option<&'a str>,
}

/// Top view of a Cube-style flight controller carrier board (mounting holes, TELEM1/2,
/// GPS, USB connectors) connected by USB leader to a small laptop glyph.
pub fn draw_firmware_board(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    state: &FirmwareBoardState<'_>,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let cy = rect.center().y + 2.0;

    let board_w = (rect.width() * 0.36).clamp(84.0, 114.0);
    let board_h = (rect.height() * 0.52).clamp(68.0, 96.0);
    let board_rect = Rect::from_center_size(
        Pos2::new(rect.max.x - board_w * 0.5 - 46.0, cy),
        vec2(board_w, board_h),
    );

    let board_col = if state.is_flashing {
        colors.accent
    } else if state.board_detected {
        colors.ok
    } else {
        colors.fg_muted
    };

    // Cube carrier board outline
    painter.rect(
        board_rect,
        CornerRadius::same(7),
        colors.surface,
        stroke(1.35, board_col),
        egui::StrokeKind::Inside,
    );

    // 4 mounting holes with outer pad rings
    for (hx, hy) in [
        (board_rect.min.x + 7.0, board_rect.min.y + 7.0),
        (board_rect.max.x - 7.0, board_rect.min.y + 7.0),
        (board_rect.min.x + 7.0, board_rect.max.y - 7.0),
        (board_rect.max.x - 7.0, board_rect.max.y - 7.0),
    ] {
        let p = Pos2::new(hx, hy);
        painter.circle_stroke(p, 3.2, stroke(1.0, colors.fg_muted));
        painter.circle_stroke(p, 1.5, stroke(1.0, colors.border));
    }

    // Central Cube core module footprint
    let cube_side = (board_h * 0.44).clamp(28.0, 40.0);
    let cube_rect = Rect::from_center_size(board_rect.center(), vec2(cube_side, cube_side));
    painter.rect(
        cube_rect,
        CornerRadius::same(3),
        colors.surface2,
        stroke(1.15, board_col),
        egui::StrokeKind::Inside,
    );
    painter.text(
        cube_rect.center(),
        Align2::CENTER_CENTER,
        if state.is_bootloader { "BOOT" } else { "MCU" },
        FontId::new(9.5, theme::mono()),
        board_col,
    );

    // Connector rows (TELEM1, TELEM2 on right edge; GPS on bottom edge)
    let draw_conn_header = |r: Rect| {
        painter.rect(
            r,
            CornerRadius::same(1),
            colors.surface2,
            stroke(1.0, colors.fg_muted),
            egui::StrokeKind::Inside,
        );
    };
    let telem1_rect = Rect::from_center_size(
        Pos2::new(board_rect.max.x - 4.0, cy - board_h * 0.20),
        vec2(8.0, 14.0),
    );
    let telem2_rect = Rect::from_center_size(
        Pos2::new(board_rect.max.x - 4.0, cy + board_h * 0.14),
        vec2(8.0, 14.0),
    );
    let gps_rect = Rect::from_center_size(
        Pos2::new(board_rect.center().x + 6.0, board_rect.max.y - 4.0),
        vec2(16.0, 8.0),
    );
    draw_conn_header(telem1_rect);
    draw_conn_header(telem2_rect);
    draw_conn_header(gps_rect);

    let label_x = board_rect.max.x + 8.0;
    draw_leader_callout(
        &painter,
        telem1_rect.center(),
        Pos2::new(label_x, telem1_rect.center().y),
        Pos2::new(label_x + 2.0, telem1_rect.center().y),
        Align2::LEFT_CENTER,
        "TELEM1",
        FontId::new(8.5, theme::mono()),
        colors.fg_muted,
        colors.border,
    );
    draw_leader_callout(
        &painter,
        telem2_rect.center(),
        Pos2::new(label_x, telem2_rect.center().y),
        Pos2::new(label_x + 2.0, telem2_rect.center().y),
        Align2::LEFT_CENTER,
        "TELEM2",
        FontId::new(8.5, theme::mono()),
        colors.fg_muted,
        colors.border,
    );
    draw_leader_callout(
        &painter,
        gps_rect.center(),
        Pos2::new(label_x, gps_rect.center().y + 4.0),
        Pos2::new(label_x + 2.0, gps_rect.center().y + 4.0),
        Align2::LEFT_CENTER,
        "GPS",
        FontId::new(8.5, theme::mono()),
        colors.fg_muted,
        colors.border,
    );

    // USB port on left edge of carrier + "USB" callout
    let usb_port = Rect::from_center_size(Pos2::new(board_rect.min.x + 3.0, cy), vec2(8.0, 16.0));
    painter.rect(
        usb_port,
        CornerRadius::same(1),
        colors.surface2,
        stroke(1.25, board_col),
        egui::StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(usb_port.max.x + 4.0, cy),
        Align2::LEFT_CENTER,
        "USB",
        FontId::new(8.5, theme::mono()),
        colors.fg_muted,
    );

    // Small laptop glyph on the far left
    let laptop_x = rect.min.x + 10.0;
    let laptop_w = 34.0_f32;
    let screen_rect = Rect::from_min_size(
        Pos2::new(laptop_x + 4.0, cy - 16.0),
        vec2(laptop_w - 8.0, 18.0),
    );
    painter.rect(
        screen_rect,
        CornerRadius::same(2),
        colors.surface,
        stroke(1.2, colors.fg_muted),
        egui::StrokeKind::Inside,
    );
    let base_pts = vec![
        Pos2::new(laptop_x + 4.0, cy + 2.0),
        Pos2::new(laptop_x + laptop_w - 4.0, cy + 2.0),
        Pos2::new(laptop_x + laptop_w, cy + 8.0),
        Pos2::new(laptop_x, cy + 8.0),
    ];
    painter.add(Shape::convex_polygon(
        base_pts,
        colors.surface,
        stroke(1.2, colors.fg_muted),
    ));

    // USB cable leader from laptop to board USB socket
    let cable_start = Pos2::new(laptop_x + laptop_w, cy + 5.0);
    let cable_mid_x = (cable_start.x + usb_port.min.x) * 0.45;
    let plug_gap = if state.board_detected { 0.0 } else { 10.0 };
    let plug_right = usb_port.min.x - plug_gap;
    let plug_rect = Rect::from_min_size(Pos2::new(plug_right - 12.0, cy - 5.0), vec2(12.0, 10.0));
    let cable_col = if state.board_detected {
        board_col
    } else {
        colors.accent
    };
    painter.add(Shape::line(
        vec![
            cable_start,
            Pos2::new(cable_mid_x, cy + 5.0),
            Pos2::new(cable_mid_x, cy),
            Pos2::new(plug_rect.min.x, cy),
        ],
        stroke(1.35, cable_col),
    ));
    painter.rect(
        plug_rect,
        CornerRadius::same(2),
        colors.surface,
        stroke(1.25, cable_col),
        egui::StrokeKind::Inside,
    );
    if !state.board_detected {
        draw_vector_arrow(
            &painter,
            Pos2::new(plug_rect.max.x + 2.0, cy),
            Pos2::new(usb_port.min.x - 1.0, cy),
            stroke(1.35, colors.accent),
            3.8,
        );
    }

    // Top board name callout from real data ("—" when undetected)
    let board_label = state.board_name.unwrap_or("—");
    let top_y = (board_rect.min.y - 16.0).max(rect.min.y + 10.0);
    draw_leader_callout(
        &painter,
        Pos2::new(board_rect.center().x, board_rect.min.y + 2.0),
        Pos2::new(board_rect.center().x - 10.0, top_y),
        Pos2::new(board_rect.center().x - 20.0, top_y),
        Align2::RIGHT_CENTER,
        board_label,
        FontId::new(11.0, theme::mono()),
        if state.board_detected {
            colors.fg
        } else {
            colors.fg_muted
        },
        colors.fg_muted,
    );

    // Bottom status caption
    let caption = if let Some(frac) = state.flash_fraction.filter(|_| state.is_flashing) {
        let pct = (frac.clamp(0.0, 1.0) * 100.0).round() as u8;
        i18n::setup_ill_flashing_pct(pct)
    } else if state.board_detected {
        if state.is_bootloader {
            i18n::t(Key::SetupIllBootloaderConnected).to_string()
        } else {
            i18n::t(Key::SetupIllUsbReady).to_string()
        }
    } else {
        i18n::t(Key::SetupIllConnectUsb).to_string()
    };
    painter.text(
        Pos2::new(rect.center().x, rect.max.y - 5.0),
        Align2::CENTER_BOTTOM,
        caption,
        FontId::new(11.0, FontFamily::Proportional),
        if state.board_detected {
            board_col
        } else {
            colors.fg_muted
        },
    );

    response
}

// ---------------------------------------------------------------------------
// 9. Flight Modes PWM Ruler Illustration (Step 7)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlightModesState<'a> {
    pub channel: i32,
    pub current_pwm: u16,
    pub active_slot: Option<u8>,
    pub live: bool,
    pub active_mode_name: Option<&'a str>,
    pub slot_modes: [&'a str; 6],
}

/// ArduPilot's six PWM bands on the 1000..=2000 µs range.
const FLIGHT_MODE_BANDS: [(u16, u16, u8); 6] = [
    (1000, 1230, 1),
    (1231, 1360, 2),
    (1361, 1490, 3),
    (1491, 1620, 4),
    (1621, 1749, 5),
    (1750, 2000, 6),
];

/// Horizontal 1000–2000 µs PWM ruler with 100 µs ticks, the 6 ArduPilot bands labelled
/// with each slot's configured mode name, and a live needle at the current channel PWM.
pub fn draw_flight_modes(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    state: &FlightModesState<'_>,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let ruler_x = rect.min.x + 14.0;
    let ruler_w = (rect.width() - 28.0).max(140.0);
    let ruler_y = rect.center().y - 12.0;
    let ruler_h = 22.0_f32;

    // Channel header top-left + live PWM top-right
    painter.text(
        Pos2::new(ruler_x, rect.min.y + 6.0),
        Align2::LEFT_TOP,
        i18n::setup_ill_ch_switch_range(state.channel),
        FontId::new(11.5, theme::semibold()),
        colors.fg,
    );
    let pwm_readout = if state.live && state.current_pwm > 0 {
        format!("{} µs", state.current_pwm)
    } else {
        "— µs".to_string()
    };
    painter.text(
        Pos2::new(ruler_x + ruler_w, rect.min.y + 6.0),
        Align2::RIGHT_TOP,
        pwm_readout,
        FontId::new(11.5, theme::mono()),
        if state.live && state.current_pwm > 0 {
            colors.accent
        } else {
            colors.fg_muted
        },
    );

    // Contiguous ruler strip with 6 ArduPilot PWM bands
    let ruler_rect = Rect::from_min_size(Pos2::new(ruler_x, ruler_y), vec2(ruler_w, ruler_h));
    painter.rect(
        ruler_rect,
        CornerRadius::same(2),
        colors.surface,
        stroke(1.1, colors.fg_muted),
        egui::StrokeKind::Inside,
    );

    for (idx, &(b_min, b_max, slot)) in FLIGHT_MODE_BANDS.iter().enumerate() {
        let u0 = pwm_to_unit(b_min);
        let u1 = pwm_to_unit(if idx == 5 { 2000 } else { b_max + 1 });
        let x0 = ruler_x + u0 * ruler_w;
        let x1 = ruler_x + u1 * ruler_w;
        let seg_rect = Rect::from_min_max(Pos2::new(x0, ruler_y), Pos2::new(x1, ruler_y + ruler_h));
        let is_active = state.live && state.active_slot == Some(slot);

        if is_active {
            painter.rect_filled(
                seg_rect,
                CornerRadius::ZERO,
                colors.accent.gamma_multiply(0.20),
            );
            painter.line_segment(
                [Pos2::new(x0, ruler_y), Pos2::new(x1, ruler_y)],
                stroke(2.0, colors.accent),
            );
            painter.line_segment(
                [
                    Pos2::new(x0, ruler_y + ruler_h),
                    Pos2::new(x1, ruler_y + ruler_h),
                ],
                stroke(2.0, colors.accent),
            );
        }

        if idx > 0 {
            painter.vline(x0, seg_rect.y_range(), stroke(1.0, colors.border));
        }

        painter.text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            format!("{slot}"),
            FontId::new(10.0, theme::mono()),
            if is_active {
                colors.accent
            } else {
                colors.fg_muted
            },
        );

        // Staggered two-row mode name callouts below ruler with leader tick
        let cx = (x0 + x1) * 0.5;
        let label_y = if idx % 2 == 0 {
            ruler_y + ruler_h + 22.0
        } else {
            ruler_y + ruler_h + 38.0
        };
        painter.line_segment(
            [
                Pos2::new(cx, ruler_y + ruler_h),
                Pos2::new(cx, label_y - 6.0),
            ],
            stroke(
                1.0,
                if is_active {
                    colors.accent
                } else {
                    colors.border
                },
            ),
        );
        let mode_name = state.slot_modes[idx];
        painter.text(
            Pos2::new(cx, label_y),
            Align2::CENTER_CENTER,
            mode_name,
            FontId::new(
                9.5,
                if is_active {
                    theme::semibold()
                } else {
                    FontFamily::Proportional
                },
            ),
            if is_active {
                colors.accent
            } else {
                colors.fg_muted
            },
        );
    }

    // 100 µs tick marks along the top edge of the ruler (labels every 200 µs for crispness)
    for step in 0..=10 {
        let pwm = 1000 + step * 100;
        let tx = ruler_x + (step as f32 / 10.0) * ruler_w;
        let major = step % 2 == 0;
        let tick_h = if major { 6.0 } else { 3.5 };
        painter.line_segment(
            [Pos2::new(tx, ruler_y - tick_h), Pos2::new(tx, ruler_y)],
            stroke(
                1.0,
                if major {
                    colors.fg_muted
                } else {
                    colors.border
                },
            ),
        );
        if major {
            let align = if step == 0 {
                Align2::LEFT_BOTTOM
            } else if step == 10 {
                Align2::RIGHT_BOTTOM
            } else {
                Align2::CENTER_BOTTOM
            };
            painter.text(
                Pos2::new(tx, ruler_y - 7.0),
                align,
                format!("{pwm}"),
                FontId::new(8.5, theme::mono()),
                colors.fg_muted,
            );
        }
    }

    // Live needle at current channel PWM
    if state.live && state.current_pwm > 0 {
        let nx = ruler_x + pwm_to_unit(state.current_pwm) * ruler_w;
        painter.line_segment(
            [
                Pos2::new(nx, ruler_y - 11.0),
                Pos2::new(nx, ruler_y + ruler_h + 2.0),
            ],
            stroke(1.75, colors.accent),
        );
        draw_arrow_head(
            &painter,
            Pos2::new(nx, ruler_y + 1.0),
            vec2(0.0, 1.0),
            4.5,
            colors.accent,
        );
        if let Some(name) = state.active_mode_name {
            painter.text(
                Pos2::new(rect.center().x, rect.max.y - 4.0),
                Align2::CENTER_BOTTOM,
                i18n::setup_ill_active_mode(name),
                FontId::new(11.0, theme::semibold()),
                colors.ok,
            );
        }
    } else {
        painter.text(
            Pos2::new(rect.center().x, rect.max.y - 4.0),
            Align2::CENTER_BOTTOM,
            i18n::t(Key::SetupIllWaitingSwitch),
            FontId::new(10.5, FontFamily::Proportional),
            colors.fg_muted,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 10. ESC Calibration 3-Stage Sequence (Step 11)
// ---------------------------------------------------------------------------

/// Engineering schematic: throttle-stick + ESC + motor chain shown as a 3-stage sequence
/// with circled stage numbers and a PWM (max -> min) dimension line.
pub fn draw_esc_calibration(ui: &mut Ui, size: Vec2, colors: &ThemeColors) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let pad_x = 12.0_f32;
    let usable_w = (rect.width() - pad_x * 2.0).max(160.0);
    let cy = rect.center().y - 4.0;

    let col_w = usable_w / 3.0;
    let x1 = rect.min.x + pad_x + col_w * 0.5;
    let x2 = rect.center().x;
    let x3 = rect.max.x - pad_x - col_w * 0.5;

    // Connecting signal chain lines between stage 1 -> 2 -> 3
    draw_vector_arrow(
        &painter,
        Pos2::new(x1 + 22.0, cy),
        Pos2::new(x2 - 26.0, cy),
        stroke(1.25, colors.fg_muted),
        4.0,
    );
    draw_vector_arrow(
        &painter,
        Pos2::new(x2 + 26.0, cy),
        Pos2::new(x3 - 22.0, cy),
        stroke(1.25, colors.accent),
        4.0,
    );

    // Stage number badges in small hairline circles at top of each stage
    let badge_y = (cy - 44.0).max(rect.min.y + 12.0);
    for (sx, num, lbl, emph) in [
        (x1, "1", i18n::t(Key::SetupIllEscStageMax), true),
        (x2, "2", i18n::t(Key::SetupIllEscStagePower), false),
        (x3, "3", i18n::t(Key::SetupIllEscStageMin), true),
    ] {
        let col = if emph { colors.accent } else { colors.fg_muted };
        painter.circle_stroke(Pos2::new(sx, badge_y), 8.5, stroke(1.25, col));
        painter.text(
            Pos2::new(sx, badge_y),
            Align2::CENTER_CENTER,
            num,
            FontId::new(9.5, theme::mono()),
            col,
        );
        painter.text(
            Pos2::new(sx, badge_y + 13.0),
            Align2::CENTER_TOP,
            lbl,
            FontId::new(10.0, FontFamily::Proportional),
            if emph { colors.fg } else { colors.fg_muted },
        );
    }

    // Helper: mini throttle gimbal stick (stick_up = true for max, false for min)
    let draw_throttle_glyph = |cx: f32, stick_up: bool| {
        let g = Rect::from_center_size(Pos2::new(cx, cy + 4.0), vec2(28.0, 28.0));
        painter.rect(
            g,
            CornerRadius::same(3),
            colors.surface,
            stroke(1.2, colors.fg_muted),
            egui::StrokeKind::Inside,
        );
        painter.vline(cx, g.y_range(), stroke(1.0, colors.border));
        let sy = if stick_up {
            g.min.y + 6.0
        } else {
            g.max.y - 6.0
        };
        painter.line_segment(
            [Pos2::new(cx, g.center().y), Pos2::new(cx, sy)],
            stroke(1.5, colors.accent),
        );
        painter.circle_filled(Pos2::new(cx, sy), 3.5, colors.accent);
    };

    // Stage 1: Throttle stick at MAX
    draw_throttle_glyph(x1, true);

    // Stage 2: ESC PCB with 3 motor phase leads + power leads
    let esc_rect = Rect::from_center_size(Pos2::new(x2, cy + 4.0), vec2(34.0, 22.0));
    painter.rect(
        esc_rect,
        CornerRadius::same(3),
        colors.surface,
        stroke(1.25, colors.fg_muted),
        egui::StrokeKind::Inside,
    );
    painter.text(
        esc_rect.center(),
        Align2::CENTER_CENTER,
        "ESC",
        FontId::new(10.0, theme::mono()),
        colors.fg,
    );
    for dy in [-5.0_f32, 0.0, 5.0] {
        painter.line_segment(
            [
                Pos2::new(esc_rect.max.x, esc_rect.center().y + dy),
                Pos2::new(esc_rect.max.x + 6.0, esc_rect.center().y + dy),
            ],
            stroke(1.0, colors.fg_muted),
        );
    }

    // Stage 3: Throttle stick at MIN + brushless motor glyph (propeller-off slash)
    draw_throttle_glyph(x3 - 15.0, false);
    let m_center = Pos2::new(x3 + 17.0, cy + 4.0);
    painter.circle_filled(m_center, 11.0, colors.surface);
    painter.circle_stroke(m_center, 11.0, stroke(1.25, colors.danger));
    painter.circle_stroke(m_center, 3.5, stroke(1.0, colors.fg_muted));
    painter.line_segment(
        [
            Pos2::new(m_center.x - 8.0, m_center.y - 8.0),
            Pos2::new(m_center.x + 8.0, m_center.y + 8.0),
        ],
        stroke(1.5, colors.danger),
    );
    painter.text(
        Pos2::new(m_center.x, m_center.y + 15.0),
        Align2::CENTER_TOP,
        i18n::t(Key::SetupIllNoProps),
        FontId::new(9.5, theme::semibold()),
        colors.danger,
    );

    // Bottom PWM dimension line: 2000 µs (MAX) -> 1000 µs (MIN)
    let dim_y = rect.max.y - 20.0;
    draw_dimension_line(
        &painter,
        Pos2::new(x1, dim_y),
        Pos2::new(x3, dim_y),
        vec2(0.0, 1.0),
        stroke(1.0, colors.fg_muted),
    );
    painter.text(
        Pos2::new(x1, dim_y + 6.0),
        Align2::CENTER_TOP,
        format!("2000 µs ({})", i18n::t(Key::SetupIllEscHigh)),
        FontId::new(9.5, theme::mono()),
        colors.accent,
    );
    painter.text(
        Pos2::new(x3, dim_y + 6.0),
        Align2::CENTER_TOP,
        format!("1000 µs ({})", i18n::t(Key::SetupIllEscLow)),
        FontId::new(9.5, theme::mono()),
        colors.fg_muted,
    );

    response
}

// ---------------------------------------------------------------------------
// 11. Lunar GCS Brand Mark
// ---------------------------------------------------------------------------

const LUNAR_MARK_ASPECT: f32 = 1012.0 / 1043.0;

fn fit_aspect_rect(bounds: Rect, aspect: f32) -> Rect {
    let bw = bounds.width().max(1.0);
    let bh = bounds.height().max(1.0);
    let (w, h) = if bw / bh > aspect {
        (bh * aspect, bh)
    } else {
        (bw, bw / aspect)
    };
    Rect::from_center_size(bounds.center(), vec2(w, h))
}

/// Renders the LUNAR UAV icon SVG inside `rect` tinted with `colors.fg`
/// (single colour, preserving the 1012x1043 aspect ratio, no background tile).
pub fn draw_lunar_mark(ui: &mut Ui, rect: Rect, colors: &ThemeColors) {
    if rect.width() <= 2.0 || rect.height() <= 2.0 {
        return;
    }
    let draw_rect = fit_aspect_rect(rect, LUNAR_MARK_ASPECT);
    egui::Image::new(egui::include_image!(
        "../../assets/brand/lunar-uav-ikon-beyaz.svg"
    ))
    .tint(colors.fg)
    .fit_to_exact_size(draw_rect.size())
    .paint_at(ui, draw_rect);
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_motors_cover_all_required_airframes() {
        let quad_x = frame_motors(1, 1);
        assert_eq!(quad_x.len(), 4);
        assert_eq!(quad_x[0].num, 1);

        let quad_plus = frame_motors(1, 0);
        assert_eq!(quad_plus.len(), 4);
        // Motor 1 right, 2 left, 3 front, 4 rear
        assert!(quad_plus[0].x > 0.5);
        assert!(quad_plus[1].x < -0.5);
        assert!(quad_plus[2].y < -0.5);
        assert!(quad_plus[3].y > 0.5);

        let hexa_x = frame_motors(2, 1);
        assert_eq!(hexa_x.len(), 6);

        let octo_x = frame_motors(3, 1);
        assert_eq!(octo_x.len(), 8);

        let y6 = frame_motors(5, 1);
        assert_eq!(y6.len(), 6);
        assert_eq!(y6.iter().filter(|m| m.coaxial_layer == 1).count(), 3);
        assert_eq!(y6.iter().filter(|m| m.coaxial_layer == -1).count(), 3);
    }

    fn by_num(motors: &[MotorSpec], num: u8) -> MotorSpec {
        *motors.iter().find(|m| m.num == num).expect("motor present")
    }

    #[test]
    fn quad_x_matches_ardupilot_layout() {
        // ArduPilot Quad X: 1 front-right CCW, 2 rear-left CCW, 3 front-left CW, 4 rear-right CW.
        let m = frame_motors(1, 1);
        let (m1, m2, m3, m4) = (by_num(&m, 1), by_num(&m, 2), by_num(&m, 3), by_num(&m, 4));
        assert!(m1.x > 0.5 && m1.y < -0.5 && m1.is_ccw);
        assert!(m2.x < -0.5 && m2.y > 0.5 && m2.is_ccw);
        assert!(m3.x < -0.5 && m3.y < -0.5 && !m3.is_ccw);
        assert!(m4.x > 0.5 && m4.y > 0.5 && !m4.is_ccw);
    }

    #[test]
    fn test_sequence_runs_clockwise_from_nose_and_is_a_permutation() {
        let frames = [
            (1, 0),
            (1, 1),
            (1, 3),
            (1, 12),
            (1, 13),
            (1, 14),
            (2, 0),
            (2, 1),
            (2, 13),
            (3, 0),
            (3, 1),
            (3, 14),
            (14, 0),
            (14, 1),
        ];
        for (class, ftype) in frames {
            let m = frame_motors(class, ftype);
            assert!(!m.is_empty(), "{class}/{ftype}");
            let mut seqs: Vec<u8> = m.iter().map(|x| x.test_seq).collect();
            seqs.sort_unstable();
            let expected: Vec<u8> = (1..=m.len() as u8).collect();
            assert_eq!(seqs, expected, "{class}/{ftype}");
            // Single-rotor frames: test order must follow the clockwise bearing from the nose.
            let mut ordered = m.clone();
            ordered.sort_by_key(|x| x.test_seq);
            let bearing = |x: &MotorSpec| x.x.atan2(-x.y).rem_euclid(std::f32::consts::TAU);
            for w in ordered.windows(2) {
                assert!(bearing(&w[0]) < bearing(&w[1]), "{class}/{ftype}");
            }
            for spec in &m {
                assert_eq!(motor_test_seq(class, ftype, spec.num), Some(spec.test_seq));
                assert_eq!(
                    motor_num_for_test_seq(class, ftype, spec.test_seq),
                    Some(spec.num)
                );
            }
        }
    }

    #[test]
    fn quad_plus_test_order_starts_at_front_motor_3() {
        assert_eq!(motor_test_seq(1, 0, 3), Some(1));
        assert_eq!(motor_test_seq(1, 0, 1), Some(2));
        assert_eq!(motor_num_for_test_seq(1, 0, 1), Some(3));
    }

    #[test]
    fn octaquad_x_pairs_match_ardupilot() {
        let m = frame_motors(4, 1);
        assert_eq!(m.len(), 8);
        // Front-right arm carries motors 1 (upper) and 6 (lower).
        let (m1, m6) = (by_num(&m, 1), by_num(&m, 6));
        assert!((m1.x - m6.x).abs() < 1e-3 && (m1.y - m6.y).abs() < 1e-3);
        assert!(m1.x > 0.5 && m1.y < -0.5);
        assert_eq!((m1.coaxial_layer, m6.coaxial_layer), (1, -1));
        assert!(m1.is_ccw && !m6.is_ccw);
    }

    #[test]
    fn unsupported_frames_have_no_guessed_diagram() {
        assert!(frame_motors(6, 0).is_empty()); // heli
        assert!(frame_motors(7, 0).is_empty()); // tri
        assert!(frame_motors(1, 4).is_empty()); // quad V-tail
        assert!(motor_test_seq(6, 0, 1).is_none());
    }

    #[test]
    fn pwm_to_unit_clamps_bounds() {
        assert_eq!(pwm_to_unit(800), 0.0);
        assert_eq!(pwm_to_unit(1000), 0.0);
        assert!((pwm_to_unit(1500) - 0.5).abs() < 1e-6);
        assert_eq!(pwm_to_unit(2000), 1.0);
        assert_eq!(pwm_to_unit(2400), 1.0);
    }

    #[test]
    fn accel_pose_info_has_all_six_poses() {
        for p in 1..=6 {
            let (title, hint) = accel_pose_info(p);
            assert!(!title.is_empty());
            assert!(!hint.is_empty());
        }
    }

    #[test]
    fn lunar_mark_fit_rect_preserves_aspect_ratio() {
        let bounds = Rect::from_min_size(Pos2::new(10.0, 20.0), vec2(40.0, 40.0));
        let fitted = fit_aspect_rect(bounds, LUNAR_MARK_ASPECT);
        assert!((fitted.center() - bounds.center()).length() < 1e-4);
        assert!((fitted.width() / fitted.height() - LUNAR_MARK_ASPECT).abs() < 1e-4);
        assert!(fitted.width() <= bounds.width() + 1e-4);
        assert!(fitted.height() <= bounds.height() + 1e-4);
    }

    #[test]
    fn flight_mode_bands_cover_six_contiguous_slots() {
        assert_eq!(FLIGHT_MODE_BANDS.len(), 6);
        assert_eq!(FLIGHT_MODE_BANDS[0].0, 1000);
        assert_eq!(FLIGHT_MODE_BANDS[5].1, 2000);
        for pair in FLIGHT_MODE_BANDS.windows(2) {
            assert_eq!(pair[0].1 + 1, pair[1].0);
        }
    }
}
