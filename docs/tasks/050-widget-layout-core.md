# 050 — Customizable fly screen, part 1: layout model + fly page drawn from a layout

## Why
The user wants a widget system like Blue Robotics Cockpit's edit mode (behavior only; write
our own code, copy nothing). Part 1: a saved, validated layout model, and the fly page drawn
from it. With the default layout the screen must look and behave exactly like today (048/049).
Part 2 (050b) adds the edit mode.

## Files you may touch
- NEW `crates/lunar-app/src/layout.rs` (+ `pub mod layout;` in `crates/lunar-app/src/lib.rs`)
- `crates/lunar-gcs/src/pages/fly.rs`
- NEW `crates/lunar-gcs/src/widgets/dashboard.rs` (+ register in `widgets/mod.rs`)
- `crates/lunar-gcs/src/widgets/instrument_panel.rs` (split the column into per-card functions)
- `crates/lunar-gcs/src/app.rs` (only: own a `LayoutStore`, pass it to the fly page)
Read first: AGENTS.md, `crates/lunar-app/src/settings.rs` (copy its load/save pattern),
`docs/design/DESIGN.md`, `widgets/shared.rs`.

## 1. Model (`lunar-app/src/layout.rs`, no egui types, serde)
```rust
pub enum WidgetKind { Map, Vehicle, Attitude, Compass, FlightValues, SystemHealth,
    Messages, Video, TeknofestMission, TestFlightTelemetry, TestFlightLog }
pub struct NormRect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 } // 0..1 of content area
pub struct WidgetInstance { pub id: u32, pub kind: WidgetKind, pub rect: NormRect,
    pub collapsed: bool }
pub struct DashboardView { pub name: String, pub widgets: Vec<WidgetInstance> } // order = z
pub struct LayoutStore { pub active: usize, pub views: Vec<DashboardView>,
    pub kpi_cards: Vec<KpiKind> }
pub enum KpiKind { Mode, Battery, Gps, Ekf, Link, AltSpeed }
```
- `#[serde(rename_all = "snake_case")]`, unknown widget kinds on load are skipped (use a
  custom deserialize or an `Other` catch-all that `validate` removes), file
  `~/.lunaruav/layouts.json`, `load()` never fails (corrupt/missing → `default()` +
  `tracing::warn!`), `save() -> Result<(), LayoutError>` (thiserror).
- `validate(&mut self)`: clamp rects into [0,1] with min w/h 0.08; dedupe ids; ensure at least
  one view and `active` in range; **ensure every view contains exactly one `Vehicle` and one
  `Map`** (add default ones if missing — the arm/takeoff/land/RTL controls must never be
  unreachable); kpi_cards 1..=6 unique.
- Helpers used by 050b: `add_widget(kind) -> u32`, `remove_widget(id) -> Result<(), LayoutError>`
  (rejects `Vehicle` and `Map`), `bring_to_front(id)`, `add_view(name)`, `duplicate_view`,
  `rename_view`, `remove_view` (keeps ≥1), `export_view(i) -> String` (JSON),
  `import_view(&str) -> Result<usize, LayoutError>` (validated).
- `LayoutStore::default()` = today's fly screen: Map full area (0,0,1,1) at the back; Vehicle
  top-left; right column = today's three cards: `FlightValues` (attitude + compass + big readouts card), `SystemHealth`,
  `Messages`, stacked in a right column (x ≈ 0.76, w ≈ 0.24); Video bottom-right of the map
  when enabled; Teknofest/TestFlight blocks where they are today (they still only appear when
  their existing conditions are true). Plain `Attitude` and `Compass` kinds exist for users who
  want them separately (single instrument cards).
- Unit tests (required): default validates unchanged; roundtrip JSON; clamp; corrupt JSON →
  default; remove Vehicle/Map rejected; import of a view without Vehicle gets one added;
  unknown kind skipped; remove_view keeps ≥1.

## 2. Fly page from the layout (`widgets/dashboard.rs` + `fly.rs`)
- `render_dashboard(ui, content_rect, view, ctx…)`: for each widget in order, compute the
  pixel rect from `NormRect` × content rect, and draw the widget inside it with a clip rect.
  Map draws without a card frame (it's the background card like today); others use
  `card_frame`/`float_card_frame` exactly as 048 does.
- Move each existing piece into its own function taking a `Rect` (vehicle card, flight values,
  system health, messages, video PiP/fullscreen swap, teknofest, test flight). **Do not change
  their insides**: same buttons, same `FlyToolAction`s, same confirm/slide dialogs, same
  context menu, same toasts. Only the placement source changes.
- Below 1100 px width the right-column widgets may shrink to their min size; everything must
  still fit 1024x600 with the default layout.
- Overlays that are not widgets stay as they are (alert bar, goto context menu, dialogs, toasts,
  mission chips).

## Rules
- AGENTS.md. No unwrap/expect outside tests. No fake data. Safety/command logic unchanged.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`, `cargo test -p lunar-app`.
  Write only inside the repo, relative paths. Edit existing files in place.
