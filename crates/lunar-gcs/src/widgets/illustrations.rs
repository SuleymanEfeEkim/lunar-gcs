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

fn draw_curved_rotation_arrow(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    is_ccw: bool,
    stroke: Stroke,
) {
    // Arc spans ~220 deg on the upper-side of the motor circle.
    let (start_a, end_a) = if is_ccw {
        (-0.20 * PI, -1.38 * PI)
    } else {
        (-0.80 * PI, 0.38 * PI)
    };
    draw_arc(painter, center, radius, start_a, end_a, 16, stroke);

    let tip = Pos2::new(
        center.x + end_a.cos() * radius,
        center.y + end_a.sin() * radius,
    );
    // Tangent along angle increment: (-sin, cos); negate for CCW (decreasing angle).
    let tangent = if is_ccw {
        vec2(end_a.sin(), -end_a.cos())
    } else {
        vec2(-end_a.sin(), end_a.cos())
    };
    draw_arrow_head(painter, tip, tangent, 4.5, stroke.color);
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

/// Top-down airframe diagram showing arms, numbered ArduPilot motors, rotation arcs (CW/CCW),
/// and nose direction arrow.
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
    let center = Pos2::new(rect.center().x, rect.center().y + 4.0);
    let min_dim = rect.width().min(rect.height() - 20.0).max(60.0);
    let arm_r = min_dim * 0.36;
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
    let motor_r = if is_octo { 11.0 } else { 13.0 };

    let frame_stroke_col = if state.highlight_frame {
        colors.accent
    } else {
        colors.fg_muted
    };

    // Subtle outer reference ring
    painter.circle_stroke(center, arm_r + motor_r + 10.0, stroke(1.0, colors.border));

    // Draw arms first (deduplicate coaxial arm endpoints)
    if state.frame_class == 1 && state.frame_type == 3 {
        // Quad H crossbar + vertical rails
        let rail_x = std::f32::consts::FRAC_1_SQRT_2 * arm_r;
        let rail_y = std::f32::consts::FRAC_1_SQRT_2 * arm_r;
        painter.line_segment(
            [
                Pos2::new(center.x - rail_x, center.y),
                Pos2::new(center.x + rail_x, center.y),
            ],
            stroke(2.0, frame_stroke_col),
        );
        painter.line_segment(
            [
                Pos2::new(center.x - rail_x, center.y - rail_y),
                Pos2::new(center.x - rail_x, center.y + rail_y),
            ],
            stroke(2.0, frame_stroke_col),
        );
        painter.line_segment(
            [
                Pos2::new(center.x + rail_x, center.y - rail_y),
                Pos2::new(center.x + rail_x, center.y + rail_y),
            ],
            stroke(2.0, frame_stroke_col),
        );
    } else {
        for m in &motors {
            if m.coaxial_layer == -1 {
                continue;
            }
            let pos = Pos2::new(center.x + m.x * arm_r, center.y + m.y * arm_r);
            let is_hl = state.highlight_motor == Some(m.num);
            let arm_col = if is_hl {
                colors.accent
            } else {
                frame_stroke_col
            };
            painter.line_segment([center, pos], stroke(2.0, arm_col));
        }
    }

    // Center hub / fuselage
    let hub_rect = Rect::from_center_size(center, vec2(26.0, 30.0));
    painter.rect(
        hub_rect,
        CornerRadius::same(7),
        colors.surface,
        stroke(1.75, frame_stroke_col),
        egui::StrokeKind::Inside,
    );

    // Nose forward arrow
    let nose_col = if state.highlight_frame {
        colors.accent
    } else {
        colors.info
    };
    draw_vector_arrow(
        &painter,
        Pos2::new(center.x, center.y + 5.0),
        Pos2::new(center.x, center.y - 22.0),
        stroke(2.0, nose_col),
        6.0,
    );
    painter.text(
        Pos2::new(center.x, center.y - 26.0),
        Align2::CENTER_BOTTOM,
        i18n::t(Key::SetupIllFront),
        FontId::new(10.5, theme::semibold()),
        nose_col,
    );

    // Draw motors
    for m in &motors {
        let coaxial_shift = match m.coaxial_layer {
            1 => vec2(-5.5, -5.5),
            -1 => vec2(6.5, 6.5),
            _ => Vec2::ZERO,
        };
        let pos = Pos2::new(center.x + m.x * arm_r, center.y + m.y * arm_r) + coaxial_shift;
        let is_selected = state.highlight_motor == Some(m.num);

        let ring_col = if is_selected {
            colors.accent
        } else if state.highlight_frame {
            if m.is_ccw { colors.info } else { colors.ok }
        } else {
            colors.fg_muted
        };

        let fill_col = if is_selected {
            colors.accent.gamma_multiply(0.18)
        } else {
            colors.surface
        };

        // Curved rotation arrow around the motor
        if m.coaxial_layer != -1 || is_selected {
            let arc_r = motor_r + 5.0;
            draw_curved_rotation_arrow(&painter, pos, arc_r, m.is_ccw, stroke(1.5, ring_col));
        }

        painter.circle_filled(pos, motor_r, fill_col);
        painter.circle_stroke(
            pos,
            motor_r,
            stroke(if is_selected { 2.0 } else { 1.5 }, ring_col),
        );

        let num_col = if is_selected {
            colors.accent
        } else {
            colors.fg
        };
        painter.text(
            pos,
            Align2::CENTER_CENTER,
            format!("{}", m.num),
            FontId::new(11.0, theme::mono()),
            num_col,
        );

        // CW / CCW label only for non-coaxial or highlighted motor to keep diagram crisp
        if m.coaxial_layer == 0 && !is_octo {
            let dir_txt = if m.is_ccw { "CCW" } else { "CW" };
            let label_y = if m.y < 0.0 {
                pos.y - motor_r - 9.0
            } else {
                pos.y + motor_r + 9.0
            };
            painter.text(
                Pos2::new(pos.x, label_y),
                Align2::CENTER_CENTER,
                dir_txt,
                FontId::new(9.5, FontFamily::Proportional),
                ring_col,
            );
        }
    }

    // Top-left frame label
    painter.text(
        Pos2::new(rect.min.x + 6.0, rect.min.y + 6.0),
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
) {
    let c = rect.center();
    let s = (rect.width().min(rect.height()) * 0.36).max(10.0);
    let sw = if s > 22.0 { 2.0 } else { 1.5 };

    // Ground reference line near bottom
    let ground_y = rect.max.y - 4.0;
    painter.line_segment(
        [
            Pos2::new(rect.min.x + 6.0, ground_y),
            Pos2::new(rect.max.x - 6.0, ground_y),
        ],
        stroke(1.0, ground_col),
    );

    match pose {
        // 1: Level (3D-ish side-oblique resting on skids)
        1 => {
            let cy = c.y - 1.0;
            // Landing skids
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.45, cy + s * 0.42),
                    Pos2::new(c.x + s * 0.45, cy + s * 0.42),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.28, cy + s * 0.12),
                    Pos2::new(c.x - s * 0.36, cy + s * 0.42),
                ],
                stroke(sw * 0.8, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.28, cy + s * 0.12),
                    Pos2::new(c.x + s * 0.36, cy + s * 0.42),
                ],
                stroke(sw * 0.8, stroke_col),
            );
            // Main arms
            painter.line_segment(
                [Pos2::new(c.x - s, cy), Pos2::new(c.x + s, cy)],
                stroke(sw, stroke_col),
            );
            // Rotor discs
            for rx in [-s, s] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + rx - s * 0.28, cy - s * 0.22),
                        Pos2::new(c.x + rx + s * 0.28, cy - s * 0.22),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [Pos2::new(c.x + rx, cy), Pos2::new(c.x + rx, cy - s * 0.22)],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            // Body + nose pointer on right
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x, cy), vec2(s * 0.65, s * 0.26)),
                CornerRadius::same(3),
                stroke_col,
            );
            draw_arrow_head(
                painter,
                Pos2::new(c.x + s * 0.56, cy),
                vec2(1.0, 0.0),
                4.5,
                nose_col,
            );
        }
        // 2: Left side (rolled 90 deg onto left arms)
        2 => {
            painter.line_segment(
                [Pos2::new(c.x, c.y - s * 0.9), Pos2::new(c.x, c.y + s * 0.9)],
                stroke(sw, stroke_col),
            );
            // Skids sticking out to the right
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.14, c.y - s * 0.3),
                    Pos2::new(c.x + s * 0.42, c.y - s * 0.38),
                ],
                stroke(sw * 0.8, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.14, c.y + s * 0.3),
                    Pos2::new(c.x + s * 0.42, c.y + s * 0.38),
                ],
                stroke(sw * 0.8, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.42, c.y - s * 0.42),
                    Pos2::new(c.x + s * 0.42, c.y + s * 0.42),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            // Rotors on the left
            for ry in [-s * 0.88, s * 0.88] {
                painter.line_segment(
                    [
                        Pos2::new(c.x - s * 0.22, c.y + ry - s * 0.22),
                        Pos2::new(c.x - s * 0.22, c.y + ry + s * 0.22),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x, c.y + ry),
                        Pos2::new(c.x - s * 0.22, c.y + ry),
                    ],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            painter.rect_filled(
                Rect::from_center_size(c, vec2(s * 0.26, s * 0.62)),
                CornerRadius::same(3),
                stroke_col,
            );
            draw_arrow_head(
                painter,
                Pos2::new(c.x - s * 0.52, c.y),
                vec2(-1.0, 0.0),
                4.5,
                nose_col,
            );
        }
        // 3: Right side (rolled 90 deg onto right arms)
        3 => {
            painter.line_segment(
                [Pos2::new(c.x, c.y - s * 0.9), Pos2::new(c.x, c.y + s * 0.9)],
                stroke(sw, stroke_col),
            );
            // Skids sticking out to the left
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.14, c.y - s * 0.3),
                    Pos2::new(c.x - s * 0.42, c.y - s * 0.38),
                ],
                stroke(sw * 0.8, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.14, c.y + s * 0.3),
                    Pos2::new(c.x - s * 0.42, c.y + s * 0.38),
                ],
                stroke(sw * 0.8, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.42, c.y - s * 0.42),
                    Pos2::new(c.x - s * 0.42, c.y + s * 0.42),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            // Rotors on the right
            for ry in [-s * 0.88, s * 0.88] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + s * 0.22, c.y + ry - s * 0.22),
                        Pos2::new(c.x + s * 0.22, c.y + ry + s * 0.22),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x, c.y + ry),
                        Pos2::new(c.x + s * 0.22, c.y + ry),
                    ],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            painter.rect_filled(
                Rect::from_center_size(c, vec2(s * 0.26, s * 0.62)),
                CornerRadius::same(3),
                stroke_col,
            );
            draw_arrow_head(
                painter,
                Pos2::new(c.x + s * 0.52, c.y),
                vec2(1.0, 0.0),
                4.5,
                nose_col,
            );
        }
        // 4: Nose down
        4 => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - s * 0.85),
                    Pos2::new(c.x, c.y + s * 0.65),
                ],
                stroke(sw, stroke_col),
            );
            for ry in [-s * 0.78, s * 0.55] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + s * 0.22, c.y + ry - s * 0.2),
                        Pos2::new(c.x + s * 0.22, c.y + ry + s * 0.2),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x, c.y + ry),
                        Pos2::new(c.x + s * 0.22, c.y + ry),
                    ],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x, c.y - s * 0.1), vec2(s * 0.26, s * 0.58)),
                CornerRadius::same(3),
                stroke_col,
            );
            // Downward nose arrow
            draw_vector_arrow(
                painter,
                Pos2::new(c.x - s * 0.45, c.y - s * 0.45),
                Pos2::new(c.x - s * 0.45, c.y + s * 0.55),
                stroke(sw, nose_col),
                5.0,
            );
        }
        // 5: Nose up
        5 => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - s * 0.65),
                    Pos2::new(c.x, c.y + s * 0.85),
                ],
                stroke(sw, stroke_col),
            );
            for ry in [-s * 0.55, s * 0.78] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + s * 0.22, c.y + ry - s * 0.2),
                        Pos2::new(c.x + s * 0.22, c.y + ry + s * 0.2),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x, c.y + ry),
                        Pos2::new(c.x + s * 0.22, c.y + ry),
                    ],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x, c.y + s * 0.1), vec2(s * 0.26, s * 0.58)),
                CornerRadius::same(3),
                stroke_col,
            );
            // Upward nose arrow
            draw_vector_arrow(
                painter,
                Pos2::new(c.x - s * 0.45, c.y + s * 0.55),
                Pos2::new(c.x - s * 0.45, c.y - s * 0.45),
                stroke(sw, nose_col),
                5.0,
            );
        }
        // 6: On its back (inverted)
        _ => {
            let cy = c.y + 2.0;
            // Skids pointing UP
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.45, cy - s * 0.42),
                    Pos2::new(c.x + s * 0.45, cy - s * 0.42),
                ],
                stroke(sw * 0.85, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.28, cy - s * 0.12),
                    Pos2::new(c.x - s * 0.36, cy - s * 0.42),
                ],
                stroke(sw * 0.8, stroke_col),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.28, cy - s * 0.12),
                    Pos2::new(c.x + s * 0.36, cy - s * 0.42),
                ],
                stroke(sw * 0.8, stroke_col),
            );
            painter.line_segment(
                [Pos2::new(c.x - s, cy), Pos2::new(c.x + s, cy)],
                stroke(sw, stroke_col),
            );
            for rx in [-s, s] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + rx - s * 0.28, cy + s * 0.22),
                        Pos2::new(c.x + rx + s * 0.28, cy + s * 0.22),
                    ],
                    stroke(sw, stroke_col),
                );
                painter.line_segment(
                    [Pos2::new(c.x + rx, cy), Pos2::new(c.x + rx, cy + s * 0.22)],
                    stroke(sw * 0.85, stroke_col),
                );
            }
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x, cy), vec2(s * 0.65, s * 0.26)),
                CornerRadius::same(3),
                stroke_col,
            );
        }
    }
}

/// Draws one small accel pose tile (drone drawing + pose number + done check).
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
            colors.accent.gamma_multiply(0.14),
            stroke(1.5, colors.accent),
            colors.accent,
        )
    } else if done {
        (colors.ok_bg, stroke(1.0, colors.ok), colors.ok)
    } else {
        (colors.surface, stroke(1.0, colors.border), colors.fg_muted)
    };

    painter.rect(
        rect,
        CornerRadius::same(8),
        fill,
        border_stroke,
        egui::StrokeKind::Inside,
    );

    // Top row inside tile: pose number left, check icon right if done
    painter.text(
        Pos2::new(rect.min.x + 5.0, rect.min.y + 4.0),
        Align2::LEFT_TOP,
        format!("{pose}"),
        FontId::new(10.0, theme::mono()),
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
            Pos2::new(rect.max.x - 5.0, rect.min.y + 4.0),
            Align2::RIGHT_TOP,
            icons::CHECK,
            FontId::proportional(10.5),
            colors.ok,
        );
    }

    let glyph_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 2.0, rect.min.y + 16.0),
        Pos2::new(rect.max.x - 2.0, rect.max.y - 4.0),
    );
    let nose_col = if active { colors.accent } else { stroke_col };
    draw_drone_pose_glyph(
        &painter,
        glyph_rect,
        pose,
        stroke_col,
        nose_col,
        colors.border,
    );

    response
}

/// Renders the accel illustration panel: large preview of the active pose on top + 6-tile row below.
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
    let top_h = (rect.height() - 72.0).max(56.0);
    let preview_rect = Rect::from_min_size(rect.min, vec2(rect.width(), top_h));
    let (pose_title, pose_hint) = accel_pose_info(active_pose);

    // Top preview title + hint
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
        Pos2::new(preview_rect.center().x, preview_rect.min.y + 4.0),
        Align2::CENTER_TOP,
        header_txt,
        FontId::new(13.0, theme::semibold()),
        title_col,
    );
    if !all_done {
        painter.text(
            Pos2::new(preview_rect.center().x, preview_rect.min.y + 22.0),
            Align2::CENTER_TOP,
            pose_hint,
            FontId::new(11.5, FontFamily::Proportional),
            colors.fg_muted,
        );
    }

    let big_glyph_rect = Rect::from_min_max(
        Pos2::new(preview_rect.min.x + 12.0, preview_rect.min.y + 38.0),
        Pos2::new(preview_rect.max.x - 12.0, preview_rect.max.y - 6.0),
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
        if is_running {
            colors.accent
        } else {
            colors.info
        },
        colors.border,
    );

    // Bottom 6-tile row
    let row_y = rect.max.y - 62.0;
    let gap = 4.0_f32;
    let tile_w = ((rect.width() - gap * 5.0) / 6.0).max(28.0);
    let tile_h = 60.0;

    for pos in 1..=6_u32 {
        let is_active = is_running && accel_pos == Some(pos);
        let is_done = all_done || (is_running && accel_pos.is_some_and(|p| p > pos));
        let tx = rect.min.x + (pos - 1) as f32 * (tile_w + gap);
        let tile_rect = Rect::from_min_size(Pos2::new(tx, row_y), vec2(tile_w, tile_h));

        ui.scope_builder(egui::UiBuilder::new().max_rect(tile_rect), |ui| {
            draw_accel_pose(ui, tile_rect.size(), colors, pos, is_active, is_done);
        });
    }

    response
}

// ---------------------------------------------------------------------------
// 3. Compass Dance Illustration
// ---------------------------------------------------------------------------

/// Draws the compass calibration "dance" diagram: drone with 3-axis rotation arrows
/// and an optional real progress ring (`None` -> no ring drawn).
pub fn draw_compass_dance(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    progress: Option<f32>,
    status: CompassCalUiStatus,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let center = rect.center();
    let r = (rect.width().min(rect.height()) * 0.40).max(28.0);

    let is_running = status == CompassCalUiStatus::Running;
    let is_done = matches!(
        status,
        CompassCalUiStatus::Success | CompassCalUiStatus::WaitingAccept
    );
    let is_failed = status == CompassCalUiStatus::Failed;

    // Progress ring ONLY when real progress exists (None -> no ring).
    if let Some(frac) = progress {
        let clamped = if frac.is_finite() {
            frac.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let ring_r = r + 6.0;
        painter.circle_stroke(center, ring_r, stroke(3.5, colors.border));
        if clamped > 0.0 {
            let ring_col = if is_done || clamped >= 0.999 {
                colors.ok
            } else if is_failed {
                colors.danger
            } else {
                colors.accent
            };
            let start = -PI * 0.5;
            let end = start + clamped * 2.0 * PI;
            draw_arc(
                &painter,
                center,
                ring_r,
                start,
                end,
                48,
                stroke(4.0, ring_col),
            );
        }

        let pct = (clamped * 100.0).round() as u8;
        painter.text(
            Pos2::new(rect.max.x - 6.0, rect.min.y + 6.0),
            Align2::RIGHT_TOP,
            format!("%{pct}"),
            FontId::new(12.0, theme::mono()),
            if is_done { colors.ok } else { colors.accent },
        );
    }

    let arrow_col = if is_done {
        colors.ok
    } else if is_running {
        colors.accent
    } else {
        colors.fg_muted
    };

    // Tilted yaw / roll / pitch rotation ellipses around drone
    let mut yaw_pts = Vec::with_capacity(28);
    for i in 0..=26 {
        let a = -0.15 * PI + (i as f32 / 26.0) * 1.55 * PI;
        yaw_pts.push(Pos2::new(
            center.x + a.cos() * r * 0.85,
            center.y + a.sin() * r * 0.30,
        ));
    }
    painter.add(Shape::line(yaw_pts.clone(), stroke(1.5, arrow_col)));
    if let (Some(&p_prev), Some(&p_last)) =
        (yaw_pts.get(yaw_pts.len().saturating_sub(2)), yaw_pts.last())
    {
        draw_arrow_head(&painter, p_last, p_last - p_prev, 5.0, arrow_col);
    }

    let mut roll_pts = Vec::with_capacity(28);
    for i in 0..=26 {
        let a = 0.25 * PI + (i as f32 / 26.0) * 1.45 * PI;
        roll_pts.push(Pos2::new(
            center.x + a.cos() * r * 0.34,
            center.y + a.sin() * r * 0.82,
        ));
    }
    painter.add(Shape::line(roll_pts.clone(), stroke(1.5, arrow_col)));
    if let (Some(&p_prev), Some(&p_last)) = (
        roll_pts.get(roll_pts.len().saturating_sub(2)),
        roll_pts.last(),
    ) {
        draw_arrow_head(&painter, p_last, p_last - p_prev, 5.0, arrow_col);
    }

    // Center drone silhouette
    let drone_col = if is_done {
        colors.ok
    } else if is_running {
        colors.fg
    } else {
        colors.fg_muted
    };
    let arm = r * 0.42;
    for (dx, dy) in [(-1.0, -0.7), (1.0, -0.7), (-1.0, 0.7), (1.0, 0.7)] {
        let tip = Pos2::new(center.x + dx * arm, center.y + dy * arm);
        painter.line_segment([center, tip], stroke(2.0, drone_col));
        painter.circle_stroke(tip, 6.0, stroke(1.5, drone_col));
    }
    painter.rect_filled(
        Rect::from_center_size(center, vec2(14.0, 18.0)),
        CornerRadius::same(4),
        drone_col,
    );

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
) {
    painter.rect(
        box_rect,
        CornerRadius::same(8),
        colors.surface,
        stroke(1.5, colors.border),
        egui::StrokeKind::Inside,
    );

    let pad = 10.0;
    let inner = box_rect.shrink(pad);
    let c = inner.center();

    // Center crosshairs
    painter.line_segment(
        [Pos2::new(inner.min.x, c.y), Pos2::new(inner.max.x, c.y)],
        stroke(1.0, colors.border),
    );
    painter.line_segment(
        [Pos2::new(c.x, inner.min.y), Pos2::new(c.x, inner.max.y)],
        stroke(1.0, colors.border),
    );

    // Min/max envelope seen so far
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
            CornerRadius::same(3),
            colors.info.gamma_multiply(0.14),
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
    painter.line_segment([c, stick_pos], stroke(1.5, dot_col));
    painter.circle_filled(stick_pos, 6.0, dot_col);
    painter.circle_stroke(stick_pos, 6.0, stroke(1.5, colors.surface));
}

/// Two RC gimbal boxes (Left: Throttle/Yaw, Right: Pitch/Roll) with live stick dots and min/max envelopes.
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
    let gap = 16.0_f32;
    let label_h = 34.0_f32;
    let max_box_w = ((rect.width() - gap) * 0.5).max(40.0);
    let max_box_h = (rect.height() - label_h).max(40.0);
    let box_side = max_box_w.min(max_box_h);

    let total_w = box_side * 2.0 + gap;
    let start_x = rect.center().x - total_w * 0.5;
    let start_y = rect.min.y + ((rect.height() - label_h - box_side) * 0.5).max(0.0);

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
    );

    painter.text(
        Pos2::new(left_rect.center().x, left_rect.max.y + 6.0),
        Align2::CENTER_TOP,
        i18n::t(Key::SetupIllThrottleYaw),
        FontId::new(11.5, theme::semibold()),
        colors.fg,
    );
    painter.text(
        Pos2::new(right_rect.center().x, right_rect.max.y + 6.0),
        Align2::CENTER_TOP,
        "Pitch / Roll",
        FontId::new(11.5, theme::semibold()),
        colors.fg,
    );

    if state.live {
        painter.text(
            Pos2::new(left_rect.center().x, left_rect.max.y + 21.0),
            Align2::CENTER_TOP,
            format!("{} / {}", state.throttle, state.yaw),
            FontId::new(10.5, theme::mono()),
            colors.fg_muted,
        );
        painter.text(
            Pos2::new(right_rect.center().x, right_rect.max.y + 21.0),
            Align2::CENTER_TOP,
            format!("{} / {}", state.pitch, state.roll),
            FontId::new(10.5, theme::mono()),
            colors.fg_muted,
        );
    } else {
        painter.text(
            Pos2::new(rect.center().x, left_rect.max.y + 21.0),
            Align2::CENTER_TOP,
            i18n::t(Key::SetupIllWaitingLiveChannel),
            FontId::new(11.0, FontFamily::Proportional),
            colors.fg_muted,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 5. Level Board & Spirit Level Illustration
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevelBoardState {
    pub roll_deg: Option<f32>,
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

/// Drone sitting on a level surface with a spirit level bubble and sensor status dots.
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
    let cx = rect.center().x;
    let surface_y = rect.min.y + rect.height() * 0.46;

    // Level table surface
    let half_table = (rect.width() * 0.42).min(115.0);
    painter.line_segment(
        [
            Pos2::new(cx - half_table, surface_y),
            Pos2::new(cx + half_table, surface_y),
        ],
        stroke(2.0, colors.fg_muted),
    );
    // Subtle surface ticks
    for i in -3..=3 {
        let tx = cx + i as f32 * (half_table * 0.28);
        painter.line_segment(
            [
                Pos2::new(tx, surface_y),
                Pos2::new(tx - 4.0, surface_y + 5.0),
            ],
            stroke(1.0, colors.border),
        );
    }

    // Drone resting on surface (rotate slightly by real roll_deg if available & not yet levelled)
    let roll_rad = if state.level_status == CalibStatus::Success {
        0.0
    } else {
        state
            .roll_deg
            .filter(|v| v.is_finite())
            .map(|d| d.clamp(-18.0, 18.0).to_radians())
            .unwrap_or(0.0)
    };
    let rot = |dx: f32, dy: f32, pivot: Pos2| -> Pos2 {
        let c = roll_rad.cos();
        let s = roll_rad.sin();
        Pos2::new(pivot.x + dx * c - dy * s, pivot.y + dx * s + dy * c)
    };
    let pivot = Pos2::new(cx, surface_y - 24.0);
    let drone_col = if state.level_status == CalibStatus::Success {
        colors.ok
    } else {
        colors.fg
    };

    // Landing skids + arms
    painter.line_segment(
        [rot(-30.0, 22.0, pivot), rot(30.0, 22.0, pivot)],
        stroke(1.5, drone_col),
    );
    painter.line_segment(
        [rot(-18.0, 6.0, pivot), rot(-24.0, 22.0, pivot)],
        stroke(1.5, drone_col),
    );
    painter.line_segment(
        [rot(18.0, 6.0, pivot), rot(24.0, 22.0, pivot)],
        stroke(1.5, drone_col),
    );
    painter.line_segment(
        [rot(-58.0, 0.0, pivot), rot(58.0, 0.0, pivot)],
        stroke(2.0, drone_col),
    );
    for sx in [-58.0_f32, 58.0] {
        painter.line_segment(
            [rot(sx, 0.0, pivot), rot(sx, -12.0, pivot)],
            stroke(1.5, drone_col),
        );
        painter.line_segment(
            [rot(sx - 16.0, -12.0, pivot), rot(sx + 16.0, -12.0, pivot)],
            stroke(2.0, drone_col),
        );
    }
    painter.rect_filled(
        Rect::from_center_size(pivot, vec2(34.0, 14.0)),
        CornerRadius::same(4),
        drone_col,
    );

    // Spirit level tube
    let tube_w = (rect.width() * 0.58).min(168.0);
    let tube_h = 22.0_f32;
    let tube_rect = Rect::from_center_size(Pos2::new(cx, surface_y + 28.0), vec2(tube_w, tube_h));
    painter.rect(
        tube_rect,
        CornerRadius::same(11),
        colors.surface,
        stroke(1.5, colors.border),
        egui::StrokeKind::Inside,
    );
    // Center tick lines
    for dx in [-11.0_f32, 11.0] {
        painter.line_segment(
            [
                Pos2::new(cx + dx, tube_rect.min.y + 2.0),
                Pos2::new(cx + dx, tube_rect.max.y - 2.0),
            ],
            stroke(1.25, colors.fg_muted),
        );
    }
    let bubble_offset = state
        .roll_deg
        .filter(|v| v.is_finite())
        .map(|d| (d.clamp(-25.0, 25.0) / 25.0) * (tube_w * 0.36))
        .unwrap_or(0.0);
    let bubble_col = if state.level_status == CalibStatus::Success {
        colors.ok
    } else if state.roll_deg.is_some_and(|d| d.abs() >= 2.0) {
        colors.accent
    } else if state.roll_deg.is_some() {
        colors.ok
    } else {
        colors.fg_muted
    };
    let bubble_rect = Rect::from_center_size(
        Pos2::new(cx + bubble_offset, tube_rect.center().y),
        vec2(18.0, 12.0),
    );
    painter.rect_filled(bubble_rect, CornerRadius::same(6), bubble_col);

    // Sensor status pills row at bottom
    let chips = [
        (i18n::t(Key::SetupIllLevel), state.level_status),
        ("Gyro", state.gyro_status),
        ("Baro", state.baro_status),
    ];
    let chip_y = rect.max.y - 14.0;
    let spacing = (rect.width() / 3.0).min(86.0);
    for (idx, (lbl, st)) in chips.into_iter().enumerate() {
        let chip_x = cx + (idx as f32 - 1.0) * spacing;
        let col = calib_status_color(st, colors);
        painter.circle_filled(Pos2::new(chip_x - 22.0, chip_y), 4.0, col);
        painter.text(
            Pos2::new(chip_x - 14.0, chip_y),
            Align2::LEFT_CENTER,
            lbl,
            FontId::new(11.5, FontFamily::Proportional),
            colors.fg_muted,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 6. Battery -> Power Module -> Flight Controller Diagram
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatteryMonitorState {
    pub monitor_type: i32,
    pub voltage_v: Option<f32>,
    pub current_a: Option<f32>,
}

/// Line diagram: Battery -> Power Module -> Flight Controller.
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
    let cy = rect.center().y;
    let active = state.monitor_type != 0;
    let line_col = if active {
        colors.accent
    } else {
        colors.fg_muted
    };

    let margin_x = 14.0;
    let usable_w = (rect.width() - margin_x * 2.0).max(160.0);
    let node_w = (usable_w * 0.24).clamp(52.0, 68.0);
    let node_h = 46.0_f32;

    let x1 = rect.min.x + margin_x + node_w * 0.5;
    let x2 = rect.center().x;
    let x3 = rect.max.x - margin_x - node_w * 0.5;

    let r1 = Rect::from_center_size(Pos2::new(x1, cy), vec2(node_w, node_h));
    let r2 = Rect::from_center_size(Pos2::new(x2, cy), vec2(node_w, node_h));
    let r3 = Rect::from_center_size(Pos2::new(x3, cy), vec2(node_w, node_h));

    // Connections (power + sense)
    draw_vector_arrow(
        &painter,
        Pos2::new(r1.max.x + 2.0, cy),
        Pos2::new(r2.min.x - 3.0, cy),
        stroke(2.0, line_col),
        5.5,
    );
    draw_vector_arrow(
        &painter,
        Pos2::new(r2.max.x + 2.0, cy - 8.0),
        Pos2::new(r3.min.x - 3.0, cy - 8.0),
        stroke(2.0, line_col),
        5.5,
    );
    // Sense line (V/A)
    let sense_col = if state.monitor_type >= 3 {
        colors.info
    } else {
        colors.border
    };
    draw_dashed_line(
        &painter,
        Pos2::new(r2.max.x + 2.0, cy + 10.0),
        Pos2::new(r3.min.x - 3.0, cy + 10.0),
        4.0,
        3.0,
        stroke(1.5, sense_col),
    );
    draw_arrow_head(
        &painter,
        Pos2::new(r3.min.x - 3.0, cy + 10.0),
        vec2(1.0, 0.0),
        4.5,
        sense_col,
    );

    // 1. Battery node
    painter.rect(
        r1,
        CornerRadius::same(8),
        colors.surface,
        stroke(1.5, colors.fg_muted),
        egui::StrokeKind::Inside,
    );
    // Battery terminals on top
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(r1.min.x + 10.0, r1.min.y - 4.0), vec2(8.0, 4.0)),
        CornerRadius::same(1),
        colors.danger,
    );
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(r1.max.x - 18.0, r1.min.y - 4.0), vec2(8.0, 4.0)),
        CornerRadius::same(1),
        colors.fg_muted,
    );
    // Cell bars inside battery
    for i in 0..3 {
        let bx = r1.min.x + 10.0 + i as f32 * 12.0;
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(bx, r1.center().y - 8.0), vec2(8.0, 16.0)),
            CornerRadius::same(2),
            if active { colors.ok } else { colors.fg_muted },
        );
    }

    // 2. Power Module node
    painter.rect(
        r2,
        CornerRadius::same(8),
        if active {
            colors.accent.gamma_multiply(0.14)
        } else {
            colors.surface
        },
        stroke(1.5, line_col),
        egui::StrokeKind::Inside,
    );
    painter.text(
        r2.center(),
        Align2::CENTER_CENTER,
        "V / A",
        FontId::new(11.5, theme::mono()),
        line_col,
    );

    // 3. Flight Controller node
    painter.rect(
        r3,
        CornerRadius::same(8),
        colors.surface,
        stroke(1.5, colors.fg_muted),
        egui::StrokeKind::Inside,
    );
    painter.rect(
        Rect::from_center_size(r3.center(), vec2(20.0, 20.0)),
        CornerRadius::same(3),
        colors.surface2,
        stroke(1.25, colors.fg_muted),
        egui::StrokeKind::Inside,
    );
    painter.text(
        r3.center(),
        Align2::CENTER_CENTER,
        "FC",
        FontId::new(10.0, theme::semibold()),
        colors.fg,
    );

    // Bottom labels
    for (r, lbl) in [
        (r1, i18n::t(Key::KpiLabelBattery)),
        (r2, i18n::t(Key::SetupIllPowerModule)),
        (r3, i18n::t(Key::ConnPortAutopilot)),
    ] {
        painter.text(
            Pos2::new(r.center().x, r.max.y + 8.0),
            Align2::CENTER_TOP,
            lbl,
            FontId::new(11.0, FontFamily::Proportional),
            colors.fg_muted,
        );
    }

    // Top live telemetry readout if present (no fake values when None)
    let live_text = match (state.voltage_v, state.current_a) {
        (Some(v), Some(a)) => Some(format!("{v:.2} V   {a:.2} A")),
        (Some(v), None) => Some(format!("{v:.2} V")),
        (None, Some(a)) => Some(format!("{a:.2} A")),
        (None, None) => None,
    };
    if let Some(txt) = live_text {
        painter.text(
            Pos2::new(rect.center().x, r2.min.y - 16.0),
            Align2::CENTER_BOTTOM,
            txt,
            FontId::new(12.5, theme::mono()),
            colors.ok,
        );
    } else {
        let status_txt = if active {
            i18n::t(Key::SetupIllMonitoringOn)
        } else {
            i18n::t(Key::SetupIllMonitoringOff)
        };
        painter.text(
            Pos2::new(rect.center().x, r2.min.y - 16.0),
            Align2::CENTER_BOTTOM,
            status_txt,
            FontId::new(11.5, FontFamily::Proportional),
            colors.fg_muted,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 7. Failsafe Flow Diagram
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FailsafeFlowState {
    pub thr_enabled: bool,
    pub gcs_enabled: bool,
    pub batt_enabled: bool,
    pub fence_enabled: bool,
    pub thr_value: i32,
    pub fence_alt_max: i32,
    pub action_label: &'static str,
}

fn draw_flow_chip(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    active: bool,
    tone_color: Color32,
    colors: &ThemeColors,
    mono_text: bool,
) {
    let fill = if active {
        tone_color.gamma_multiply(0.14)
    } else {
        colors.surface
    };
    let border = if active { tone_color } else { colors.border };
    let fg = if active { colors.fg } else { colors.fg_muted };
    painter.rect(
        rect,
        CornerRadius::same(8),
        fill,
        stroke(if active { 1.5 } else { 1.0 }, border),
        egui::StrokeKind::Inside,
    );
    let font = if mono_text {
        FontId::new(11.0, theme::mono())
    } else {
        FontId::new(11.0, theme::semibold())
    };
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
}

/// Flow diagram: triggers (Sinyal kaybı / Batarya / Çit) -> bekle/eşik -> RTL/İniş.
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
    let any_active =
        state.thr_enabled || state.gcs_enabled || state.batt_enabled || state.fence_enabled;

    let col1_x = rect.min.x + 4.0;
    let col1_w = (rect.width() * 0.34).clamp(76.0, 102.0);
    let col2_w = (rect.width() * 0.24).clamp(56.0, 74.0);
    let col3_w = (rect.width() * 0.26).clamp(64.0, 86.0);
    let col2_x = rect.center().x - col2_w * 0.5 + 8.0;
    let col3_x = rect.max.x - col3_w - 4.0;

    let triggers = [
        (i18n::t(Key::SetupIllFsRcLoss), state.thr_enabled),
        (i18n::t(Key::SetupIllFsGcsLoss), state.gcs_enabled),
        (i18n::t(Key::KpiLabelBattery), state.batt_enabled),
        (i18n::t(Key::SetupIllFsGeofence), state.fence_enabled),
    ];

    let chip_h = 26.0_f32;
    let row_gap = 8.0_f32;
    let total_h = triggers.len() as f32 * chip_h + (triggers.len() as f32 - 1.0) * row_gap;
    let start_y = rect.center().y - total_h * 0.5;

    let wait_rect = Rect::from_center_size(
        Pos2::new(col2_x + col2_w * 0.5, rect.center().y),
        vec2(col2_w, 34.0),
    );
    let action_rect = Rect::from_center_size(
        Pos2::new(col3_x + col3_w * 0.5, rect.center().y),
        vec2(col3_w, 38.0),
    );

    for (i, (label, active)) in triggers.into_iter().enumerate() {
        let ry = start_y + i as f32 * (chip_h + row_gap);
        let chip_rect = Rect::from_min_size(Pos2::new(col1_x, ry), vec2(col1_w, chip_h));
        draw_flow_chip(
            &painter,
            chip_rect,
            label,
            active,
            colors.warn,
            colors,
            false,
        );
        let arrow_col = if active { colors.accent } else { colors.border };
        draw_vector_arrow(
            &painter,
            Pos2::new(chip_rect.max.x + 2.0, chip_rect.center().y),
            Pos2::new(wait_rect.min.x - 4.0, wait_rect.center().y),
            stroke(1.5, arrow_col),
            4.5,
        );
    }

    draw_flow_chip(
        &painter,
        wait_rect,
        i18n::t(Key::SetupIllFsWait),
        any_active,
        colors.info,
        colors,
        false,
    );

    let out_col = if any_active {
        colors.accent
    } else {
        colors.danger
    };
    draw_vector_arrow(
        &painter,
        Pos2::new(wait_rect.max.x + 2.0, wait_rect.center().y),
        Pos2::new(action_rect.min.x - 4.0, action_rect.center().y),
        stroke(1.75, out_col),
        5.0,
    );

    draw_flow_chip(
        &painter,
        action_rect,
        state.action_label,
        true,
        if any_active { colors.ok } else { colors.danger },
        colors,
        false,
    );

    // Subtle threshold summary below wait/action
    let summary = if state.fence_enabled {
        i18n::setup_ill_fs_summary_fence(state.thr_value, state.fence_alt_max)
    } else {
        i18n::setup_ill_fs_summary_thr(state.thr_value)
    };
    painter.text(
        Pos2::new(rect.center().x + 20.0, rect.max.y - 6.0),
        Align2::CENTER_BOTTOM,
        summary,
        FontId::new(10.5, theme::mono()),
        colors.fg_muted,
    );

    response
}

// ---------------------------------------------------------------------------
// 8. Firmware Board + USB Cable Illustration
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FirmwareBoardState {
    pub board_detected: bool,
    pub is_bootloader: bool,
    pub is_flashing: bool,
    pub flash_fraction: Option<f32>,
}

/// Flight controller PCB with USB cable plug.
pub fn draw_firmware_board(
    ui: &mut Ui,
    size: Vec2,
    colors: &ThemeColors,
    state: &FirmwareBoardState,
) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let cy = rect.center().y - 4.0;

    let board_w = (rect.width() * 0.42).clamp(92.0, 128.0);
    let board_h = (rect.height() * 0.56).clamp(74.0, 108.0);
    let board_rect = Rect::from_center_size(
        Pos2::new(rect.center().x + 32.0, cy),
        vec2(board_w, board_h),
    );

    let board_col = if state.is_flashing {
        colors.accent
    } else if state.board_detected {
        colors.ok
    } else {
        colors.fg_muted
    };

    // PCB outline
    painter.rect(
        board_rect,
        CornerRadius::same(10),
        colors.surface,
        stroke(1.75, board_col),
        egui::StrokeKind::Inside,
    );

    // 4 mounting holes
    for (hx, hy) in [
        (board_rect.min.x + 8.0, board_rect.min.y + 8.0),
        (board_rect.max.x - 8.0, board_rect.min.y + 8.0),
        (board_rect.min.x + 8.0, board_rect.max.y - 8.0),
        (board_rect.max.x - 8.0, board_rect.max.y - 8.0),
    ] {
        painter.circle_stroke(Pos2::new(hx, hy), 3.0, stroke(1.25, colors.border));
    }

    // Center MCU chip + pins
    let mcu_size = 34.0;
    let mcu_rect = Rect::from_center_size(board_rect.center(), vec2(mcu_size, mcu_size));
    for i in -1..=1 {
        let offset = i as f32 * 8.0;
        painter.line_segment(
            [
                Pos2::new(mcu_rect.center().x + offset, mcu_rect.min.y - 4.0),
                Pos2::new(mcu_rect.center().x + offset, mcu_rect.max.y + 4.0),
            ],
            stroke(1.25, colors.fg_muted),
        );
        painter.line_segment(
            [
                Pos2::new(mcu_rect.min.x - 4.0, mcu_rect.center().y + offset),
                Pos2::new(mcu_rect.max.x + 4.0, mcu_rect.center().y + offset),
            ],
            stroke(1.25, colors.fg_muted),
        );
    }
    painter.rect(
        mcu_rect,
        CornerRadius::same(4),
        colors.surface2,
        stroke(1.5, board_col),
        egui::StrokeKind::Inside,
    );
    painter.text(
        mcu_rect.center(),
        Align2::CENTER_CENTER,
        if state.is_bootloader { "BOOT" } else { "MCU" },
        FontId::new(10.0, theme::semibold()),
        board_col,
    );

    // Status LED
    let led_pos = Pos2::new(board_rect.max.x - 16.0, board_rect.min.y + 16.0);
    painter.circle_filled(led_pos, 4.0, board_col);

    // USB port socket on left edge of PCB
    let port_rect = Rect::from_center_size(Pos2::new(board_rect.min.x + 2.0, cy), vec2(12.0, 22.0));
    painter.rect(
        port_rect,
        CornerRadius::same(2),
        colors.surface2,
        stroke(1.5, board_col),
        egui::StrokeKind::Inside,
    );

    // USB cable plug (attached if detected, gap + arrow if waiting)
    let gap = if state.board_detected { 0.0 } else { 18.0 };
    let plug_right = port_rect.min.x - gap;
    let tip_rect = Rect::from_min_size(Pos2::new(plug_right - 10.0, cy - 7.0), vec2(10.0, 14.0));
    let shell_rect = Rect::from_min_size(
        Pos2::new(tip_rect.min.x - 28.0, cy - 11.0),
        vec2(28.0, 22.0),
    );

    let cable_col = if state.board_detected {
        board_col
    } else {
        colors.accent
    };
    painter.rect(
        tip_rect,
        CornerRadius::same(2),
        colors.surface2,
        stroke(1.5, cable_col),
        egui::StrokeKind::Inside,
    );
    painter.rect(
        shell_rect,
        CornerRadius::same(4),
        colors.surface,
        stroke(1.5, cable_col),
        egui::StrokeKind::Inside,
    );
    // Cable line extending left
    painter.line_segment(
        [
            Pos2::new(rect.min.x + 8.0, cy),
            Pos2::new(shell_rect.min.x, cy),
        ],
        stroke(2.5, cable_col),
    );

    if !state.board_detected {
        draw_vector_arrow(
            &painter,
            Pos2::new(tip_rect.max.x + 2.0, cy),
            Pos2::new(port_rect.min.x - 2.0, cy),
            stroke(1.75, colors.accent),
            4.5,
        );
    }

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
        Pos2::new(rect.center().x, rect.max.y - 6.0),
        Align2::CENTER_BOTTOM,
        caption,
        FontId::new(11.5, FontFamily::Proportional),
        if state.board_detected {
            board_col
        } else {
            colors.fg_muted
        },
    );

    response
}

// ---------------------------------------------------------------------------
// 9. Flight Modes PWM Bar Illustration (Step 7)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlightModesState<'a> {
    pub channel: i32,
    pub current_pwm: u16,
    pub active_slot: Option<u8>,
    pub live: bool,
    pub active_mode_name: Option<&'a str>,
}

/// 6-slot PWM mode bar showing active slot and real live channel PWM.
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
    let cy = rect.center().y;
    let bar_w = (rect.width() - 20.0).max(120.0);
    let bar_h = 36.0;
    let bar_x = rect.center().x - bar_w * 0.5;
    let bar_y = cy - bar_h * 0.5 + 8.0;

    // Channel header
    painter.text(
        Pos2::new(rect.center().x, bar_y - 34.0),
        Align2::CENTER_BOTTOM,
        i18n::setup_ill_ch_switch_range(state.channel),
        FontId::new(12.0, theme::semibold()),
        colors.fg,
    );

    // 6 slot segments
    let gap = 3.0_f32;
    let seg_w = (bar_w - gap * 5.0) / 6.0;
    for slot in 1..=6_u8 {
        let sx = bar_x + (slot - 1) as f32 * (seg_w + gap);
        let seg_rect = Rect::from_min_size(Pos2::new(sx, bar_y), vec2(seg_w, bar_h));
        let is_active = state.live && state.active_slot == Some(slot);

        let (fill, stroke, num_col) = if is_active {
            (
                colors.accent.gamma_multiply(0.18),
                stroke(1.75, colors.accent),
                colors.accent,
            )
        } else {
            (colors.surface, stroke(1.0, colors.border), colors.fg_muted)
        };
        painter.rect(
            seg_rect,
            CornerRadius::same(6),
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        painter.text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            format!("{slot}"),
            FontId::new(12.0, theme::mono()),
            num_col,
        );
    }

    // PWM range labels
    painter.text(
        Pos2::new(bar_x, bar_y + bar_h + 6.0),
        Align2::LEFT_TOP,
        "1000",
        FontId::new(10.0, theme::mono()),
        colors.fg_muted,
    );
    painter.text(
        Pos2::new(bar_x + bar_w, bar_y + bar_h + 6.0),
        Align2::RIGHT_TOP,
        "2000 µs",
        FontId::new(10.0, theme::mono()),
        colors.fg_muted,
    );

    // Live needle
    if state.live && state.current_pwm > 0 {
        let unit = pwm_to_unit(state.current_pwm);
        let nx = bar_x + unit * bar_w;
        draw_vector_arrow(
            &painter,
            Pos2::new(nx, bar_y - 16.0),
            Pos2::new(nx, bar_y - 2.0),
            stroke(2.0, colors.accent),
            5.0,
        );
        painter.text(
            Pos2::new(nx, bar_y - 19.0),
            Align2::CENTER_BOTTOM,
            format!("{} µs", state.current_pwm),
            FontId::new(11.0, theme::mono()),
            colors.accent,
        );

        if let Some(name) = state.active_mode_name {
            painter.text(
                Pos2::new(rect.center().x, bar_y + bar_h + 26.0),
                Align2::CENTER_TOP,
                i18n::setup_ill_active_mode(name),
                FontId::new(12.0, theme::semibold()),
                colors.ok,
            );
        }
    } else {
        painter.text(
            Pos2::new(rect.center().x, bar_y + bar_h + 26.0),
            Align2::CENTER_TOP,
            i18n::t(Key::SetupIllWaitingSwitch),
            FontId::new(11.5, FontFamily::Proportional),
            colors.fg_muted,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// 10. ESC Calibration Schematic (Step 11)
// ---------------------------------------------------------------------------

/// Schematic showing Battery -> ESC -> Motor (propeller removed) and High->Low throttle signal.
pub fn draw_esc_calibration(ui: &mut Ui, size: Vec2, colors: &ThemeColors) -> Response {
    let (rect, response) = allocate_canvas(ui, size);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let cy = rect.center().y + 10.0;
    let margin_x = 14.0;
    let usable_w = (rect.width() - margin_x * 2.0).max(150.0);
    let node_w = (usable_w * 0.24).clamp(50.0, 66.0);
    let node_h = 42.0_f32;

    let x1 = rect.min.x + margin_x + node_w * 0.5;
    let x2 = rect.center().x;
    let x3 = rect.max.x - margin_x - node_w * 0.5;

    let r1 = Rect::from_center_size(Pos2::new(x1, cy), vec2(node_w, node_h));
    let r2 = Rect::from_center_size(Pos2::new(x2, cy), vec2(node_w, node_h));
    let r3 = Rect::from_center_size(Pos2::new(x3, cy), vec2(node_w, node_h));

    // Throttle signal step waveform above ESC: High -> Low
    let wave_y = r2.min.y - 26.0;
    let wave_pts = vec![
        Pos2::new(x2 - 42.0, wave_y),
        Pos2::new(x2 - 42.0, wave_y - 16.0),
        Pos2::new(x2 + 2.0, wave_y - 16.0),
        Pos2::new(x2 + 2.0, wave_y),
        Pos2::new(x2 + 42.0, wave_y),
    ];
    painter.add(Shape::line(wave_pts, stroke(1.75, colors.accent)));
    painter.text(
        Pos2::new(x2 - 20.0, wave_y - 20.0),
        Align2::CENTER_BOTTOM,
        i18n::t(Key::SetupIllEscHigh),
        FontId::new(10.0, FontFamily::Proportional),
        colors.accent,
    );
    painter.text(
        Pos2::new(x2 + 24.0, wave_y - 4.0),
        Align2::CENTER_BOTTOM,
        i18n::t(Key::SetupIllEscLow),
        FontId::new(10.0, FontFamily::Proportional),
        colors.fg_muted,
    );

    draw_vector_arrow(
        &painter,
        Pos2::new(r1.max.x + 2.0, cy),
        Pos2::new(r2.min.x - 3.0, cy),
        stroke(1.75, colors.fg_muted),
        5.0,
    );
    draw_vector_arrow(
        &painter,
        Pos2::new(r2.max.x + 2.0, cy),
        Pos2::new(r3.min.x - 3.0, cy),
        stroke(1.75, colors.accent),
        5.0,
    );

    // Battery
    painter.rect(
        r1,
        CornerRadius::same(8),
        colors.surface,
        stroke(1.5, colors.fg_muted),
        egui::StrokeKind::Inside,
    );
    painter.text(
        r1.center(),
        Align2::CENTER_CENTER,
        i18n::t(Key::KpiLabelBattery),
        FontId::new(11.0, FontFamily::Proportional),
        colors.fg_muted,
    );

    // ESC
    painter.rect(
        r2,
        CornerRadius::same(8),
        colors.accent.gamma_multiply(0.14),
        stroke(1.5, colors.accent),
        egui::StrokeKind::Inside,
    );
    painter.text(
        r2.center(),
        Align2::CENTER_CENTER,
        "ESC",
        FontId::new(11.5, theme::semibold()),
        colors.accent,
    );

    // Motor with propeller-off danger slash
    painter.circle_filled(r3.center(), 20.0, colors.surface);
    painter.circle_stroke(r3.center(), 20.0, stroke(1.5, colors.danger));
    // Propeller blades + slash
    painter.line_segment(
        [
            Pos2::new(r3.center().x - 13.0, r3.center().y),
            Pos2::new(r3.center().x + 13.0, r3.center().y),
        ],
        stroke(2.0, colors.fg_muted),
    );
    painter.line_segment(
        [
            Pos2::new(r3.center().x - 12.0, r3.center().y - 12.0),
            Pos2::new(r3.center().x + 12.0, r3.center().y + 12.0),
        ],
        stroke(2.0, colors.danger),
    );
    painter.text(
        Pos2::new(r3.center().x, r3.max.y + 8.0),
        Align2::CENTER_TOP,
        i18n::t(Key::SetupIllNoProps),
        FontId::new(11.0, theme::semibold()),
        colors.danger,
    );

    response
}

// ---------------------------------------------------------------------------
// 11. Lunar GCS Brand Mark
// ---------------------------------------------------------------------------

/// Computes the outer and inner arc points of the crescent moon inside `rect`
/// (`(outer_points, inner_points)` from upper cusp to lower cusp).
fn lunar_crescent_arcs(rect: Rect) -> (Vec<Pos2>, Vec<Pos2>) {
    const SEGMENTS: usize = 24;
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let r = s * 0.44;
    let moon_center = Pos2::new(c.x - r * 0.08, c.y + r * 0.06);
    let offset = vec2(r * 0.42, -r * 0.26);
    let cut_center = moon_center + offset;
    let r_cut = r * 0.82;

    let d = offset.length();
    let cos_alpha = ((r * r + d * d - r_cut * r_cut) / (2.0 * r * d)).clamp(-1.0, 1.0);
    let alpha = cos_alpha.acos();
    let phi = offset.y.atan2(offset.x);

    let a1_start = phi - alpha;
    let a1_end = phi + alpha - 2.0 * PI;

    let cusp_a = Pos2::new(
        moon_center.x + r * a1_start.cos(),
        moon_center.y + r * a1_start.sin(),
    );
    let cusp_b = Pos2::new(
        moon_center.x + r * a1_end.cos(),
        moon_center.y + r * a1_end.sin(),
    );

    let a2_start = (cusp_a.y - cut_center.y).atan2(cusp_a.x - cut_center.x);
    let mut a2_end = (cusp_b.y - cut_center.y).atan2(cusp_b.x - cut_center.x);
    if a2_end > a2_start {
        a2_end -= 2.0 * PI;
    }

    let mut outer = Vec::with_capacity(SEGMENTS + 1);
    let mut inner = Vec::with_capacity(SEGMENTS + 1);
    for i in 0..=SEGMENTS {
        let t = i as f32 / SEGMENTS as f32;
        let a1 = a1_start + (a1_end - a1_start) * t;
        let a2 = a2_start + (a2_end - a2_start) * t;
        outer.push(Pos2::new(
            moon_center.x + r * a1.cos(),
            moon_center.y + r * a1.sin(),
        ));
        inner.push(Pos2::new(
            cut_center.x + r_cut * a2.cos(),
            cut_center.y + r_cut * a2.sin(),
        ));
    }
    (outer, inner)
}

/// Draws the Lunar GCS vector brand mark inside `rect`:
/// a crescent moon (`colors.moon`) cradling a small quadrotor silhouette (`colors.accent`).
pub fn draw_lunar_mark(painter: &egui::Painter, rect: Rect, colors: &ThemeColors) {
    let s = rect.width().min(rect.height());
    if s <= 2.0 {
        return;
    }

    let (outer, inner) = lunar_crescent_arcs(rect);
    let n = outer.len().saturating_sub(1);
    if n >= 2 {
        let mut mesh = egui::Mesh::default();
        for (p_out, p_in) in outer.iter().zip(inner.iter()) {
            mesh.colored_vertex(*p_out, colors.moon);
            mesh.colored_vertex(*p_in, colors.moon);
        }
        for i in 0..n as u32 {
            let o0 = 2 * i;
            let i0 = 2 * i + 1;
            let o1 = 2 * (i + 1);
            let i1 = 2 * (i + 1) + 1;
            if i > 0 {
                mesh.add_triangle(o0, o1, i0);
            }
            if (i + 1) < n as u32 {
                mesh.add_triangle(o1, i1, i0);
            }
        }
        painter.add(Shape::mesh(std::sync::Arc::new(mesh)));

        // Subtle contour stroke for crisp anti-aliased cusps at 32 px and 64 px
        let mut outline = Vec::with_capacity(outer.len() + inner.len());
        outline.extend_from_slice(&outer);
        outline.extend(inner.iter().rev().copied());
        painter.add(Shape::closed_line(outline, stroke(0.75, colors.moon)));
    }

    // Small quadrotor silhouette nestled in the crescent's upper-right bay
    let c = rect.center();
    let r = s * 0.44;
    let quad_c = Pos2::new(c.x + r * 0.42, c.y - r * 0.32);
    let arm_reach = r * 0.28;
    let arm_w = (s * 0.055).max(1.3);
    let rotor_r = (s * 0.068).max(1.6);
    let arm_stroke = stroke(arm_w, colors.accent);

    for &(dx, dy) in &[(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let tip = Pos2::new(quad_c.x + dx * arm_reach, quad_c.y + dy * arm_reach);
        painter.line_segment([quad_c, tip], arm_stroke);
        painter.circle_filled(tip, rotor_r, colors.accent);
    }

    let hub_r = (s * 0.075).max(1.8);
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(quad_c.x, quad_c.y - hub_r * 1.15),
            Pos2::new(quad_c.x + hub_r * 0.85, quad_c.y),
            Pos2::new(quad_c.x, quad_c.y + hub_r * 1.15),
            Pos2::new(quad_c.x - hub_r * 0.85, quad_c.y),
        ],
        colors.accent,
        Stroke::NONE,
    ));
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
    fn lunar_crescent_arcs_stay_inside_rect_and_meet_at_cusps() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), vec2(64.0, 64.0));
        let (outer, inner) = lunar_crescent_arcs(rect);
        assert_eq!(outer.len(), 25);
        assert_eq!(inner.len(), 25);
        assert!((outer[0] - inner[0]).length() < 0.05);
        assert!((outer[24] - inner[24]).length() < 0.05);
        for p in outer.iter().chain(inner.iter()) {
            assert!(rect.contains(*p), "crescent point {p:?} outside {rect:?}");
        }
    }
}
