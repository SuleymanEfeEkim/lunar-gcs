//! Interactive map component powered by `walkers`.

use egui::{
    Align2, Button, Color32, CornerRadius, FontId, Frame, Margin, RichText, Stroke, StrokeKind, Ui,
};
use lunar_app::session::{SessionSnapshot, SessionStatus};
use walkers::sources::TileSource;
use walkers::{
    HttpOptions, HttpTiles, Map, MapMemory, Plugin, Position, Projector, TileId, lat_lon,
};

use crate::theme::ThemeColors;

#[derive(Clone, Copy)]
pub struct EsriSatellite;

impl TileSource for EsriSatellite {
    fn tile_url(&self, tile_id: TileId) -> String {
        format!(
            "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{}/{}/{}",
            tile_id.zoom, tile_id.y, tile_id.x
        )
    }

    fn attribution(&self) -> walkers::sources::Attribution {
        walkers::sources::Attribution {
            text: "Esri, Maxar, Earthstar Geographics",
            url: "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer",
            logo_light: None,
            logo_dark: None,
        }
    }

    fn max_zoom(&self) -> u8 {
        17
    }
}

#[derive(Clone, Copy)]
pub struct OsmStreet;

impl TileSource for OsmStreet {
    fn tile_url(&self, tile_id: TileId) -> String {
        format!(
            "https://tile.openstreetmap.org/{}/{}/{}.png",
            tile_id.zoom, tile_id.x, tile_id.y
        )
    }

    fn attribution(&self) -> walkers::sources::Attribution {
        walkers::sources::Attribution {
            text: "(c) OpenStreetMap contributors",
            url: "https://www.openstreetmap.org/copyright",
            logo_light: None,
            logo_dark: None,
        }
    }

    fn max_zoom(&self) -> u8 {
        19
    }
}

pub struct MapState {
    pub satellite_tiles: HttpTiles,
    pub street_tiles: HttpTiles,
    pub is_satellite: bool,
    pub map_memory: MapMemory,
    pub center_pos: Position,
    pub has_jumped_to_vehicle: bool,
    pub following_vehicle: bool,
    pub track: Vec<(f64, f64)>,
    pub target_pos: Option<(f64, f64, f32)>,
    pub pending_goto_click: Option<(egui::Pos2, f64, f64)>,
}

impl MapState {
    pub fn new(ctx: &egui::Context) -> Self {
        let cache_dir = directories::ProjectDirs::from("com", "lunaruav", "LunarUavGCS")
            .map(|p| p.cache_dir().join("map_tiles"))
            .unwrap_or_else(|| std::env::temp_dir().join("lunaruav_gcs_tiles"));

        let sat_options = HttpOptions {
            cache: Some(cache_dir.clone()),
            ..Default::default()
        };
        let street_options = HttpOptions {
            cache: Some(cache_dir),
            ..Default::default()
        };

        let satellite_tiles = HttpTiles::with_options(EsriSatellite, sat_options, ctx.to_owned());
        let street_tiles = HttpTiles::with_options(OsmStreet, street_options, ctx.to_owned());

        let mut map_memory = MapMemory::default();
        let center_pos = lat_lon(39.0, 35.0);
        map_memory.center_at(center_pos);
        let _ = map_memory.set_zoom(5.0);

        Self {
            satellite_tiles,
            street_tiles,
            is_satellite: true,
            map_memory,
            center_pos,
            has_jumped_to_vehicle: false,
            following_vehicle: true,
            track: Vec::new(),
            target_pos: None,
            pending_goto_click: None,
        }
    }

    pub fn update_telemetry(&mut self, snapshot: &SessionSnapshot) {
        if let (Some(lat), Some(lon)) = (snapshot.telemetry.lat, snapshot.telemetry.lon) {
            let current_pos = lat_lon(lat, lon);

            if let Some((t_lat, t_lon, _)) = self.target_pos {
                let dist = crate::widgets::instrument_panel::haversine(lat, lon, t_lat, t_lon);
                if dist < 2.0 {
                    self.target_pos = None;
                }
            }

            let has_3d =
                lunar_app::health::gps_fix_3d(snapshot.telemetry.gps_fix.as_deref()) == Some(true);

            // Without a 3D fix just stop recording; a short GPS drop in flight
            // must not wipe the trail. Bogus jumps are handled below.
            if has_3d {
                if let Some(&(last_lat, last_lon)) = self.track.last() {
                    let jump_dist =
                        crate::widgets::instrument_panel::haversine(last_lat, last_lon, lat, lon);
                    if jump_dist > 1000.0 {
                        self.track.clear();
                    }
                }

                let should_append = match self.track.last() {
                    Some(&(last_lat, last_lon)) => {
                        (last_lat - lat).abs() > 0.000005 || (last_lon - lon).abs() > 0.000005
                    }
                    None => true,
                };

                if should_append {
                    if self.track.len() >= 2000 {
                        self.track.remove(0);
                    }
                    self.track.push((lat, lon));
                }
            }

            if !self.has_jumped_to_vehicle {
                self.has_jumped_to_vehicle = true;
                self.center_pos = current_pos;
                self.map_memory.center_at(current_pos);
                let _ = self.map_memory.set_zoom(17.0);
            } else if self.following_vehicle {
                self.center_pos = current_pos;
                self.map_memory.center_at(current_pos);
            }
        }
    }
}

struct FlightMapPlugin {
    vehicle_pos: Option<Position>,
    heading_deg: Option<f32>,
    is_lost: bool,
    home_pos: Option<Position>,
    track: Vec<(f64, f64)>,
    target_pos: Option<(f64, f64, f32)>,
    clicked_goto: std::sync::Arc<std::sync::Mutex<Option<(egui::Pos2, f64, f64)>>>,
    colors: ThemeColors,
    on_vehicle: Option<Vec<lunar_core::mission::MissionItem>>,
    current_seq: Option<u16>,
}

impl Plugin for FlightMapPlugin {
    fn run(
        self: Box<Self>,
        ui: &mut Ui,
        response: &egui::Response,
        projector: &Projector,
        _map_memory: &MapMemory,
    ) {
        let painter = ui.painter();

        // 1. Draw flown track (last 2000 points, blue line with a dark casing)
        if self.track.len() >= 2 {
            let pts: Vec<egui::Pos2> = self
                .track
                .iter()
                .map(|&(lat, lon)| projector.project(lat_lon(lat, lon)).to_pos2())
                .collect();

            // Dark casing
            painter.add(egui::Shape::line(
                pts.clone(),
                Stroke::new(5.0_f32, self.colors.map_halo),
            ));
            // Blue line
            painter.add(egui::Shape::line(
                pts,
                Stroke::new(3.0_f32, self.colors.info),
            ));
        }

        // 2. Draw home marker "H"
        if let Some(home) = self.home_pos {
            let p = projector.project(home).to_pos2();
            painter.circle_filled(p, 12.0_f32, self.colors.surface);
            painter.circle_stroke(p, 12.0_f32, Stroke::new(2.0_f32, self.colors.info));
            painter.text(
                p,
                Align2::CENTER_CENTER,
                "H",
                FontId::new(12.0, egui::FontFamily::Proportional),
                self.colors.fg,
            );
        }

        // 3. Draw target marker if active (Goto target)
        if let Some((t_lat, t_lon, t_alt)) = self.target_pos {
            let p = projector.project(lat_lon(t_lat, t_lon)).to_pos2();
            painter.circle_filled(p, 14.0_f32, self.colors.info_bg);
            painter.circle_stroke(p, 14.0_f32, Stroke::new(2.0_f32, self.colors.info));
            painter.line_segment(
                [p - egui::vec2(10.0, 0.0), p + egui::vec2(10.0, 0.0)],
                Stroke::new(1.5_f32, self.colors.info),
            );
            painter.line_segment(
                [p - egui::vec2(0.0, 10.0), p + egui::vec2(0.0, 10.0)],
                Stroke::new(1.5_f32, self.colors.info),
            );
            let badge_rect =
                egui::Rect::from_center_size(p + egui::vec2(0.0, 22.0), egui::vec2(44.0, 18.0));
            painter.rect_filled(badge_rect, CornerRadius::same(2), self.colors.info);
            painter.text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                format!("{t_alt:.0}m"),
                crate::theme::font_meta(),
                self.colors.fg_on_solid,
            );
        }

        // 3.5. Draw vehicle mission route, leg arrows, and waypoint markers (Fly map draws ONLY on_vehicle)
        if let Some(items) = &self.on_vehicle {
            let valid_wps: Vec<&lunar_core::mission::MissionItem> = items
                .iter()
                .filter(|it| it.seq != 0 && (it.x != 0 || it.y != 0))
                .collect();

            if valid_wps.len() >= 2 {
                let pts: Vec<egui::Pos2> = valid_wps
                    .iter()
                    .map(|it| {
                        let lat = it.x as f64 / 1e7;
                        let lon = it.y as f64 / 1e7;
                        projector.project(lat_lon(lat, lon)).to_pos2()
                    })
                    .collect();

                // 7px casing under the route line (DESIGN.md §8)
                painter.add(egui::Shape::line(
                    pts.clone(),
                    Stroke::new(7.0_f32, self.colors.map_halo),
                ));
                // 3px info route line
                painter.add(egui::Shape::line(
                    pts.clone(),
                    Stroke::new(3.0_f32, self.colors.info),
                ));

                // Direction arrow chevrons at leg midpoints
                for i in 0..pts.len() - 1 {
                    let p1 = pts[i];
                    let p2 = pts[i + 1];
                    let delta = p2 - p1;
                    if delta.length() > 24.0 {
                        let mid = p1 + delta * 0.5;
                        let dir = delta.normalized();
                        let normal = egui::vec2(-dir.y, dir.x);

                        let tip = mid + dir * 6.0;
                        let wing1 = mid - dir * 4.0 + normal * 5.0;
                        let wing2 = mid - dir * 4.0 - normal * 5.0;

                        painter
                            .line_segment([wing1, tip], Stroke::new(4.0_f32, self.colors.map_halo));
                        painter
                            .line_segment([wing2, tip], Stroke::new(4.0_f32, self.colors.map_halo));
                        painter.line_segment([wing1, tip], Stroke::new(2.0_f32, self.colors.info));
                        painter.line_segment([wing2, tip], Stroke::new(2.0_f32, self.colors.info));
                    }
                }
            }

            // Draw waypoint markers "N · ALT m" (skip label if it overlaps an earlier label)
            let mut drawn_label_rects: Vec<egui::Rect> = Vec::new();
            for wp in &valid_wps {
                let lat = wp.x as f64 / 1e7;
                let lon = wp.y as f64 / 1e7;
                let p = projector.project(lat_lon(lat, lon)).to_pos2();
                let is_current = self.current_seq.is_some_and(|s| s == wp.seq);

                // Number inside circle is always drawn
                if is_current {
                    painter.circle_stroke(p, 14.0_f32, Stroke::new(2.0_f32, self.colors.info));
                    painter.circle_filled(p, 10.0_f32, self.colors.info);
                    painter.text(
                        p,
                        Align2::CENTER_CENTER,
                        format!("{}", wp.seq),
                        crate::theme::font_meta(),
                        self.colors.fg_on_solid,
                    );
                } else {
                    painter.circle_filled(p, 9.0_f32, self.colors.surface);
                    painter.circle_stroke(p, 9.0_f32, Stroke::new(2.0_f32, self.colors.info));
                    painter.text(
                        p,
                        Align2::CENTER_CENTER,
                        format!("{}", wp.seq),
                        crate::theme::font_meta(),
                        self.colors.fg,
                    );
                }

                let badge_pos = p + egui::vec2(0.0, 16.0);
                let badge_rect = egui::Rect::from_center_size(badge_pos, egui::vec2(56.0, 18.0));
                let overlaps = drawn_label_rects.iter().any(|r| r.intersects(badge_rect));
                if !overlaps {
                    drawn_label_rects.push(badge_rect);
                    let badge_text = format!("{} · {:.0}m", wp.seq, wp.z);
                    let (fill, stroke_c, text_c) = if is_current {
                        (self.colors.info, self.colors.info, self.colors.fg_on_solid)
                    } else {
                        (self.colors.surface, self.colors.border, self.colors.fg)
                    };
                    painter.rect_filled(badge_rect, CornerRadius::same(2), fill);
                    painter.rect_stroke(
                        badge_rect,
                        CornerRadius::same(2),
                        Stroke::new(1.0_f32, stroke_c),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        badge_rect.center(),
                        Align2::CENTER_CENTER,
                        badge_text,
                        crate::theme::font_meta(),
                        text_c,
                    );
                }
            }
        }

        // 4. Draw vehicle marker
        if let Some(vpos) = self.vehicle_pos {
            let p = projector.project(vpos).to_pos2();
            let heading = self.heading_deg.unwrap_or(0.0).to_radians();

            if self.is_lost {
                painter.circle_stroke(p, 22.0_f32, Stroke::new(3.0_f32, self.colors.danger));
            }

            let tip_len = 16.0;
            let wing_len = 12.0;
            let wing_angle = 145.0_f32.to_radians();

            let tip = p + egui::vec2(heading.sin(), -heading.cos()) * tip_len;
            let left = p + egui::vec2((heading + wing_angle).sin(), -(heading + wing_angle).cos())
                * wing_len;
            let right = p + egui::vec2((heading - wing_angle).sin(), -(heading - wing_angle).cos())
                * wing_len;
            let center_notch = p - egui::vec2(heading.sin(), -heading.cos()) * 4.0;

            let arrow = vec![tip, right, center_notch, left];
            painter.add(egui::Shape::convex_polygon(
                arrow,
                self.colors.fg_on_solid,
                Stroke::new(2.0_f32, self.colors.map_halo),
            ));
        }

        // 5. Detect secondary click (right-click) for "Buraya git"
        if response.secondary_clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let unproj = projector.unproject(pos.to_vec2());
            if let Ok(mut lock) = self.clicked_goto.lock() {
                *lock = Some((pos, unproj.y(), unproj.x()));
            }
        }
    }
}

pub fn render_map(
    ui: &mut Ui,
    state: &mut MapState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    state.update_telemetry(snapshot);

    let vehicle_pos = match (snapshot.telemetry.lat, snapshot.telemetry.lon) {
        (Some(lat), Some(lon)) => Some(lat_lon(lat, lon)),
        _ => None,
    };
    let home_pos = match (snapshot.telemetry.home_lat, snapshot.telemetry.home_lon) {
        (Some(lat), Some(lon)) => Some(lat_lon(lat, lon)),
        _ => None,
    };
    let is_lost = snapshot.status == SessionStatus::Lost;

    let clicked_goto = std::sync::Arc::new(std::sync::Mutex::new(None));
    let clicked_goto_clone = std::sync::Arc::clone(&clicked_goto);

    let plugin = FlightMapPlugin {
        vehicle_pos,
        heading_deg: snapshot.telemetry.heading_deg,
        is_lost,
        home_pos,
        track: state.track.clone(),
        target_pos: state.target_pos,
        clicked_goto,
        colors: *colors,
        on_vehicle: snapshot.mission_on_vehicle.clone(),
        current_seq: snapshot.mission_current_seq,
    };

    let tiles = if state.is_satellite {
        &mut state.satellite_tiles
    } else {
        &mut state.street_tiles
    };

    let map = Map::new(Some(tiles), &mut state.map_memory, state.center_pos).with_plugin(plugin);

    let response = ui.add(map);

    if let Ok(mut lock) = clicked_goto_clone.lock()
        && let Some(click) = lock.take()
    {
        state.pending_goto_click = Some(click);
    }

    if response.dragged() {
        state.following_vehicle = false;
    }

    // Floating UI overlays on top of map
    let map_rect = response.rect;

    // 1. "Aracı izle" button (grouped with Uydu/Sokak at top-right of map to avoid fly_tools overlap at top-left)
    if !state.following_vehicle && vehicle_pos.is_some() {
        let btn_pos = egui::pos2(map_rect.max.x - 260.0, map_rect.min.y + 16.0);
        let btn_rect = egui::Rect::from_min_size(btn_pos, egui::vec2(110.0, 32.0));

        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(btn_rect));
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.info))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 4))
            .show(&mut child_ui, |ui| {
                if ui
                    .button(RichText::new("Aracı izle").color(colors.info).strong())
                    .clicked()
                {
                    state.following_vehicle = true;
                    if let Some(pos) = vehicle_pos {
                        state.center_pos = pos;
                        state.map_memory.center_at(pos);
                    }
                }
            });
    }

    // 2. Uydu / Sokak toggle (top-right of map)
    let toggle_pos = egui::pos2(map_rect.max.x - 140.0, map_rect.min.y + 16.0);
    let toggle_rect = egui::Rect::from_min_size(toggle_pos, egui::vec2(124.0, 32.0));
    let mut toggle_ui = ui.new_child(egui::UiBuilder::new().max_rect(toggle_rect));

    Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(4, 2))
        .show(&mut toggle_ui, |ui| {
            ui.horizontal(|ui| {
                let sat_btn = Button::new(RichText::new("Uydu").size(12.0).color(
                    if state.is_satellite {
                        colors.info
                    } else {
                        colors.fg_muted
                    },
                ));
                if ui.add(sat_btn).clicked() {
                    state.is_satellite = true;
                }

                let street_btn = Button::new(RichText::new("Sokak").size(12.0).color(
                    if !state.is_satellite {
                        colors.info
                    } else {
                        colors.fg_muted
                    },
                ));
                if ui.add(street_btn).clicked() {
                    state.is_satellite = false;
                }
            });
        });

    // 3. Attribution text visible at bottom-left (beside nav rail, away from instrument panel)
    let attr_text = if state.is_satellite {
        "Esri, Maxar, Earthstar Geographics"
    } else {
        "(c) OpenStreetMap contributors"
    };

    let attr_pos = egui::pos2(map_rect.min.x + 80.0, map_rect.max.y - 24.0);
    let attr_rect = egui::Rect::from_min_size(attr_pos, egui::vec2(220.0, 18.0));
    let mut attr_ui = ui.new_child(egui::UiBuilder::new().max_rect(attr_rect));

    Frame::NONE
        .fill(Color32::from_black_alpha(140))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(6, 2))
        .show(&mut attr_ui, |ui| {
            ui.label(
                RichText::new(attr_text)
                    .size(12.0)
                    .color(colors.fg_on_solid),
            );
        });
}
