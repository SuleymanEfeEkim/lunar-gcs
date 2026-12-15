//! Slide to confirm custom widget (DESIGN.md §8).
//!
//! Drag the handle to ≥ 95% of the track to confirm; releasing early resets.
//! Keyboard: when focused, holding Enter or Space for 1.5 seconds confirms.

use egui::{Align2, CornerRadius, FontId, Key, Pos2, Rect, Sense, Stroke, Ui, vec2};

use crate::theme::{self, ThemeColors};

const HANDLE_SIZE: f32 = 44.0;
const CONFIRM_THRESHOLD: f32 = 0.95;
const KEY_HOLD_DURATION_S: f64 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SlideTone {
    #[default]
    Info,
    Danger,
}

#[derive(Debug, Clone, Default)]
pub struct SlideState {
    pub progress: f32,
    pub is_dragging: bool,
    pub hold_start: Option<f64>,
    pub confirmed: bool,
}

impl SlideState {
    pub fn reset(&mut self) {
        self.progress = 0.0;
        self.is_dragging = false;
        self.hold_start = None;
        self.confirmed = false;
    }
}

pub fn render_slide_to_confirm(
    ui: &mut Ui,
    state: &mut SlideState,
    label: &str,
    disabled: bool,
    tone: SlideTone,
    colors: &ThemeColors,
) -> bool {
    let desired_width = ui.available_width().max(240.0);
    let (rect, response) = ui.allocate_exact_size(
        vec2(desired_width, HANDLE_SIZE),
        if disabled {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        },
    );

    let mut just_confirmed = false;

    if !disabled {
        let current_time = ui.input(|i| i.time);
        let max_slide = (rect.width() - HANDLE_SIZE).max(1.0);

        // 1. Mouse / Touch Dragging
        if response.drag_started() {
            state.is_dragging = true;
        }

        if state.is_dragging
            && response.dragged()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let offset = (pos.x - rect.min.x - HANDLE_SIZE / 2.0).clamp(0.0, max_slide);
            state.progress = (offset / max_slide).clamp(0.0, 1.0);
            if state.progress >= CONFIRM_THRESHOLD && !state.confirmed {
                state.confirmed = true;
                state.progress = 1.0;
                just_confirmed = true;
            }
        }

        if response.drag_stopped() {
            state.is_dragging = false;
            if !state.confirmed {
                state.progress = 0.0;
            }
        }

        // 2. Keyboard Hold (Enter or Space) when focused
        let enter_held = ui.input(|i| i.key_down(Key::Enter) || i.key_down(Key::Space));
        if response.has_focus() && enter_held {
            match state.hold_start {
                None => {
                    state.hold_start = Some(current_time);
                }
                Some(start) => {
                    let elapsed = current_time - start;
                    let p = (elapsed / KEY_HOLD_DURATION_S).clamp(0.0, 1.0) as f32;
                    state.progress = p;
                    if p >= 1.0 && !state.confirmed {
                        state.confirmed = true;
                        just_confirmed = true;
                    }
                }
            }
            ui.ctx().request_repaint();
        } else if !state.is_dragging {
            state.hold_start = None;
            if !state.confirmed {
                state.progress = 0.0;
            }
        }
    } else {
        state.progress = 0.0;
        state.is_dragging = false;
        state.hold_start = None;
    }

    // 3. Render track background
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), colors.surface2);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(
            if response.has_focus() && !disabled {
                2.0_f32
            } else {
                1.0_f32
            },
            if response.has_focus() && !disabled {
                colors.accent
            } else {
                colors.border
            },
        ),
        egui::StrokeKind::Outside,
    );

    // 4. Render filled progress bar
    let fill_color = match tone {
        SlideTone::Info => colors.accent,
        SlideTone::Danger => colors.danger_solid,
    };

    let filled_width = (HANDLE_SIZE + state.progress * (rect.width() - HANDLE_SIZE)).max(0.0);
    let fill_rect = Rect::from_min_size(rect.min, vec2(filled_width, HANDLE_SIZE));
    painter.rect_filled(fill_rect, CornerRadius::same(6), fill_color);

    // 5. Render label text centered
    let text_color = if state.progress > 0.45 {
        match tone {
            SlideTone::Info => colors.accent_fg,
            SlideTone::Danger => colors.fg_on_solid,
        }
    } else if disabled {
        colors.fg_muted
    } else {
        colors.fg
    };

    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::font_body_semibold(),
        text_color,
    );

    // 6. Render sliding handle
    let handle_x = rect.min.x + state.progress * (rect.width() - HANDLE_SIZE);
    let handle_rect = Rect::from_min_size(
        Pos2::new(handle_x, rect.min.y),
        vec2(HANDLE_SIZE, HANDLE_SIZE),
    );

    let handle_fill = if disabled {
        colors.surface2
    } else {
        colors.surface
    };
    painter.rect_filled(handle_rect, CornerRadius::same(6), handle_fill);
    painter.rect_stroke(
        handle_rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, colors.border),
        egui::StrokeKind::Outside,
    );

    // Handle chevron icon
    let icon_color = if disabled {
        colors.fg_muted
    } else {
        match tone {
            SlideTone::Info => colors.accent,
            SlideTone::Danger => colors.danger_solid,
        }
    };
    painter.text(
        handle_rect.center(),
        Align2::CENTER_CENTER,
        crate::icons::CARET_RIGHT,
        FontId::new(20.0, egui::FontFamily::Proportional),
        icon_color,
    );

    just_confirmed
}
