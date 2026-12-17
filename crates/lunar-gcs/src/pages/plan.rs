//! Görev Planlama (Plan) page: map with walkers, waypoint editing, geofences,
//! rally points, QGC .plan compatibility, validation, and transfer controls.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use egui::{
    Align2, Area, Color32, CornerRadius, FontId, Frame, Id, Margin, Order, Pos2, Rect, RichText,
    ScrollArea, Stroke, StrokeKind, Ui, vec2,
};
use lunar_app::mission::{
    FenceCircle, FencePolygon, MAV_CMD_DO_DIGICAM_CONTROL, MAV_CMD_DO_MOUNT_CONTROL,
    MAV_CMD_DO_SET_CAM_TRIGG_DIST, MissionDraft, RallyPoint, build_plan_json, missions_equal,
    parse_plan_json, validate_draft,
};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::AppSettings;
use lunar_app::survey::{
    CAMERA_PRESETS, CameraSurveyConfig, SurveyParams, SurveyResult, compute_camera_metrics,
    generate_survey, longest_edge_angle_deg,
};
use lunar_core::command::{
    GIMBAL_PITCH_MAX_DEG, GIMBAL_PITCH_MIN_DEG, GIMBAL_YAW_MAX_DEG, GIMBAL_YAW_MIN_DEG,
};
use lunar_core::mission::MAV_CMD_DO_SET_ROI;
use walkers::{Map, MapMemory, Plugin, Position, Projector, lat_lon};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::map_view::{MapState, draw_dashed_polyline};
use crate::widgets::shared::{self, non_neg, non_neg_vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlanTab {
    #[default]
    Mission,
    Fence,
    Rally,
    Survey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FenceDrawMode {
    #[default]
    Polygon,
    Circle,
}

pub struct PlanPageState {
    pub map_state: MapState,
    pub active_tab: PlanTab,
    pub fence_draw_mode: FenceDrawMode,
    pub fence_inclusion: bool,
    pub selected_item_seq: Option<u16>,
    pub default_altitude: f32,
    pub in_progress_poly: Vec<(f64, f64)>,
    pub in_progress_circle_center: Option<(f64, f64)>,
    pub survey_polygon: Vec<(f64, f64)>,
    pub survey_closed: bool,
    pub survey_altitude_m: f32,
    pub survey_angle_deg: f32,
    pub survey_use_camera: bool,
    pub survey_spacing_m: f32,
    pub survey_trigger_enabled: bool,
    pub survey_trigger_distance_m: f32,
    pub survey_camera_idx: usize,
    pub survey_front_overlap_pct: f32,
    pub survey_side_overlap_pct: f32,
    pub survey_overshoot_m: f32,
    pub survey_speed_enabled: bool,
    pub survey_speed_m_s: f32,
    pub clear_dialog_open: bool,
    pub danger_dialog_open: bool,
    pub danger_issues: Vec<String>,
    pub warn_dialog_open: bool,
    pub warn_issues: Vec<String>,
    pub airspace_expanded: bool,
    pub toasts: shared::ToastQueue,
}

impl PlanPageState {
    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            map_state: MapState::new(ctx),
            active_tab: PlanTab::Mission,
            fence_draw_mode: FenceDrawMode::Polygon,
            fence_inclusion: true,
            selected_item_seq: None,
            default_altitude: 30.0,
            in_progress_poly: Vec::new(),
            in_progress_circle_center: None,
            survey_polygon: Vec::new(),
            survey_closed: false,
            survey_altitude_m: 30.0,
            survey_angle_deg: 0.0,
            survey_use_camera: false,
            survey_spacing_m: 20.0,
            survey_trigger_enabled: false,
            survey_trigger_distance_m: 15.0,
            survey_camera_idx: 0,
            survey_front_overlap_pct: 70.0,
            survey_side_overlap_pct: 60.0,
            survey_overshoot_m: 0.0,
            survey_speed_enabled: true,
            survey_speed_m_s: 5.0,
            clear_dialog_open: false,
            danger_dialog_open: false,
            danger_issues: Vec::new(),
            warn_dialog_open: false,
            warn_issues: Vec::new(),
            airspace_expanded: false,
            toasts: shared::ToastQueue::default(),
        }
    }

    pub fn survey_params(&self) -> SurveyParams {
        let camera = if self.survey_use_camera {
            let spec = CAMERA_PRESETS
                .get(self.survey_camera_idx)
                .copied()
                .unwrap_or(CAMERA_PRESETS[0]);
            Some(CameraSurveyConfig {
                spec,
                front_overlap: (self.survey_front_overlap_pct / 100.0).clamp(0.0, 0.95),
                side_overlap: (self.survey_side_overlap_pct / 100.0).clamp(0.0, 0.95),
            })
        } else {
            None
        };

        SurveyParams {
            polygon: self.survey_polygon.clone(),
            altitude_m: self.survey_altitude_m,
            spacing_m: self.survey_spacing_m,
            angle_deg: self.survey_angle_deg,
            overshoot_m: self.survey_overshoot_m,
            trigger_distance_m: if !self.survey_use_camera && self.survey_trigger_enabled {
                Some(self.survey_trigger_distance_m)
            } else {
                None
            },
            speed_m_s: if self.survey_speed_enabled {
                Some(self.survey_speed_m_s)
            } else {
                None
            },
            camera,
        }
    }

    pub fn add_toast(&mut self, is_error: bool, message: impl Into<String>) {
        self.toasts.push(is_error, message);
    }

    pub fn prune_toasts(&mut self) {
        self.toasts.prune();
    }
}

fn haversine(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let d_lat = (lat2 - lat1).to_radians();
    let d_lon = (lon2 - lon1).to_radians();
    let a = (d_lat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (d_lon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    6_371_000.0 * c
}

#[allow(dead_code)]
fn format_distance(dist_m: f64) -> String {
    if dist_m < 1000.0 {
        format!("{:.0} m", dist_m)
    } else {
        format!("{:.2} km", dist_m / 1000.0)
    }
}

fn format_flight_time(time_s: f64) -> String {
    i18n::plan_flight_time(time_s)
}

fn command_name(cmd: u16) -> &'static str {
    match cmd {
        16 => i18n::t(Key::PlanCmdWaypoint),
        22 => i18n::t(Key::PlanCmdTakeoff),
        21 => i18n::t(Key::PlanCmdLand),
        20 => i18n::t(Key::PlanCmdRtl),
        19 => i18n::t(Key::PlanCmdLoiterTime),
        178 => i18n::t(Key::PlanCmdChangeSpeed),
        201 => i18n::t(Key::PlanCmdSetRoi),
        MAV_CMD_DO_SET_CAM_TRIGG_DIST => i18n::t(Key::PlanCmdCamTriggDist),
        MAV_CMD_DO_DIGICAM_CONTROL => i18n::t(Key::PlanCmdTakePhoto),
        MAV_CMD_DO_MOUNT_CONTROL => i18n::t(Key::PlanCmdMountControl),
        177 => i18n::t(Key::PlanCmdJump),
        _ => i18n::t(Key::PlanCmdOther),
    }
}

fn draw_open_polygon(
    painter: &egui::Painter,
    projector: &Projector,
    points: &[(f64, f64)],
    color: Color32,
) -> Vec<Pos2> {
    let pts: Vec<Pos2> = points
        .iter()
        .map(|&(lat, lon)| projector.project(lat_lon(lat, lon)).to_pos2())
        .collect();

    if pts.len() >= 2 {
        painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.0_f32, color)));
    }
    for (idx, pt) in pts.iter().enumerate() {
        if idx == 0 && pts.len() >= 3 {
            painter.circle_stroke(*pt, 8.0_f32, Stroke::new(2.0_f32, color));
        }
        painter.circle_filled(*pt, 4.0_f32, color);
    }
    pts
}

struct PlanMapPlugin {
    draft: MissionDraft,
    selected_seq: Option<u16>,
    in_progress_poly: Vec<(f64, f64)>,
    in_progress_circle_center: Option<(f64, f64)>,
    survey_polygon: Vec<(f64, f64)>,
    survey_closed: bool,
    survey_preview_wps: Vec<(f64, f64)>,
    vehicle_pos: Option<Position>,
    heading_deg: Option<f32>,
    is_lost: bool,
    home_pos: Option<Position>,
    colors: ThemeColors,
    telemetry: lunar_app::telemetry::Telemetry,
    traffic_prefs: shared::MapTrafficPrefs,
    airspace_warn_seqs: HashSet<u16>,
    dragged_item: Arc<Mutex<Option<(u16, f64, f64)>>>,
    dragged_survey_vertex: Arc<Mutex<Option<(usize, f64, f64)>>>,
    survey_close_clicked: Arc<Mutex<bool>>,
    clicked_map: Arc<Mutex<Option<(f64, f64)>>>,
    selected_item: Arc<Mutex<Option<u16>>>,
}

impl Plugin for PlanMapPlugin {
    fn run(
        self: Box<Self>,
        ui: &mut Ui,
        response: &egui::Response,
        projector: &Projector,
        map_memory: &MapMemory,
    ) {
        // 0. Draw openAIP airspace layer beneath fences and route
        crate::widgets::map_view::draw_airspace_layer(
            ui,
            response,
            projector,
            map_memory,
            &self.colors,
        );

        let painter = ui.painter();
        let mut marker_interacted = false;

        // 1. Draw Fence Polygons
        for poly in &self.draft.fence_polygons {
            if poly.points.len() >= 3 {
                let pts: Vec<Pos2> = poly
                    .points
                    .iter()
                    .map(|&(lat, lon)| projector.project(lat_lon(lat, lon)).to_pos2())
                    .collect();

                let fill_c = if poly.inclusion {
                    Color32::from_rgba_unmultiplied(34, 197, 94, 35)
                } else {
                    Color32::from_rgba_unmultiplied(239, 68, 68, 35)
                };
                let stroke_c = if poly.inclusion {
                    self.colors.ok
                } else {
                    self.colors.danger
                };

                painter.add(egui::Shape::convex_polygon(
                    pts.clone(),
                    fill_c,
                    Stroke::new(2.0_f32, stroke_c),
                ));

                for pt in &pts {
                    painter.circle_filled(*pt, 3.5_f32, stroke_c);
                }
            }
        }

        // 2. Draw Fence Circles
        for circle in &self.draft.fence_circles {
            let p_center = projector
                .project(lat_lon(circle.center.0, circle.center.1))
                .to_pos2();
            let edge_lat = circle.center.0 + (circle.radius / 6_371_000.0).to_degrees();
            let p_edge = projector
                .project(lat_lon(edge_lat, circle.center.1))
                .to_pos2();
            let r_px = ((p_edge.y - p_center.y).abs() as f32).max(4.0_f32);

            let fill_c = if circle.inclusion {
                self.colors.ok.linear_multiply(0.2)
            } else {
                self.colors.danger.linear_multiply(0.2)
            };
            let stroke_c = if circle.inclusion {
                self.colors.ok
            } else {
                self.colors.danger
            };

            painter.circle_filled(p_center, r_px, fill_c);
            painter.circle_stroke(p_center, r_px, Stroke::new(2.0_f32, stroke_c));
        }

        // 3. Draw in-progress Fence Polygon (reused helper)
        if !self.in_progress_poly.is_empty() {
            draw_open_polygon(painter, projector, &self.in_progress_poly, self.colors.warn);
        }

        // 3.5. Draw Survey Polygon & Preview Grid
        if !self.survey_polygon.is_empty() {
            if !self.survey_closed {
                let pts =
                    draw_open_polygon(painter, projector, &self.survey_polygon, self.colors.info);
                if pts.len() >= 3 {
                    let close_rect = Rect::from_center_size(pts[0], vec2(24.0, 24.0));
                    let close_resp = ui.interact(
                        close_rect,
                        ui.make_persistent_id("survey_poly_close_handle"),
                        egui::Sense::click(),
                    );
                    if close_resp.clicked() {
                        marker_interacted = true;
                        if let Ok(mut lock) = self.survey_close_clicked.lock() {
                            *lock = true;
                        }
                    }
                }
            } else {
                let pts: Vec<Pos2> = self
                    .survey_polygon
                    .iter()
                    .map(|&(lat, lon)| projector.project(lat_lon(lat, lon)).to_pos2())
                    .collect();

                // Closed outline works for both convex and concave polygons.
                painter.add(egui::Shape::closed_line(
                    pts.clone(),
                    Stroke::new(4.0_f32, self.colors.map_halo),
                ));
                painter.add(egui::Shape::closed_line(
                    pts.clone(),
                    Stroke::new(2.0_f32, self.colors.info),
                ));

                // Live survey flight lines preview
                if self.survey_preview_wps.len() >= 2 {
                    let preview_pts: Vec<Pos2> = self
                        .survey_preview_wps
                        .iter()
                        .map(|&(lat, lon)| projector.project(lat_lon(lat, lon)).to_pos2())
                        .collect();

                    draw_dashed_polyline(
                        painter,
                        &preview_pts,
                        Stroke::new(4.0_f32, self.colors.map_halo),
                        8.0,
                        5.0,
                    );
                    draw_dashed_polyline(
                        painter,
                        &preview_pts,
                        Stroke::new(2.0_f32, self.colors.info),
                        8.0,
                        5.0,
                    );

                    // Direction chevron on scan legs
                    for &[p1, p2] in preview_pts.as_chunks::<2>().0 {
                        let delta = p2 - p1;
                        if delta.length() > 24.0 {
                            let mid = p1 + delta * 0.5;
                            let dir = delta.normalized();
                            let normal = vec2(-dir.y, dir.x);
                            let tip = mid + dir * 5.0;
                            let w1 = mid - dir * 3.5 + normal * 4.0;
                            let w2 = mid - dir * 3.5 - normal * 4.0;
                            painter.line_segment([w1, tip], Stroke::new(1.8_f32, self.colors.info));
                            painter.line_segment([w2, tip], Stroke::new(1.8_f32, self.colors.info));
                        }
                    }

                    if let Some(&start_pt) = preview_pts.first() {
                        painter.circle_filled(start_pt, 5.0_f32, self.colors.ok);
                        painter.circle_stroke(
                            start_pt,
                            5.0_f32,
                            Stroke::new(1.5_f32, self.colors.map_halo),
                        );
                    }
                    if let Some(&end_pt) = preview_pts.last() {
                        painter.circle_filled(end_pt, 5.0_f32, self.colors.warn);
                        painter.circle_stroke(
                            end_pt,
                            5.0_f32,
                            Stroke::new(1.5_f32, self.colors.map_halo),
                        );
                    }
                }

                // Draggable vertex handles
                for (idx, pt) in pts.iter().enumerate() {
                    let handle_rect = Rect::from_center_size(*pt, vec2(24.0, 24.0));
                    let handle_id = ui.make_persistent_id(("survey_vertex_drag", idx));
                    let handle_resp =
                        ui.interact(handle_rect, handle_id, egui::Sense::click_and_drag());

                    if handle_resp.clicked() {
                        marker_interacted = true;
                    }
                    if handle_resp.dragged() {
                        marker_interacted = true;
                        if let Some(ptr) = handle_resp.interact_pointer_pos() {
                            let unproj = projector.unproject(ptr.to_vec2());
                            if let Ok(mut lock) = self.dragged_survey_vertex.lock() {
                                *lock = Some((idx, unproj.y(), unproj.x()));
                            }
                        }
                    }

                    let r = if handle_resp.hovered() || handle_resp.dragged() {
                        7.0_f32
                    } else {
                        5.5_f32
                    };
                    painter.circle_filled(*pt, r, self.colors.surface);
                    painter.circle_stroke(*pt, r, Stroke::new(2.0_f32, self.colors.info));
                }
            }
        }

        // 4. Draw in-progress Circle Center
        if let Some((c_lat, c_lon)) = self.in_progress_circle_center {
            let p = projector.project(lat_lon(c_lat, c_lon)).to_pos2();
            painter.circle_filled(p, 5.0_f32, self.colors.warn);
            painter.circle_stroke(p, 10.0_f32, Stroke::new(1.5_f32, self.colors.warn));
        }

        // 5. Draw Rally Points
        for (idx, rp) in self.draft.rally_points.iter().enumerate() {
            let p = projector.project(lat_lon(rp.lat, rp.lon)).to_pos2();
            let rect = Rect::from_center_size(p, vec2(20.0, 20.0));
            painter.rect_filled(rect, CornerRadius::same(2), self.colors.surface);
            painter.rect_stroke(
                rect,
                CornerRadius::same(2),
                Stroke::new(1.5_f32, self.colors.warn),
                StrokeKind::Inside,
            );
            painter.text(
                p,
                Align2::CENTER_CENTER,
                format!("R{}", idx + 1),
                FontId::new(10.0, egui::FontFamily::Proportional),
                self.colors.warn,
            );
            let badge_rect = Rect::from_center_size(p + vec2(0.0, 16.0), vec2(44.0, 14.0));
            painter.rect_filled(badge_rect, CornerRadius::same(2), self.colors.surface);
            painter.rect_stroke(
                badge_rect,
                CornerRadius::same(2),
                Stroke::new(1.0_f32, self.colors.border),
                StrokeKind::Inside,
            );
            painter.text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                format!("{:.0}m", rp.alt),
                FontId::new(9.0, egui::FontFamily::Proportional),
                self.colors.fg,
            );
        }

        // 6. Draw Mission Route & Waypoints (ROI targets are drawn as markers, not legs)
        let valid_wps: Vec<&lunar_core::mission::MissionItem> = self
            .draft
            .items
            .iter()
            .filter(|it| it.seq != 0 && (it.x != 0 || it.y != 0))
            .collect();
        let route_wps: Vec<&lunar_core::mission::MissionItem> = valid_wps
            .iter()
            .copied()
            .filter(|it| it.command != MAV_CMD_DO_SET_ROI && it.command != 195)
            .collect();

        if route_wps.len() >= 2 {
            let pts: Vec<Pos2> = route_wps
                .iter()
                .map(|it| {
                    let lat = it.x as f64 / 1e7;
                    let lon = it.y as f64 / 1e7;
                    projector.project(lat_lon(lat, lon)).to_pos2()
                })
                .collect();

            // Dark/light halo dashed casing under the route line
            draw_dashed_polyline(
                painter,
                &pts,
                Stroke::new(5.0_f32, self.colors.map_halo),
                10.0,
                6.0,
            );
            // 3px accent dashed route line
            draw_dashed_polyline(
                painter,
                &pts,
                Stroke::new(3.0_f32, self.colors.accent),
                10.0,
                6.0,
            );

            // Direction arrow chevrons at leg midpoints
            for i in 0..pts.len() - 1 {
                let p1 = pts[i];
                let p2 = pts[i + 1];
                let delta = p2 - p1;
                if delta.length() > 24.0 {
                    let mid = p1 + delta * 0.5;
                    let dir = delta.normalized();
                    let normal = vec2(-dir.y, dir.x);

                    let tip = mid + dir * 6.0;
                    let wing1 = mid - dir * 4.0 + normal * 5.0;
                    let wing2 = mid - dir * 4.0 - normal * 5.0;

                    painter.line_segment([wing1, tip], Stroke::new(4.0_f32, self.colors.map_halo));
                    painter.line_segment([wing2, tip], Stroke::new(4.0_f32, self.colors.map_halo));
                    painter.line_segment([wing1, tip], Stroke::new(2.0_f32, self.colors.accent));
                    painter.line_segment([wing2, tip], Stroke::new(2.0_f32, self.colors.accent));
                }
            }
        }

        // 7. Draw Home Marker
        if let Some(home) = self.home_pos {
            let p = projector.project(home).to_pos2();
            painter.circle_filled(p, 12.0_f32, self.colors.surface);
            painter.circle_stroke(p, 12.0_f32, Stroke::new(2.0_f32, self.colors.accent));
            painter.text(
                p,
                Align2::CENTER_CENTER,
                "H",
                FontId::new(12.0, egui::FontFamily::Proportional),
                self.colors.fg,
            );
        }

        // 8. Draw Live Vehicle Marker
        if let Some(vpos) = self.vehicle_pos {
            let p = projector.project(vpos).to_pos2();
            let heading = self.heading_deg.unwrap_or(0.0).to_radians();

            if self.is_lost {
                painter.circle_stroke(p, 22.0_f32, Stroke::new(3.0_f32, self.colors.danger));
            }

            let tip_len = 16.0;
            let wing_len = 12.0;
            let wing_angle = 145.0_f32.to_radians();

            let tip = p + vec2(heading.sin(), -heading.cos()) * tip_len;
            let left =
                p + vec2((heading + wing_angle).sin(), -(heading + wing_angle).cos()) * wing_len;
            let right =
                p + vec2((heading - wing_angle).sin(), -(heading - wing_angle).cos()) * wing_len;
            let center_notch = p - vec2(heading.sin(), -heading.cos()) * 4.0;

            let arrow = vec![tip, right, center_notch, left];
            painter.add(egui::Shape::convex_polygon(
                arrow,
                self.colors.fg_on_solid,
                Stroke::new(2.0_f32, self.colors.map_halo),
            ));
        }

        // 9. Interactive Waypoint Markers (drag & selection)
        let mut drawn_label_rects: Vec<Rect> = Vec::new();
        for wp in &valid_wps {
            let lat = wp.x as f64 / 1e7;
            let lon = wp.y as f64 / 1e7;
            let p = projector.project(lat_lon(lat, lon)).to_pos2();
            let is_selected = self.selected_seq == Some(wp.seq);

            let marker_rect = Rect::from_center_size(p, vec2(32.0, 32.0));
            let marker_id = ui.make_persistent_id(format!("plan_wp_drag_{}", wp.seq));
            let marker_resp = ui.interact(marker_rect, marker_id, egui::Sense::click_and_drag());

            if marker_resp.clicked() {
                marker_interacted = true;
                if let Ok(mut lock) = self.selected_item.lock() {
                    *lock = Some(wp.seq);
                }
            }

            if marker_resp.dragged() {
                marker_interacted = true;
                if let Some(ptr) = marker_resp.interact_pointer_pos() {
                    let unproj = projector.unproject(ptr.to_vec2());
                    if let Ok(mut lock) = self.dragged_item.lock() {
                        *lock = Some((wp.seq, unproj.y(), unproj.x()));
                    }
                }
            }

            let circle_fill = theme::DARK_COLORS.surface;
            let num_font = FontId::new(11.5, theme::mono());
            let is_airspace_warn = self.airspace_warn_seqs.contains(&wp.seq);
            let is_roi = wp.command == MAV_CMD_DO_SET_ROI || wp.command == 195;
            if is_airspace_warn {
                let warn_r = if is_selected { 19.0_f32 } else { 15.0_f32 };
                painter.circle_stroke(p, warn_r, Stroke::new(2.5_f32, self.colors.warn));
            }
            if is_roi {
                if is_selected {
                    painter.circle_stroke(p, 14.5_f32, Stroke::new(2.5_f32, self.colors.info));
                }
                painter.circle_filled(p, 9.0_f32, circle_fill);
                painter.circle_stroke(p, 9.0_f32, Stroke::new(2.0_f32, self.colors.info));
                painter.line_segment(
                    [p + vec2(-12.0, 0.0), p + vec2(12.0, 0.0)],
                    Stroke::new(1.5_f32, self.colors.info),
                );
                painter.line_segment(
                    [p + vec2(0.0, -12.0), p + vec2(0.0, 12.0)],
                    Stroke::new(1.5_f32, self.colors.info),
                );
            } else {
                if is_selected {
                    painter.circle_stroke(p, 15.5_f32, Stroke::new(2.5_f32, self.colors.accent));
                    painter.circle_filled(p, 11.0_f32, circle_fill);
                    painter.circle_stroke(p, 11.0_f32, Stroke::new(2.0_f32, self.colors.accent));
                } else {
                    painter.circle_filled(p, 10.5_f32, circle_fill);
                    painter.circle_stroke(
                        p,
                        10.5_f32,
                        Stroke::new(1.5_f32, self.colors.fg_on_solid),
                    );
                }
                painter.text(
                    p,
                    Align2::CENTER_CENTER,
                    format!("{}", wp.seq),
                    num_font,
                    self.colors.fg_on_solid,
                );
            }

            let badge_pos = p + vec2(0.0, 17.0);
            let badge_rect = Rect::from_center_size(badge_pos, vec2(52.0, 16.0));
            let overlaps = drawn_label_rects.iter().any(|r| r.intersects(badge_rect));
            if !overlaps {
                drawn_label_rects.push(badge_rect);
                let badge_text = if is_roi {
                    format!("ROI {}", wp.seq)
                } else {
                    format!("{} · {:.0}m", wp.seq, wp.z)
                };
                let (b_fill, b_stroke, b_text) = if is_selected {
                    (
                        if is_roi {
                            self.colors.info
                        } else {
                            self.colors.accent
                        },
                        if is_roi {
                            self.colors.info
                        } else {
                            self.colors.accent
                        },
                        self.colors.accent_fg,
                    )
                } else if is_roi {
                    (self.colors.surface, self.colors.info, self.colors.info)
                } else {
                    (self.colors.surface, self.colors.border, self.colors.fg)
                };
                painter.rect_filled(badge_rect, CornerRadius::same(4), b_fill);
                painter.rect_stroke(
                    badge_rect,
                    CornerRadius::same(4),
                    Stroke::new(1.0_f32, b_stroke),
                    StrokeKind::Inside,
                );
                painter.text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    badge_text,
                    FontId::new(11.5, theme::mono()),
                    b_text,
                );
            }
        }

        // 9.5. Draw ADS-B traffic targets
        crate::widgets::map_view::draw_adsb_traffic(
            ui,
            projector,
            map_memory.zoom(),
            &self.telemetry,
            self.traffic_prefs,
            &self.colors,
            "plan_map",
        );

        // 10. Map Click Handling for adding points
        if response.clicked()
            && !marker_interacted
            && let Some(pos) = response.interact_pointer_pos()
        {
            let unproj = projector.unproject(pos.to_vec2());
            if let Ok(mut lock) = self.clicked_map.lock() {
                *lock = Some((unproj.y(), unproj.x()));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_plan_page(
    ui: &mut Ui,
    state: &mut PlanPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    wx_ui: &shared::WxUiState,
    colors: &ThemeColors,
) {
    state.prune_toasts();

    // Process command outcomes from session
    for outcome in session.poll_outcomes() {
        match outcome.result {
            Ok(()) => state.add_toast(false, i18n::command_accepted(&outcome.name)),
            Err(e) => state.add_toast(true, e.message_tr),
        }
    }

    let is_connected = snapshot.status == SessionStatus::Connected;

    // --- 1. TOP TOOLBAR ---
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        ui.allocate_ui_with_layout(
            vec2(non_neg(ui.available_width()), 36.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                // Mode Tabs (shared segmented pill)
                shared::tab_bar(
                    ui,
                    colors,
                    &mut state.active_tab,
                    &[
                        (PlanTab::Mission, i18n::t(Key::PlanTabMission)),
                        (PlanTab::Fence, i18n::t(Key::PlanTabFence)),
                        (PlanTab::Rally, i18n::t(Key::PlanTabRally)),
                        (PlanTab::Survey, i18n::t(Key::PlanTabSurvey)),
                    ],
                );

                // Default altitude (surface2 rounded input)
                ui.label(
                    RichText::new(i18n::t(Key::PlanDefaultAltLabel))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
                Frame::NONE
                    .fill(colors.surface2)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 0))
                    .show(ui, |ui| {
                        ui.set_height(32.0);
                        ui.horizontal_centered(|ui| {
                            ui.style_mut().visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                            ui.style_mut().visuals.widgets.inactive.weak_bg_fill =
                                Color32::TRANSPARENT;
                            ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                            ui.add(
                                egui::DragValue::new(&mut state.default_altitude)
                                    .range(1.0..=120.0)
                                    .speed(1.0)
                                    .suffix(" m"),
                            );
                        });
                    });

                // File Open (.plan)
                if shared::secondary_button(ui, colors, i18n::t(Key::PlanOpenBtn)).clicked()
                    && let Some(path) = crate::widgets::file_dialog::pick_file(
                        i18n::t(Key::PlanOpenBtn),
                        &[("Plan File", &["plan", "json"])],
                    )
                {
                    match std::fs::read_to_string(&path) {
                        Ok(content) => match parse_plan_json(&content) {
                            Ok(draft) => {
                                session.set_mission_draft(draft);
                                state.add_toast(false, i18n::t(Key::PlanFileLoaded));
                            }
                            Err(e) => {
                                state.add_toast(true, i18n::plan_file_parse_err(&e.to_string()));
                            }
                        },
                        Err(e) => {
                            state.add_toast(true, i18n::plan_file_open_err(&e.to_string()));
                        }
                    }
                }

                let has_draft_items = !snapshot.mission_draft.items.is_empty();

                // File Save (.plan)
                if secondary_button_enabled(ui, colors, i18n::t(Key::PlanSaveBtn), has_draft_items)
                    .clicked()
                {
                    let draft = snapshot.mission_draft.clone();
                    match build_plan_json(&draft) {
                        Ok(json) => {
                            if let Some(path) = crate::widgets::file_dialog::save_file(
                                i18n::t(Key::PlanSaveBtn),
                                "mission.plan",
                                &[("Plan File", &["plan"])],
                            ) {
                                if let Err(e) = std::fs::write(&path, json) {
                                    state.add_toast(true, i18n::plan_file_save_err(&e.to_string()));
                                } else {
                                    state.add_toast(false, i18n::t(Key::PlanFileSaved));
                                }
                            }
                        }
                        Err(e) => {
                            state.add_toast(true, i18n::plan_build_err(&e.to_string()));
                        }
                    }
                }

                // Download from Vehicle
                let is_reading = snapshot.mission_is_reading;
                if secondary_button_enabled(
                    ui,
                    colors,
                    i18n::t(Key::PlanDownloadBtn),
                    is_connected && !is_reading,
                )
                .clicked()
                {
                    session.read_vehicle_mission();
                    state.add_toast(false, i18n::t(Key::PlanReadingToast));
                }

                // Upload to Vehicle: Primary Action
                let can_upload = is_connected && has_draft_items;
                if primary_button_enabled(ui, colors, i18n::t(Key::PlanUploadBtn), can_upload)
                    .clicked()
                {
                    let on_ground = snapshot.telemetry.armed != Some(true);
                    let issues = validate_draft(&snapshot.mission_draft, on_ground);
                    let dangers: Vec<String> = issues
                        .iter()
                        .filter(|i| i.severity == lunar_core::mission::ValidationSeverity::Danger)
                        .map(|i| i.message_tr.clone())
                        .collect();
                    let warns: Vec<String> = issues
                        .iter()
                        .filter(|i| i.severity == lunar_core::mission::ValidationSeverity::Warn)
                        .map(|i| i.message_tr.clone())
                        .collect();

                    if !dangers.is_empty() {
                        state.danger_issues = dangers;
                        state.danger_dialog_open = true;
                    } else if !warns.is_empty() {
                        state.warn_issues = warns;
                        state.warn_dialog_open = true;
                    } else {
                        session.upload_mission(false);
                        state.add_toast(false, i18n::t(Key::PlanUploadingToast));
                    }
                }

                // Clear Vehicle Mission
                if danger_button_enabled(ui, colors, i18n::t(Key::PlanClearBtn), is_connected)
                    .clicked()
                {
                    state.clear_dialog_open = true;
                }
            },
        );

        ui.add_space(6.0);

        // Status Line & Transfer Progress
        ui.horizontal(|ui| {
            if snapshot.mission_is_reading {
                ui.label(
                    RichText::new(i18n::t(Key::PlanReadingStatus))
                        .size(12.0)
                        .color(colors.accent),
                );
            } else if let Some(err) = &snapshot.mission_read_error {
                ui.label(
                    RichText::new(i18n::plan_read_err(err))
                        .size(12.0)
                        .color(colors.danger),
                );
                if shared::secondary_button(ui, colors, i18n::t(Key::PlanReadAgainBtn)).clicked() {
                    session.read_vehicle_mission();
                }
            } else {
                let vehicle_count_str = match &snapshot.mission_on_vehicle {
                    None => if !is_connected {
                        i18n::t(Key::Disconnected)
                    } else {
                        i18n::t(Key::PlanUnknown)
                    }
                    .to_string(),
                    Some(v) => i18n::plan_point_count(v.iter().filter(|it| it.seq != 0).count()),
                };

                ui.label(
                    RichText::new(i18n::t(Key::FlyDiffOnVehicle))
                        .size(12.0)
                        .color(colors.fg_muted),
                );
                ui.label(
                    RichText::new(vehicle_count_str)
                        .font(FontId::new(12.0, theme::mono()))
                        .color(colors.fg),
                );

                ui.label(RichText::new("/").size(12.0).color(colors.border));

                let draft_count = snapshot
                    .mission_draft
                    .items
                    .iter()
                    .filter(|it| it.seq != 0)
                    .count();

                ui.label(
                    RichText::new(i18n::t(Key::PlanDraftLabel))
                        .size(12.0)
                        .color(colors.fg_muted),
                );
                ui.label(
                    RichText::new(i18n::plan_point_count(draft_count))
                        .font(FontId::new(12.0, theme::mono()))
                        .color(colors.fg),
                );
                ui.label(RichText::new("—").size(12.0).color(colors.fg_muted));

                if draft_count == 0 {
                    ui.label(
                        RichText::new(i18n::t(Key::PlanDraftEmpty))
                            .size(12.0)
                            .color(colors.fg_muted),
                    );
                } else if snapshot.mission_on_vehicle.is_some()
                    && missions_equal(
                        Some(&snapshot.mission_draft.items),
                        snapshot.mission_on_vehicle.as_deref(),
                    )
                {
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            icons::CHECK,
                            i18n::t(Key::PlanMatchesVehicle)
                        ))
                        .size(12.0)
                        .strong()
                        .color(colors.ok),
                    );
                } else {
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            icons::WARNING,
                            i18n::t(Key::PlanNotUploaded)
                        ))
                        .size(12.0)
                        .strong()
                        .color(colors.warn),
                    );
                }

                if draft_count == 0
                    && snapshot
                        .mission_on_vehicle
                        .as_ref()
                        .is_some_and(|v| v.iter().any(|it| it.seq != 0))
                    && ui
                        .button(
                            RichText::new(i18n::t(Key::PlanOpenVehicleMission))
                                .size(11.5)
                                .color(colors.accent),
                        )
                        .clicked()
                {
                    session.copy_vehicle_to_draft();
                }
            }

            // Transfer progress if any (hide once finished)
            if let Some(prog) = snapshot.mission_progress
                && prog.done < prog.total
            {
                ui.separator();
                let act = if prog.is_upload {
                    i18n::t(Key::PlanUploading)
                } else {
                    i18n::t(Key::PlanDownloading)
                };
                let frac = (prog.done as f32 / prog.total.max(1) as f32).clamp(0.0, 1.0);
                ui.label(
                    RichText::new(format!("{act} ({} / {})", prog.done, prog.total))
                        .font(FontId::new(12.0, theme::mono()))
                        .color(colors.accent),
                );
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(120.0)
                        .animate(true),
                );
                ui.label(
                    RichText::new(format!("{:.0}%", frac * 100.0))
                        .font(FontId::new(12.0, theme::mono()))
                        .color(colors.fg_muted),
                );
            }
        });
    });
    ui.add_space(8.0);

    // --- 2. MAIN SPLIT: LEFT PANEL + RIGHT MAP ---
    let survey_params_snapshot = state.survey_params();
    let survey_eval: Option<Result<SurveyResult, lunar_app::survey::SurveyError>> =
        if state.survey_closed && state.survey_polygon.len() >= 3 {
            Some(generate_survey(&survey_params_snapshot))
        } else {
            None
        };
    let survey_preview_wps = match &survey_eval {
        Some(Ok(res)) => res.waypoints.clone(),
        _ => Vec::new(),
    };
    let airspace_eval = evaluate_mission_airspace(
        &snapshot.mission_draft,
        &snapshot.telemetry,
        settings,
        wx_ui,
    );

    let avail_h = non_neg(ui.available_height());
    let split_w = non_neg(ui.available_width());
    let panel_width = 380.0_f32;
    let mut map_rect = Rect::ZERO;

    ui.allocate_ui_with_layout(
        vec2(split_w, avail_h),
        egui::Layout::left_to_right(egui::Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

            // --- LEFT COLUMN (exactly 380 px wide, full remaining height) ---
            ui.allocate_ui_with_layout(
                vec2(panel_width, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(panel_width);
                    ui.set_height(avail_h);

                    shared::card_frame(colors).show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.set_height(non_neg(ui.available_height()));

                    match state.active_tab {
                        PlanTab::Mission => {
                            // Summary section: title 14 semibold, meta mono
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::PlanSummaryTitle))
                                        .font(FontId::new(14.0, theme::semibold()))
                                        .color(colors.fg),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(i18n::plan_item_count(
                                                snapshot.mission_draft.items.len(),
                                            ))
                                            .font(FontId::new(11.5, theme::mono()))
                                            .color(colors.fg_muted),
                                        );
                                    },
                                );
                            });

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    vec2(120.0, 36.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.label(
                                            RichText::new(i18n::t(Key::PlanDistanceLabel))
                                                .font(theme::font_meta())
                                                .color(colors.fg_muted),
                                        );
                                        let dist_m = snapshot.mission_draft.total_distance();
                                        let (num_str, unit_str) = if dist_m < 1000.0 {
                                            (format!("{:.0}", dist_m), " m")
                                        } else {
                                            (format!("{:.2}", dist_m / 1000.0), " km")
                                        };
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                                            ui.label(
                                                RichText::new(num_str)
                                                    .font(theme::font_value())
                                                    .color(colors.fg),
                                            );
                                            ui.label(
                                                RichText::new(unit_str)
                                                    .font(theme::font_meta())
                                                    .color(colors.fg_muted),
                                            );
                                        });
                                    },
                                );
                                ui.add_space(16.0);
                                ui.allocate_ui_with_layout(
                                    vec2(140.0, 36.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.label(
                                            RichText::new(i18n::t(Key::PlanEstTimeLabel))
                                                .font(theme::font_meta())
                                                .color(colors.fg_muted),
                                        );
                                        let time_s = snapshot.mission_draft.estimated_time(5.0);
                                        ui.label(
                                            RichText::new(format_flight_time(time_s))
                                                .font(theme::font_value())
                                                .color(colors.fg),
                                        );
                                    },
                                );
                            });

                            if settings.wx_enabled {
                                ui.add_space(10.0);
                                render_plan_airspace_card(
                                    ui,
                                    &mut state.airspace_expanded,
                                    &airspace_eval,
                                    colors,
                                );
                            }

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::PlanWaypointListTitle))
                                        .font(FontId::new(14.0, theme::semibold()))
                                        .color(colors.fg),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let wp_count = snapshot
                                            .mission_draft
                                            .items
                                            .iter()
                                            .filter(|it| it.seq != 0)
                                            .count();
                                        ui.label(
                                            RichText::new(i18n::plan_point_count(wp_count))
                                                .font(FontId::new(11.5, theme::mono()))
                                                .color(colors.fg_muted),
                                        );
                                        ui.menu_button(
                                            RichText::new(format!(
                                                "{} {}",
                                                icons::PLUS,
                                                i18n::t(Key::PlanAddItemMenuBtn)
                                            ))
                                            .font(FontId::new(11.5, theme::semibold()))
                                            .color(colors.fg),
                                            |ui| {
                                                if ui
                                                    .button(i18n::t(Key::PlanAddItemTakePhoto))
                                                    .clicked()
                                                {
                                                    let mut added_seq = None;
                                                    session.update_draft(|d| {
                                                        added_seq = Some(d.add_do_take_photo());
                                                    });
                                                    state.selected_item_seq = added_seq;
                                                    ui.close();
                                                }
                                                if ui
                                                    .button(i18n::t(Key::PlanAddItemTriggerDist))
                                                    .clicked()
                                                {
                                                    let mut added_seq = None;
                                                    session.update_draft(|d| {
                                                        added_seq =
                                                            Some(d.add_do_trigger_distance(15.0));
                                                    });
                                                    state.selected_item_seq = added_seq;
                                                    ui.close();
                                                }
                                                if ui
                                                    .button(i18n::t(Key::PlanAddItemGimbalAngle))
                                                    .clicked()
                                                {
                                                    let mut added_seq = None;
                                                    session.update_draft(|d| {
                                                        added_seq =
                                                            Some(d.add_do_gimbal_angles(-45.0, 0.0));
                                                    });
                                                    state.selected_item_seq = added_seq;
                                                    ui.close();
                                                }
                                                if ui.button(i18n::t(Key::PlanAddItemRoi)).clicked()
                                                {
                                                    let (lat, lon) = state
                                                        .selected_item_seq
                                                        .and_then(|s| {
                                                            snapshot
                                                                .mission_draft
                                                                .items
                                                                .iter()
                                                                .find(|i| {
                                                                    i.seq == s
                                                                        && (i.x != 0 || i.y != 0)
                                                                })
                                                                .map(|i| (i.lat(), i.lon()))
                                                        })
                                                        .or_else(|| {
                                                            snapshot
                                                                .mission_draft
                                                                .items
                                                                .iter()
                                                                .rev()
                                                                .find(|i| i.x != 0 || i.y != 0)
                                                                .map(|i| (i.lat(), i.lon()))
                                                        })
                                                        .or_else(|| {
                                                            snapshot
                                                                .mission_draft
                                                                .home_position
                                                                .map(|h| (h[0], h[1]))
                                                        })
                                                        .or_else(|| {
                                                            snapshot
                                                                .telemetry
                                                                .lat
                                                                .zip(snapshot.telemetry.lon)
                                                        })
                                                        .unwrap_or((41.0, 29.0));
                                                    let alt = state.default_altitude;
                                                    let mut added_seq = None;
                                                    session.update_draft(|d| {
                                                        added_seq =
                                                            Some(d.add_do_roi(lat, lon, alt));
                                                    });
                                                    state.selected_item_seq = added_seq;
                                                    ui.close();
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                            ui.add_space(8.0);

                            let wp_scroll_h = non_neg(ui.available_height());
                            ScrollArea::vertical()
                                .id_salt("plan_waypoints_scroll")
                                .max_height(wp_scroll_h)
                                .min_scrolled_height(wp_scroll_h.min(48.0))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(non_neg(ui.available_width()));
                                    if snapshot.mission_draft.items.is_empty() {
                                        ui.vertical_centered(|ui| {
                                            ui.add_space(20.0);
                                            ui.label(
                                                RichText::new(i18n::t(Key::PlanNoWaypointsTitle))
                                                    .font(theme::font_body_semibold())
                                                    .color(colors.fg_muted),
                                            );
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(i18n::t(Key::PlanNoWaypointsHint))
                                                    .font(theme::font_meta())
                                                    .color(colors.fg_muted),
                                            );
                                            ui.add_space(20.0);
                                        });
                                    } else {
                                        let mut move_up_idx = None;
                                        let mut move_down_idx = None;
                                        let mut remove_seq = None;

                                        let selected_fill = Color32::from_rgba_unmultiplied(
                                            colors.accent.r(),
                                            colors.accent.g(),
                                            colors.accent.b(),
                                            36,
                                        );
                                        let items_len = snapshot.mission_draft.items.len();
                                        for (idx, it) in
                                            snapshot.mission_draft.items.iter().enumerate()
                                        {
                                            let is_sel = state.selected_item_seq == Some(it.seq);
                                            let fill_c = if is_sel {
                                                selected_fill
                                            } else {
                                                colors.surface2
                                            };
                                            let stroke_c =
                                                if is_sel { colors.accent } else { colors.border };

                                            Frame::NONE
                                                .fill(fill_c)
                                                .stroke(Stroke::new(1.0_f32, stroke_c))
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(Margin::symmetric(8, 6))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        // Seq circle
                                                        let (c_bg, c_fg) = if is_sel {
                                                            (colors.accent, colors.accent_fg)
                                                        } else {
                                                            (
                                                                theme::DARK_COLORS.surface,
                                                                colors.fg_on_solid,
                                                            )
                                                        };
                                                        let rect = ui
                                                            .allocate_exact_size(
                                                                vec2(22.0, 22.0),
                                                                egui::Sense::hover(),
                                                            )
                                                            .0;
                                                        ui.painter().circle_filled(
                                                            rect.center(),
                                                            10.0,
                                                            c_bg,
                                                        );
                                                        ui.painter().text(
                                                            rect.center(),
                                                            Align2::CENTER_CENTER,
                                                            format!("{}", it.seq),
                                                            FontId::new(11.5, theme::mono()),
                                                            c_fg,
                                                        );

                                                        let item_title = match it.command {
                                                            178 => format!(
                                                                "{} · {:.1} m/s",
                                                                command_name(it.command),
                                                                it.param2
                                                            ),
                                                            MAV_CMD_DO_SET_CAM_TRIGG_DIST => {
                                                                if it.param1 <= 0.0 {
                                                                    i18n::t(Key::PlanBadgeTriggerOff)
                                                                        .to_string()
                                                                } else {
                                                                    format!(
                                                                        "{} · {:.1} m",
                                                                        command_name(it.command),
                                                                        it.param1
                                                                    )
                                                                }
                                                            }
                                                            MAV_CMD_DO_DIGICAM_CONTROL => {
                                                                i18n::t(Key::PlanBadgePhoto)
                                                                    .to_string()
                                                            }
                                                            MAV_CMD_DO_MOUNT_CONTROL => {
                                                                format!(
                                                                    "{} · {:.0}° / {:.0}°",
                                                                    i18n::t(Key::PlanBadgeGimbal),
                                                                    it.param1,
                                                                    it.param3
                                                                )
                                                            }
                                                            MAV_CMD_DO_SET_ROI => {
                                                                format!(
                                                                    "{} · {:.0}m",
                                                                    i18n::t(Key::PlanBadgeRoi),
                                                                    it.z
                                                                )
                                                            }
                                                            _ => format!(
                                                                "{} · {:.0}m",
                                                                command_name(it.command),
                                                                it.z
                                                            ),
                                                        };
                                                        if ui
                                                            .add(
                                                                egui::Label::new(
                                                                    RichText::new(item_title)
                                                                        .font(theme::font_body())
                                                                        .color(colors.fg),
                                                                )
                                                                .truncate()
                                                                .sense(egui::Sense::click()),
                                                            )
                                                            .on_hover_cursor(
                                                                egui::CursorIcon::PointingHand,
                                                            )
                                                            .clicked()
                                                        {
                                                            state.selected_item_seq = Some(it.seq);
                                                        }

                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                if ui
                                                                    .button(
                                                                        RichText::new(icons::TRASH)
                                                                            .size(12.0)
                                                                            .color(colors.danger),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    remove_seq = Some(it.seq);
                                                                }
                                                                if idx < items_len - 1
                                                                    && ui
                                                                        .button(
                                                                            RichText::new(
                                                                                icons::ARROW_DOWN,
                                                                            )
                                                                            .size(12.0),
                                                                        )
                                                                        .clicked()
                                                                {
                                                                    move_down_idx = Some(idx);
                                                                }
                                                                if idx > 0
                                                                    && ui
                                                                        .button(
                                                                            RichText::new(
                                                                                icons::ARROW_UP,
                                                                            )
                                                                            .size(12.0),
                                                                        )
                                                                        .clicked()
                                                                {
                                                                    move_up_idx = Some(idx);
                                                                }
                                                            },
                                                        );
                                                    });
                                                });
                                            ui.add_space(4.0);
                                        }

                                        if let Some(s) = remove_seq {
                                            session.update_draft(|d| d.remove_item(s));
                                            if state.selected_item_seq == Some(s) {
                                                state.selected_item_seq = None;
                                            }
                                        }
                                        if let Some(idx) = move_up_idx {
                                            session.update_draft(|d| d.move_item(idx, idx - 1));
                                        }
                                        if let Some(idx) = move_down_idx {
                                            session.update_draft(|d| d.move_item(idx, idx + 1));
                                        }
                                    }

                                    // Selected item editor
                                    if let Some(seq) = state.selected_item_seq
                                        && let Some(item) = snapshot
                                            .mission_draft
                                            .items
                                            .iter()
                                            .find(|i| i.seq == seq)
                                    {
                                        ui.add_space(10.0);
                                        Frame::NONE
                                            .fill(colors.surface2)
                                            .stroke(Stroke::new(1.0_f32, colors.border))
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(Margin::same(10))
                                            .show(ui, |ui| {
                                                ui.set_width(non_neg(ui.available_width()));
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(i18n::plan_point_details(
                                                            seq,
                                                        ))
                                                        .font(FontId::new(14.0, theme::semibold()))
                                                        .color(colors.fg),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if ui
                                                                .button(i18n::t(Key::Close))
                                                                .clicked()
                                                            {
                                                                state.selected_item_seq = None;
                                                            }
                                                        },
                                                    );
                                                });

                                                ui.add_space(6.0);

                                                // Command dropdown
                                                let mut cur_cmd = item.command;
                                                egui::ComboBox::from_label(i18n::t(
                                                    Key::PlanCommandLabel,
                                                ))
                                                .selected_text(command_name(cur_cmd))
                                                .show_ui(ui, |ui| {
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        16,
                                                        i18n::t(Key::PlanCmdWaypoint),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        22,
                                                        i18n::t(Key::PlanCmdTakeoff),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        21,
                                                        i18n::t(Key::PlanCmdLand),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        20,
                                                        i18n::t(Key::PlanCmdRtl),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        19,
                                                        i18n::t(Key::PlanCmdLoiterTime),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        178,
                                                        i18n::t(Key::PlanCmdChangeSpeed),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        MAV_CMD_DO_SET_ROI,
                                                        i18n::t(Key::PlanCmdSetRoi),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        MAV_CMD_DO_SET_CAM_TRIGG_DIST,
                                                        i18n::t(Key::PlanCmdCamTriggDist),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        MAV_CMD_DO_DIGICAM_CONTROL,
                                                        i18n::t(Key::PlanCmdTakePhoto),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        MAV_CMD_DO_MOUNT_CONTROL,
                                                        i18n::t(Key::PlanCmdMountControl),
                                                    );
                                                    ui.selectable_value(
                                                        &mut cur_cmd,
                                                        177,
                                                        i18n::t(Key::PlanCmdJump),
                                                    );
                                                });
                                                if cur_cmd != item.command {
                                                    session.update_draft(|d| {
                                                        d.update_item_command(seq, cur_cmd)
                                                    });
                                                }

                                                ui.add_space(6.0);

                                                // Command-specific parameter editor
                                                match item.command {
                                                    MAV_CMD_DO_DIGICAM_CONTROL => {
                                                        ui.label(
                                                            RichText::new(i18n::t(
                                                                Key::PlanDoCmdNoPosNote,
                                                            ))
                                                            .size(11.5)
                                                            .color(colors.fg_muted),
                                                        );
                                                    }
                                                    MAV_CMD_DO_SET_CAM_TRIGG_DIST => {
                                                        let mut dist = item.param1;
                                                        ui.horizontal(|ui| {
                                                            ui.label(i18n::t(
                                                                Key::PlanTriggerDistLabel,
                                                            ));
                                                            if ui
                                                                .add(
                                                                    egui::DragValue::new(&mut dist)
                                                                        .range(0.0..=500.0)
                                                                        .speed(0.5)
                                                                        .max_decimals(1)
                                                                        .suffix(" m"),
                                                                )
                                                                .changed()
                                                            {
                                                                session.update_draft(|d| {
                                                                    d.update_item_params(
                                                                        seq, dist, 0.0, 1.0, 0.0,
                                                                    )
                                                                });
                                                            }
                                                        });
                                                        ui.label(
                                                            RichText::new(i18n::t(
                                                                Key::PlanTriggerOffHint,
                                                            ))
                                                            .size(11.0)
                                                            .color(colors.fg_muted),
                                                        );
                                                    }
                                                    MAV_CMD_DO_MOUNT_CONTROL => {
                                                        let mut pitch = item.param1.clamp(
                                                            GIMBAL_PITCH_MIN_DEG,
                                                            GIMBAL_PITCH_MAX_DEG,
                                                        );
                                                        let mut yaw = item.param3.clamp(
                                                            GIMBAL_YAW_MIN_DEG,
                                                            GIMBAL_YAW_MAX_DEG,
                                                        );
                                                        let mut changed = false;
                                                        ui.horizontal(|ui| {
                                                            ui.label(i18n::t(
                                                                Key::PlanGimbalPitchLabel,
                                                            ));
                                                            changed |= ui
                                                                .add(
                                                                    egui::DragValue::new(
                                                                        &mut pitch,
                                                                    )
                                                                    .range(
                                                                        GIMBAL_PITCH_MIN_DEG
                                                                            ..=GIMBAL_PITCH_MAX_DEG,
                                                                    )
                                                                    .speed(1.0)
                                                                    .suffix("°"),
                                                                )
                                                                .changed();
                                                        });
                                                        ui.horizontal(|ui| {
                                                            ui.label(i18n::t(
                                                                Key::PlanGimbalYawLabel,
                                                            ));
                                                            changed |= ui
                                                                .add(
                                                                    egui::DragValue::new(&mut yaw)
                                                                        .range(
                                                                            GIMBAL_YAW_MIN_DEG
                                                                                ..=GIMBAL_YAW_MAX_DEG,
                                                                        )
                                                                        .speed(1.0)
                                                                        .suffix("°"),
                                                                )
                                                                .changed();
                                                        });
                                                        if changed {
                                                            session.update_draft(|d| {
                                                                d.update_item_params(
                                                                    seq, pitch, 0.0, yaw, 0.0,
                                                                )
                                                            });
                                                        }
                                                        ui.label(
                                                            RichText::new(i18n::t(
                                                                Key::PlanDoCmdNoPosNote,
                                                            ))
                                                            .size(11.0)
                                                            .color(colors.fg_muted),
                                                        );
                                                    }
                                                    MAV_CMD_DO_SET_ROI => {
                                                        let mut lat = item.lat();
                                                        let mut lon = item.lon();
                                                        let mut alt = item.z;
                                                        ui.horizontal(|ui| {
                                                            ui.label(i18n::t(Key::PlanLatLabel));
                                                            let lat_ch = ui
                                                                .add(
                                                                    egui::DragValue::new(&mut lat)
                                                                        .range(-90.0..=90.0)
                                                                        .speed(0.00001)
                                                                        .max_decimals(6),
                                                                )
                                                                .changed();
                                                            ui.label(i18n::t(Key::PlanLonLabel));
                                                            let lon_ch = ui
                                                                .add(
                                                                    egui::DragValue::new(&mut lon)
                                                                        .range(-180.0..=180.0)
                                                                        .speed(0.00001)
                                                                        .max_decimals(6),
                                                                )
                                                                .changed();
                                                            if lat_ch || lon_ch {
                                                                session.update_draft(|d| {
                                                                    d.update_item_coords(
                                                                        seq, lat, lon,
                                                                    )
                                                                });
                                                            }
                                                        });
                                                        ui.horizontal(|ui| {
                                                            ui.label(i18n::t(Key::PlanRoiAltLabel));
                                                            if ui
                                                                .add(
                                                                    egui::DragValue::new(&mut alt)
                                                                        .range(-50.0..=500.0)
                                                                        .speed(1.0)
                                                                        .suffix(" m"),
                                                                )
                                                                .changed()
                                                            {
                                                                session.update_draft(|d| {
                                                                    d.update_item_altitude(seq, alt)
                                                                });
                                                            }
                                                        });
                                                        ui.label(
                                                            RichText::new(i18n::t(
                                                                Key::PlanRoiMapHint,
                                                            ))
                                                            .size(11.0)
                                                            .color(colors.fg_muted),
                                                        );
                                                    }
                                                    178 => {
                                                        let mut speed = item.param2;
                                                        ui.horizontal(|ui| {
                                                            ui.label(i18n::t(Key::PlanSpeedLabel));
                                                            if ui
                                                                .add(
                                                                    egui::DragValue::new(
                                                                        &mut speed,
                                                                    )
                                                                    .range(0.5..=50.0)
                                                                    .speed(0.5)
                                                                    .suffix(" m/s"),
                                                                )
                                                                .changed()
                                                            {
                                                                session.update_draft(|d| {
                                                                    d.update_item_params(
                                                                        seq,
                                                                        item.param1,
                                                                        speed,
                                                                        item.param3,
                                                                        item.param4,
                                                                    )
                                                                });
                                                            }
                                                        });
                                                    }
                                                    19 => {
                                                        let mut hold = item.param1;
                                                        let mut alt = item.z;
                                                        ui.horizontal(|ui| {
                                                            ui.label(i18n::t(
                                                                Key::PlanHoldTimeLabel,
                                                            ));
                                                            if ui
                                                                .add(
                                                                    egui::DragValue::new(&mut hold)
                                                                        .range(0.0..=600.0)
                                                                        .speed(1.0)
                                                                        .suffix(" s"),
                                                                )
                                                                .changed()
                                                            {
                                                                session.update_draft(|d| {
                                                                    d.update_item_params(
                                                                        seq,
                                                                        hold,
                                                                        item.param2,
                                                                        item.param3,
                                                                        item.param4,
                                                                    )
                                                                });
                                                            }
                                                        });
                                                        ui.horizontal(|ui| {
                                                            ui.label(i18n::t(
                                                                Key::PlanAltitudeLabel,
                                                            ));
                                                            if ui
                                                                .add(
                                                                    egui::DragValue::new(&mut alt)
                                                                        .range(1.0..=120.0)
                                                                        .speed(1.0),
                                                                )
                                                                .changed()
                                                            {
                                                                session.update_draft(|d| {
                                                                    d.update_item_altitude(seq, alt)
                                                                });
                                                            }
                                                        });
                                                    }
                                                    20 | 177 => {
                                                        if item.command == 177 {
                                                            ui.label(
                                                                RichText::new(i18n::t(
                                                                    Key::PlanDoCmdNoPosNote,
                                                                ))
                                                                .size(11.0)
                                                                .color(colors.fg_muted),
                                                            );
                                                        }
                                                    }
                                                    _ => {
                                                        let mut alt = item.z;
                                                        ui.horizontal(|ui| {
                                                            ui.label(i18n::t(
                                                                Key::PlanAltitudeLabel,
                                                            ));
                                                            if ui
                                                                .add(
                                                                    egui::DragValue::new(&mut alt)
                                                                        .range(1.0..=120.0)
                                                                        .speed(1.0),
                                                                )
                                                                .changed()
                                                            {
                                                                session.update_draft(|d| {
                                                                    d.update_item_altitude(seq, alt)
                                                                });
                                                            }
                                                        });
                                                    }
                                                }
                                            });
                                    }
                                });
                        }
                        PlanTab::Fence => {
                            ui.label(
                                RichText::new(i18n::t(Key::PlanFenceToolsTitle))
                                    .font(FontId::new(14.0, theme::semibold()))
                                    .color(colors.fg),
                            );
                            ui.add_space(8.0);

                            // Draw mode
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    &mut state.fence_draw_mode,
                                    FenceDrawMode::Polygon,
                                    i18n::t(Key::PlanFencePolygon),
                                );
                                ui.selectable_value(
                                    &mut state.fence_draw_mode,
                                    FenceDrawMode::Circle,
                                    i18n::t(Key::PlanFenceCircle),
                                );
                            });

                            ui.add_space(4.0);
                            // Inclusion / Exclusion
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    &mut state.fence_inclusion,
                                    true,
                                    i18n::t(Key::PlanFenceInclusion),
                                );
                                ui.selectable_value(
                                    &mut state.fence_inclusion,
                                    false,
                                    i18n::t(Key::PlanFenceExclusion),
                                );
                            });

                            ui.add_space(6.0);
                            let hint = if state.fence_draw_mode == FenceDrawMode::Polygon {
                                i18n::t(Key::PlanFencePolyHint)
                            } else {
                                i18n::t(Key::PlanFenceCircleHint)
                            };
                            ui.label(
                                RichText::new(hint)
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::PlanFenceDefinedTitle))
                                        .font(FontId::new(14.0, theme::semibold()))
                                        .color(colors.fg),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let count = snapshot.mission_draft.fence_polygons.len()
                                            + snapshot.mission_draft.fence_circles.len();
                                        ui.label(
                                            RichText::new(i18n::plan_fence_count(count))
                                                .font(FontId::new(11.5, theme::mono()))
                                                .color(colors.fg_muted),
                                        );
                                    },
                                );
                            });
                            ui.add_space(8.0);

                            let fence_scroll_h = non_neg(ui.available_height());
                            ScrollArea::vertical()
                                .id_salt("plan_fence_scroll")
                                .max_height(fence_scroll_h)
                                .min_scrolled_height(fence_scroll_h.min(48.0))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(non_neg(ui.available_width()));

                                    // Polygon list
                                    let mut remove_poly_idx = None;
                                    for (idx, poly) in
                                        snapshot.mission_draft.fence_polygons.iter().enumerate()
                                    {
                                        ui.horizontal(|ui| {
                                            let tag = if poly.inclusion {
                                                i18n::t(Key::PlanFenceTagIncl)
                                            } else {
                                                i18n::t(Key::PlanFenceTagExcl)
                                            };
                                            let col = if poly.inclusion {
                                                colors.ok
                                            } else {
                                                colors.danger
                                            };
                                            ui.label(RichText::new(tag).size(11.0).color(col));
                                            ui.label(
                                                RichText::new(i18n::plan_fence_poly_item(
                                                    poly.points.len(),
                                                ))
                                                .size(12.0)
                                                .color(colors.fg),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .button(
                                                            RichText::new(icons::TRASH)
                                                                .size(12.0)
                                                                .color(colors.danger),
                                                        )
                                                        .clicked()
                                                    {
                                                        remove_poly_idx = Some(idx);
                                                    }
                                                },
                                            );
                                        });
                                    }
                                    if let Some(i) = remove_poly_idx {
                                        session.update_draft(|d| {
                                            if i < d.fence_polygons.len() {
                                                d.fence_polygons.remove(i);
                                            }
                                        });
                                    }

                                    // Circle list
                                    let mut remove_circle_idx = None;
                                    for (idx, circle) in
                                        snapshot.mission_draft.fence_circles.iter().enumerate()
                                    {
                                        ui.horizontal(|ui| {
                                            let tag = if circle.inclusion {
                                                i18n::t(Key::PlanFenceTagIncl)
                                            } else {
                                                i18n::t(Key::PlanFenceTagExcl)
                                            };
                                            let col = if circle.inclusion {
                                                colors.ok
                                            } else {
                                                colors.danger
                                            };
                                            ui.label(RichText::new(tag).size(11.0).color(col));
                                            ui.label(
                                                RichText::new(i18n::plan_fence_circle_item(
                                                    circle.radius,
                                                ))
                                                .size(12.0)
                                                .color(colors.fg),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .button(
                                                            RichText::new(icons::TRASH)
                                                                .size(12.0)
                                                                .color(colors.danger),
                                                        )
                                                        .clicked()
                                                    {
                                                        remove_circle_idx = Some(idx);
                                                    }
                                                },
                                            );
                                        });
                                    }
                                    if let Some(i) = remove_circle_idx {
                                        session.update_draft(|d| {
                                            if i < d.fence_circles.len() {
                                                d.fence_circles.remove(i);
                                            }
                                        });
                                    }

                                    if !snapshot.mission_draft.fence_polygons.is_empty()
                                        || !snapshot.mission_draft.fence_circles.is_empty()
                                    {
                                        ui.add_space(8.0);
                                        if shared::danger_button(
                                            ui,
                                            colors,
                                            i18n::t(Key::PlanFenceClearAll),
                                        )
                                        .clicked()
                                        {
                                            session.update_draft(|d| {
                                                d.fence_polygons.clear();
                                                d.fence_circles.clear();
                                            });
                                        }
                                    }
                                });
                        }
                        PlanTab::Rally => {
                            ui.label(
                                RichText::new(i18n::t(Key::PlanRallyTitle))
                                    .font(FontId::new(14.0, theme::semibold()))
                                    .color(colors.fg),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(i18n::t(Key::PlanRallyHint))
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::PlanRallyDefinedTitle))
                                        .font(FontId::new(14.0, theme::semibold()))
                                        .color(colors.fg),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(i18n::plan_point_count(
                                                snapshot.mission_draft.rally_points.len(),
                                            ))
                                            .font(FontId::new(11.5, theme::mono()))
                                            .color(colors.fg_muted),
                                        );
                                    },
                                );
                            });
                            ui.add_space(8.0);

                            let rally_scroll_h = non_neg(ui.available_height());
                            ScrollArea::vertical()
                                .id_salt("plan_rally_scroll")
                                .max_height(rally_scroll_h)
                                .min_scrolled_height(rally_scroll_h.min(48.0))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(non_neg(ui.available_width()));
                                    let mut remove_rp_idx = None;
                                    for (idx, rp) in
                                        snapshot.mission_draft.rally_points.iter().enumerate()
                                    {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "R{} · ({:.5}, {:.5}) · {:.0}m",
                                                    idx + 1,
                                                    rp.lat,
                                                    rp.lon,
                                                    rp.alt
                                                ))
                                                .font(FontId::new(12.0, theme::mono()))
                                                .color(colors.fg),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .button(
                                                            RichText::new(icons::TRASH)
                                                                .size(12.0)
                                                                .color(colors.danger),
                                                        )
                                                        .clicked()
                                                    {
                                                        remove_rp_idx = Some(idx);
                                                    }
                                                },
                                            );
                                        });
                                    }
                                    if let Some(i) = remove_rp_idx {
                                        session.update_draft(|d| {
                                            if i < d.rally_points.len() {
                                                d.rally_points.remove(i);
                                            }
                                        });
                                    }

                                    if !snapshot.mission_draft.rally_points.is_empty() {
                                        ui.add_space(8.0);
                                        if shared::danger_button(
                                            ui,
                                            colors,
                                            i18n::t(Key::PlanRallyClearAll),
                                        )
                                        .clicked()
                                        {
                                            session.update_draft(|d| d.rally_points.clear());
                                        }
                                    }
                                });
                        }
                        PlanTab::Survey => {
                            render_survey_panel(
                                ui,
                                state,
                                session,
                                colors,
                                &survey_params_snapshot,
                                survey_eval.as_ref(),
                            );
                        }
                    }
                });
            },
        );

        // --- RIGHT MAP ---
        let vehicle_pos = match (snapshot.telemetry.lat, snapshot.telemetry.lon) {
            (Some(lat), Some(lon)) => Some(lat_lon(lat, lon)),
            _ => None,
        };
        let home_pos = match (snapshot.telemetry.home_lat, snapshot.telemetry.home_lon) {
            (Some(lat), Some(lon)) => Some(lat_lon(lat, lon)),
            _ => snapshot
                .mission_draft
                .home_position
                .map(|[lat, lon, _]| lat_lon(lat, lon)),
        };
        let is_lost = snapshot.status == SessionStatus::Lost;

        if let (false, Some(pos)) = (
            state.map_state.has_jumped_to_vehicle,
            vehicle_pos.or(home_pos),
        ) {
            state.map_state.has_jumped_to_vehicle = true;
            state.map_state.center_pos = pos;
            state.map_state.map_memory.center_at(pos);
            let _ = state.map_state.map_memory.set_zoom(16.0);
        }

        let dragged_item = Arc::new(Mutex::new(None));
        let dragged_clone = Arc::clone(&dragged_item);
        let dragged_survey_vertex = Arc::new(Mutex::new(None));
        let dragged_survey_clone = Arc::clone(&dragged_survey_vertex);
        let survey_close_clicked = Arc::new(Mutex::new(false));
        let survey_close_clone = Arc::clone(&survey_close_clicked);
        let clicked_map = Arc::new(Mutex::new(None));
        let clicked_clone = Arc::clone(&clicked_map);
        let selected_item = Arc::new(Mutex::new(None));
        let selected_clone = Arc::clone(&selected_item);

        let traffic_prefs = shared::map_traffic_prefs(ui.ctx());
        let plugin = PlanMapPlugin {
            draft: snapshot.mission_draft.clone(),
            selected_seq: state.selected_item_seq,
            in_progress_poly: state.in_progress_poly.clone(),
            in_progress_circle_center: state.in_progress_circle_center,
            survey_polygon: state.survey_polygon.clone(),
            survey_closed: state.survey_closed,
            survey_preview_wps,
            vehicle_pos,
            heading_deg: snapshot.telemetry.heading_deg,
            is_lost,
            home_pos,
            colors: *colors,
            telemetry: snapshot.telemetry.clone(),
            traffic_prefs,
            airspace_warn_seqs: airspace_eval.warn_seqs.clone(),
            dragged_item: dragged_clone,
            dragged_survey_vertex: dragged_survey_clone,
            survey_close_clicked: survey_close_clone,
            clicked_map: clicked_clone,
            selected_item: selected_clone,
        };

        crate::widgets::map_view::keep_tiles_flowing(ui.ctx());

        let tiles = if state.map_state.is_satellite {
            &mut state.map_state.satellite_tiles
        } else {
            &mut state.map_state.street_tiles
        };

        let map = Map::new(
            Some(tiles),
            &mut state.map_state.map_memory,
            state.map_state.center_pos,
        )
        .with_plugin(plugin);
        let map = crate::widgets::map_view::with_input_prefs(ui, map);

        let map_card_w = non_neg(ui.available_width());
        let mut map_inner_rect = Rect::ZERO;
        let mut map_dragged = false;

        ui.allocate_ui_with_layout(
            vec2(map_card_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(map_card_w);
                ui.set_height(avail_h);
                shared::card_frame(colors)
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        let inner_w = non_neg(ui.available_width());
                        let inner_h = non_neg(ui.available_height());
                        ui.set_width(inner_w);
                        ui.set_height(inner_h);
                        map_inner_rect = ui.available_rect_before_wrap();
                        ui.set_clip_rect(map_inner_rect);

                        let map_response = ui.add_sized(vec2(inner_w, inner_h), map);
                        map_dragged = map_response.dragged();

                        paint_rounded_corner_mask(
                            ui.painter(),
                            map_inner_rect,
                            10.0,
                            colors.surface,
                        );
                        ui.painter().rect_stroke(
                            map_inner_rect,
                            CornerRadius::same(10),
                            Stroke::new(1.0_f32, colors.border),
                            StrokeKind::Inside,
                        );
                    });
            },
        );

        if map_dragged {
            state.map_state.following_vehicle = false;
        }

        // Handle dragged item
        if let Ok(mut lock) = dragged_item.lock()
            && let Some((seq, lat, lon)) = lock.take()
        {
            session.update_draft(|d| d.update_item_coords(seq, lat, lon));
        }

        // Handle dragged survey polygon vertex
        if let Ok(mut lock) = dragged_survey_vertex.lock()
            && let Some((idx, lat, lon)) = lock.take()
            && idx < state.survey_polygon.len()
        {
            state.survey_polygon[idx] = (lat, lon);
        }

        // Handle clicking first vertex ring to close open survey polygon
        if let Ok(mut lock) = survey_close_clicked.lock()
            && *lock
        {
            *lock = false;
            if state.survey_polygon.len() >= 3 {
                state.survey_closed = true;
            }
        }

        // Handle item selection
        if let Ok(mut lock) = selected_item.lock()
            && let Some(seq) = lock.take()
        {
            state.selected_item_seq = Some(seq);
        }

        // Handle map click
        if let Ok(mut lock) = clicked_map.lock()
            && let Some((lat, lon)) = lock.take()
        {
            match state.active_tab {
                PlanTab::Mission => {
                    let alt = state.default_altitude;
                    session.update_draft(|d| {
                        d.add_item(lat, lon, Some(alt));
                    });
                }
                PlanTab::Fence => {
                    if state.fence_draw_mode == FenceDrawMode::Polygon {
                        if state.in_progress_poly.len() >= 3 {
                            if let Some(&first) = state.in_progress_poly.first() {
                                let dist = haversine(first.0, first.1, lat, lon);
                                if dist < 30.0 {
                                    // Close polygon
                                    let pts = std::mem::take(&mut state.in_progress_poly);
                                    let id = format!(
                                        "poly_{}",
                                        snapshot.mission_draft.fence_polygons.len()
                                    );
                                    let inc = state.fence_inclusion;
                                    session.update_draft(|d| {
                                        d.fence_polygons.push(FencePolygon {
                                            id,
                                            inclusion: inc,
                                            points: pts,
                                        });
                                    });
                                } else {
                                    state.in_progress_poly.push((lat, lon));
                                }
                            }
                        } else {
                            state.in_progress_poly.push((lat, lon));
                        }
                    } else {
                        // Circle mode
                        if let Some(center) = state.in_progress_circle_center.take() {
                            let radius = haversine(center.0, center.1, lat, lon);
                            if radius >= 5.0 {
                                let id = format!(
                                    "circle_{}",
                                    snapshot.mission_draft.fence_circles.len()
                                );
                                let inc = state.fence_inclusion;
                                session.update_draft(|d| {
                                    d.fence_circles.push(FenceCircle {
                                        id,
                                        inclusion: inc,
                                        center,
                                        radius,
                                    });
                                });
                            }
                        } else {
                            state.in_progress_circle_center = Some((lat, lon));
                        }
                    }
                }
                PlanTab::Rally => {
                    let id = format!("rally_{}", snapshot.mission_draft.rally_points.len());
                    let alt = state.default_altitude;
                    session.update_draft(|d| {
                        d.rally_points.push(RallyPoint { id, lat, lon, alt });
                    });
                }
                PlanTab::Survey => {
                    if !state.survey_closed {
                        if state.survey_polygon.len() >= 3
                            && let Some(&first) = state.survey_polygon.first()
                            && haversine(first.0, first.1, lat, lon) < 30.0
                        {
                            state.survey_closed = true;
                        } else {
                            state.survey_polygon.push((lat, lon));
                        }
                    }
                }
            }
        }

        // Floating map overlay controls (matching Fly page)
        map_rect = map_inner_rect;
        crate::widgets::map_view::render_map_overlays(
            ui,
            &mut state.map_state,
            map_inner_rect,
            vehicle_pos,
            home_pos,
            "plan",
            colors,
        );
    });

    // --- 3. MODAL DIALOGS ---
    let screen_rect = ui.ctx().content_rect();

    // Danger Validation Dialog
    if state.danger_dialog_open {
        Area::new(Id::new("plan_danger_dialog_scrim"))
            .order(Order::Middle)
            .fixed_pos(screen_rect.min)
            .show(ui.ctx(), |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(non_neg_vec2(screen_rect.size()), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(160));
            });

        egui::Window::new(i18n::t(Key::PlanDangerDialogTitle))
            .id(Id::new("plan_danger_dialog_window"))
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(screen_rect.center())
            .frame(
                Frame::NONE
                    .fill(colors.surface)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(20)),
            )
            .show(ui.ctx(), |ui| {
                ui.set_width(420.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::PlanDangerDialogTitle))
                            .size(18.0)
                            .strong()
                            .color(colors.danger),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::shared::dialog_close_button(ui, colors).clicked() {
                            state.danger_dialog_open = false;
                        }
                    });
                });

                ui.add_space(8.0);
                ui.label(
                    RichText::new(i18n::t(Key::PlanDangerDialogDesc))
                        .size(13.0)
                        .color(colors.fg_muted),
                );

                ui.add_space(8.0);
                let frame_resp = Frame::NONE
                    .fill(colors.danger_bg)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        for err in &state.danger_issues {
                            ui.label(
                                RichText::new(format!("- {err}"))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                        }
                    });
                let rect = frame_resp.response.rect;
                let bar_rect = Rect::from_min_max(
                    rect.left_top(),
                    Pos2::new(rect.left() + 3.0, rect.bottom()),
                );
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(2), colors.danger);

                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if shared::secondary_button(ui, colors, i18n::t(Key::Close)).clicked() {
                        state.danger_dialog_open = false;
                    }
                });
            });
    }

    // Warning Validation Dialog
    if state.warn_dialog_open {
        Area::new(Id::new("plan_warn_dialog_scrim"))
            .order(Order::Middle)
            .fixed_pos(screen_rect.min)
            .show(ui.ctx(), |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(non_neg_vec2(screen_rect.size()), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(160));
            });

        egui::Window::new(i18n::t(Key::PlanWarnDialogTitle))
            .id(Id::new("plan_warn_dialog_window"))
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(screen_rect.center())
            .frame(
                Frame::NONE
                    .fill(colors.surface)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(20)),
            )
            .show(ui.ctx(), |ui| {
                ui.set_width(420.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::PlanWarnDialogTitle))
                            .size(18.0)
                            .strong()
                            .color(colors.warn),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::shared::dialog_close_button(ui, colors).clicked() {
                            state.warn_dialog_open = false;
                        }
                    });
                });

                ui.add_space(8.0);
                ui.label(
                    RichText::new(i18n::t(Key::PlanWarnDialogDesc))
                        .size(13.0)
                        .color(colors.fg_muted),
                );

                ui.add_space(8.0);
                let frame_resp = Frame::NONE
                    .fill(colors.warn_bg)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        for warn in &state.warn_issues {
                            ui.label(
                                RichText::new(format!("- {warn}"))
                                    .size(12.0)
                                    .color(colors.fg),
                            );
                        }
                    });
                let rect = frame_resp.response.rect;
                let bar_rect = Rect::from_min_max(
                    rect.left_top(),
                    Pos2::new(rect.left() + 3.0, rect.bottom()),
                );
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(2), colors.warn);

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if shared::primary_button(ui, colors, i18n::t(Key::PlanUploadBtn)).clicked() {
                        state.warn_dialog_open = false;
                        session.upload_mission(true);
                        state.add_toast(false, i18n::t(Key::PlanUploadingToast));
                    }

                    if shared::secondary_button(ui, colors, i18n::t(Key::Cancel)).clicked() {
                        state.warn_dialog_open = false;
                    }
                });
            });
    }

    // Clear Mission Confirm Dialog
    if state.clear_dialog_open {
        Area::new(Id::new("plan_clear_dialog_scrim"))
            .order(Order::Middle)
            .fixed_pos(screen_rect.min)
            .show(ui.ctx(), |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(non_neg_vec2(screen_rect.size()), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(160));
            });

        egui::Window::new(i18n::t(Key::PlanClearDialogTitle))
            .id(Id::new("plan_clear_dialog_window"))
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(screen_rect.center())
            .frame(
                Frame::NONE
                    .fill(colors.surface)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(20)),
            )
            .show(ui.ctx(), |ui| {
                ui.set_width(400.0);
                ui.label(
                    RichText::new(i18n::t(Key::PlanClearDialogTitle))
                        .size(18.0)
                        .strong()
                        .color(colors.fg),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(i18n::t(Key::PlanClearDialogDesc))
                        .size(14.0)
                        .color(colors.fg_muted),
                );

                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if shared::danger_button(ui, colors, i18n::t(Key::PlanClearDialogTitle))
                        .clicked()
                    {
                        state.clear_dialog_open = false;
                        session.clear_mission();
                        state.add_toast(false, i18n::t(Key::PlanClearingToast));
                    }

                    if shared::secondary_button(ui, colors, i18n::t(Key::Cancel)).clicked() {
                        state.clear_dialog_open = false;
                    }
                });
            });
    }

    // Toast Notifications (bottom-centre of the map area, above map controls)
    shared::render_toasts(
        ui.ctx(),
        Id::new("plan_toasts_layer"),
        &mut state.toasts,
        map_rect,
        colors,
    );
}

fn primary_button_enabled(
    ui: &mut Ui,
    colors: &ThemeColors,
    text: &str,
    enabled: bool,
) -> egui::Response {
    if enabled {
        shared::primary_button(ui, colors, text)
    } else {
        let btn = egui::Button::new(
            RichText::new(text)
                .color(colors.fg_muted.gamma_multiply(0.55))
                .font(theme::font_body_semibold()),
        )
        .fill(colors.accent.gamma_multiply(0.30))
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(vec2(0.0, 32.0));
        ui.add_enabled(false, btn)
    }
}

fn secondary_button_enabled(
    ui: &mut Ui,
    colors: &ThemeColors,
    text: &str,
    enabled: bool,
) -> egui::Response {
    if enabled {
        shared::secondary_button(ui, colors, text)
    } else {
        let btn = egui::Button::new(
            RichText::new(text)
                .color(colors.fg_muted.gamma_multiply(0.55))
                .font(theme::font_body()),
        )
        .fill(colors.surface2.gamma_multiply(0.60))
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(vec2(0.0, 32.0));
        ui.add_enabled(false, btn)
    }
}

fn danger_button_enabled(
    ui: &mut Ui,
    colors: &ThemeColors,
    text: &str,
    enabled: bool,
) -> egui::Response {
    if enabled {
        shared::danger_button(ui, colors, text)
    } else {
        let btn = egui::Button::new(
            RichText::new(text)
                .color(colors.danger.gamma_multiply(0.45))
                .font(theme::font_body_semibold()),
        )
        .fill(colors.danger_bg.gamma_multiply(0.50))
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(vec2(0.0, 32.0));
        ui.add_enabled(false, btn)
    }
}

fn render_survey_panel(
    ui: &mut Ui,
    state: &mut PlanPageState,
    session: &Session,
    colors: &ThemeColors,
    params: &SurveyParams,
    survey_eval: Option<&Result<SurveyResult, lunar_app::survey::SurveyError>>,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(i18n::t(Key::PlanSurveyTitle))
                .font(FontId::new(14.0, theme::semibold()))
                .color(colors.fg),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(i18n::plan_survey_vertices(state.survey_polygon.len()))
                    .font(FontId::new(11.5, theme::mono()))
                    .color(colors.fg_muted),
            );
        });
    });

    ui.add_space(6.0);
    let hint = if state.survey_closed {
        i18n::t(Key::PlanSurveyEditHint)
    } else {
        i18n::t(Key::PlanSurveyDrawHint)
    };
    ui.add(
        egui::Label::new(
            RichText::new(hint)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        )
        .wrap(),
    );

    if !state.survey_polygon.is_empty() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if !state.survey_closed
                && state.survey_polygon.len() >= 3
                && shared::secondary_button(ui, colors, i18n::t(Key::PlanSurveyClosePolyBtn))
                    .clicked()
            {
                state.survey_closed = true;
            }
            if shared::secondary_button(ui, colors, i18n::t(Key::PlanSurveyClearPolyBtn)).clicked()
            {
                state.survey_polygon.clear();
                state.survey_closed = false;
            }
        });
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);

    // Reserve bottom row for "Göreve ekle" and "İptal"
    let footer_h = 40.0_f32;
    let scroll_h = non_neg(ui.available_height() - footer_h);

    ScrollArea::vertical()
        .id_salt("plan_survey_scroll")
        .max_height(scroll_h)
        .min_scrolled_height(scroll_h.min(48.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));

            // Altitude
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::t(Key::PlanSurveyAltitudeLabel))
                        .font(theme::font_body())
                        .color(colors.fg),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                    ui.add(
                        egui::DragValue::new(&mut state.survey_altitude_m)
                            .range(1.0..=120.0)
                            .speed(1.0)
                            .suffix(" m"),
                    );
                });
            });

            ui.add_space(6.0);

            // Angle slider + "fit to longest edge" button
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::t(Key::PlanSurveyAngleLabel))
                        .font(theme::font_body())
                        .color(colors.fg),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_fit = state.survey_polygon.len() >= 2;
                    if secondary_button_enabled(
                        ui,
                        colors,
                        i18n::t(Key::PlanSurveyFitLongestBtn),
                        can_fit,
                    )
                    .clicked()
                        && let Some(ang) = longest_edge_angle_deg(&state.survey_polygon)
                    {
                        state.survey_angle_deg = ang.round();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                ui.add(
                    egui::Slider::new(&mut state.survey_angle_deg, 0.0..=360.0)
                        .step_by(1.0)
                        .suffix("°"),
                );
            });

            ui.add_space(6.0);

            // Spacing vs Camera mode selector
            ui.push_id("survey_spacing_mode_tabs", |ui| {
                shared::tab_bar(
                    ui,
                    colors,
                    &mut state.survey_use_camera,
                    &[
                        (false, i18n::t(Key::PlanSurveyModeManual)),
                        (true, i18n::t(Key::PlanSurveyModeCamera)),
                    ],
                );
            });
            ui.add_space(6.0);

            if !state.survey_use_camera {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::PlanSurveySpacingLabel))
                            .font(theme::font_body())
                            .color(colors.fg),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                        ui.add(
                            egui::DragValue::new(&mut state.survey_spacing_m)
                                .range(1.0..=500.0)
                                .speed(0.5)
                                .suffix(" m"),
                        );
                    });
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.checkbox(
                        &mut state.survey_trigger_enabled,
                        i18n::t(Key::PlanSurveyTriggerEnable),
                    );
                    if state.survey_trigger_enabled {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                            ui.add(
                                egui::DragValue::new(&mut state.survey_trigger_distance_m)
                                    .range(1.0..=500.0)
                                    .speed(0.5)
                                    .suffix(" m"),
                            );
                        });
                    }
                });
            } else {
                let selected_spec = CAMERA_PRESETS
                    .get(state.survey_camera_idx)
                    .copied()
                    .unwrap_or(CAMERA_PRESETS[0]);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::PlanSurveyCameraLabel))
                            .font(theme::font_body())
                            .color(colors.fg),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::ComboBox::from_id_salt("survey_camera_combo")
                            .selected_text(selected_spec.name)
                            .show_ui(ui, |ui| {
                                for (idx, preset) in CAMERA_PRESETS.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut state.survey_camera_idx,
                                        idx,
                                        preset.name,
                                    );
                                }
                            });
                    });
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::PlanSurveyFrontOverlapLabel))
                            .font(theme::font_body())
                            .color(colors.fg),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                        ui.add(
                            egui::Slider::new(&mut state.survey_front_overlap_pct, 0.0..=95.0)
                                .step_by(1.0)
                                .suffix("%"),
                        );
                    });
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::PlanSurveySideOverlapLabel))
                            .font(theme::font_body())
                            .color(colors.fg),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                        ui.add(
                            egui::Slider::new(&mut state.survey_side_overlap_pct, 0.0..=95.0)
                                .step_by(1.0)
                                .suffix("%"),
                        );
                    });
                });

                if let Ok(metrics) = compute_camera_metrics(
                    &selected_spec,
                    state.survey_altitude_m,
                    (state.survey_front_overlap_pct / 100.0).clamp(0.0, 0.95),
                    (state.survey_side_overlap_pct / 100.0).clamp(0.0, 0.95),
                ) {
                    ui.label(
                        RichText::new(format!(
                            "{}: {:.1} m  |  {}: {:.1} m",
                            i18n::t(Key::PlanSurveyDerivedSpacing),
                            metrics.spacing_m,
                            i18n::t(Key::PlanSurveyDerivedTrigger),
                            metrics.trigger_distance_m
                        ))
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                    );
                }
            }

            ui.add_space(6.0);

            // Overshoot
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::t(Key::PlanSurveyOvershootLabel))
                        .font(theme::font_body())
                        .color(colors.fg),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                    ui.add(
                        egui::DragValue::new(&mut state.survey_overshoot_m)
                            .range(0.0..=100.0)
                            .speed(1.0)
                            .suffix(" m"),
                    );
                });
            });

            ui.add_space(4.0);

            // Speed
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut state.survey_speed_enabled,
                    i18n::t(Key::PlanSurveySpeedEnable),
                );
                if state.survey_speed_enabled {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                        ui.add(
                            egui::DragValue::new(&mut state.survey_speed_m_s)
                                .range(1.0..=30.0)
                                .speed(0.5)
                                .suffix(" m/s"),
                        );
                    });
                }
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            // Live Preview Stats
            ui.label(
                RichText::new(i18n::t(Key::PlanSurveyStatsTitle))
                    .font(FontId::new(14.0, theme::semibold()))
                    .color(colors.fg),
            );
            ui.add_space(6.0);

            match survey_eval {
                None => {
                    ui.label(
                        RichText::new(i18n::t(Key::NoData))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                }
                Some(Err(err)) => {
                    let msg = i18n::plan_survey_error(err);
                    shared::callout(ui, colors, shared::BadgeTone::Danger, icons::WARNING, &msg);
                }
                Some(Ok(res)) => {
                    let lines_str = format!("{}", res.line_count);
                    let len_str = format_distance(res.total_length_m);
                    let time_str = res
                        .est_time_s
                        .map(format_flight_time)
                        .unwrap_or_else(|| "—".to_string());
                    let photos_str = res
                        .photo_count
                        .map(|p| format!("{p}"))
                        .unwrap_or_else(|| "—".to_string());
                    let gsd_str = res
                        .gsd_cm_px
                        .map(|g| format!("{g:.2} cm/px"))
                        .unwrap_or_else(|| "—".to_string());

                    ui.horizontal(|ui| {
                        survey_stat_cell(
                            ui,
                            colors,
                            i18n::t(Key::PlanSurveyStatLines),
                            &lines_str,
                            96.0,
                        );
                        survey_stat_cell(
                            ui,
                            colors,
                            i18n::t(Key::PlanSurveyStatLength),
                            &len_str,
                            116.0,
                        );
                        survey_stat_cell(
                            ui,
                            colors,
                            i18n::t(Key::PlanSurveyStatTime),
                            &time_str,
                            104.0,
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        survey_stat_cell(
                            ui,
                            colors,
                            i18n::t(Key::PlanSurveyStatPhotos),
                            &photos_str,
                            96.0,
                        );
                        survey_stat_cell(
                            ui,
                            colors,
                            i18n::t(Key::PlanSurveyStatGsd),
                            &gsd_str,
                            140.0,
                        );
                    });
                }
            }
        });

    ui.add_space(8.0);
    let can_add = matches!(survey_eval, Some(Ok(_)));
    ui.horizontal(|ui| {
        if primary_button_enabled(ui, colors, i18n::t(Key::PlanSurveyAddBtn), can_add).clicked()
            && let Some(Ok(res)) = survey_eval
        {
            let wp_count = res.waypoints.len();
            let alt = params.altitude_m;
            let spd = params.speed_m_s;
            let trig = res.trigger_distance_m;
            session.update_draft(|d| {
                d.append_survey(res, alt, spd, trig);
            });
            state.survey_polygon.clear();
            state.survey_closed = false;
            state.active_tab = PlanTab::Mission;
            state.add_toast(false, i18n::plan_survey_added_toast(wp_count));
        }

        if shared::secondary_button(ui, colors, i18n::t(Key::Cancel)).clicked() {
            state.survey_polygon.clear();
            state.survey_closed = false;
            state.active_tab = PlanTab::Mission;
        }
    });
}

fn survey_stat_cell(ui: &mut Ui, colors: &ThemeColors, label: &str, value: &str, width: f32) {
    ui.allocate_ui_with_layout(
        vec2(width, 36.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.label(
                RichText::new(label)
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
            ui.label(
                RichText::new(value)
                    .font(theme::font_value())
                    .color(colors.fg),
            );
        },
    );
}

fn paint_rounded_corner_mask(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    mask_color: Color32,
) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    if r <= 0.5 {
        return;
    }

    const STEPS: usize = 8;
    let corners = [
        (
            rect.left_top(),
            rect.left_top() + vec2(r, r),
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
        (
            rect.right_top(),
            rect.right_top() + vec2(-r, r),
            1.5 * std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
        ),
        (
            rect.right_bottom(),
            rect.right_bottom() + vec2(-r, -r),
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            rect.left_bottom(),
            rect.left_bottom() + vec2(r, -r),
            0.5 * std::f32::consts::PI,
            std::f32::consts::PI,
        ),
    ];

    let mut mesh = egui::Mesh::default();
    for (corner, arc_center, start_a, end_a) in corners {
        let base_idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, mask_color);
        for step in 0..=STEPS {
            let t = step as f32 / STEPS as f32;
            let a = start_a + (end_a - start_a) * t;
            let pt = arc_center + vec2(a.cos() * r, a.sin() * r);
            mesh.colored_vertex(pt, mask_color);
        }
        for step in 0..STEPS {
            mesh.add_triangle(
                base_idx,
                base_idx + 1 + step as u32,
                base_idx + 2 + step as u32,
            );
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

struct MissionAirspaceEval {
    warnings: Vec<String>,
    warn_seqs: HashSet<u16>,
    status_msg: Option<&'static str>,
    is_dimmed: bool,
    has_data: bool,
    unknown_alt: bool,
}

fn waypoint_msl_m(wp: &lunar_core::mission::MissionItem, ground_msl_m: Option<f64>) -> Option<f64> {
    let z = f64::from(wp.z);
    if !z.is_finite() {
        return None;
    }
    match wp.frame {
        // MAV_FRAME_GLOBAL / MAV_FRAME_GLOBAL_INT (AMSL)
        0 | 5 => Some(z),
        // MAV_FRAME_GLOBAL_RELATIVE_ALT / MAV_FRAME_GLOBAL_RELATIVE_ALT_INT
        3 | 6 => ground_msl_m.map(|g| g + z),
        // MAV_FRAME_GLOBAL_TERRAIN_ALT / MAV_FRAME_GLOBAL_TERRAIN_ALT_INT (treated as relative)
        10 | 11 => ground_msl_m.map(|g| g + z),
        _ => None,
    }
}

struct ZoneWarningAccum {
    zone: Arc<lunar_app::airspace::Zone>,
    lower_str: String,
    upper_str: String,
    wp_seqs: Vec<u16>,
    legs: Vec<(u16, u16)>,
}

fn compute_mission_airspace_warnings(
    draft: &MissionDraft,
    telemetry: &lunar_app::telemetry::Telemetry,
    store: &lunar_app::airspace::AirspaceStore,
) -> (Vec<String>, HashSet<u16>, bool) {
    compute_mission_airspace_warnings_for(draft, telemetry, store, i18n::current_lang())
}

fn compute_mission_airspace_warnings_for(
    draft: &MissionDraft,
    telemetry: &lunar_app::telemetry::Telemetry,
    store: &lunar_app::airspace::AirspaceStore,
    lang: i18n::Lang,
) -> (Vec<String>, HashSet<u16>, bool) {
    let route_wps: Vec<&lunar_core::mission::MissionItem> = draft
        .items
        .iter()
        .filter(|it| {
            it.seq != 0
                && (it.x != 0 || it.y != 0)
                && it.command != MAV_CMD_DO_SET_ROI
                && it.command != 195
        })
        .collect();
    if route_wps.is_empty() {
        return (Vec::new(), HashSet::new(), false);
    }

    let home_msl_m = draft
        .home_position
        .map(|[_, _, alt]| alt)
        .filter(|a| a.is_finite())
        .or_else(|| shared::telemetry_ground_msl_m(telemetry));

    let mut unknown_alt = home_msl_m.is_none();
    let mut warn_seqs = HashSet::new();
    let mut groups: HashMap<
        (String, lunar_app::airspace::ZoneKind, String, String),
        ZoneWarningAccum,
    > = HashMap::new();

    let mut record_zone =
        |z: Arc<lunar_app::airspace::Zone>, wp_seq: Option<u16>, leg: Option<(u16, u16)>| {
            let lower_str = z.lower.display_string();
            let upper_str = z.upper.display_string();
            let key = (z.name.clone(), z.kind, lower_str.clone(), upper_str.clone());
            let entry = groups.entry(key).or_insert_with(|| ZoneWarningAccum {
                zone: z,
                lower_str,
                upper_str,
                wp_seqs: Vec::new(),
                legs: Vec::new(),
            });
            if let Some(seq) = wp_seq
                && !entry.wp_seqs.contains(&seq)
            {
                entry.wp_seqs.push(seq);
            }
            if let Some(l) = leg
                && !entry.legs.contains(&l)
            {
                entry.legs.push(l);
            }
        };

    for wp in &route_wps {
        let lat = wp.x as f64 / 1e7;
        let lon = wp.y as f64 / 1e7;
        let zones = match (home_msl_m, waypoint_msl_m(wp, home_msl_m)) {
            (Some(ground_msl), Some(alt_msl)) => store.zones_at_alt(lat, lon, alt_msl, ground_msl),
            _ => {
                unknown_alt = true;
                store.zones_at(lat, lon)
            }
        };
        for z in zones {
            warn_seqs.insert(wp.seq);
            record_zone(z, Some(wp.seq), None);
        }
    }

    for pair in route_wps.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let a_ll = (a.x as f64 / 1e7, a.y as f64 / 1e7);
        let b_ll = (b.x as f64 / 1e7, b.y as f64 / 1e7);
        let zones = match (
            home_msl_m,
            waypoint_msl_m(a, home_msl_m),
            waypoint_msl_m(b, home_msl_m),
        ) {
            (Some(ground_msl), Some(alt_a), Some(alt_b)) => {
                store.zones_crossed_alt(a_ll, b_ll, alt_a, alt_b, ground_msl)
            }
            _ => {
                unknown_alt = true;
                store.zones_crossed(a_ll, b_ll)
            }
        };
        for z in zones {
            warn_seqs.insert(a.seq);
            warn_seqs.insert(b.seq);
            record_zone(z, None, Some((a.seq, b.seq)));
        }
    }

    let mut list: Vec<ZoneWarningAccum> = groups.into_values().collect();
    list.sort_by(|a, b| {
        a.zone
            .kind
            .sort_priority()
            .cmp(&b.zone.kind.sort_priority())
            .then_with(|| a.zone.name.cmp(&b.zone.name))
            .then_with(|| a.lower_str.cmp(&b.lower_str))
            .then_with(|| a.upper_str.cmp(&b.upper_str))
    });

    let warnings = list
        .into_iter()
        .map(|g| {
            let lim = format!("{}–{}", g.lower_str, g.upper_str);
            i18n::plan_airspace_zone_warn_for(
                &g.zone.name,
                i18n::wx_zone_kind_label_for(g.zone.kind, lang),
                &lim,
                &g.wp_seqs,
                &g.legs,
                lang,
            )
        })
        .collect();

    (warnings, warn_seqs, unknown_alt)
}

fn evaluate_mission_airspace(
    draft: &MissionDraft,
    telemetry: &lunar_app::telemetry::Telemetry,
    settings: &AppSettings,
    wx_ui: &shared::WxUiState,
) -> MissionAirspaceEval {
    if !settings.wx_enabled {
        return MissionAirspaceEval {
            warnings: Vec::new(),
            warn_seqs: HashSet::new(),
            status_msg: Some(i18n::t(Key::WxDisabledNotice)),
            is_dimmed: true,
            has_data: false,
            unknown_alt: false,
        };
    }
    if !wx_ui.has_fix() {
        return MissionAirspaceEval {
            warnings: Vec::new(),
            warn_seqs: HashSet::new(),
            status_msg: Some(i18n::t(Key::WxWaitingVehicleFix)),
            is_dimmed: true,
            has_data: false,
            unknown_alt: false,
        };
    }
    if wx_ui.offline {
        return MissionAirspaceEval {
            warnings: Vec::new(),
            warn_seqs: HashSet::new(),
            status_msg: Some(i18n::t(Key::WxNoInternet)),
            is_dimmed: true,
            has_data: false,
            unknown_alt: false,
        };
    }
    if !settings.airspace_enabled {
        return MissionAirspaceEval {
            warnings: Vec::new(),
            warn_seqs: HashSet::new(),
            status_msg: Some(i18n::t(Key::WxAirspaceLayerOff)),
            is_dimmed: true,
            has_data: false,
            unknown_alt: false,
        };
    }
    if wx_ui.all_nearby_no_data() {
        return MissionAirspaceEval {
            warnings: Vec::new(),
            warn_seqs: HashSet::new(),
            status_msg: Some(i18n::t(Key::WxAirspaceNoCountryData)),
            is_dimmed: false,
            has_data: false,
            unknown_alt: false,
        };
    }
    if !wx_ui.has_airspace_data_for_nearby() {
        return MissionAirspaceEval {
            warnings: Vec::new(),
            warn_seqs: HashSet::new(),
            status_msg: Some(i18n::t(Key::PlanAirspaceNoData)),
            is_dimmed: wx_ui.loading_airspace,
            has_data: false,
            unknown_alt: false,
        };
    }

    let has_route_wps = draft.items.iter().any(|it| {
        it.seq != 0
            && (it.x != 0 || it.y != 0)
            && it.command != MAV_CMD_DO_SET_ROI
            && it.command != 195
    });
    if !has_route_wps {
        return MissionAirspaceEval {
            warnings: Vec::new(),
            warn_seqs: HashSet::new(),
            status_msg: Some(i18n::t(Key::PlanAirspaceNoMission)),
            is_dimmed: false,
            has_data: true,
            unknown_alt: false,
        };
    }

    let (warnings, warn_seqs, unknown_alt) =
        compute_mission_airspace_warnings(draft, telemetry, &wx_ui.airspace_store);

    MissionAirspaceEval {
        warnings,
        warn_seqs,
        status_msg: None,
        is_dimmed: false,
        has_data: true,
        unknown_alt,
    }
}

fn render_plan_airspace_card(
    ui: &mut Ui,
    expanded: &mut bool,
    eval: &MissionAirspaceEval,
    colors: &ThemeColors,
) {
    const MAX_COLLAPSED: usize = 4;
    let has_warnings = !eval.warnings.is_empty();
    let (bg, border, fg) = if has_warnings {
        (
            colors.warn_bg,
            colors.warn.gamma_multiply(0.55),
            colors.warn,
        )
    } else if eval.is_dimmed {
        (
            colors.surface2.gamma_multiply(0.6),
            colors.border.gamma_multiply(0.6),
            colors.fg_muted,
        )
    } else {
        (colors.surface2, colors.border, colors.fg_muted)
    };

    Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.label(
                    RichText::new(egui_phosphor::regular::POLYGON)
                        .size(13.0)
                        .color(fg),
                );
                ui.label(
                    RichText::new(i18n::t(Key::PlanAirspaceCheckTitle))
                        .font(theme::font_body_semibold())
                        .color(if has_warnings { fg } else { colors.fg }),
                );
            });
            ui.add_space(4.0);
            if let Some(msg) = eval.status_msg {
                ui.add(
                    egui::Label::new(RichText::new(msg).font(theme::font_meta()).color(fg)).wrap(),
                );
            } else {
                if eval.unknown_alt && eval.has_data {
                    ui.add(
                        egui::Label::new(
                            RichText::new(i18n::t(Key::PlanAirspaceUnknownAltNote))
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        )
                        .wrap(),
                    );
                    ui.add_space(2.0);
                }

                if eval.warnings.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(i18n::t(Key::PlanAirspaceNoIssues))
                                .font(theme::font_meta())
                                .color(colors.ok),
                        )
                        .wrap(),
                    );
                } else {
                    if eval.warnings.len() <= MAX_COLLAPSED || !*expanded {
                        for row in eval.warnings.iter().take(MAX_COLLAPSED) {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(row).font(theme::font_meta()).color(colors.fg),
                                )
                                .wrap(),
                            );
                        }
                        if eval.warnings.len() > MAX_COLLAPSED {
                            let extra = eval.warnings.len() - MAX_COLLAPSED;
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(i18n::plan_airspace_more(extra))
                                            .font(theme::font_meta())
                                            .color(colors.info),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                *expanded = true;
                            }
                        }
                    } else {
                        ScrollArea::vertical()
                            .id_salt("plan_airspace_warnings_scroll")
                            .max_height(160.0)
                            .min_scrolled_height(48.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(non_neg(ui.available_width()));
                                for row in &eval.warnings {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(row)
                                                .font(theme::font_meta())
                                                .color(colors.fg),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                        if ui
                            .add(
                                egui::Label::new(
                                    RichText::new(i18n::t(Key::PlanAirspaceCollapseBtn))
                                        .font(theme::font_meta())
                                        .color(colors.info),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            *expanded = false;
                        }
                    }

                    if eval.has_data {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("© openAIP")
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        );
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunar_app::airspace::{
        AirspaceStore, BBox, CachedCountryAirspace, Limit, LimitUnit, ReferenceDatum, Zone,
        ZoneKind,
    };
    use lunar_app::telemetry::Telemetry;
    use lunar_core::mission::MissionItem;

    fn zone(name: &str, kind: ZoneKind, lower: Limit, upper: Limit) -> Zone {
        Zone {
            name: name.to_string(),
            kind,
            icao_class: None,
            country: "TR".to_string(),
            lower,
            upper,
            updated_at: String::new(),
            polygons: vec![vec![(39.8, 32.7), (39.8, 33.0), (40.1, 33.0), (40.1, 32.7)]],
            holes: Vec::new(),
            bbox: BBox {
                min_lon: 32.7,
                min_lat: 39.8,
                max_lon: 33.0,
                max_lat: 40.1,
            },
        }
    }

    fn wp_with_frame(seq: u16, lat: f64, lon: f64, z: f32, frame: u8) -> MissionItem {
        let mut it = MissionItem::waypoint(seq, lat, lon, z);
        it.frame = frame;
        it
    }

    #[test]
    fn test_plan_airspace_vertical_grouping_and_sorting() {
        let gnd = Limit {
            value: 0.0,
            unit: LimitUnit::Meters,
            datum: ReferenceDatum::Gnd,
        };
        let tma = zone(
            "ANKARA TMA",
            ZoneKind::Tma,
            Limit {
                value: 4500.0,
                unit: LimitUnit::Feet,
                datum: ReferenceDatum::Msl,
            },
            Limit {
                value: 245.0,
                unit: LimitUnit::FlightLevel,
                datum: ReferenceDatum::Std,
            },
        );
        let ctr = zone(
            "ESENBOGA CTR",
            ZoneKind::Ctr,
            gnd,
            Limit {
                value: 4000.0,
                unit: LimitUnit::Feet,
                datum: ReferenceDatum::Msl,
            },
        );
        let danger = zone(
            "LT-D20 ANKARA / MÜRTED",
            ZoneKind::Danger,
            gnd,
            Limit {
                value: 12000.0,
                unit: LimitUnit::Feet,
                datum: ReferenceDatum::Msl,
            },
        );
        let restricted = zone(
            "LT-R10",
            ZoneKind::Restricted,
            gnd,
            Limit {
                value: 5000.0,
                unit: LimitUnit::Feet,
                datum: ReferenceDatum::Msl,
            },
        );
        let prohibited = zone(
            "LT-P01",
            ZoneKind::Prohibited,
            gnd,
            Limit {
                value: 3500.0,
                unit: LimitUnit::Feet,
                datum: ReferenceDatum::Msl,
            },
        );

        let store =
            AirspaceStore::with_cache_dir(std::env::temp_dir().join("lunaruav_plan_asp_test"));
        store.insert_country(CachedCountryAirspace {
            cc: "tr".to_string(),
            fetched_at_unix: 1_797_500_000,
            no_data: false,
            zones: vec![tma, ctr, danger, restricted, prohibited],
        });

        // WP 1 outside, WP 2 outside, WP 3 inside box at 40 m AGL; home = 900 m MSL
        let mut draft = MissionDraft::new();
        draft.home_position = Some([39.9, 32.5, 900.0]);
        draft.items = vec![
            wp_with_frame(1, 39.95, 32.50, 40.0, 3),
            wp_with_frame(2, 39.95, 32.60, 40.0, 3),
            wp_with_frame(3, 39.95, 32.85, 40.0, 10), // terrain frame treated as relative
        ];

        let telemetry = Telemetry::default();
        let (warnings, warn_seqs, unknown_alt) =
            compute_mission_airspace_warnings_for(&draft, &telemetry, &store, i18n::Lang::Tr);

        assert!(!unknown_alt);
        assert!(warn_seqs.contains(&2));
        assert!(warn_seqs.contains(&3));
        assert!(!warn_seqs.contains(&1));

        // TMA (4500 ft MSL) is excluded at 940 m MSL; remaining 4 sorted: Prohibited, Restricted, Danger, CTR.
        assert_eq!(warnings.len(), 4);
        assert!(warnings[0].starts_with("LT-P01 (Yasaklı"));
        assert!(warnings[1].starts_with("LT-R10 (Kısıtlı"));
        assert!(warnings[2].starts_with("LT-D20 ANKARA / MÜRTED (Tehlikeli"));
        assert!(warnings[2].ends_with(": 3. nokta, 2–3 bacağı"));
        assert!(warnings[3].starts_with("ESENBOGA CTR (CTR"));

        // Unknown home altitude falls back to 2D and includes TMA + sets unknown_alt = true
        draft.home_position = None;
        let (warnings_2d, _, unknown_2d) =
            compute_mission_airspace_warnings_for(&draft, &telemetry, &store, i18n::Lang::Tr);
        assert!(unknown_2d);
        assert_eq!(warnings_2d.len(), 5);
        assert!(warnings_2d[4].starts_with("ANKARA TMA (TMA"));

        // AMSL waypoint at 2000 m MSL with vehicle home = 900 m MSL hits TMA too
        draft.items = vec![wp_with_frame(1, 39.95, 32.85, 2000.0, 0)];
        let tel_with_home = Telemetry {
            home_alt_m: Some(900.0),
            ..Default::default()
        };
        let (warnings_amsl, _, unknown_amsl) =
            compute_mission_airspace_warnings_for(&draft, &tel_with_home, &store, i18n::Lang::Tr);
        assert!(!unknown_amsl);
        assert!(warnings_amsl.iter().any(|w| w.starts_with("ANKARA TMA")));
    }
}
