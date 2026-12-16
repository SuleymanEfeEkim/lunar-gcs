//! Customizable Fly screen dashboard layout model and persistence (`~/.lunaruav/layouts.json`).
//!
//! Pure data model with no UI library dependencies; handles serialization,
//! unknown widget skipping, invariant validation, and view/widget manipulation.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

/// Errors produced when managing or persisting dashboard layouts.
#[derive(Debug)]
pub enum LayoutError {
    Io(std::io::Error),
    Json(serde_json::Error),
    ProtectedWidget,
    WidgetNotFound(u32),
    LastView,
    InvalidViewIndex(usize),
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => {
                let msg = lunar_core::lang::describe_io_error(e);
                if lunar_core::lang::is_english() {
                    write!(f, "Could not save layout file: {msg}")
                } else {
                    write!(f, "Düzen dosyası kaydedilemedi: {msg}")
                }
            }
            Self::Json(e) => {
                if lunar_core::lang::is_english() {
                    write!(f, "Invalid layout JSON format: {e}")
                } else {
                    write!(f, "Düzen JSON biçimi geçersiz: {e}")
                }
            }
            Self::ProtectedWidget => f.write_str(lunar_core::lang::pick(
                "Harita ve Araç widget'ları kaldırılamaz",
                "Map and Vehicle widgets cannot be removed",
            )),
            Self::WidgetNotFound(id) => {
                if lunar_core::lang::is_english() {
                    write!(f, "Widget not found: {id}")
                } else {
                    write!(f, "Widget bulunamadı: {id}")
                }
            }
            Self::LastView => f.write_str(lunar_core::lang::pick(
                "En az bir görünüm kalmalıdır",
                "At least one view must remain",
            )),
            Self::InvalidViewIndex(idx) => {
                if lunar_core::lang::is_english() {
                    write!(f, "Invalid view index: {idx}")
                } else {
                    write!(f, "Geçersiz görünüm indeksi: {idx}")
                }
            }
        }
    }
}

impl std::error::Error for LayoutError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for LayoutError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for LayoutError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

/// Supported widget types on the Fly dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    Map,
    Vehicle,
    Attitude,
    Compass,
    FlightValues,
    SystemHealth,
    Messages,
    Video,
    Camera,
    TeknofestMission,
    TestFlightTelemetry,
    TestFlightLog,
}

impl WidgetKind {
    /// Turkish/English display name for UI labels.
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Map => lunar_core::lang::pick("Harita", "Map"),
            Self::Vehicle => lunar_core::lang::pick("Araç", "Vehicle"),
            Self::Attitude => lunar_core::lang::pick("Yapay ufuk", "Artificial Horizon"),
            Self::Compass => lunar_core::lang::pick("Pusula", "Compass"),
            Self::FlightValues => lunar_core::lang::pick("Uçuş göstergesi", "Flight Instruments"),
            Self::SystemHealth => lunar_core::lang::pick("Sistem sağlığı", "System Health"),
            Self::Messages => lunar_core::lang::pick("Mesajlar", "Messages"),
            Self::Video => lunar_core::lang::pick("Video", "Video"),
            Self::Camera => lunar_core::lang::pick("Kamera", "Camera"),
            Self::TeknofestMission => {
                lunar_core::lang::pick("Teknofest görevi", "Teknofest Mission")
            }
            Self::TestFlightTelemetry => {
                lunar_core::lang::pick("Test uçuşu telemetrisi", "Test Flight Telemetry")
            }
            Self::TestFlightLog => lunar_core::lang::pick("Test uçuşu günlüğü", "Test Flight Log"),
        }
    }

    /// Addable widget kinds shown in the editor catalog (excludes Map and Vehicle).
    pub const ADDABLE: [WidgetKind; 10] = [
        Self::Attitude,
        Self::Compass,
        Self::FlightValues,
        Self::SystemHealth,
        Self::Messages,
        Self::Video,
        Self::Camera,
        Self::TeknofestMission,
        Self::TestFlightTelemetry,
        Self::TestFlightLog,
    ];

    /// Whether this widget is required in every view and cannot be removed.
    pub const fn is_protected(self) -> bool {
        matches!(self, Self::Map | Self::Vehicle)
    }

    /// Default normalized `(w, h)` when adding a widget of this kind.
    pub const fn default_size(self) -> (f32, f32) {
        match self {
            Self::Map => (1.0, 1.0),
            Self::Vehicle => (0.20, 0.48),
            Self::Attitude => (0.20, 0.28),
            Self::Compass => (0.20, 0.28),
            Self::FlightValues => (0.24, 0.48),
            Self::SystemHealth => (0.24, 0.24),
            Self::Messages => (0.24, 0.26),
            Self::Video => (0.23, 0.25),
            Self::Camera => (0.23, 0.42),
            Self::TeknofestMission => (0.21, 0.20),
            Self::TestFlightTelemetry => (0.23, 0.34),
            Self::TestFlightLog => (0.35, 0.22),
        }
    }
}

/// Normalized rectangle in `[0.0, 1.0]` relative to the Fly page content area.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl NormRect {
    /// Minimum normalized width/height allowed by validation.
    pub const MIN_SIZE: f32 = 0.08;

    /// Creates a new normalized rectangle.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// Clamps coordinates and dimensions into `[0.0, 1.0]` with `w, h >= 0.08`.
    pub fn clamp_unit(&mut self) {
        let raw_w = if self.w.is_finite() {
            self.w
        } else {
            Self::MIN_SIZE
        };
        let raw_h = if self.h.is_finite() {
            self.h
        } else {
            Self::MIN_SIZE
        };
        let raw_x = if self.x.is_finite() { self.x } else { 0.0 };
        let raw_y = if self.y.is_finite() { self.y } else { 0.0 };

        self.w = raw_w.clamp(Self::MIN_SIZE, 1.0);
        self.h = raw_h.clamp(Self::MIN_SIZE, 1.0);
        self.x = raw_x.clamp(0.0, (1.0 - self.w).max(0.0));
        self.y = raw_y.clamp(0.0, (1.0 - self.h).max(0.0));
    }
}

/// Single placed widget instance inside a dashboard view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetInstance {
    pub id: u32,
    pub kind: WidgetKind,
    pub rect: NormRect,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawWidgetKind {
    Map,
    Vehicle,
    Attitude,
    Compass,
    FlightValues,
    SystemHealth,
    Messages,
    Video,
    Camera,
    TeknofestMission,
    TestFlightTelemetry,
    TestFlightLog,
    #[serde(other)]
    Other,
}

impl RawWidgetKind {
    fn into_widget_kind(self) -> Option<WidgetKind> {
        match self {
            Self::Map => Some(WidgetKind::Map),
            Self::Vehicle => Some(WidgetKind::Vehicle),
            Self::Attitude => Some(WidgetKind::Attitude),
            Self::Compass => Some(WidgetKind::Compass),
            Self::FlightValues => Some(WidgetKind::FlightValues),
            Self::SystemHealth => Some(WidgetKind::SystemHealth),
            Self::Messages => Some(WidgetKind::Messages),
            Self::Video => Some(WidgetKind::Video),
            Self::Camera => Some(WidgetKind::Camera),
            Self::TeknofestMission => Some(WidgetKind::TeknofestMission),
            Self::TestFlightTelemetry => Some(WidgetKind::TestFlightTelemetry),
            Self::TestFlightLog => Some(WidgetKind::TestFlightLog),
            Self::Other => None,
        }
    }
}

#[derive(Deserialize)]
struct RawWidgetInstance {
    id: u32,
    kind: RawWidgetKind,
    rect: NormRect,
    #[serde(default)]
    collapsed: bool,
}

fn deserialize_widgets<'de, D>(deserializer: D) -> Result<Vec<WidgetInstance>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Vec::<RawWidgetInstance>::deserialize(deserializer)?;
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        if let Some(kind) = item.kind.into_widget_kind() {
            out.push(WidgetInstance {
                id: item.id,
                kind,
                rect: item.rect,
                collapsed: item.collapsed,
            });
        } else {
            tracing::warn!(id = item.id, "Skipping unknown widget kind in layout");
        }
    }
    Ok(out)
}

/// Named dashboard view. Order of `widgets` is z-order (0 = back, last = front).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DashboardView {
    pub name: String,
    #[serde(deserialize_with = "deserialize_widgets")]
    pub widgets: Vec<WidgetInstance>,
}

/// Top KPI strip card identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KpiKind {
    Mode,
    Battery,
    Gps,
    Ekf,
    Link,
    AltSpeed,
}

impl KpiKind {
    /// All supported KPI strip cards in their default order.
    pub const ALL: [KpiKind; 6] = [
        Self::Mode,
        Self::Battery,
        Self::Gps,
        Self::Ekf,
        Self::Link,
        Self::AltSpeed,
    ];

    /// Turkish/English display label for the KPI card selector.
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Mode => lunar_core::lang::pick("Mod", "Mode"),
            Self::Battery => lunar_core::lang::pick("Batarya", "Battery"),
            Self::Gps => "GPS",
            Self::Ekf => "EKF",
            Self::Link => lunar_core::lang::pick("Link", "Link"),
            Self::AltSpeed => lunar_core::lang::pick("İrtifa·Hız", "Alt·Speed"),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawKpiKind {
    Mode,
    Battery,
    Gps,
    Ekf,
    Link,
    AltSpeed,
    #[serde(other)]
    Other,
}

impl RawKpiKind {
    fn into_kpi_kind(self) -> Option<KpiKind> {
        match self {
            Self::Mode => Some(KpiKind::Mode),
            Self::Battery => Some(KpiKind::Battery),
            Self::Gps => Some(KpiKind::Gps),
            Self::Ekf => Some(KpiKind::Ekf),
            Self::Link => Some(KpiKind::Link),
            Self::AltSpeed => Some(KpiKind::AltSpeed),
            Self::Other => None,
        }
    }
}

fn deserialize_kpi_cards<'de, D>(deserializer: D) -> Result<Vec<KpiKind>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Vec::<RawKpiKind>::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .filter_map(RawKpiKind::into_kpi_kind)
        .collect())
}

fn default_kpi_cards() -> Vec<KpiKind> {
    vec![
        KpiKind::Mode,
        KpiKind::Battery,
        KpiKind::Gps,
        KpiKind::Ekf,
        KpiKind::Link,
        KpiKind::AltSpeed,
    ]
}

/// Complete persisted Fly dashboard layout store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutStore {
    pub active: usize,
    pub views: Vec<DashboardView>,
    #[serde(
        default = "default_kpi_cards",
        deserialize_with = "deserialize_kpi_cards"
    )]
    pub kpi_cards: Vec<KpiKind>,
}

impl Default for LayoutStore {
    fn default() -> Self {
        Self {
            active: 0,
            views: vec![Self::default_view()],
            kpi_cards: default_kpi_cards(),
        }
    }
}

impl LayoutStore {
    /// Builds the default dashboard view matching the standard Fly screen (048/049).
    pub fn default_view() -> DashboardView {
        DashboardView {
            name: lunar_core::lang::pick("Varsayılan", "Default").to_string(),
            widgets: vec![
                WidgetInstance {
                    id: 1,
                    kind: WidgetKind::Map,
                    rect: NormRect::new(0.0, 0.0, 1.0, 1.0),
                    collapsed: false,
                },
                WidgetInstance {
                    id: 2,
                    kind: WidgetKind::Vehicle,
                    rect: NormRect::new(0.01, 0.02, 0.20, 0.48),
                    collapsed: false,
                },
                WidgetInstance {
                    id: 3,
                    kind: WidgetKind::FlightValues,
                    rect: NormRect::new(0.76, 0.0, 0.24, 0.62),
                    collapsed: false,
                },
                WidgetInstance {
                    id: 4,
                    kind: WidgetKind::SystemHealth,
                    rect: NormRect::new(0.76, 0.63, 0.24, 0.37),
                    collapsed: false,
                },
                WidgetInstance {
                    id: 6,
                    kind: WidgetKind::Video,
                    rect: NormRect::new(0.52, 0.73, 0.23, 0.25),
                    collapsed: false,
                },
                WidgetInstance {
                    id: 7,
                    kind: WidgetKind::TeknofestMission,
                    rect: NormRect::new(0.54, 0.07, 0.21, 0.20),
                    collapsed: false,
                },
                WidgetInstance {
                    id: 8,
                    kind: WidgetKind::TestFlightTelemetry,
                    rect: NormRect::new(0.52, 0.07, 0.23, 0.34),
                    collapsed: false,
                },
                WidgetInstance {
                    id: 9,
                    kind: WidgetKind::TestFlightLog,
                    rect: NormRect::new(0.01, 0.69, 0.35, 0.22),
                    collapsed: false,
                },
                WidgetInstance {
                    id: 10,
                    kind: WidgetKind::Camera,
                    rect: NormRect::new(0.52, 0.29, 0.23, 0.42),
                    collapsed: false,
                },
            ],
        }
    }

    /// Canonical path to `~/.lunaruav/layouts.json`.
    pub fn layouts_path() -> PathBuf {
        let home = directories::BaseDirs::new()
            .map(|b| b.home_dir().to_path_buf())
            .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(".lunaruav").join("layouts.json")
    }

    /// Loads layouts from `~/.lunaruav/layouts.json`. Never fails; returns default on error.
    pub fn load() -> Self {
        let path = Self::layouts_path();
        Self::load_from_path(&path)
    }

    /// Loads layouts from a specific file path. Never fails; logs a warning and returns default on corrupt JSON.
    pub fn load_from_path(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(content) => match serde_json::from_str::<LayoutStore>(&content) {
                Ok(mut store) => {
                    store.validate();
                    store
                }
                Err(err) => {
                    tracing::warn!(
                        %err,
                        path = %path.display(),
                        "Failed to parse layouts.json, falling back to default"
                    );
                    Self::default()
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                tracing::warn!(
                    %err,
                    path = %path.display(),
                    "Failed to read layouts.json, falling back to default"
                );
                Self::default()
            }
        }
    }

    /// Saves layouts to `~/.lunaruav/layouts.json`.
    pub fn save(&self) -> Result<(), LayoutError> {
        let path = Self::layouts_path();
        self.save_to_path(&path)
    }

    /// Saves layouts to a specific file path.
    pub fn save_to_path(&self, path: &Path) -> Result<(), LayoutError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    /// Enforces all invariants on views, rects, IDs, protected widgets, and KPI cards.
    pub fn validate(&mut self) {
        if self.views.is_empty() {
            self.views.push(Self::default_view());
        }
        if self.active >= self.views.len() {
            self.active = self.views.len() - 1;
        }
        for view in &mut self.views {
            Self::validate_view(view);
        }

        let mut seen_kpi = HashSet::new();
        self.kpi_cards.retain(|k| seen_kpi.insert(*k));
        if self.kpi_cards.is_empty() {
            self.kpi_cards = default_kpi_cards();
        }
        self.kpi_cards.truncate(6);
    }

    /// Validates a single dashboard view in place.
    pub fn validate_view(view: &mut DashboardView) {
        if view.name.trim().is_empty() {
            view.name = lunar_core::lang::pick("Görünüm", "View").to_string();
        }

        // 1. Clamp every widget rect
        for w in &mut view.widgets {
            w.rect.clamp_unit();
        }

        // 2. Ensure unique non-zero IDs while preserving valid unique IDs
        let mut seen_ids = HashSet::new();
        let mut max_id = view.widgets.iter().map(|w| w.id).max().unwrap_or(0);
        let mut needs_new_id = vec![false; view.widgets.len()];
        for (idx, w) in view.widgets.iter().enumerate() {
            if w.id == 0 || !seen_ids.insert(w.id) {
                needs_new_id[idx] = true;
            }
        }
        for (idx, w) in view.widgets.iter_mut().enumerate() {
            if needs_new_id[idx] {
                max_id = max_id.saturating_add(1);
                w.id = max_id;
                seen_ids.insert(w.id);
            }
        }

        // 3. Ensure at most one Map and one Vehicle (keep the first of each)
        let mut has_map = false;
        let mut has_vehicle = false;
        view.widgets.retain(|w| match w.kind {
            WidgetKind::Map => {
                if has_map {
                    false
                } else {
                    has_map = true;
                    true
                }
            }
            WidgetKind::Vehicle => {
                if has_vehicle {
                    false
                } else {
                    has_vehicle = true;
                    true
                }
            }
            _ => true,
        });

        // 4. Add missing Map (at index 0 / back) and missing Vehicle
        if !has_map {
            max_id = max_id.saturating_add(1);
            let mut id = max_id;
            while seen_ids.contains(&id) {
                id = id.saturating_add(1);
            }
            seen_ids.insert(id);
            max_id = id;
            view.widgets.insert(
                0,
                WidgetInstance {
                    id,
                    kind: WidgetKind::Map,
                    rect: NormRect::new(0.0, 0.0, 1.0, 1.0),
                    collapsed: false,
                },
            );
        }

        if !has_vehicle {
            max_id = max_id.saturating_add(1);
            let mut id = max_id;
            while seen_ids.contains(&id) {
                id = id.saturating_add(1);
            }
            view.widgets.push(WidgetInstance {
                id,
                kind: WidgetKind::Vehicle,
                rect: NormRect::new(0.01, 0.02, 0.20, 0.48),
                collapsed: false,
            });
        }
    }

    /// Returns the currently active view.
    pub fn active_view(&self) -> &DashboardView {
        // `validate()` guarantees `views` is non-empty and `active < views.len()`,
        // but keep fallback safe without unwrap/expect.
        self.views
            .get(self.active)
            .unwrap_or_else(|| &self.views[0])
    }

    /// Returns a mutable reference to the currently active view.
    pub fn active_view_mut(&mut self) -> &mut DashboardView {
        if self.views.is_empty() {
            self.views.push(Self::default_view());
        }
        if self.active >= self.views.len() {
            self.active = self.views.len() - 1;
        }
        &mut self.views[self.active]
    }

    /// Adds a widget of `kind` to the active view at a free cascade spot and returns its ID.
    /// If `kind` is `Map` or `Vehicle` and already exists in the view, returns the existing ID.
    pub fn add_widget(&mut self, kind: WidgetKind) -> u32 {
        let view = self.active_view_mut();
        if kind.is_protected()
            && let Some(existing) = view.widgets.iter().find(|w| w.kind == kind)
        {
            return existing.id;
        }

        let next_id = view
            .widgets
            .iter()
            .map(|w| w.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let (w, h) = kind.default_size();

        let mut x = 0.04_f32;
        let mut y = 0.04_f32;
        for _ in 0..16 {
            let collides = view.widgets.iter().any(|existing| {
                existing.kind != WidgetKind::Map
                    && (existing.rect.x - x).abs() < 0.025
                    && (existing.rect.y - y).abs() < 0.025
            });
            if !collides {
                break;
            }
            x += 0.03;
            y += 0.03;
            if x + w > 0.96 || y + h > 0.96 {
                x = 0.04;
                y = 0.04;
                break;
            }
        }

        let mut rect = NormRect::new(x, y, w, h);
        rect.clamp_unit();
        view.widgets.push(WidgetInstance {
            id: next_id,
            kind,
            rect,
            collapsed: false,
        });
        next_id
    }

    /// Removes a widget by ID from the active view. Rejects removing `Map` or `Vehicle`.
    pub fn remove_widget(&mut self, id: u32) -> Result<(), LayoutError> {
        let view = self.active_view_mut();
        let Some(pos) = view.widgets.iter().position(|w| w.id == id) else {
            return Err(LayoutError::WidgetNotFound(id));
        };
        if view.widgets[pos].kind.is_protected() {
            return Err(LayoutError::ProtectedWidget);
        }
        view.widgets.remove(pos);
        Ok(())
    }

    /// Moves the widget with `id` in the active view to the front (end of `widgets`).
    pub fn bring_to_front(&mut self, id: u32) {
        let view = self.active_view_mut();
        if let Some(pos) = view.widgets.iter().position(|w| w.id == id) {
            let widget = view.widgets.remove(pos);
            view.widgets.push(widget);
        }
    }

    /// Adds a new minimal valid view with `name`, switches to it, and returns its index.
    pub fn add_view(&mut self, name: impl Into<String>) -> usize {
        let mut view = DashboardView {
            name: name.into(),
            widgets: Vec::new(),
        };
        Self::validate_view(&mut view);
        self.views.push(view);
        self.active = self.views.len() - 1;
        self.active
    }

    /// Duplicates view at `index`, switches to the copy, and returns its index.
    pub fn duplicate_view(&mut self, index: usize) -> Result<usize, LayoutError> {
        let Some(source) = self.views.get(index).cloned() else {
            return Err(LayoutError::InvalidViewIndex(index));
        };
        let mut copy = source;
        let copy_suffix = lunar_core::lang::pick("kopya", "copy");
        copy.name = format!("{} ({copy_suffix})", copy.name);
        Self::validate_view(&mut copy);
        self.views.push(copy);
        self.active = self.views.len() - 1;
        Ok(self.active)
    }

    /// Renames the view at `index`.
    pub fn rename_view(
        &mut self,
        index: usize,
        name: impl Into<String>,
    ) -> Result<(), LayoutError> {
        let Some(view) = self.views.get_mut(index) else {
            return Err(LayoutError::InvalidViewIndex(index));
        };
        let trimmed = name.into().trim().to_string();
        if !trimmed.is_empty() {
            view.name = trimmed;
        }
        Ok(())
    }

    /// Removes the view at `index`, keeping at least one view.
    pub fn remove_view(&mut self, index: usize) -> Result<(), LayoutError> {
        if self.views.len() <= 1 {
            return Err(LayoutError::LastView);
        }
        if index >= self.views.len() {
            return Err(LayoutError::InvalidViewIndex(index));
        }
        self.views.remove(index);
        if self.active >= self.views.len() {
            self.active = self.views.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
        Ok(())
    }

    /// Exports view at `index` as pretty-printed JSON.
    pub fn export_view(&self, index: usize) -> String {
        match self.views.get(index) {
            Some(view) => serde_json::to_string_pretty(view).unwrap_or_default(),
            None => String::new(),
        }
    }

    /// Imports a `DashboardView` from JSON, validates it, appends it, and returns its index.
    pub fn import_view(&mut self, json: &str) -> Result<usize, LayoutError> {
        let mut view: DashboardView = serde_json::from_str(json)?;
        Self::validate_view(&mut view);
        self.views.push(view);
        self.active = self.views.len() - 1;
        Ok(self.active)
    }

    /// Updates the normalized rectangle of widget `id` in the active view, clamped to valid bounds.
    pub fn set_widget_rect(&mut self, id: u32, mut rect: NormRect) {
        rect.clamp_unit();
        let view = self.active_view_mut();
        if let Some(widget) = view.widgets.iter_mut().find(|w| w.id == id) {
            widget.rect = rect;
        }
    }

    /// Toggles visibility of `kind` in `kpi_cards`, enforcing at least 1 and at most 6 unique items.
    pub fn toggle_kpi_card(&mut self, kind: KpiKind) {
        if let Some(pos) = self.kpi_cards.iter().position(|&k| k == kind) {
            if self.kpi_cards.len() > 1 {
                self.kpi_cards.remove(pos);
            }
        } else if self.kpi_cards.len() < 6 {
            self.kpi_cards.push(kind);
        }
    }

    /// Moves an enabled `kind` in `kpi_cards` by `delta` (`-1` = earlier/up, `+1` = later/down).
    pub fn move_kpi_card(&mut self, kind: KpiKind, delta: isize) {
        let Some(pos) = self.kpi_cards.iter().position(|&k| k == kind) else {
            return;
        };
        let target = pos as isize + delta;
        if target >= 0 && (target as usize) < self.kpi_cards.len() {
            self.kpi_cards.swap(pos, target as usize);
        }
    }

    /// Resets the entire store back to the factory default layout.
    pub fn reset_to_default(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_validates_unchanged() {
        let original = LayoutStore::default();
        let mut validated = original.clone();
        validated.validate();
        assert_eq!(original, validated);
    }

    #[test]
    fn json_roundtrip() {
        let original = LayoutStore::default();
        let json = serde_json::to_string_pretty(&original).unwrap();
        let mut parsed: LayoutStore = serde_json::from_str(&json).unwrap();
        parsed.validate();
        assert_eq!(original, parsed);
    }

    #[test]
    fn clamp_rects_into_unit_and_min_size() {
        let mut store = LayoutStore {
            active: 5,
            views: vec![DashboardView {
                name: "Test".to_string(),
                widgets: vec![
                    WidgetInstance {
                        id: 1,
                        kind: WidgetKind::Map,
                        rect: NormRect::new(0.0, 0.0, 1.0, 1.0),
                        collapsed: false,
                    },
                    WidgetInstance {
                        id: 2,
                        kind: WidgetKind::Vehicle,
                        rect: NormRect::new(-0.2, 0.95, 0.02, 1.5),
                        collapsed: false,
                    },
                    WidgetInstance {
                        id: 3,
                        kind: WidgetKind::Messages,
                        rect: NormRect::new(0.92, 0.92, 0.25, 0.25),
                        collapsed: false,
                    },
                ],
            }],
            kpi_cards: vec![KpiKind::Mode, KpiKind::Mode],
        };
        store.validate();

        assert_eq!(store.active, 0);
        assert_eq!(store.kpi_cards, vec![KpiKind::Mode]);

        let veh = &store.views[0].widgets[1].rect;
        assert!((veh.w - 0.08).abs() < 1e-6);
        assert!((veh.h - 1.0).abs() < 1e-6);
        assert!((veh.x - 0.0).abs() < 1e-6);
        assert!((veh.y - 0.0).abs() < 1e-6);

        let msg = &store.views[0].widgets[2].rect;
        assert!((msg.x - 0.75).abs() < 1e-6);
        assert!((msg.y - 0.75).abs() < 1e-6);
        assert!((msg.w - 0.25).abs() < 1e-6);
        assert!((msg.h - 0.25).abs() < 1e-6);
    }

    #[test]
    fn corrupt_json_falls_back_to_default() {
        let dir =
            std::env::temp_dir().join(format!("lunaruav_layout_corrupt_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("layouts.json");
        std::fs::write(&file, "{ not valid json !!!").unwrap();

        let loaded = LayoutStore::load_from_path(&file);
        assert_eq!(loaded, LayoutStore::default());

        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn remove_vehicle_and_map_rejected() {
        let mut store = LayoutStore::default();
        let map_id = store
            .active_view()
            .widgets
            .iter()
            .find(|w| w.kind == WidgetKind::Map)
            .unwrap()
            .id;
        let veh_id = store
            .active_view()
            .widgets
            .iter()
            .find(|w| w.kind == WidgetKind::Vehicle)
            .unwrap()
            .id;
        let msg_id = store
            .active_view()
            .widgets
            .iter()
            .find(|w| w.kind == WidgetKind::SystemHealth)
            .unwrap()
            .id;

        assert!(matches!(
            store.remove_widget(map_id),
            Err(LayoutError::ProtectedWidget)
        ));
        assert!(matches!(
            store.remove_widget(veh_id),
            Err(LayoutError::ProtectedWidget)
        ));
        assert!(store.remove_widget(msg_id).is_ok());
        assert!(matches!(
            store.remove_widget(msg_id),
            Err(LayoutError::WidgetNotFound(_))
        ));
    }

    #[test]
    fn import_view_without_vehicle_or_map_adds_them() {
        let mut store = LayoutStore::default();
        let json = r#"{
            "name": "Minimal",
            "widgets": [
                {
                    "id": 10,
                    "kind": "attitude",
                    "rect": { "x": 0.5, "y": 0.1, "w": 0.2, "h": 0.3 },
                    "collapsed": false
                }
            ]
        }"#;
        let idx = store.import_view(json).unwrap();
        let view = &store.views[idx];
        assert_eq!(
            view.widgets
                .iter()
                .filter(|w| w.kind == WidgetKind::Map)
                .count(),
            1
        );
        assert_eq!(
            view.widgets
                .iter()
                .filter(|w| w.kind == WidgetKind::Vehicle)
                .count(),
            1
        );
        assert_eq!(
            view.widgets
                .iter()
                .filter(|w| w.kind == WidgetKind::Attitude)
                .count(),
            1
        );
        // Map should be inserted at the back (index 0)
        assert_eq!(view.widgets[0].kind, WidgetKind::Map);
    }

    #[test]
    fn unknown_widget_kind_skipped_on_load() {
        let json = r#"{
            "active": 0,
            "views": [
                {
                    "name": "Özel",
                    "widgets": [
                        { "id": 1, "kind": "map", "rect": { "x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0 } },
                        { "id": 2, "kind": "vehicle", "rect": { "x": 0.01, "y": 0.02, "w": 0.2, "h": 0.48 } },
                        { "id": 3, "kind": "some_future_plugin_widget", "rect": { "x": 0.3, "y": 0.3, "w": 0.2, "h": 0.2 } },
                        { "id": 4, "kind": "compass", "rect": { "x": 0.7, "y": 0.1, "w": 0.2, "h": 0.25 } }
                    ]
                }
            ],
            "kpi_cards": ["mode", "unknown_kpi", "battery"]
        }"#;
        let mut store: LayoutStore = serde_json::from_str(json).unwrap();
        store.validate();
        assert_eq!(store.views[0].widgets.len(), 3);
        assert_eq!(store.views[0].widgets[2].kind, WidgetKind::Compass);
        assert_eq!(store.kpi_cards, vec![KpiKind::Mode, KpiKind::Battery]);
    }

    #[test]
    fn remove_view_keeps_at_least_one() {
        let mut store = LayoutStore::default();
        assert!(matches!(store.remove_view(0), Err(LayoutError::LastView)));
        assert_eq!(store.views.len(), 1);

        let idx = store.add_view("İkinci");
        assert_eq!(store.views.len(), 2);
        assert_eq!(store.active, idx);

        assert!(store.remove_view(idx).is_ok());
        assert_eq!(store.views.len(), 1);
        assert_eq!(store.active, 0);
        assert!(matches!(store.remove_view(0), Err(LayoutError::LastView)));
    }

    #[test]
    fn view_helpers_and_dedupe_ids() {
        let mut store = LayoutStore::default();
        let added = store.add_widget(WidgetKind::Compass);
        assert!(added > 9);

        store.bring_to_front(2);
        assert_eq!(store.active_view().widgets.last().unwrap().id, 2);

        let dup_idx = store.duplicate_view(0).unwrap();
        assert_eq!(dup_idx, 1);
        store.rename_view(dup_idx, "Yarışma").unwrap();
        assert_eq!(store.views[dup_idx].name, "Yarışma");

        let exported = store.export_view(dup_idx);
        assert!(exported.contains("Yarışma"));

        // Duplicate IDs get deduped
        store.views[dup_idx].widgets[0].id = 42;
        store.views[dup_idx].widgets[1].id = 42;
        store.validate();
        let ids: HashSet<u32> = store.views[dup_idx].widgets.iter().map(|w| w.id).collect();
        assert_eq!(ids.len(), store.views[dup_idx].widgets.len());
    }

    #[test]
    fn kpi_cards_toggle_enforces_at_least_one_and_reorders() {
        let mut store = LayoutStore::default();
        assert_eq!(store.kpi_cards, KpiKind::ALL.to_vec());

        // Remove 5 cards, leaving only the last one
        for &k in &KpiKind::ALL[..5] {
            store.toggle_kpi_card(k);
        }
        assert_eq!(store.kpi_cards, vec![KpiKind::AltSpeed]);

        // Removing the last remaining card is ignored (at least 1 must remain)
        store.toggle_kpi_card(KpiKind::AltSpeed);
        assert_eq!(store.kpi_cards, vec![KpiKind::AltSpeed]);

        // Re-adding appends and moving swaps order
        store.toggle_kpi_card(KpiKind::Battery);
        assert_eq!(store.kpi_cards, vec![KpiKind::AltSpeed, KpiKind::Battery]);
        store.move_kpi_card(KpiKind::Battery, -1);
        assert_eq!(store.kpi_cards, vec![KpiKind::Battery, KpiKind::AltSpeed]);
        // Out-of-bounds move is a no-op
        store.move_kpi_card(KpiKind::Battery, -1);
        assert_eq!(store.kpi_cards, vec![KpiKind::Battery, KpiKind::AltSpeed]);
    }

    #[test]
    fn set_widget_rect_clamps_and_addable_excludes_protected() {
        assert!(!WidgetKind::ADDABLE.contains(&WidgetKind::Map));
        assert!(!WidgetKind::ADDABLE.contains(&WidgetKind::Vehicle));
        assert_eq!(WidgetKind::ADDABLE.len(), 10);
        for &k in &KpiKind::ALL {
            assert!(!k.label_tr().is_empty());
        }

        let mut store = LayoutStore::default();
        let id = store.add_widget(WidgetKind::Compass);
        store.set_widget_rect(id, NormRect::new(-0.5, 0.95, 0.01, 0.5));
        let w = store
            .active_view()
            .widgets
            .iter()
            .find(|w| w.id == id)
            .unwrap();
        assert!((w.rect.x - 0.0).abs() < 1e-6);
        assert!((w.rect.y - 0.5).abs() < 1e-6);
        assert!((w.rect.w - NormRect::MIN_SIZE).abs() < 1e-6);
        assert!((w.rect.h - 0.5).abs() < 1e-6);
    }
}
