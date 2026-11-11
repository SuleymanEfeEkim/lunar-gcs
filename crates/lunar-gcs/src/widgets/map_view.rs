//! Interactive map component powered by `walkers`.

use egui::{Align2, Button, Color32, CornerRadius, FontId, Frame, Margin, RichText, Stroke, Ui};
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
            text: "© OpenStreetMap contributors",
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
        }
    }

    pub fn update_telemetry(&mut self, snapshot: &SessionSnapshot) {
        if let (Some(lat), Some(lon)) = (snapshot.telemetry.lat, snapshot.telemetry.lon) {
            let current_pos = lat_lon(lat, lon);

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
    colors: ThemeColors,
}

impl Plugin for FlightMapPlugin {
    fn run(
        self: Box<Self>,
        ui: &mut Ui,
        _response: &egui::Response,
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

        // 3. Draw vehicle marker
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
                Color32::WHITE,
                Stroke::new(2.0_f32, Color32::from_rgb(0x11, 0x11, 0x11)),
            ));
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

    let plugin = FlightMapPlugin {
        vehicle_pos,
        heading_deg: snapshot.telemetry.heading_deg,
        is_lost,
        home_pos,
        track: state.track.clone(),
        colors: *colors,
    };

    let tiles = if state.is_satellite {
        &mut state.satellite_tiles
    } else {
        &mut state.street_tiles
    };

    let map = Map::new(Some(tiles), &mut state.map_memory, state.center_pos).with_plugin(plugin);

    let response = ui.add(map);

    if response.dragged() {
        state.following_vehicle = false;
    }

    // Floating UI overlays on top of map
    let map_rect = response.rect;

    // 1. "Aracı izle" button (top-left of map)
    if !state.following_vehicle && vehicle_pos.is_some() {
        let btn_pos = map_rect.min + egui::vec2(16.0, 16.0);
        let btn_rect = egui::Rect::from_min_size(btn_pos, egui::vec2(100.0, 32.0));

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

    // 3. Attribution text always visible bottom-right
    let attr_text = if state.is_satellite {
        "Esri, Maxar, Earthstar Geographics"
    } else {
        "© OpenStreetMap contributors"
    };

    let attr_pos = egui::pos2(map_rect.max.x - 220.0, map_rect.max.y - 20.0);
    let attr_rect = egui::Rect::from_min_size(attr_pos, egui::vec2(210.0, 16.0));
    let mut attr_ui = ui.new_child(egui::UiBuilder::new().max_rect(attr_rect));

    Frame::NONE
        .fill(Color32::from_black_alpha(140))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(6, 2))
        .show(&mut attr_ui, |ui| {
            ui.label(RichText::new(attr_text).size(10.0).color(Color32::WHITE));
        });
}
