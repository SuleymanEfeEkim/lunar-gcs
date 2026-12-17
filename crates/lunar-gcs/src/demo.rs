//! Demo automation, virtual-time timelines, cursor overlay, and background PNG frame writer.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;

use egui::{
    Color32, Context, Event, Id, LayerId, Modifiers, Order, PointerButton, Pos2, Rect, Shape,
    Stroke, Vec2, vec2,
};

use crate::theme::{self, ThemeColors};

const MISSING_TARGET_TIMEOUT_SECS: f64 = 3.0;
const PNG_CHANNEL_CAPACITY: usize = 8;

static DEMO_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Enables or disables per-frame demo target registration.
pub fn set_active(active: bool) {
    DEMO_ACTIVE.store(active, Ordering::Relaxed);
}

/// Returns `true` when a `--demo` script is active.
#[inline]
pub fn is_active() -> bool {
    DEMO_ACTIVE.load(Ordering::Relaxed)
}

fn targets_id() -> Id {
    Id::new("lunar_demo_targets_map")
}

fn preferred_widget_id() -> Id {
    Id::new("lunar_demo_preferred_widget")
}

/// Clears per-frame registered demo target rects at the start of `App::update`.
pub fn begin_frame(ctx: &Context) {
    if !is_active() {
        return;
    }
    ctx.data_mut(|d| {
        d.insert_temp::<HashMap<String, Rect>>(targets_id(), HashMap::new());
        d.remove_temp::<u32>(preferred_widget_id());
    });
}

/// Registers a UI element's screen rectangle under `key` for the current frame.
/// Cheap no-op when no demo script is active.
pub fn mark(ctx: &Context, key: &str, rect: Rect) {
    if !is_active() || !rect.is_positive() {
        return;
    }
    ctx.data_mut(|d| {
        let map = d.get_temp_mut_or_default::<HashMap<String, Rect>>(targets_id());
        map.insert(key.to_string(), rect);
    });
}

/// Marks the preferred widget ID (e.g. `FlightValues`) for the `widgets` demo script.
pub fn set_preferred_widget_id(ctx: &Context, widget_id: u32) {
    if !is_active() {
        return;
    }
    ctx.data_mut(|d| {
        d.insert_temp::<u32>(preferred_widget_id(), widget_id);
    });
}

fn snapshot_targets(ctx: &Context) -> (HashMap<String, Rect>, Option<u32>) {
    ctx.data(|d| {
        let map = d
            .get_temp::<HashMap<String, Rect>>(targets_id())
            .unwrap_or_default();
        let pref = d.get_temp::<u32>(preferred_widget_id());
        (map, pref)
    })
}

/// Built-in demo scripts selectable via `--demo NAME`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoScript {
    Widgets,
    Theme,
    Tour,
}

impl DemoScript {
    /// Parses a CLI `--demo` script name.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "widgets" => Some(Self::Widgets),
            "theme" => Some(Self::Theme),
            "tour" => Some(Self::Tour),
            _ => None,
        }
    }

    /// Default virtual-time recording duration in seconds for this script.
    pub const fn duration_secs(self) -> f64 {
        match self {
            Self::Widgets => 12.0,
            Self::Theme => 9.0,
            Self::Tour => 14.0,
        }
    }
}

/// Smooth cubic ease-in-out curve mapping `t` in `[0.0, 1.0]` to `[0.0, 1.0]`.
#[inline]
pub fn ease_in_out(t: f64) -> f64 {
    if !t.is_finite() {
        return if t.is_sign_positive() && t.is_infinite() {
            1.0
        } else {
            0.0
        };
    }
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Smoothly interpolates between `from` and `to` using [`ease_in_out`].
#[inline]
pub fn lerp_pos(from: Pos2, to: Pos2, t: f64) -> Pos2 {
    let e = ease_in_out(t) as f32;
    Pos2::new(from.x + (to.x - from.x) * e, from.y + (to.y - from.y) * e)
}

/// Descriptor for a single step in a demo timeline.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineStepDef {
    pub label: &'static str,
    pub duration_s: f64,
}

/// Result of querying a timeline at a given virtual time.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineSelection {
    pub index: usize,
    pub label: &'static str,
    pub local_t: f64,
    pub finished: bool,
}

/// Pure step selection: given `steps` and virtual time `t_s`, returns the active step index,
/// label, normalized local progress in `[0.0, 1.0]`, and whether the timeline has finished.
#[cfg(test)]
pub fn select_timeline_step(steps: &[TimelineStepDef], t_s: f64) -> TimelineSelection {
    if steps.is_empty() {
        return TimelineSelection {
            index: 0,
            label: "",
            local_t: 1.0,
            finished: true,
        };
    }
    let t = if t_s.is_finite() && t_s > 0.0 {
        t_s
    } else {
        0.0
    };
    let mut acc = 0.0_f64;
    for (idx, step) in steps.iter().enumerate() {
        let dur = step.duration_s.max(0.0);
        let end = acc + dur;
        if t < end || dur <= 0.0 && t <= end {
            let local_t = if dur > 0.0 {
                ((t - acc) / dur).clamp(0.0, 1.0)
            } else {
                1.0
            };
            return TimelineSelection {
                index: idx,
                label: step.label,
                local_t,
                finished: false,
            };
        }
        acc = end;
    }
    let last_idx = steps.len() - 1;
    TimelineSelection {
        index: last_idx,
        label: steps[last_idx].label,
        local_t: 1.0,
        finished: true,
    }
}

#[cfg(test)]
const WIDGETS_TIMELINE_DEFS: &[TimelineStepDef] = &[
    TimelineStepDef {
        label: "enter",
        duration_s: 0.4,
    },
    TimelineStepDef {
        label: "move_to_widget",
        duration_s: 0.9,
    },
    TimelineStepDef {
        label: "drag_widget",
        duration_s: 1.5,
    },
    TimelineStepDef {
        label: "pause_after_drag",
        duration_s: 0.7,
    },
    TimelineStepDef {
        label: "move_to_grip",
        duration_s: 0.7,
    },
    TimelineStepDef {
        label: "resize_widget",
        duration_s: 1.2,
    },
    TimelineStepDef {
        label: "pause_after_resize",
        duration_s: 0.8,
    },
    TimelineStepDef {
        label: "move_to_compass",
        duration_s: 0.9,
    },
    TimelineStepDef {
        label: "click_compass",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "pause_after_add",
        duration_s: 1.5,
    },
    TimelineStepDef {
        label: "move_to_done",
        duration_s: 0.8,
    },
    TimelineStepDef {
        label: "click_done",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "hold_final",
        duration_s: 1.8,
    },
];

#[cfg(test)]
const THEME_TIMELINE_DEFS: &[TimelineStepDef] = &[
    TimelineStepDef {
        label: "enter",
        duration_s: 0.4,
    },
    TimelineStepDef {
        label: "move_to_theme",
        duration_s: 1.4,
    },
    TimelineStepDef {
        label: "click_theme_1",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "wait_theme_1",
        duration_s: 2.5,
    },
    TimelineStepDef {
        label: "recheck_theme",
        duration_s: 0.25,
    },
    TimelineStepDef {
        label: "click_theme_2",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "wait_theme_2",
        duration_s: 2.5,
    },
    TimelineStepDef {
        label: "hold_final",
        duration_s: 1.69,
    },
];

#[cfg(test)]
const TOUR_TIMELINE_DEFS: &[TimelineStepDef] = &[
    TimelineStepDef {
        label: "hold_fly_start",
        duration_s: 0.8,
    },
    TimelineStepDef {
        label: "move_to_plan",
        duration_s: 0.45,
    },
    TimelineStepDef {
        label: "click_plan",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "hold_plan",
        duration_s: 1.7,
    },
    TimelineStepDef {
        label: "move_to_setup",
        duration_s: 0.4,
    },
    TimelineStepDef {
        label: "click_setup",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "hold_setup",
        duration_s: 1.7,
    },
    TimelineStepDef {
        label: "move_to_params",
        duration_s: 0.4,
    },
    TimelineStepDef {
        label: "click_params",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "hold_params",
        duration_s: 1.7,
    },
    TimelineStepDef {
        label: "move_to_analysis",
        duration_s: 0.4,
    },
    TimelineStepDef {
        label: "click_analysis",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "hold_analysis",
        duration_s: 1.7,
    },
    TimelineStepDef {
        label: "move_to_plugins",
        duration_s: 0.4,
    },
    TimelineStepDef {
        label: "click_plugins",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "hold_plugins",
        duration_s: 1.7,
    },
    TimelineStepDef {
        label: "move_to_fly",
        duration_s: 0.45,
    },
    TimelineStepDef {
        label: "click_fly",
        duration_s: 0.12,
    },
    TimelineStepDef {
        label: "hold_fly_end",
        duration_s: 1.5,
    },
];

/// Returns the static step definitions for `script`.
#[cfg(test)]
pub const fn script_timeline_defs(script: DemoScript) -> &'static [TimelineStepDef] {
    match script {
        DemoScript::Widgets => WIDGETS_TIMELINE_DEFS,
        DemoScript::Theme => THEME_TIMELINE_DEFS,
        DemoScript::Tour => TOUR_TIMELINE_DEFS,
    }
}

/// Pure segment action used for deterministic unit testing of pointer position & button state.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub enum PureSegmentAction {
    Hold(Pos2),
    Move { from: Pos2, to: Pos2 },
    Drag { from: Pos2, to: Pos2 },
    Click(Pos2),
}

/// Concrete pure timeline segment with duration and pointer action.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub struct PureSegment {
    pub label: &'static str,
    pub duration_s: f64,
    pub action: PureSegmentAction,
}

/// Evaluates concrete `segments` at virtual time `t_s`, returning
/// `(step_index, step_label, pointer_position, primary_button_down)`.
#[cfg(test)]
pub fn evaluate_pure_timeline(
    segments: &[PureSegment],
    t_s: f64,
) -> (usize, &'static str, Pos2, bool) {
    if segments.is_empty() {
        return (0, "", Pos2::ZERO, false);
    }
    let defs: Vec<TimelineStepDef> = segments
        .iter()
        .map(|s| TimelineStepDef {
            label: s.label,
            duration_s: s.duration_s,
        })
        .collect();
    let sel = select_timeline_step(&defs, t_s);
    let seg = &segments[sel.index];
    let (pos, down) = match seg.action {
        PureSegmentAction::Hold(p) => (p, false),
        PureSegmentAction::Move { from, to } => (lerp_pos(from, to, sel.local_t), false),
        PureSegmentAction::Drag { from, to } => (lerp_pos(from, to, sel.local_t), !sel.finished),
        PureSegmentAction::Click(p) => (p, !sel.finished && sel.local_t < 0.5),
    };
    (sel.index, sel.label, pos, down)
}

#[derive(Debug, Clone)]
enum TargetRef {
    Static(&'static str),
    PreferredWidget,
    ChosenGrip,
}

impl TargetRef {
    fn describe(&self, chosen_widget: Option<u32>) -> String {
        match self {
            Self::Static(k) => (*k).to_string(),
            Self::PreferredWidget => "editor.widget.<preferred>".to_string(),
            Self::ChosenGrip => match chosen_widget {
                Some(id) => format!("editor.grip.{id}"),
                None => "editor.grip.<none>".to_string(),
            },
        }
    }
}

#[derive(Debug, Clone)]
enum ScriptAction {
    Pause {
        duration_s: f64,
    },
    ClickTarget {
        target: TargetRef,
        move_s: f64,
        click_s: f64,
    },
    DragWidget {
        move_s: f64,
        drag_s: f64,
        delta: Vec2,
    },
    ResizeWidget {
        move_s: f64,
        drag_s: f64,
        grow_fraction: f32,
    },
}

#[derive(Debug, Clone)]
enum StepPhase {
    Init,
    Moving {
        from: Pos2,
        to: Pos2,
        started_at: f64,
        move_s: f64,
        widget_rect: Rect,
    },
    DoubleClickBringFront {
        pos: Pos2,
        widget_rect: Rect,
        sub_frame: u8,
    },
    Clicking {
        pos: Pos2,
        started_at: f64,
        click_s: f64,
        pressed_sent: bool,
    },
    Dragging {
        from: Pos2,
        to: Pos2,
        started_at: f64,
        drag_s: f64,
        pressed_sent: bool,
        settled_at_end: bool,
    },
}

/// Stateful virtual-time demo script driver pushing synthetic egui pointer events.
pub struct DemoRunner {
    script: DemoScript,
    steps: Vec<ScriptAction>,
    step_index: usize,
    step_start_s: Option<f64>,
    phase: StepPhase,
    waiting_since: Option<f64>,
    warned_missing: bool,
    chosen_widget_id: Option<u32>,
    cursor_pos: Option<Pos2>,
    primary_down: bool,
}

impl DemoRunner {
    /// Creates a new demo runner for `script`.
    pub fn new(script: DemoScript) -> Self {
        let steps = build_script_actions(script);
        Self {
            script,
            steps,
            step_index: 0,
            step_start_s: None,
            phase: StepPhase::Init,
            waiting_since: None,
            warned_missing: false,
            chosen_widget_id: None,
            cursor_pos: None,
            primary_down: false,
        }
    }

    /// Returns `true` once every step in the script has completed.
    pub fn is_finished(&self) -> bool {
        self.step_index >= self.steps.len()
    }

    fn advance_step(&mut self, t_s: f64) {
        self.step_index += 1;
        self.step_start_s = Some(t_s);
        self.phase = StepPhase::Init;
        self.waiting_since = None;
        self.warned_missing = false;
    }

    /// Advances the script to virtual time `t_s` and appends synthetic pointer events to `events`.
    pub fn step(&mut self, ctx: &Context, t_s: f64, screen_rect: Rect, events: &mut Vec<Event>) {
        let start_pos = self
            .cursor_pos
            .unwrap_or_else(|| entry_pos(self.script, screen_rect));
        if self.cursor_pos.is_none() {
            self.cursor_pos = Some(start_pos);
            self.step_start_s = Some(t_s);
            events.push(Event::PointerMoved(start_pos));
        }

        if self.step_index >= self.steps.len() {
            if self.primary_down {
                self.primary_down = false;
                events.push(Event::PointerButton {
                    pos: start_pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                });
            }
            return;
        }

        let action = self.steps[self.step_index].clone();
        let step_started = *self.step_start_s.get_or_insert(t_s);

        match action {
            ScriptAction::Pause { duration_s } => {
                if self.primary_down {
                    self.primary_down = false;
                    events.push(Event::PointerButton {
                        pos: start_pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    });
                }
                if (t_s - step_started).max(0.0) >= duration_s {
                    self.advance_step(t_s);
                }
            }
            ScriptAction::ClickTarget {
                target,
                move_s,
                click_s,
            } => {
                self.step_click_target(ctx, t_s, start_pos, events, &target, move_s, click_s);
            }
            ScriptAction::DragWidget {
                move_s,
                drag_s,
                delta,
            } => {
                self.step_drag_widget(
                    ctx,
                    t_s,
                    screen_rect,
                    start_pos,
                    events,
                    move_s,
                    drag_s,
                    delta,
                );
            }
            ScriptAction::ResizeWidget {
                move_s,
                drag_s,
                grow_fraction,
            } => {
                self.step_resize_widget(
                    ctx,
                    t_s,
                    screen_rect,
                    start_pos,
                    events,
                    move_s,
                    drag_s,
                    grow_fraction,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn step_click_target(
        &mut self,
        ctx: &Context,
        t_s: f64,
        current_pos: Pos2,
        events: &mut Vec<Event>,
        target: &TargetRef,
        move_s: f64,
        click_s: f64,
    ) {
        if matches!(self.phase, StepPhase::Init) {
            let Some((_, rect)) = self.resolve_target(ctx, target) else {
                self.handle_missing_target(t_s, target);
                return;
            };
            self.waiting_since = None;
            self.warned_missing = false;
            self.phase = StepPhase::Moving {
                from: current_pos,
                to: rect.center(),
                started_at: t_s,
                move_s,
                widget_rect: rect,
            };
        }

        if let StepPhase::Moving {
            from,
            to,
            started_at,
            move_s,
            ..
        } = self.phase
        {
            let progress = if move_s <= 0.0 {
                1.0
            } else {
                ((t_s - started_at) / move_s).clamp(0.0, 1.0)
            };
            let pos = lerp_pos(from, to, progress);
            self.cursor_pos = Some(pos);
            events.push(Event::PointerMoved(pos));
            if progress >= 1.0 {
                self.phase = StepPhase::Clicking {
                    pos: to,
                    started_at: t_s,
                    click_s,
                    pressed_sent: false,
                };
            }
            return;
        }

        if let StepPhase::Clicking {
            pos,
            started_at,
            click_s,
            pressed_sent,
        } = self.phase
        {
            if !pressed_sent {
                self.cursor_pos = Some(pos);
                self.primary_down = true;
                events.push(Event::PointerMoved(pos));
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                });
                self.phase = StepPhase::Clicking {
                    pos,
                    started_at: t_s,
                    click_s,
                    pressed_sent: true,
                };
            } else if (t_s - started_at).max(0.0) >= click_s {
                self.primary_down = false;
                events.push(Event::PointerMoved(pos));
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                });
                self.advance_step(t_s);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn step_drag_widget(
        &mut self,
        ctx: &Context,
        t_s: f64,
        screen_rect: Rect,
        current_pos: Pos2,
        events: &mut Vec<Event>,
        move_s: f64,
        drag_s: f64,
        delta: Vec2,
    ) {
        if matches!(self.phase, StepPhase::Init) {
            let Some((widget_id, rect)) = self.resolve_target(ctx, &TargetRef::PreferredWidget)
            else {
                self.handle_missing_target(t_s, &TargetRef::PreferredWidget);
                return;
            };
            self.chosen_widget_id = widget_id;
            self.waiting_since = None;
            self.warned_missing = false;
            self.phase = StepPhase::Moving {
                from: current_pos,
                to: rect.center(),
                started_at: t_s,
                move_s,
                widget_rect: rect,
            };
        }

        if let StepPhase::Moving {
            from,
            to,
            started_at,
            move_s,
            widget_rect,
        } = self.phase
        {
            let progress = if move_s <= 0.0 {
                1.0
            } else {
                ((t_s - started_at) / move_s).clamp(0.0, 1.0)
            };
            let pos = lerp_pos(from, to, progress);
            self.cursor_pos = Some(pos);
            events.push(Event::PointerMoved(pos));
            if progress >= 1.0 {
                self.phase = StepPhase::DoubleClickBringFront {
                    pos: to,
                    widget_rect,
                    sub_frame: 0,
                };
            }
            return;
        }

        if let StepPhase::DoubleClickBringFront {
            pos,
            widget_rect,
            sub_frame,
        } = self.phase
        {
            events.push(Event::PointerMoved(pos));
            match sub_frame {
                0 | 2 => {
                    self.primary_down = true;
                    events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    });
                    self.phase = StepPhase::DoubleClickBringFront {
                        pos,
                        widget_rect,
                        sub_frame: sub_frame + 1,
                    };
                }
                1 | 3 => {
                    self.primary_down = false;
                    events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    });
                    if sub_frame == 3 {
                        let end = clamp_pos_to_rect(pos + delta, screen_rect.shrink(16.0));
                        self.phase = StepPhase::Dragging {
                            from: pos,
                            to: end,
                            started_at: t_s,
                            drag_s,
                            pressed_sent: false,
                            settled_at_end: false,
                        };
                    } else {
                        self.phase = StepPhase::DoubleClickBringFront {
                            pos,
                            widget_rect,
                            sub_frame: sub_frame + 1,
                        };
                    }
                }
                _ => {}
            }
            return;
        }

        self.drive_drag_phase(t_s, events);
    }

    #[allow(clippy::too_many_arguments)]
    fn step_resize_widget(
        &mut self,
        ctx: &Context,
        t_s: f64,
        screen_rect: Rect,
        current_pos: Pos2,
        events: &mut Vec<Event>,
        move_s: f64,
        drag_s: f64,
        grow_fraction: f32,
    ) {
        if matches!(self.phase, StepPhase::Init) {
            let Some((_, grip_rect)) = self.resolve_target(ctx, &TargetRef::ChosenGrip) else {
                self.handle_missing_target(t_s, &TargetRef::ChosenGrip);
                return;
            };
            let widget_rect = self
                .chosen_widget_id
                .and_then(|id| {
                    let (map, _) = snapshot_targets(ctx);
                    map.get(&format!("editor.widget.{id}")).copied()
                })
                .unwrap_or(grip_rect);
            self.waiting_since = None;
            self.warned_missing = false;
            self.phase = StepPhase::Moving {
                from: current_pos,
                to: grip_rect.center(),
                started_at: t_s,
                move_s,
                widget_rect,
            };
        }

        if let StepPhase::Moving {
            from,
            to,
            started_at,
            move_s,
            widget_rect,
        } = self.phase
        {
            let progress = if move_s <= 0.0 {
                1.0
            } else {
                ((t_s - started_at) / move_s).clamp(0.0, 1.0)
            };
            let pos = lerp_pos(from, to, progress);
            self.cursor_pos = Some(pos);
            events.push(Event::PointerMoved(pos));
            if progress >= 1.0 {
                let dx = (widget_rect.width() * grow_fraction).max(24.0);
                let dy = (widget_rect.height() * grow_fraction).max(24.0);
                let end = clamp_pos_to_rect(to + vec2(dx, dy), screen_rect.shrink(10.0));
                self.phase = StepPhase::Dragging {
                    from: to,
                    to: end,
                    started_at: t_s,
                    drag_s,
                    pressed_sent: false,
                    settled_at_end: false,
                };
            }
            return;
        }

        self.drive_drag_phase(t_s, events);
    }

    fn drive_drag_phase(&mut self, t_s: f64, events: &mut Vec<Event>) {
        if let StepPhase::Dragging {
            from,
            to,
            started_at,
            drag_s,
            pressed_sent,
            settled_at_end,
        } = self.phase
        {
            if !pressed_sent {
                self.cursor_pos = Some(from);
                self.primary_down = true;
                events.push(Event::PointerMoved(from));
                events.push(Event::PointerButton {
                    pos: from,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                });
                self.phase = StepPhase::Dragging {
                    from,
                    to,
                    started_at: t_s,
                    drag_s,
                    pressed_sent: true,
                    settled_at_end: false,
                };
                return;
            }

            let progress = if drag_s <= 0.0 {
                1.0
            } else {
                ((t_s - started_at) / drag_s).clamp(0.0, 1.0)
            };
            let pos = lerp_pos(from, to, progress);
            self.cursor_pos = Some(pos);
            events.push(Event::PointerMoved(pos));

            if progress >= 1.0 {
                if !settled_at_end {
                    self.phase = StepPhase::Dragging {
                        from,
                        to,
                        started_at,
                        drag_s,
                        pressed_sent: true,
                        settled_at_end: true,
                    };
                } else {
                    self.primary_down = false;
                    events.push(Event::PointerButton {
                        pos: to,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    });
                    self.advance_step(t_s);
                }
            }
        }
    }

    fn resolve_target(&self, ctx: &Context, target: &TargetRef) -> Option<(Option<u32>, Rect)> {
        let (map, pref_id) = snapshot_targets(ctx);
        match target {
            TargetRef::Static(key) => map.get(*key).copied().map(|r| (None, r)),
            TargetRef::ChosenGrip => {
                let id = self.chosen_widget_id?;
                map.get(&format!("editor.grip.{id}"))
                    .copied()
                    .map(|r| (Some(id), r))
            }
            TargetRef::PreferredWidget => {
                if let Some(id) = pref_id
                    && let Some(&rect) = map.get(&format!("editor.widget.{id}"))
                    && map.contains_key(&format!("editor.grip.{id}"))
                {
                    return Some((Some(id), rect));
                }
                let mut candidates: Vec<(u32, Rect)> = map
                    .iter()
                    .filter_map(|(k, &rect)| {
                        let id_str = k.strip_prefix("editor.widget.")?;
                        let id: u32 = id_str.parse().ok()?;
                        if map.contains_key(&format!("editor.grip.{id}")) {
                            Some((id, rect))
                        } else {
                            None
                        }
                    })
                    .collect();
                candidates.sort_by_key(|(id, _)| *id);
                candidates
                    .into_iter()
                    .next()
                    .map(|(id, rect)| (Some(id), rect))
            }
        }
    }

    fn handle_missing_target(&mut self, t_s: f64, target: &TargetRef) {
        let started = *self.waiting_since.get_or_insert(t_s);
        if !self.warned_missing {
            tracing::warn!(
                target = %target.describe(self.chosen_widget_id),
                "Demo target missing, waiting"
            );
            self.warned_missing = true;
        }
        if (t_s - started) >= MISSING_TARGET_TIMEOUT_SECS {
            tracing::warn!(
                target = %target.describe(self.chosen_widget_id),
                "Demo target missing for 3 s, skipping step"
            );
            self.advance_step(t_s);
        }
    }

    /// Draws the synthetic cursor arrow overlay (~22 px white arrow with dark outline)
    /// on the top layer at the current pointer position.
    pub fn draw_cursor_overlay(&self, ctx: &Context, colors: &ThemeColors) {
        let Some(pos) = self.cursor_pos else {
            return;
        };
        let painter = ctx.layer_painter(LayerId::new(
            Order::Tooltip,
            Id::new("lunar_demo_cursor_overlay"),
        ));

        if self.primary_down {
            painter.circle_stroke(
                pos,
                11.0,
                Stroke::new(2.0_f32, colors.accent.gamma_multiply(0.75)),
            );
        }

        // Classic ~22 px arrow with tip at `pos`, decomposed into convex polygons so
        // the concave tail notch renders cleanly without triangulation artifacts.
        let p0 = pos;
        let p1 = pos + vec2(0.0, 20.5);
        let p2 = pos + vec2(5.0, 15.8);
        let p3 = pos + vec2(9.0, 22.5);
        let p4 = pos + vec2(11.6, 21.2);
        let p5 = pos + vec2(7.6, 14.4);
        let p6 = pos + vec2(14.2, 14.4);

        let fill = theme::DARK_COLORS.fg_on_solid;
        let outline = theme::DARK_COLORS.bg;
        let shadow = Color32::from_rgba_unmultiplied(outline.r(), outline.g(), outline.b(), 80);

        let shadow_offset = vec2(1.2, 1.8);
        for tri in [
            [p0, p1, p2],
            [p0, p2, p5],
            [p0, p5, p6],
            [p2, p3, p4],
            [p2, p4, p5],
        ] {
            let shifted = tri.map(|p| p + shadow_offset);
            painter.add(Shape::convex_polygon(
                shifted.to_vec(),
                shadow,
                Stroke::NONE,
            ));
        }
        for tri in [
            [p0, p1, p2],
            [p0, p2, p5],
            [p0, p5, p6],
            [p2, p3, p4],
            [p2, p4, p5],
        ] {
            painter.add(Shape::convex_polygon(tri.to_vec(), fill, Stroke::NONE));
        }
        painter.add(Shape::closed_line(
            vec![p0, p1, p2, p3, p4, p5, p6],
            Stroke::new(1.5_f32, outline),
        ));
    }
}

fn entry_pos(script: DemoScript, screen_rect: Rect) -> Pos2 {
    match script {
        DemoScript::Widgets => Pos2::new(screen_rect.center().x, screen_rect.max.y - 28.0),
        DemoScript::Theme | DemoScript::Tour => screen_rect.center(),
    }
}

fn clamp_pos_to_rect(pos: Pos2, bounds: Rect) -> Pos2 {
    if !bounds.is_positive() {
        return pos;
    }
    Pos2::new(
        pos.x.clamp(bounds.min.x, bounds.max.x),
        pos.y.clamp(bounds.min.y, bounds.max.y),
    )
}

fn build_script_actions(script: DemoScript) -> Vec<ScriptAction> {
    match script {
        DemoScript::Widgets => vec![
            ScriptAction::Pause { duration_s: 0.4 },
            ScriptAction::DragWidget {
                move_s: 0.9,
                drag_s: 1.5,
                delta: vec2(-200.0, 120.0),
            },
            ScriptAction::Pause { duration_s: 0.7 },
            ScriptAction::ResizeWidget {
                move_s: 0.7,
                drag_s: 1.2,
                grow_fraction: 0.25,
            },
            ScriptAction::Pause { duration_s: 0.8 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("editor.add.compass"),
                move_s: 0.9,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 1.5 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("editor.done"),
                move_s: 0.8,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 1.8 },
        ],
        DemoScript::Theme => vec![
            ScriptAction::Pause { duration_s: 0.4 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("topbar.theme"),
                move_s: 1.4,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 2.5 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("topbar.theme"),
                move_s: 0.25,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 2.5 },
            ScriptAction::Pause { duration_s: 1.7 },
        ],
        DemoScript::Tour => vec![
            ScriptAction::Pause { duration_s: 0.8 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("nav.plan"),
                move_s: 0.45,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 1.7 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("nav.setup"),
                move_s: 0.4,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 1.7 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("nav.params"),
                move_s: 0.4,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 1.7 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("nav.analysis"),
                move_s: 0.4,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 1.7 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("nav.plugins"),
                move_s: 0.4,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 1.7 },
            ScriptAction::ClickTarget {
                target: TargetRef::Static("nav.fly"),
                move_s: 0.45,
                click_s: 0.12,
            },
            ScriptAction::Pause { duration_s: 1.5 },
        ],
    }
}

struct FrameJob {
    path: PathBuf,
    image: Arc<egui::ColorImage>,
}

/// Bounded background PNG encoder writing `DIR/frame_00001.png`, `frame_00002.png`, ...
pub struct FrameWriter {
    dir: PathBuf,
    tx: Option<mpsc::SyncSender<FrameJob>>,
    handle: Option<JoinHandle<()>>,
}

impl FrameWriter {
    /// Creates `dir` if needed and spawns the background PNG encoding thread.
    pub fn new(dir: PathBuf) -> Self {
        if let Err(err) = std::fs::create_dir_all(&dir) {
            tracing::error!(%err, dir = %dir.display(), "Failed to create record output directory");
        }
        let (tx, rx) = mpsc::sync_channel::<FrameJob>(PNG_CHANNEL_CAPACITY);
        let handle = match std::thread::Builder::new()
            .name("lunar-record-png".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    write_png_frame(&job.path, &job.image);
                }
            }) {
            Ok(h) => Some(h),
            Err(err) => {
                tracing::error!(%err, "Failed to spawn PNG frame writer thread");
                None
            }
        };
        Self {
            dir,
            tx: Some(tx),
            handle,
        }
    }

    /// Queues `image` as 1-based 5-digit `frame_NNNNN.png` in the output directory.
    pub fn send_frame(&self, frame_number: u64, image: Arc<egui::ColorImage>) {
        let Some(tx) = &self.tx else {
            return;
        };
        let path = self.dir.join(format!("frame_{frame_number:05}.png"));
        if let Err(err) = tx.send(FrameJob { path, image }) {
            tracing::error!(%err, frame_number, "Failed to queue recorded frame for encoding");
        }
    }

    /// Closes the channel and waits for all queued PNG frames to finish writing.
    pub fn finish(&mut self) {
        self.tx.take();
        if let Some(handle) = self.handle.take()
            && let Err(err) = handle.join()
        {
            tracing::error!(?err, "PNG frame writer thread panicked");
        }
    }
}

impl Drop for FrameWriter {
    fn drop(&mut self) {
        self.finish();
    }
}

fn write_png_frame(path: &PathBuf, image: &egui::ColorImage) {
    let width = u32::try_from(image.size[0]).unwrap_or(0);
    let height = u32::try_from(image.size[1]).unwrap_or(0);
    if width == 0 || height == 0 {
        tracing::error!(
            width,
            height,
            path = %path.display(),
            "Recorded screenshot has invalid dimensions"
        );
        return;
    }

    let mut raw_pixels = Vec::with_capacity(image.pixels.len() * 4);
    for color in &image.pixels {
        raw_pixels.extend_from_slice(&color.to_array());
    }

    let Some(img_buf) = image::RgbaImage::from_raw(width, height, raw_pixels) else {
        tracing::error!(
            path = %path.display(),
            "Failed to build RGBA buffer for recorded frame"
        );
        return;
    };

    if let Err(err) = img_buf.save_with_format(path, image::ImageFormat::Png) {
        tracing::error!(%err, path = %path.display(), "Failed to save recorded frame PNG");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_demo_script_from_name_and_durations() {
        assert_eq!(DemoScript::from_name("widgets"), Some(DemoScript::Widgets));
        assert_eq!(DemoScript::from_name("THEME"), Some(DemoScript::Theme));
        assert_eq!(DemoScript::from_name(" tour "), Some(DemoScript::Tour));
        assert_eq!(DemoScript::from_name("unknown"), None);

        assert!((DemoScript::Widgets.duration_secs() - 12.0).abs() < 1e-9);
        assert!((DemoScript::Theme.duration_secs() - 9.0).abs() < 1e-9);
        assert!((DemoScript::Tour.duration_secs() - 14.0).abs() < 1e-9);
    }

    #[test]
    fn test_ease_in_out_and_lerp_pos() {
        assert_eq!(ease_in_out(-1.0), 0.0);
        assert_eq!(ease_in_out(0.0), 0.0);
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-9);
        assert_eq!(ease_in_out(1.0), 1.0);
        assert_eq!(ease_in_out(2.0), 1.0);
        assert_eq!(ease_in_out(f64::NAN), 0.0);
        assert_eq!(ease_in_out(f64::INFINITY), 1.0);
        assert!(ease_in_out(0.25) < 0.25);
        assert!(ease_in_out(0.75) > 0.75);

        let a = Pos2::new(100.0, 200.0);
        let b = Pos2::new(300.0, 100.0);
        assert_eq!(lerp_pos(a, b, 0.0), a);
        assert_eq!(lerp_pos(a, b, 1.0), b);
        let mid = lerp_pos(a, b, 0.5);
        assert!((mid.x - 200.0).abs() < 1e-4);
        assert!((mid.y - 150.0).abs() < 1e-4);
    }

    #[test]
    fn test_select_timeline_step_pure() {
        let defs = script_timeline_defs(DemoScript::Theme);
        let s0 = select_timeline_step(defs, 0.0);
        assert_eq!(s0.index, 0);
        assert_eq!(s0.label, "enter");
        assert!((s0.local_t - 0.0).abs() < 1e-9);
        assert!(!s0.finished);

        let s1 = select_timeline_step(defs, 1.1);
        assert_eq!(s1.index, 1);
        assert_eq!(s1.label, "move_to_theme");
        assert!((s1.local_t - 0.5).abs() < 1e-9);
        assert!(!s1.finished);

        let s_end = select_timeline_step(defs, 20.0);
        assert_eq!(s_end.index, defs.len() - 1);
        assert_eq!(s_end.label, "hold_final");
        assert_eq!(s_end.local_t, 1.0);
        assert!(s_end.finished);
    }

    #[test]
    fn test_evaluate_pure_timeline_pointer_and_button() {
        let segments = vec![
            PureSegment {
                label: "move",
                duration_s: 1.0,
                action: PureSegmentAction::Move {
                    from: Pos2::new(0.0, 0.0),
                    to: Pos2::new(100.0, 0.0),
                },
            },
            PureSegment {
                label: "drag",
                duration_s: 2.0,
                action: PureSegmentAction::Drag {
                    from: Pos2::new(100.0, 0.0),
                    to: Pos2::new(100.0, 200.0),
                },
            },
            PureSegment {
                label: "click",
                duration_s: 0.2,
                action: PureSegmentAction::Click(Pos2::new(100.0, 200.0)),
            },
            PureSegment {
                label: "hold",
                duration_s: 1.0,
                action: PureSegmentAction::Hold(Pos2::new(100.0, 200.0)),
            },
        ];

        let (idx, label, pos, down) = evaluate_pure_timeline(&segments, 0.5);
        assert_eq!(idx, 0);
        assert_eq!(label, "move");
        assert!((pos.x - 50.0).abs() < 1e-4);
        assert!(!down);

        let (idx, label, pos, down) = evaluate_pure_timeline(&segments, 2.0);
        assert_eq!(idx, 1);
        assert_eq!(label, "drag");
        assert!((pos.y - 100.0).abs() < 1e-4);
        assert!(down);

        let (idx, label, pos, down) = evaluate_pure_timeline(&segments, 3.05);
        assert_eq!(idx, 2);
        assert_eq!(label, "click");
        assert_eq!(pos, Pos2::new(100.0, 200.0));
        assert!(down);

        let (idx, label, pos, down) = evaluate_pure_timeline(&segments, 3.15);
        assert_eq!(idx, 2);
        assert_eq!(label, "click");
        assert_eq!(pos, Pos2::new(100.0, 200.0));
        assert!(!down);

        let (idx, label, pos, down) = evaluate_pure_timeline(&segments, 3.5);
        assert_eq!(idx, 3);
        assert_eq!(label, "hold");
        assert_eq!(pos, Pos2::new(100.0, 200.0));
        assert!(!down);
    }
}
