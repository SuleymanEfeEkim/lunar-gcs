//! Right-side messages and security alerts drawer with filtering, search, freeze, copy, and save.

use std::collections::VecDeque;
use std::time::{Instant, SystemTime};

use egui::{
    Area, Color32, CornerRadius, FontId, Frame, Id, Key, Layout, Margin, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, Ui, vec2,
};
use lunar_app::alerts::{AlertSeverity, SecurityAlertItem};
use lunar_app::session::{EventItem, EventSeverity, EventSource, Session, SessionSnapshot};

use crate::i18n::{self, Key as I18nKey};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, BadgeTone, non_neg};

const DRAWER_WIDTH: f32 = 420.0;
const DRAWER_ANIM_SECS: f32 = 0.160;

/// Filter for event log categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EventFilter {
    #[default]
    All,
    Crit,
    Warn,
    Info,
    Gcs,
}

/// State for the Messages & Alerts drawer.
#[derive(Debug, Default)]
pub struct MessagesWindowState {
    pub filter: EventFilter,
    pub search_query: String,
    pub frozen_events: Option<VecDeque<EventItem>>,
    pub copied_feedback: Option<Instant>,
    pub status_message: Option<(String, Instant)>,
    was_open: bool,
    open_anim_start: Option<Instant>,
}

impl MessagesWindowState {
    pub fn is_frozen(&self) -> bool {
        self.frozen_events.is_some()
    }
}

pub fn render_messages_window(
    ctx: &egui::Context,
    session: &Session,
    snapshot: &SessionSnapshot,
    state: &mut MessagesWindowState,
    open: &mut bool,
    colors: &ThemeColors,
) {
    if !*open {
        if state.was_open {
            state.was_open = false;
            state.open_anim_start = None;
            shared::set_drawer_open(ctx, false);
        }
        return;
    }

    if !state.was_open {
        state.was_open = true;
        state.open_anim_start = Some(Instant::now());
    }

    if !shared::is_modal_open(ctx) && ctx.input(|i| i.key_pressed(Key::Escape)) {
        *open = false;
        state.was_open = false;
        state.open_anim_start = None;
        shared::set_drawer_open(ctx, false);
        return;
    }

    shared::set_drawer_open(ctx, true);

    let anim_t = match state.open_anim_start {
        Some(start) => (start.elapsed().as_secs_f32() / DRAWER_ANIM_SECS).clamp(0.0, 1.0),
        None => 1.0,
    };
    if anim_t < 1.0 {
        ctx.request_repaint();
    }
    let eased = 1.0 - (1.0 - anim_t).powi(3);

    let screen_rect = ctx.content_rect();
    let fallback_top = (screen_rect.min.y + 120.0).min(screen_rect.max.y - 160.0);
    let top_y = shared::header_bottom(ctx).unwrap_or(fallback_top).clamp(
        screen_rect.min.y,
        (screen_rect.max.y - 160.0).max(screen_rect.min.y),
    );

    let drawer_w = DRAWER_WIDTH.min(non_neg(screen_rect.width() - 16.0).max(280.0));
    let drawer_h = non_neg(screen_rect.max.y - top_y);
    let drawer_x = screen_rect.max.x - drawer_w * eased;
    let drawer_pos = Pos2::new(drawer_x, top_y);
    let drawer_rect = Rect::from_min_size(drawer_pos, vec2(drawer_w, drawer_h));
    let clip_rect = Rect::from_min_max(Pos2::new(screen_rect.min.x, top_y), screen_rect.max);

    let shadow_alpha = if colors.bg.r() < 128 { 44 } else { 20 };
    let mut close_requested = false;

    Area::new(Id::new("messages_drawer_area"))
        .order(Order::Foreground)
        .fixed_pos(drawer_pos)
        .show(ctx, |ui| {
            ui.set_clip_rect(clip_rect);
            // Absorb pointer events over the drawer so map overlays/cards behind never get hover tooltips.
            ui.interact(
                drawer_rect,
                Id::new("messages_drawer_shield"),
                Sense::click(),
            );

            let inner_w = non_neg(drawer_w - 32.0);
            let inner_h = non_neg(drawer_h - 32.0);

            Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius {
                    nw: 12,
                    sw: 12,
                    ne: 0,
                    se: 0,
                })
                .inner_margin(Margin::same(16))
                .shadow(egui::Shadow {
                    offset: [-4, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(shadow_alpha),
                })
                .show(ui, |ui| {
                    ui.set_min_size(vec2(inner_w, inner_h));
                    ui.set_max_size(vec2(inner_w, inner_h));
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                    // Header: 16 semibold title left, 28x28 close X ghost right (no collapse triangle)
                    ui.horizontal(|ui| {
                        ui.set_width(inner_w);
                        ui.label(
                            RichText::new(i18n::t(I18nKey::MessagesAndAlerts))
                                .font(FontId::new(16.0, theme::semibold()))
                                .color(colors.fg),
                        );
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if shared::ghost_close_button(ui, colors).clicked() {
                                close_requested = true;
                            }
                        });
                    });

                    ui.add_space(12.0);
                    render_messages_content(ui, session, snapshot, state, colors);
                });
        });

    if close_requested {
        *open = false;
        state.was_open = false;
        state.open_anim_start = None;
        shared::set_drawer_open(ctx, false);
    }
}

fn render_messages_content(
    ui: &mut Ui,
    session: &Session,
    snapshot: &SessionSnapshot,
    state: &mut MessagesWindowState,
    colors: &ThemeColors,
) {
    let avail_w = non_neg(ui.available_width());

    // 1. Security Alerts Section (top)
    let undismissed_alerts: Vec<&SecurityAlertItem> =
        snapshot.alerts.iter().filter(|a| !a.dismissed).collect();

    if !undismissed_alerts.is_empty() {
        ui.horizontal(|ui| {
            ui.set_width(avail_w);
            ui.label(
                RichText::new(i18n::messages_alerts_header(undismissed_alerts.len()))
                    .font(theme::font_body_semibold())
                    .color(colors.danger),
            );

            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if shared::secondary_button(ui, colors, i18n::t(I18nKey::MessagesClearAll))
                    .clicked()
                {
                    session.clear_alerts();
                }
            });
        });

        ui.add_space(6.0);

        // Grows with the window so several alerts stay readable; never below the old 132 px.
        let alerts_max_h = (ui.available_height() * 0.45).max(132.0);
        ScrollArea::vertical()
            .id_salt("security_alerts_scroll")
            .max_height(alerts_max_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(avail_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                for alert in &undismissed_alerts {
                    render_alert_row(ui, alert, session, colors);
                }
            });

        ui.add_space(10.0);
        draw_divider(ui, avail_w, colors);
        ui.add_space(10.0);
    }

    // 2. Events Log Toolbar
    render_log_toolbar(ui, snapshot, state, colors);

    ui.add_space(8.0);
    draw_divider(ui, avail_w, colors);

    // 3. Events List (bottom)
    let query = state.search_query.trim().to_lowercase();
    let events_iter = match &state.frozen_events {
        Some(frozen) => frozen.iter(),
        None => snapshot.events.iter(),
    };
    let has_any_events = match &state.frozen_events {
        Some(frozen) => !frozen.is_empty(),
        None => !snapshot.events.is_empty(),
    };

    let filtered_events: Vec<&EventItem> = events_iter
        .rev() // Newest first
        .filter(|e| matches_filter(e, state.filter))
        .filter(|e| query.is_empty() || e.text.to_lowercase().contains(&query))
        .collect();

    if filtered_events.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(30.0);
            let msg = if !has_any_events {
                i18n::t(I18nKey::MessagesEmpty)
            } else {
                i18n::t(I18nKey::MessagesEmptyFiltered)
            };
            ui.label(
                RichText::new(msg)
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        });
        return;
    }

    ScrollArea::vertical()
        .id_salt("events_log_scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(false)
        .show(ui, |ui| {
            let list_w = non_neg(ui.available_width());
            ui.set_width(list_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for (idx, event) in filtered_events.iter().enumerate() {
                if idx > 0 {
                    draw_divider(ui, list_w, colors);
                }
                render_event_row(ui, list_w, event, colors);
            }
        });
}

fn draw_divider(ui: &mut Ui, width: f32, colors: &ThemeColors) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, colors.border);
    }
}

fn render_alert_row(
    ui: &mut Ui,
    alert: &SecurityAlertItem,
    session: &Session,
    colors: &ThemeColors,
) {
    let (bar_color, title_color, bg_color) = match alert.severity {
        AlertSeverity::Danger => (colors.danger, colors.danger, colors.danger_bg),
        AlertSeverity::Warn => (colors.warn, colors.warn, colors.warn_bg),
        AlertSeverity::Info => (colors.info, colors.info, colors.info_bg),
    };

    let time_str = format_system_time(alert.last_at);

    Frame::NONE
        .fill(bg_color)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(10, 8))
        .stroke(Stroke::NONE)
        .show(ui, |ui| {
            let row_w = non_neg(ui.available_width());
            ui.set_width(row_w);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                // Indicator strip on the left (3 px)
                let (rect, _) = ui.allocate_exact_size(vec2(3.0, 22.0), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(2), bar_color);

                let text_w = non_neg(row_w - 46.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, 0.0),
                    Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                            ui.label(
                                RichText::new(&time_str)
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg_muted),
                            );
                            ui.label(
                                RichText::new(&alert.title)
                                    .font(theme::font_body_semibold())
                                    .color(title_color),
                            );
                            if alert.count > 1 {
                                Frame::NONE
                                    .fill(colors.border)
                                    .corner_radius(CornerRadius::same(255))
                                    .inner_margin(Margin::symmetric(6, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("×{}", alert.count))
                                                .font(FontId::new(11.5, theme::mono()))
                                                .color(colors.fg_muted),
                                        );
                                    });
                            }
                        });
                        if !alert.hint.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&alert.hint)
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                )
                                .wrap(),
                            );
                        }
                    },
                );

                // Dismiss button on right
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let close_btn = egui::Button::new(
                        RichText::new(icons::CLOSE)
                            .size(13.0)
                            .color(colors.fg_muted),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6))
                    .min_size(vec2(24.0, 24.0));
                    if ui
                        .add(close_btn)
                        .on_hover_text(i18n::t(I18nKey::MessagesDismissAlert))
                        .clicked()
                    {
                        session.dismiss_alert(alert.id);
                    }
                });
            });
        });
}

fn ghost_toolbar_button(
    ui: &mut Ui,
    colors: &ThemeColors,
    icon: &str,
    label: &str,
    active_tone: Option<BadgeTone>,
) -> egui::Response {
    let (fg, bg) = match active_tone {
        Some(tone) => tone.colors(colors),
        None => (colors.fg_muted, Color32::TRANSPARENT),
    };
    let font = if active_tone.is_some() {
        theme::font_body_semibold()
    } else {
        theme::font_body()
    };
    let text = format!("{icon}  {label}");
    let galley = ui.painter().layout_no_wrap(text.clone(), font, fg);
    let size = vec2(galley.size().x + 16.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let draw_bg = if active_tone.is_some() {
            bg
        } else if hovered {
            colors.surface2
        } else {
            Color32::TRANSPARENT
        };
        let draw_fg = if active_tone.is_some() {
            fg
        } else if hovered {
            colors.fg
        } else {
            colors.fg_muted
        };

        if draw_bg != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), draw_bg);
        }

        let draw_galley = ui.painter().layout_no_wrap(
            text,
            if active_tone.is_some() {
                theme::font_body_semibold()
            } else {
                theme::font_body()
            },
            draw_fg,
        );
        let pos = Pos2::new(
            rect.center().x - draw_galley.size().x * 0.5,
            rect.center().y - draw_galley.size().y * 0.5,
        );
        ui.painter().galley(pos, draw_galley, draw_fg);
    }

    response
}

fn render_log_toolbar(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    state: &mut MessagesWindowState,
    colors: &ThemeColors,
) {
    let avail_w = non_neg(ui.available_width());
    ui.vertical(|ui| {
        ui.set_width(avail_w);
        ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

        // 1. Segmented filter tabs
        let filters = [
            (EventFilter::All, i18n::t(I18nKey::MessagesFilterAll)),
            (EventFilter::Crit, i18n::t(I18nKey::MessagesFilterCrit)),
            (EventFilter::Warn, i18n::t(I18nKey::MessagesFilterWarn)),
            (EventFilter::Info, i18n::t(I18nKey::MessagesFilterInfo)),
            (EventFilter::Gcs, "GCS"),
        ];
        shared::tab_bar(ui, colors, &mut state.filter, &filters);

        // 2. Full-width search input
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 0))
            .show(ui, |ui| {
                ui.set_width(non_neg(avail_w - 20.0));
                ui.set_height(32.0);
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    ui.label(
                        RichText::new(icons::SEARCH)
                            .size(14.0)
                            .color(colors.fg_muted),
                    );
                    let edit_w = non_neg(avail_w - 46.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut state.search_query)
                            .frame(false)
                            .hint_text(
                                RichText::new(i18n::t(I18nKey::MessagesSearchHint))
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            )
                            .desired_width(edit_w)
                            .vertical_align(egui::Align::Center),
                    );
                });
            });

        // 3. Overflow action row on ONE line: Freeze, Copy, Save as ghost icon+text buttons
        ui.horizontal(|ui| {
            ui.set_width(avail_w);
            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);

            let is_frozen = state.is_frozen();
            let (freeze_icon, freeze_label, freeze_tone) = if is_frozen {
                (
                    icons::PLAY,
                    i18n::t(I18nKey::MessagesResume),
                    Some(BadgeTone::Warn),
                )
            } else {
                (icons::PAUSE, i18n::t(I18nKey::MessagesFreeze), None)
            };

            if ghost_toolbar_button(ui, colors, freeze_icon, freeze_label, freeze_tone)
                .on_hover_text(if is_frozen {
                    i18n::t(I18nKey::MessagesResumeTooltip)
                } else {
                    i18n::t(I18nKey::MessagesFreezeTooltip)
                })
                .clicked()
            {
                if is_frozen {
                    state.frozen_events = None;
                } else {
                    state.frozen_events = Some(snapshot.events.clone());
                }
            }

            let copied_recent = state
                .copied_feedback
                .map(|t| t.elapsed().as_millis() < 1500)
                .unwrap_or(false);
            let (copy_icon, copy_label, copy_tone) = if copied_recent {
                (
                    icons::CHECK,
                    i18n::t(I18nKey::MessagesCopied),
                    Some(BadgeTone::Ok),
                )
            } else {
                (icons::COPY, i18n::t(I18nKey::MessagesCopy), None)
            };

            if ghost_toolbar_button(ui, colors, copy_icon, copy_label, copy_tone)
                .on_hover_text(i18n::t(I18nKey::MessagesCopyTooltip))
                .clicked()
            {
                let text = format_current_events(snapshot, state);
                ui.ctx().copy_text(text);
                state.copied_feedback = Some(Instant::now());
            }

            if ghost_toolbar_button(ui, colors, icons::SAVE, i18n::t(I18nKey::Save), None)
                .on_hover_text(i18n::t(I18nKey::MessagesSaveTooltip))
                .clicked()
            {
                let text = format_current_events(snapshot, state);
                if let Some(path) = crate::widgets::file_dialog::save_file(
                    i18n::t(I18nKey::Save),
                    i18n::t(I18nKey::MessagesDefaultFilename),
                    &[(i18n::t(I18nKey::MessagesFileFilterText), &["txt"])],
                ) {
                    if let Err(e) = std::fs::write(&path, text) {
                        state.status_message =
                            Some((i18n::messages_save_error(&e.to_string()), Instant::now()));
                    } else {
                        state.status_message = Some((
                            i18n::t(I18nKey::MessagesFileSaved).to_string(),
                            Instant::now(),
                        ));
                    }
                }
            }
        });

        if let Some((msg, time)) = &state.status_message
            && time.elapsed().as_secs() < 4
        {
            ui.label(
                RichText::new(msg)
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
        }
    });
}

fn format_current_events(snapshot: &SessionSnapshot, state: &MessagesWindowState) -> String {
    let query = state.search_query.trim().to_lowercase();
    let events_iter = match &state.frozen_events {
        Some(frozen) => frozen.iter(),
        None => snapshot.events.iter(),
    };
    let mut out = String::new();

    for e in events_iter
        .rev()
        .filter(|e| matches_filter(e, state.filter))
        .filter(|e| query.is_empty() || e.text.to_lowercase().contains(&query))
    {
        let time = format_system_time(e.time);
        let src = match e.source {
            EventSource::Vehicle => i18n::t(I18nKey::MessagesSourceVehicle),
            EventSource::Gcs => "GCS",
        };
        let level = match e.severity {
            EventSeverity::Emergency | EventSeverity::Alert | EventSeverity::Critical => {
                i18n::t(I18nKey::MessagesFilterCrit)
            }
            EventSeverity::Error | EventSeverity::Warning => i18n::t(I18nKey::MessagesFilterWarn),
            EventSeverity::Notice | EventSeverity::Info => i18n::t(I18nKey::MessagesFilterInfo),
            EventSeverity::Debug => i18n::t(I18nKey::MessagesLevelDebug),
        };
        out.push_str(&format!("{time}\t{src}\t{level}\t{}\n", e.text));
    }

    out
}

fn matches_filter(event: &EventItem, filter: EventFilter) -> bool {
    match filter {
        EventFilter::All => true,
        EventFilter::Crit => matches!(
            event.severity,
            EventSeverity::Emergency | EventSeverity::Alert | EventSeverity::Critical
        ),
        EventFilter::Warn => matches!(
            event.severity,
            EventSeverity::Error | EventSeverity::Warning
        ),
        EventFilter::Info => matches!(
            event.severity,
            EventSeverity::Notice | EventSeverity::Info | EventSeverity::Debug
        ),
        EventFilter::Gcs => event.source == EventSource::Gcs,
    }
}

fn render_event_row(ui: &mut Ui, width: f32, event: &EventItem, colors: &ThemeColors) {
    let (level_text, level_color) = match event.severity {
        EventSeverity::Emergency | EventSeverity::Alert | EventSeverity::Critical => {
            (i18n::t(I18nKey::MessagesFilterCrit), colors.danger)
        }
        EventSeverity::Error | EventSeverity::Warning => {
            (i18n::t(I18nKey::MessagesFilterWarn), colors.warn)
        }
        EventSeverity::Notice | EventSeverity::Info => {
            (i18n::t(I18nKey::MessagesFilterInfo), colors.fg_muted)
        }
        EventSeverity::Debug => (i18n::t(I18nKey::MessagesLevelDebug), colors.fg_muted),
    };

    let source_str = match event.source {
        EventSource::Vehicle => i18n::t(I18nKey::MessagesSourceVehicle),
        EventSource::Gcs => "GCS",
    };

    let time_str = format_system_time(event.time);

    Frame::NONE
        .fill(Color32::TRANSPARENT)
        .inner_margin(Margin::symmetric(2, 8))
        .show(ui, |ui| {
            let inner_w = non_neg(width - 4.0);
            ui.set_width(inner_w);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 4.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                    // Time: mono 12 fg_muted
                    ui.label(
                        RichText::new(&time_str)
                            .font(FontId::new(12.0, theme::mono()))
                            .color(colors.fg_muted),
                    );

                    // Source: 11.5 fg_muted
                    ui.label(
                        RichText::new(source_str)
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );

                    // Level: small text tag colored by tone (Bilgi = fg_muted, Uyarı = warn, Kritik = danger)
                    ui.label(
                        RichText::new(level_text)
                            .font(FontId::new(11.5, theme::semibold()))
                            .color(level_color),
                    );
                });

                // Message: fg, wraps across full row width
                ui.add(
                    egui::Label::new(
                        RichText::new(&event.text)
                            .font(theme::font_body())
                            .color(colors.fg),
                    )
                    .wrap(),
                );
            });
        });
}

fn format_system_time(time: SystemTime) -> String {
    let duration = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = duration.as_secs();
    let secs = total_secs % 60;
    let mins = (total_secs / 60) % 60;
    let hours = (total_secs / 3600) % 24;
    format!("{hours:02}:{mins:02}:{secs:02}")
}
