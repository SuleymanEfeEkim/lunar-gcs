//! Interactive map component powered by `walkers`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::{
    Align2, Area, Button, Color32, CornerRadius, FontId, Frame, Id, Margin, Order, Pos2, RichText,
    Sense, Stroke, StrokeKind, Ui, vec2,
};
use lunar_app::alerts::{TrafficProximity, TrafficThreat, evaluate_traffic_proximity};
use lunar_app::session::{SessionSnapshot, SessionStatus};
use lunar_app::settings::AltUnit;
use lunar_app::telemetry::Telemetry;
use walkers::sources::{Attribution, TileSource};
use walkers::{
    HttpOptions, HttpTiles, LocalTiles, Map, MapMemory, Plugin, Position, Projector, TileId,
    TilePiece, Tiles, lat_lon,
};

use crate::i18n::{self, Key};
use crate::icons;
use crate::offline_tiles::{
    self, GeoBounds, MAX_ESRI_ZOOM, MIN_OFFLINE_ZOOM, clear_generation, offline_esri_dir,
    tile_generation,
};
use crate::theme::{self, ThemeColors};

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

/// Snapshot of the Fly map's visible bounds and integer zoom level for offline downloads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlyMapViewport {
    pub bounds: GeoBounds,
    pub zoom: u8,
}

const FLY_VIEWPORT_DATA_KEY: &str = "lunar_fly_map_viewport";

/// Stores the latest Fly map viewport in egui context temporary memory.
pub fn record_fly_viewport(ctx: &egui::Context, viewport: FlyMapViewport) {
    ctx.data_mut(|d| d.insert_temp(Id::new(FLY_VIEWPORT_DATA_KEY), viewport));
}

/// Reads the last recorded Fly map viewport from egui context temporary memory.
pub fn read_fly_viewport(ctx: &egui::Context) -> Option<FlyMapViewport> {
    ctx.data(|d| d.get_temp::<FlyMapViewport>(Id::new(FLY_VIEWPORT_DATA_KEY)))
}

/// Offline-first satellite tile provider: serves exact tiles from `{dir}/{z}/{x}/{y}.png`
/// when present on disk, otherwise falls back to `HttpTiles`.
pub struct OfflineFirstTiles {
    local: LocalTiles,
    http: HttpTiles,
    dir: PathBuf,
    ctx: egui::Context,
    exists_memo: HashMap<TileId, bool>,
    memo_generation: u64,
    clear_generation: u64,
}

impl OfflineFirstTiles {
    const MAX_MEMO_ENTRIES: usize = 8192;

    pub fn new(dir: PathBuf, http: HttpTiles, ctx: egui::Context) -> Self {
        let local = LocalTiles::new(dir.clone(), ctx.clone());
        Self {
            local,
            http,
            dir,
            ctx,
            exists_memo: HashMap::new(),
            memo_generation: tile_generation(),
            clear_generation: clear_generation(),
        }
    }
}

impl Tiles for OfflineFirstTiles {
    fn at(&mut self, tile_id: TileId) -> Option<TilePiece> {
        let cur_clear = clear_generation();
        if self.clear_generation != cur_clear {
            self.local = LocalTiles::new(self.dir.clone(), self.ctx.clone());
            self.exists_memo.clear();
            self.clear_generation = cur_clear;
            self.memo_generation = tile_generation();
        } else {
            let cur_gen = tile_generation();
            if self.memo_generation != cur_gen {
                self.exists_memo.clear();
                self.memo_generation = cur_gen;
            }
        }

        if self.exists_memo.len() >= Self::MAX_MEMO_ENTRIES
            && !self.exists_memo.contains_key(&tile_id)
        {
            self.exists_memo.clear();
        }

        let has_exact_local = *self.exists_memo.entry(tile_id).or_insert_with(|| {
            let path = offline_tiles::tile_path(&self.dir, tile_id);
            std::fs::metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
        });

        if has_exact_local {
            self.local.at(tile_id)
        } else {
            self.http.at(tile_id)
        }
    }

    fn attribution(&self) -> Attribution {
        self.http.attribution()
    }

    fn tile_size(&self) -> u32 {
        self.http.tile_size()
    }
}

/// Uniform tile layer wrapper so satellite (offline-first) and street (online-only)
/// layers share a concrete type across map pages.
pub enum MapTileLayer {
    Satellite(Box<OfflineFirstTiles>),
    Street(Box<HttpTiles>),
}

impl Tiles for MapTileLayer {
    fn at(&mut self, tile_id: TileId) -> Option<TilePiece> {
        match self {
            Self::Satellite(t) => t.at(tile_id),
            Self::Street(t) => t.at(tile_id),
        }
    }

    fn attribution(&self) -> Attribution {
        match self {
            Self::Satellite(t) => t.attribution(),
            Self::Street(t) => t.attribution(),
        }
    }

    fn tile_size(&self) -> u32 {
        match self {
            Self::Satellite(t) => t.tile_size(),
            Self::Street(t) => t.tile_size(),
        }
    }
}

pub struct MapState {
    pub satellite_tiles: MapTileLayer,
    pub street_tiles: MapTileLayer,
    pub is_satellite: bool,
    pub map_memory: MapMemory,
    pub center_pos: Position,
    pub has_jumped_to_vehicle: bool,
    pub following_vehicle: bool,
    pub track: Vec<(f64, f64)>,
    pub target_pos: Option<(f64, f64, f32)>,
    pub pending_goto_click: Option<(egui::Pos2, f64, f64)>,
    pub pending_select_vehicle: Option<u8>,
    pub active_sysid: Option<u8>,
    pub pip_reserved_height: f32,
    pub last_visible_bounds: Option<GeoBounds>,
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

        let satellite_http = HttpTiles::with_options(EsriSatellite, sat_options, ctx.to_owned());
        let satellite_tiles = MapTileLayer::Satellite(Box::new(OfflineFirstTiles::new(
            offline_esri_dir(),
            satellite_http,
            ctx.to_owned(),
        )));
        let street_tiles = MapTileLayer::Street(Box::new(HttpTiles::with_options(
            OsmStreet,
            street_options,
            ctx.to_owned(),
        )));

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
            pending_select_vehicle: None,
            active_sysid: None,
            pip_reserved_height: 0.0,
            last_visible_bounds: None,
        }
    }

    pub fn update_telemetry(&mut self, snapshot: &SessionSnapshot) {
        if snapshot.active_vehicle_id != self.active_sysid {
            self.active_sysid = snapshot.active_vehicle_id;
            self.track.clear();
            self.target_pos = None;
        }
        if let (Some(lat), Some(lon)) = (snapshot.telemetry.lat, snapshot.telemetry.lon)
            && lunar_app::telemetry::valid_position(lat, lon)
        {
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
    clicked_goto: Arc<Mutex<Option<(egui::Pos2, f64, f64)>>>,
    clicked_vehicle: Arc<Mutex<Option<u8>>>,
    visible_bounds: Arc<Mutex<Option<GeoBounds>>>,
    colors: ThemeColors,
    on_vehicle: Option<Vec<lunar_core::mission::MissionItem>>,
    current_seq: Option<u16>,
    telemetry: Telemetry,
    traffic_prefs: crate::widgets::shared::MapTrafficPrefs,
    other_vehicles: Vec<lunar_core::connection::VehicleSummary>,
}

impl Plugin for FlightMapPlugin {
    fn run(
        self: Box<Self>,
        ui: &mut Ui,
        response: &egui::Response,
        projector: &Projector,
        map_memory: &MapMemory,
    ) {
        // 0. Draw openAIP airspace layer beneath tracks/waypoints (Fly & Plan share this helper)
        draw_airspace_layer(ui, response, projector, map_memory, &self.colors);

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
            painter.rect_filled(badge_rect, CornerRadius::same(4), self.colors.info);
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
                .filter(|it| {
                    it.seq != 0
                        && (it.x != 0 || it.y != 0)
                        && it.command != 201
                        && it.command != 195
                })
                .collect();
            let roi_items: Vec<&lunar_core::mission::MissionItem> = items
                .iter()
                .filter(|it| (it.command == 201 || it.command == 195) && (it.x != 0 || it.y != 0))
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
                        let normal = egui::vec2(-dir.y, dir.x);

                        let tip = mid + dir * 6.0;
                        let wing1 = mid - dir * 4.0 + normal * 5.0;
                        let wing2 = mid - dir * 4.0 - normal * 5.0;

                        painter
                            .line_segment([wing1, tip], Stroke::new(4.0_f32, self.colors.map_halo));
                        painter
                            .line_segment([wing2, tip], Stroke::new(4.0_f32, self.colors.map_halo));
                        painter
                            .line_segment([wing1, tip], Stroke::new(2.0_f32, self.colors.accent));
                        painter
                            .line_segment([wing2, tip], Stroke::new(2.0_f32, self.colors.accent));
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
                    painter.circle_stroke(p, 14.0_f32, Stroke::new(2.0_f32, self.colors.accent));
                    painter.circle_filled(p, 10.0_f32, self.colors.accent);
                    painter.text(
                        p,
                        Align2::CENTER_CENTER,
                        format!("{}", wp.seq),
                        crate::theme::font_meta(),
                        self.colors.accent_fg,
                    );
                } else {
                    painter.circle_filled(p, 9.0_f32, self.colors.surface);
                    painter.circle_stroke(p, 9.0_f32, Stroke::new(2.0_f32, self.colors.accent));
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
                        (
                            self.colors.accent,
                            self.colors.accent,
                            self.colors.accent_fg,
                        )
                    } else {
                        (self.colors.surface, self.colors.border, self.colors.fg)
                    };
                    painter.rect_filled(badge_rect, CornerRadius::same(4), fill);
                    painter.rect_stroke(
                        badge_rect,
                        CornerRadius::same(4),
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

            // Draw ROI targets distinctly (crosshair + "ROI" badge, outside flight path)
            for roi in &roi_items {
                let lat = roi.x as f64 / 1e7;
                let lon = roi.y as f64 / 1e7;
                let p = projector.project(lat_lon(lat, lon)).to_pos2();
                painter.circle_filled(p, 7.0_f32, self.colors.surface);
                painter.circle_stroke(p, 7.0_f32, Stroke::new(2.0_f32, self.colors.info));
                painter.line_segment(
                    [p + egui::vec2(-10.0, 0.0), p + egui::vec2(10.0, 0.0)],
                    Stroke::new(1.5_f32, self.colors.info),
                );
                painter.line_segment(
                    [p + egui::vec2(0.0, -10.0), p + egui::vec2(0.0, 10.0)],
                    Stroke::new(1.5_f32, self.colors.info),
                );
                let badge_rect =
                    egui::Rect::from_center_size(p + egui::vec2(0.0, 15.0), egui::vec2(38.0, 16.0));
                painter.rect_filled(badge_rect, CornerRadius::same(4), self.colors.surface);
                painter.rect_stroke(
                    badge_rect,
                    CornerRadius::same(4),
                    Stroke::new(1.0_f32, self.colors.info),
                    StrokeKind::Inside,
                );
                painter.text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    format!("ROI {}", roi.seq),
                    crate::theme::font_meta(),
                    self.colors.info,
                );
            }
        }

        // 4. Draw non-active vehicles (smaller grey/blue markers with "#N" badge; click to select)
        for ov in &self.other_vehicles {
            if let (Some(lat), Some(lon)) = (ov.lat, ov.lon)
                && lunar_app::telemetry::valid_position(lat, lon)
            {
                let p = projector.project(lat_lon(lat, lon)).to_pos2();
                draw_small_vehicle_arrow(
                    painter,
                    p,
                    ov.heading_deg,
                    self.colors.info,
                    self.colors.map_halo,
                );
                let label = format!("#{}", ov.system_id);
                let galley =
                    painter.layout_no_wrap(label, crate::theme::font_meta(), self.colors.fg);
                let badge_w = (galley.size().x + 8.0).max(24.0);
                let badge_rect = egui::Rect::from_center_size(
                    p + egui::vec2(0.0, 15.0),
                    egui::vec2(badge_w, 16.0),
                );
                painter.rect_filled(badge_rect, CornerRadius::same(4), self.colors.surface);
                painter.rect_stroke(
                    badge_rect,
                    CornerRadius::same(4),
                    Stroke::new(1.0_f32, self.colors.info),
                    StrokeKind::Inside,
                );
                let text_pos = Pos2::new(
                    badge_rect.center().x - galley.size().x * 0.5,
                    badge_rect.center().y - galley.size().y * 0.5,
                );
                painter.galley(text_pos, galley, self.colors.fg);

                let hit_rect =
                    egui::Rect::from_center_size(p, egui::vec2(28.0, 28.0)).union(badge_rect);
                let resp = ui.interact(
                    hit_rect,
                    ui.make_persistent_id(("map_other_vehicle", ov.system_id)),
                    Sense::click(),
                );
                let mode = ov.mode_name.unwrap_or("—");
                let tip = i18n::vehicle_map_tooltip(ov.system_id, mode, ov.battery_pct, ov.armed);
                let resp = resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tip);
                if resp.clicked()
                    && let Ok(mut lock) = self.clicked_vehicle.lock()
                {
                    *lock = Some(ov.system_id);
                }
            }
        }

        // 4.5. Draw active vehicle marker (orange)
        if let Some(vpos) = self.vehicle_pos {
            let p = projector.project(vpos).to_pos2();

            if self.is_lost {
                painter.circle_stroke(p, 22.0_f32, Stroke::new(3.0_f32, self.colors.danger));
            }

            draw_vehicle_arrow(
                painter,
                p,
                self.heading_deg,
                self.colors.accent,
                self.colors.fg_on_solid,
            );
        }

        // 4.5. Draw ADS-B traffic targets
        draw_adsb_traffic(
            ui,
            projector,
            map_memory.zoom(),
            &self.telemetry,
            self.traffic_prefs,
            &self.colors,
            "fly_map",
        );

        // 5. Detect secondary click (right-click) for "Buraya git"
        if response.secondary_clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let unproj = projector.unproject(pos.to_vec2());
            if let Ok(mut lock) = self.clicked_goto.lock() {
                *lock = Some((pos, unproj.y(), unproj.x()));
            }
        }

        // 6. Record visible bounds of main map viewport
        if response.rect.is_positive() && response.rect.width() > 360.0 {
            let tl = projector.unproject(response.rect.left_top().to_vec2());
            let br = projector.unproject(response.rect.right_bottom().to_vec2());
            if let Some(bounds) = GeoBounds::new(tl.y(), tl.x(), br.y(), br.x())
                && let Ok(mut lock) = self.visible_bounds.lock()
            {
                *lock = Some(bounds);
            }
        }
    }
}

/// Draws a smaller secondary directional arrow for non-active vehicles on the map.
fn draw_small_vehicle_arrow(
    painter: &egui::Painter,
    p: Pos2,
    heading_deg: Option<f32>,
    fill: Color32,
    stroke_color: Color32,
) {
    let heading = heading_deg.unwrap_or(0.0).to_radians();
    let tip_len = 11.5;
    let wing_len = 8.5;
    let wing_angle = 145.0_f32.to_radians();

    let tip = p + egui::vec2(heading.sin(), -heading.cos()) * tip_len;
    let left =
        p + egui::vec2((heading + wing_angle).sin(), -(heading + wing_angle).cos()) * wing_len;
    let right =
        p + egui::vec2((heading - wing_angle).sin(), -(heading - wing_angle).cos()) * wing_len;
    let center_notch = p - egui::vec2(heading.sin(), -heading.cos()) * 3.0;

    let arrow = vec![tip, right, center_notch, left];
    painter.add(egui::Shape::convex_polygon(
        arrow,
        fill,
        Stroke::new(1.5_f32, stroke_color),
    ));
}

/// Draws the standard directional vehicle arrow at screen position `p`.
pub fn draw_vehicle_arrow(
    painter: &egui::Painter,
    p: Pos2,
    heading_deg: Option<f32>,
    fill: Color32,
    stroke_color: Color32,
) {
    let heading = heading_deg.unwrap_or(0.0).to_radians();
    let tip_len = 16.0;
    let wing_len = 12.0;
    let wing_angle = 145.0_f32.to_radians();

    let tip = p + egui::vec2(heading.sin(), -heading.cos()) * tip_len;
    let left =
        p + egui::vec2((heading + wing_angle).sin(), -(heading + wing_angle).cos()) * wing_len;
    let right =
        p + egui::vec2((heading - wing_angle).sin(), -(heading - wing_angle).cos()) * wing_len;
    let center_notch = p - egui::vec2(heading.sin(), -heading.cos()) * 4.0;

    let arrow = vec![tip, right, center_notch, left];
    painter.add(egui::Shape::convex_polygon(
        arrow,
        fill,
        Stroke::new(2.0_f32, stroke_color),
    ));
}

/// walkers moves only one downloaded tile into its cache per frame, so with the app's low idle
/// repaint rate a screen of tiles could take tens of seconds to appear. While a map is on
/// screen keep frames flowing at ~30 fps so tiles show up as soon as they arrive.
pub fn keep_tiles_flowing(ctx: &egui::Context) {
    ctx.request_repaint_after(std::time::Duration::from_millis(33));
}

pub fn render_map(
    ui: &mut Ui,
    state: &mut MapState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    keep_tiles_flowing(ui.ctx());
    state.update_telemetry(snapshot);

    let vehicle_pos = match (snapshot.telemetry.lat, snapshot.telemetry.lon) {
        (Some(lat), Some(lon)) if lunar_app::telemetry::valid_position(lat, lon) => {
            Some(lat_lon(lat, lon))
        }
        _ => None,
    };
    let home_pos = match (snapshot.telemetry.home_lat, snapshot.telemetry.home_lon) {
        (Some(lat), Some(lon)) if lunar_app::telemetry::valid_position(lat, lon) => {
            Some(lat_lon(lat, lon))
        }
        _ => None,
    };
    let is_lost = snapshot.status == SessionStatus::Lost;

    let clicked_goto = Arc::new(Mutex::new(None));
    let clicked_goto_clone = Arc::clone(&clicked_goto);
    let clicked_vehicle = Arc::new(Mutex::new(None));
    let clicked_vehicle_clone = Arc::clone(&clicked_vehicle);
    let visible_bounds = Arc::new(Mutex::new(None));
    let visible_bounds_clone = Arc::clone(&visible_bounds);

    let other_vehicles: Vec<_> = snapshot
        .vehicles
        .iter()
        .filter(|v| Some(v.system_id) != snapshot.active_vehicle_id)
        .cloned()
        .collect();

    let traffic_prefs = crate::widgets::shared::map_traffic_prefs(ui.ctx());
    let plugin = FlightMapPlugin {
        vehicle_pos,
        heading_deg: snapshot.telemetry.heading_deg,
        is_lost,
        home_pos,
        track: state.track.clone(),
        target_pos: state.target_pos,
        clicked_goto,
        clicked_vehicle,
        visible_bounds,
        colors: *colors,
        on_vehicle: snapshot.mission_on_vehicle.clone(),
        current_seq: snapshot.mission_current_seq,
        telemetry: snapshot.telemetry.clone(),
        traffic_prefs,
        other_vehicles,
    };

    let tiles = if state.is_satellite {
        &mut state.satellite_tiles
    } else {
        &mut state.street_tiles
    };

    let map = with_input_prefs(
        ui,
        Map::new(Some(tiles), &mut state.map_memory, state.center_pos).with_plugin(plugin),
    );

    let response = ui.add(map);

    if let Ok(mut lock) = clicked_goto_clone.lock()
        && let Some(click) = lock.take()
    {
        state.pending_goto_click = Some(click);
    }

    if let Ok(mut lock) = clicked_vehicle_clone.lock()
        && let Some(sysid) = lock.take()
    {
        state.pending_select_vehicle = Some(sysid);
    }

    if let Ok(mut lock) = visible_bounds_clone.lock()
        && let Some(bounds) = lock.take()
    {
        state.last_visible_bounds = Some(bounds);
        let zoom = (state.map_memory.zoom().floor() as u8).clamp(MIN_OFFLINE_ZOOM, MAX_ESRI_ZOOM);
        record_fly_viewport(ui.ctx(), FlyMapViewport { bounds, zoom });
    }

    if response.dragged() {
        state.following_vehicle = false;
    }

    render_map_overlays(
        ui,
        state,
        response.rect,
        vehicle_pos,
        home_pos,
        "fly",
        colors,
    );
}

/// Renders floating map overlay controls: bottom-left `[− | + | Ortala]`, `[Uydu | Sokak]`,
/// zoom/scale chip, and bottom-right attribution chip.
pub fn render_map_overlays(
    ui: &mut Ui,
    state: &mut MapState,
    map_rect: egui::Rect,
    vehicle_pos: Option<Position>,
    home_pos: Option<Position>,
    id_prefix: &str,
    colors: &ThemeColors,
) {
    // Floating UI overlays on top of main map (skip in small PiP)
    if map_rect.width() <= 360.0 {
        return;
    }

    let screen_rect = ui.ctx().content_rect();
    let is_dark = colors.bg.r() < 128;
    let float_bg = crate::widgets::shared::float_fill(colors.surface);
    let track_bg = if is_dark {
        float_bg
    } else {
        crate::widgets::shared::float_fill(colors.surface2)
    };
    let max_zoom = if state.is_satellite { 17.0 } else { 19.0 };
    let current_zoom = state.map_memory.zoom();
    let center_target = vehicle_pos.or(home_pos);

    // 1. Bottom-left map control groups: [− | + | Ortala], [Uydu | Sokak], and mono zoom/scale chip
    let bl_offset = vec2(
        (map_rect.min.x + 12.0) - screen_rect.min.x,
        (map_rect.max.y - 12.0) - screen_rect.max.y,
    );
    Area::new(Id::new(format!("{id_prefix}_map_controls_area")))
        .order(Order::Middle)
        .anchor(Align2::LEFT_BOTTOM, bl_offset)
        .show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                // Group 1: [− | + | Ortala]
                let g1 = Frame::NONE
                    .fill(float_bg)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(4, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);

                            let minus_btn = Button::new(
                                RichText::new(icons::MINUS).size(14.0).color(colors.fg),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(28.0, 28.0));
                            if ui
                                .add(minus_btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(i18n::t(Key::MapZoomOut))
                                .clicked()
                            {
                                let _ = state
                                    .map_memory
                                    .set_zoom((current_zoom - 1.0).clamp(2.0, max_zoom));
                            }

                            control_divider(ui, colors);

                            let plus_btn =
                                Button::new(RichText::new(icons::PLUS).size(14.0).color(colors.fg))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(vec2(28.0, 28.0));
                            if ui
                                .add(plus_btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(i18n::t(Key::MapZoomIn))
                                .clicked()
                            {
                                let _ = state
                                    .map_memory
                                    .set_zoom((current_zoom + 1.0).clamp(2.0, max_zoom));
                            }

                            control_divider(ui, colors);

                            let can_center = center_target.is_some();
                            let follow_active = state.following_vehicle && vehicle_pos.is_some();
                            let active_fill = crate::widgets::shared::float_fill(if is_dark {
                                colors.surface2
                            } else {
                                colors.surface
                            });
                            let (center_icon_color, center_text_color) = if !can_center {
                                let disabled = colors.fg_muted.gamma_multiply(0.45);
                                (disabled, disabled)
                            } else if follow_active {
                                (colors.fg, colors.fg)
                            } else {
                                (colors.fg_muted, colors.fg_muted)
                            };
                            let text_font = if follow_active {
                                theme::font_body_semibold()
                            } else {
                                theme::font_body()
                            };
                            let icon_g = ui.painter().layout_no_wrap(
                                icons::LOCATE.to_string(),
                                FontId::new(14.0, egui::FontFamily::Proportional),
                                center_icon_color,
                            );
                            let text_g = ui.painter().layout_no_wrap(
                                i18n::t(Key::MapCenter).to_string(),
                                text_font,
                                center_text_color,
                            );
                            let pad_x = 8.0_f32;
                            let icon_gap = 4.0_f32;
                            let btn_w = pad_x * 2.0 + icon_g.size().x + icon_gap + text_g.size().x;
                            let sense = if can_center {
                                Sense::click()
                            } else {
                                Sense::hover()
                            };
                            let (c_rect, center_resp) =
                                ui.allocate_exact_size(vec2(btn_w, 28.0), sense);
                            if ui.is_rect_visible(c_rect) {
                                let hovered = can_center && center_resp.hovered();
                                if follow_active {
                                    ui.painter().rect(
                                        c_rect,
                                        CornerRadius::same(6),
                                        active_fill,
                                        Stroke::new(1.0_f32, colors.border),
                                        StrokeKind::Inside,
                                    );
                                } else if hovered {
                                    ui.painter().rect_filled(
                                        c_rect,
                                        CornerRadius::same(6),
                                        colors.surface_hover,
                                    );
                                }
                                let draw_fg = if hovered {
                                    colors.fg
                                } else {
                                    center_text_color
                                };
                                let ic_pos = Pos2::new(
                                    c_rect.min.x + pad_x,
                                    c_rect.center().y - icon_g.size().y * 0.5,
                                );
                                let tx_pos = Pos2::new(
                                    ic_pos.x + icon_g.size().x + icon_gap,
                                    c_rect.center().y - text_g.size().y * 0.5,
                                );
                                ui.painter().galley(ic_pos, icon_g, draw_fg);
                                ui.painter().galley(tx_pos, text_g, draw_fg);
                            }
                            let center_resp = if can_center {
                                center_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(i18n::t(Key::MapCenterTooltip))
                            } else {
                                center_resp.on_disabled_hover_text(i18n::t(Key::MapNoVehiclePos))
                            };
                            if center_resp.clicked()
                                && let Some(pos) = center_target
                            {
                                state.following_vehicle = true;
                                state.center_pos = pos;
                                state.map_memory.center_at(pos);
                            }
                        });
                    });
                crate::widgets::shared::paint_overlay_top_highlight(
                    ui.painter(),
                    g1.response.rect,
                    8.0,
                    colors,
                );

                // Group 2: Uydu / Sokak segmented control (neutral raised active segment)
                let g2 = Frame::NONE
                    .fill(track_bg)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                            if map_layer_segment(
                                ui,
                                i18n::t(Key::SettingsMapLayerSatellite),
                                state.is_satellite,
                                colors,
                            ) {
                                state.is_satellite = true;
                            }
                            if map_layer_segment(
                                ui,
                                i18n::t(Key::SettingsMapLayerStreet),
                                !state.is_satellite,
                                colors,
                            ) {
                                state.is_satellite = false;
                            }
                        });
                    });
                crate::widgets::shared::paint_overlay_top_highlight(
                    ui.painter(),
                    g2.response.rect,
                    8.0,
                    colors,
                );

                // Group 3: Zoom / ground scale info chip in mono
                let m_per_px = 156_543.03 * state.center_pos.y().to_radians().cos().abs()
                    / 2.0_f64.powf(current_zoom);
                let scale_m = (m_per_px * 60.0).max(1.0);
                let scale_text = if scale_m >= 1000.0 {
                    format!("Z{:.0} · {:.1} km", current_zoom, scale_m / 1000.0)
                } else {
                    format!("Z{:.0} · {:.0} m", current_zoom, scale_m)
                };
                let g3 = Frame::NONE
                    .fill(float_bg)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(8, 8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(scale_text)
                                .font(FontId::new(11.5, theme::mono()))
                                .color(colors.fg_muted),
                        );
                    });
                crate::widgets::shared::paint_overlay_top_highlight(
                    ui.painter(),
                    g3.response.rect,
                    8.0,
                    colors,
                );

                // Group 4: Airspace layer toggle chip (shown when wx_enabled is true)
                if let Some(air_ctx) = crate::widgets::shared::map_airspace_context(ui.ctx())
                    && air_ctx.wx_enabled
                {
                    let can_toggle = air_ctx.has_fix && !air_ctx.offline;
                    let is_on = air_ctx.airspace_enabled && can_toggle;
                    let g4 = Frame::NONE
                        .fill(float_bg)
                        .stroke(Stroke::new(
                            1.0_f32,
                            if is_on { colors.accent } else { colors.border },
                        ))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(3))
                        .show(ui, |ui| {
                            let label = i18n::t(Key::AirspaceToggleLabel);
                            let font = if is_on {
                                theme::font_body_semibold()
                            } else {
                                theme::font_body()
                            };
                            let text_color = if !can_toggle {
                                colors.fg_muted.gamma_multiply(0.45)
                            } else if is_on {
                                colors.fg
                            } else {
                                colors.fg_muted
                            };
                            let icon_g = ui.painter().layout_no_wrap(
                                egui_phosphor::regular::POLYGON.to_string(),
                                FontId::proportional(13.0),
                                text_color,
                            );
                            let text_g =
                                ui.painter()
                                    .layout_no_wrap(label.to_string(), font, text_color);
                            let pad_x = 8.0_f32;
                            let gap = 5.0_f32;
                            let btn_w = pad_x * 2.0 + icon_g.size().x + gap + text_g.size().x;
                            let sense = if can_toggle {
                                Sense::click()
                            } else {
                                Sense::hover()
                            };
                            let (b_rect, b_resp) = ui.allocate_exact_size(vec2(btn_w, 26.0), sense);
                            if ui.is_rect_visible(b_rect) {
                                let hovered = can_toggle && b_resp.hovered();
                                if is_on {
                                    let active_fill =
                                        crate::widgets::shared::float_fill(if is_dark {
                                            colors.surface2
                                        } else {
                                            colors.surface
                                        });
                                    ui.painter().rect(
                                        b_rect,
                                        CornerRadius::same(6),
                                        active_fill,
                                        Stroke::new(1.0_f32, colors.accent),
                                        StrokeKind::Inside,
                                    );
                                } else if hovered {
                                    ui.painter().rect_filled(
                                        b_rect,
                                        CornerRadius::same(6),
                                        colors.surface_hover,
                                    );
                                }
                                let draw_c = if !can_toggle {
                                    text_color
                                } else if is_on || hovered {
                                    colors.fg
                                } else {
                                    colors.fg_muted
                                };
                                let ic_pos = Pos2::new(
                                    b_rect.min.x + pad_x,
                                    b_rect.center().y - icon_g.size().y * 0.5,
                                );
                                let tx_pos = Pos2::new(
                                    ic_pos.x + icon_g.size().x + gap,
                                    b_rect.center().y - text_g.size().y * 0.5,
                                );
                                ui.painter().galley(ic_pos, icon_g, draw_c);
                                ui.painter().galley(tx_pos, text_g, draw_c);
                            }
                            if can_toggle {
                                if b_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    crate::widgets::shared::push_airspace_toggle_request(ui.ctx());
                                }
                            } else {
                                let tip = if !air_ctx.has_fix {
                                    i18n::t(Key::WxWaitingVehicleFix)
                                } else {
                                    i18n::t(Key::WxNoInternet)
                                };
                                b_resp.on_disabled_hover_text(tip);
                            }
                        });
                    crate::widgets::shared::paint_overlay_top_highlight(
                        ui.painter(),
                        g4.response.rect,
                        8.0,
                        colors,
                    );
                }
            });
        });

    // 2. Attribution chip bottom-left, above the map controls (the right side is often
    // covered by dashboard cards)
    let airspace_on = crate::widgets::shared::map_airspace_context(ui.ctx())
        .is_some_and(|c| c.wx_enabled && c.airspace_enabled);
    let base_attr = if state.is_satellite {
        "Esri, Maxar, Earthstar Geographics"
    } else {
        "(c) OpenStreetMap contributors"
    };
    let attr_text = if airspace_on {
        format!("{base_attr} · © openAIP")
    } else {
        base_attr.to_string()
    };
    let bl_offset = vec2(
        (map_rect.min.x + 12.0) - screen_rect.min.x,
        (map_rect.max.y - 56.0) - screen_rect.max.y,
    );
    Area::new(Id::new(format!("{id_prefix}_map_attribution_area")))
        .order(Order::Middle)
        .anchor(Align2::LEFT_BOTTOM, bl_offset)
        .show(ui.ctx(), |ui| {
            let attr_resp = Frame::NONE
                .fill(float_bg)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(attr_text.clone())
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                });
            crate::widgets::shared::paint_overlay_top_highlight(
                ui.painter(),
                attr_resp.response.rect,
                4.0,
                colors,
            );
        });
}

fn control_divider(ui: &mut Ui, colors: &ThemeColors) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, 18.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, colors.border);
}

fn map_layer_segment(ui: &mut Ui, label: &str, active: bool, colors: &ThemeColors) -> bool {
    let is_dark = colors.bg.r() < 128;
    let active_fill = crate::widgets::shared::float_fill(if is_dark {
        colors.surface2
    } else {
        colors.surface
    });
    let font = if active {
        theme::font_body_semibold()
    } else {
        theme::font_body()
    };
    let text_color = if active { colors.fg } else { colors.fg_muted };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, text_color);
    let width = (galley.size().x + 20.0).max(52.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        if active {
            ui.painter().rect(
                rect,
                CornerRadius::same(6),
                active_fill,
                Stroke::new(1.0_f32, colors.border),
                StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), colors.surface_hover);
        }
        let draw_color = if active || resp.hovered() {
            colors.fg
        } else {
            colors.fg_muted
        };
        let text_pos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, draw_color);
    }
    resp.clicked()
}

pub fn draw_dashed_polyline(
    painter: &egui::Painter,
    pts: &[Pos2],
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    if pts.len() < 2 || dash_len <= 0.0 {
        return;
    }
    let period = dash_len + gap_len;
    for seg in pts.windows(2) {
        let p1 = seg[0];
        let p2 = seg[1];
        let delta = p2 - p1;
        let len = delta.length();
        if len < 0.5 {
            continue;
        }
        let dir = delta / len;
        let mut d = 0.0_f32;
        while d < len {
            let end = (d + dash_len).min(len);
            painter.line_segment([p1 + dir * d, p1 + dir * end], stroke);
            d += period;
        }
    }
}

/// Minimum map zoom level at which ADS-B callsign/altitude labels are shown.
pub const ADSB_LABEL_MIN_ZOOM: f64 = 11.0;

/// Formats a signed relative altitude offset (`+120 m`, `-45 m`, `+0 m`) in the given unit.
pub fn format_rel_alt(rel_m: f32, unit: AltUnit) -> String {
    let (val, suffix) = match unit {
        AltUnit::Meters => (rel_m, "m"),
        AltUnit::Feet => (rel_m * 3.28084, "ft"),
    };
    let rounded = val.round();
    if rounded.abs() < 0.5 {
        format!("+0 {suffix}")
    } else {
        format!("{rounded:+.0} {suffix}")
    }
}

/// Formats a horizontal distance in meters (`320 m` or `1.4 km`).
pub fn format_traffic_distance(dist_m: f64) -> String {
    if dist_m < 1000.0 {
        format!("{dist_m:.0} m")
    } else {
        format!("{:.1} km", dist_m / 1000.0)
    }
}

fn draw_traffic_aircraft_icon(
    painter: &egui::Painter,
    center: Pos2,
    heading_deg: Option<f32>,
    fill: Color32,
    halo: Color32,
) {
    let rad = heading_deg.unwrap_or(0.0).to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let pt = |dx: f32, dy: f32| -> Pos2 {
        center + vec2(dx * cos_a - dy * sin_a, dx * sin_a + dy * cos_a)
    };

    let fuselage = vec![
        pt(0.0, -10.5),
        pt(1.7, -4.5),
        pt(1.4, 7.5),
        pt(0.0, 9.5),
        pt(-1.4, 7.5),
        pt(-1.7, -4.5),
    ];
    let right_wing = vec![pt(1.2, -2.5), pt(10.5, 2.0), pt(10.5, 4.2), pt(1.2, 1.5)];
    let left_wing = vec![
        pt(-1.2, -2.5),
        pt(-1.2, 1.5),
        pt(-10.5, 4.2),
        pt(-10.5, 2.0),
    ];
    let tailplane = vec![pt(-4.5, 6.8), pt(4.5, 6.8), pt(4.5, 8.6), pt(-4.5, 8.6)];

    let parts = [fuselage, right_wing, left_wing, tailplane];
    for poly in &parts {
        painter.add(egui::Shape::convex_polygon(
            poly.clone(),
            halo,
            Stroke::new(3.0_f32, halo),
        ));
    }
    for poly in parts {
        painter.add(egui::Shape::convex_polygon(poly, fill, Stroke::NONE));
    }
}

fn format_traffic_tooltip(
    target: &lunar_app::telemetry::TrafficTarget,
    prox: Option<TrafficProximity>,
    prefs: crate::widgets::shared::MapTrafficPrefs,
) -> String {
    let callsign = target.callsign.as_deref().unwrap_or("—");
    let icao_hex = format!("{:06X}", target.icao);
    let alt_str = match (target.alt_m, prox.and_then(|p| p.rel_alt_m)) {
        (Some(abs_m), Some(rel_m)) => {
            let (v, u) = prefs.alt_unit.format(abs_m);
            format!("{v} {u} ({})", format_rel_alt(rel_m, prefs.alt_unit))
        }
        (Some(abs_m), None) => {
            let (v, u) = prefs.alt_unit.format(abs_m);
            format!("{v} {u}")
        }
        _ => "—".to_string(),
    };
    let speed_str = match target.hor_speed_m_s {
        Some(spd) => {
            let (v, u) = prefs.speed_unit.format(spd);
            format!("{v} {u}")
        }
        None => "—".to_string(),
    };
    let dist_str = prox
        .map(|p| format_traffic_distance(p.horizontal_dist_m))
        .unwrap_or_else(|| "—".to_string());
    let squawk_str = target
        .squawk
        .map(|sq| format!("{sq:04}"))
        .unwrap_or_else(|| "—".to_string());

    let mut lines = Vec::with_capacity(7);
    if let Some(p) = prox {
        match p.threat {
            TrafficThreat::Danger => lines.push(i18n::t(Key::TrafficThreatDanger).to_string()),
            TrafficThreat::Warn => lines.push(i18n::t(Key::TrafficThreatWarn).to_string()),
            TrafficThreat::Normal => {}
        }
    }
    lines.push(format!("{}: {callsign}", i18n::t(Key::TrafficCallsign)));
    lines.push(format!("{}: {icao_hex}", i18n::t(Key::TrafficIcao)));
    lines.push(format!("{}: {alt_str}", i18n::t(Key::TrafficAltitude)));
    lines.push(format!("{}: {speed_str}", i18n::t(Key::TrafficSpeed)));
    lines.push(format!("{}: {dist_str}", i18n::t(Key::TrafficDistance)));
    lines.push(format!("{}: {squawk_str}", i18n::t(Key::TrafficSquawk)));
    lines.join("\n")
}

/// Draws tracked ADS-B traffic targets on any `walkers` map (Fly and Plan).
pub fn draw_adsb_traffic(
    ui: &mut Ui,
    projector: &Projector,
    zoom: f64,
    telemetry: &Telemetry,
    prefs: crate::widgets::shared::MapTrafficPrefs,
    colors: &ThemeColors,
    id_prefix: &str,
) {
    if !prefs.show_traffic || telemetry.traffic.is_empty() {
        return;
    }

    let mut entries: Vec<(
        u32,
        &lunar_app::telemetry::TrafficTarget,
        Option<TrafficProximity>,
    )> = telemetry
        .traffic
        .iter()
        .map(|(&icao, target)| {
            let prox = evaluate_traffic_proximity(telemetry, target);
            (icao, target, prox)
        })
        .collect();
    entries.sort_by_key(|(icao, _, prox)| {
        (
            prox.map(|p| p.threat).unwrap_or(TrafficThreat::Normal),
            *icao,
        )
    });

    let show_labels = zoom >= ADSB_LABEL_MIN_ZOOM;
    let mut drawn_label_rects: Vec<egui::Rect> = Vec::new();
    let float_bg = crate::widgets::shared::float_fill(colors.surface);

    for (icao, target, prox) in entries {
        let p = projector.project(lat_lon(target.lat, target.lon)).to_pos2();
        if !ui.clip_rect().contains(p) {
            continue;
        }
        let threat = prox.map(|pr| pr.threat).unwrap_or(TrafficThreat::Normal);
        let color = match threat {
            TrafficThreat::Danger => colors.danger,
            TrafficThreat::Warn => colors.warn,
            TrafficThreat::Normal => colors.info,
        };

        {
            let painter = ui.painter();
            if threat == TrafficThreat::Danger {
                painter.circle_stroke(p, 15.5_f32, Stroke::new(1.5_f32, colors.danger));
            }
            draw_traffic_aircraft_icon(painter, p, target.heading_deg, color, colors.map_halo);

            if show_labels {
                let name = target
                    .callsign
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("{icao:06X}"));
                let alt_part = match (prox.and_then(|pr| pr.rel_alt_m), target.alt_m) {
                    (Some(rel_m), _) => Some(format_rel_alt(rel_m, prefs.alt_unit)),
                    (None, Some(abs_m)) => {
                        let (v, u) = prefs.alt_unit.format(abs_m);
                        Some(format!("{v} {u}"))
                    }
                    (None, None) => None,
                };
                let label_text = match alt_part {
                    Some(alt) => format!("{name}  {alt}"),
                    None => name,
                };
                let (fill_c, stroke_c, text_c) = match threat {
                    TrafficThreat::Danger => (colors.danger_bg, colors.danger, colors.danger),
                    TrafficThreat::Warn => (colors.warn_bg, colors.warn, colors.warn),
                    TrafficThreat::Normal => (float_bg, colors.border, colors.fg),
                };
                let galley = painter.layout_no_wrap(label_text, theme::font_meta(), text_c);
                let badge_w = galley.size().x + 10.0;
                let badge_rect =
                    egui::Rect::from_center_size(p + vec2(0.0, 19.0), vec2(badge_w, 17.0));
                if !drawn_label_rects.iter().any(|r| r.intersects(badge_rect)) {
                    drawn_label_rects.push(badge_rect);
                    painter.rect_filled(badge_rect, CornerRadius::same(4), fill_c);
                    painter.rect_stroke(
                        badge_rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, stroke_c),
                        StrokeKind::Inside,
                    );
                    let text_pos = Pos2::new(
                        badge_rect.center().x - galley.size().x * 0.5,
                        badge_rect.center().y - galley.size().y * 0.5,
                    );
                    painter.galley(text_pos, galley, text_c);
                }
            }
        }

        let hit_rect = egui::Rect::from_center_size(p, vec2(26.0, 26.0));
        let resp = ui.interact(
            hit_rect,
            ui.make_persistent_id((id_prefix, "adsb_tgt", icao)),
            Sense::hover(),
        );
        resp.on_hover_text(format_traffic_tooltip(target, prox, prefs));
    }
}

/// Draws the openAIP airspace polygons and hover tooltip on a `walkers` map.
///
/// Shared by both `FlightMapPlugin` (Fly page) and `PlanMapPlugin` (Plan page).
pub fn draw_airspace_layer(
    ui: &mut Ui,
    response: &egui::Response,
    projector: &Projector,
    map_memory: &MapMemory,
    colors: &ThemeColors,
) {
    let Some(air_ctx) = crate::widgets::shared::map_airspace_context(ui.ctx()) else {
        return;
    };
    if !air_ctx.wx_enabled || !air_ctx.airspace_enabled || !air_ctx.has_fix || air_ctx.offline {
        return;
    }
    if map_memory.zoom() < 6.0 {
        return;
    }

    let nw = projector.unproject(response.rect.min.to_vec2());
    let se = projector.unproject(response.rect.max.to_vec2());
    let min_lon = nw.x().min(se.x());
    let max_lon = nw.x().max(se.x());
    let min_lat = nw.y().min(se.y());
    let max_lat = nw.y().max(se.y());

    let zones = air_ctx
        .store
        .zones_in_bbox(min_lon, min_lat, max_lon, max_lat);
    if zones.is_empty() {
        return;
    }

    let painter = ui.painter();
    let clip = response.rect.expand(40.0);

    for zone in &zones {
        let stroke_c = crate::pages::weather::zone_kind_color(zone.kind, colors);
        let fill_c = Color32::from_rgba_unmultiplied(stroke_c.r(), stroke_c.g(), stroke_c.b(), 44);

        for ring in &zone.polygons {
            let pts = decimate_ring_to_screen(ring, projector);
            if pts.len() < 3 {
                continue;
            }
            let (mut min_x, mut min_y, mut max_x, mut max_y) = (
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            );
            for p in &pts {
                min_x = min_x.min(p.x);
                min_y = min_y.min(p.y);
                max_x = max_x.max(p.x);
                max_y = max_y.max(p.y);
            }
            let bounds = egui::Rect::from_min_max(Pos2::new(min_x, min_y), Pos2::new(max_x, max_y));
            if !bounds.intersects(clip) || (bounds.width() < 4.0 && bounds.height() < 4.0) {
                continue;
            }

            if let Some(mesh) = triangulate_ring_mesh(&pts, fill_c) {
                painter.add(egui::Shape::mesh(mesh));
            }
            painter.add(egui::Shape::closed_line(
                pts,
                Stroke::new(1.5_f32, stroke_c),
            ));
        }

        for poly_holes in &zone.holes {
            for hole in poly_holes {
                let hole_pts = decimate_ring_to_screen(hole, projector);
                if hole_pts.len() >= 3 {
                    painter.add(egui::Shape::closed_line(
                        hole_pts,
                        Stroke::new(1.1_f32, stroke_c.gamma_multiply(0.75)),
                    ));
                }
            }
        }
    }

    if response.hovered()
        && let Some(ptr_pos) = ui.ctx().input(|i| i.pointer.hover_pos())
        && response.rect.contains(ptr_pos)
    {
        let geo = projector.unproject(ptr_pos.to_vec2());
        let hover_lat = geo.y();
        let hover_lon = geo.x();
        let mut lines = Vec::new();
        for zone in &zones {
            if zone.contains_point(hover_lat, hover_lon) {
                let kind = i18n::wx_zone_kind_label(zone.kind);
                let lim = format!(
                    "{} - {}",
                    zone.lower.display_string(),
                    zone.upper.display_string()
                );
                lines.push(format!("{} ({kind}) | {lim}", zone.name));
                if lines.len() >= 4 {
                    break;
                }
            }
        }
        if !lines.is_empty() {
            lines.push("© openAIP".to_string());
            response.clone().on_hover_text(lines.join("\n"));
        }
    }
}

fn decimate_ring_to_screen(ring: &[(f64, f64)], projector: &Projector) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(ring.len().min(512));
    for &(lat, lon) in ring {
        let p = projector.project(lat_lon(lat, lon)).to_pos2();
        if !p.x.is_finite() || !p.y.is_finite() {
            continue;
        }
        if let Some(prev) = out.last()
            && prev.distance_sq(p) < 2.25
        {
            continue;
        }
        out.push(p);
    }
    if out.len() >= 2
        && let (Some(first), Some(last)) = (out.first(), out.last())
        && first.distance_sq(*last) < 2.25
    {
        out.pop();
    }
    out
}

/// Pure-Rust ear-clipping triangulation so concave openAIP zones fill accurately.
fn triangulate_ring_mesh(pts: &[Pos2], fill: Color32) -> Option<egui::Mesh> {
    if pts.len() < 3 || pts.len() > 512 {
        return None;
    }

    let mut area2 = 0.0_f64;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        area2 += f64::from(a.x) * f64::from(b.y) - f64::from(b.x) * f64::from(a.y);
    }
    if area2.abs() < 1.0 {
        return None;
    }

    let mut rem: Vec<usize> = if area2 > 0.0 {
        (0..pts.len()).collect()
    } else {
        (0..pts.len()).rev().collect()
    };

    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(pts.len());
    for &p in pts {
        mesh.colored_vertex(p, fill);
    }

    let mut guard = 0usize;
    let max_iters = pts.len() * pts.len() + 4;
    while rem.len() > 3 && guard < max_iters {
        guard += 1;
        let m = rem.len();
        let mut clipped = false;
        for i in 0..m {
            let i_prev = rem[(i + m - 1) % m];
            let i_curr = rem[i];
            let i_next = rem[(i + 1) % m];
            let (a, b, c) = (pts[i_prev], pts[i_curr], pts[i_next]);
            if tri_cross(a, b, c) <= 0.0 {
                continue;
            }
            let any_inside = rem.iter().any(|&idx| {
                idx != i_prev && idx != i_curr && idx != i_next && point_in_tri(pts[idx], a, b, c)
            });
            if any_inside {
                continue;
            }
            mesh.add_triangle(i_prev as u32, i_curr as u32, i_next as u32);
            rem.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            break;
        }
    }
    if rem.len() == 3 {
        mesh.add_triangle(rem[0] as u32, rem[1] as u32, rem[2] as u32);
    }
    if mesh.indices.is_empty() {
        None
    } else {
        Some(mesh)
    }
}

fn tri_cross(a: Pos2, b: Pos2, c: Pos2) -> f64 {
    f64::from(b.x - a.x) * f64::from(c.y - a.y) - f64::from(b.y - a.y) * f64::from(c.x - a.x)
}

fn point_in_tri(p: Pos2, a: Pos2, b: Pos2, c: Pos2) -> bool {
    let c1 = tri_cross(a, b, p);
    let c2 = tri_cross(b, c, p);
    let c3 = tri_cross(c, a, p);
    c1 >= -1e-4 && c2 >= -1e-4 && c3 >= -1e-4
}

/// How long after the last notched mouse-wheel event the map keeps treating scrolling as
/// zoom (egui smooths one notch over several frames).
const MOUSE_WHEEL_HOLD_S: f64 = 0.35;

/// Kind of scroll input seen in this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WheelKind {
    None,
    /// Notched mouse wheel: whole-line vertical steps.
    Mouse,
    /// Touchpad / precise scrolling: pixel units, fractional lines or horizontal motion.
    Touchpad,
}

/// Classifies one wheel event. Windows precision touchpads also report `Line` units, but
/// with fractional and often horizontal deltas; a mouse notch is a whole vertical step.
fn classify_wheel(unit: egui::MouseWheelUnit, delta: egui::Vec2) -> WheelKind {
    let whole_vertical =
        delta.x == 0.0 && delta.y != 0.0 && (delta.y - delta.y.round()).abs() < 1e-3;
    match unit {
        egui::MouseWheelUnit::Page => WheelKind::Mouse,
        egui::MouseWheelUnit::Line if whole_vertical => WheelKind::Mouse,
        _ => WheelKind::Touchpad,
    }
}

/// Applies input preferences to a map. Left-drag always pans. A notched mouse wheel zooms
/// directly; touchpad scrolling keeps the touchpad behaviour (two-finger scroll pans,
/// pinch or Ctrl+scroll zooms).
pub fn with_input_prefs<'a, 'b, 'c>(
    ui: &egui::Ui,
    map: walkers::Map<'a, 'b, 'c>,
) -> walkers::Map<'a, 'b, 'c> {
    let id = egui::Id::new("lunar_map_last_mouse_wheel");
    let (now, kind) = ui.input(|i| {
        let mut kind = WheelKind::None;
        for e in &i.raw.events {
            if let egui::Event::MouseWheel { unit, delta, .. } = e {
                kind = match (kind, classify_wheel(*unit, *delta)) {
                    (WheelKind::Touchpad, _) | (_, WheelKind::Touchpad) => WheelKind::Touchpad,
                    _ => WheelKind::Mouse,
                };
            }
        }
        (i.time, kind)
    });
    match kind {
        WheelKind::Mouse => ui.ctx().data_mut(|d| d.insert_temp(id, now)),
        WheelKind::Touchpad => ui.ctx().data_mut(|d| d.remove::<f64>(id)),
        WheelKind::None => {}
    }
    let last = ui.ctx().data(|d| d.get_temp::<f64>(id));
    let mouse_wheel = last.is_some_and(|t| now - t < MOUSE_WHEEL_HOLD_S);
    map.zoom_with_ctrl(!mouse_wheel)
}

#[cfg(test)]
mod wheel_tests {
    use super::*;
    use egui::{MouseWheelUnit as U, vec2};

    #[test]
    fn mouse_notch_is_mouse() {
        assert_eq!(classify_wheel(U::Line, vec2(0.0, 1.0)), WheelKind::Mouse);
        assert_eq!(classify_wheel(U::Line, vec2(0.0, -3.0)), WheelKind::Mouse);
    }

    #[test]
    fn touchpad_deltas_are_touchpad() {
        assert_eq!(
            classify_wheel(U::Line, vec2(0.0, 0.35)),
            WheelKind::Touchpad
        );
        assert_eq!(classify_wheel(U::Line, vec2(1.0, 0.0)), WheelKind::Touchpad);
        assert_eq!(
            classify_wheel(U::Point, vec2(0.0, 12.0)),
            WheelKind::Touchpad
        );
    }
}
