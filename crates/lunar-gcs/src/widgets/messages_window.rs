//! Collapsible messages and security alerts window with filtering, search, freeze, copy, and save.

use std::collections::VecDeque;
use std::time::{Instant, SystemTime};

use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke, Ui,
    Window, vec2,
};
use lunar_app::alerts::{AlertSeverity, SecurityAlertItem};
use lunar_app::session::{EventItem, EventSeverity, EventSource, Session, SessionSnapshot};

use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared;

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

/// State for the Messages & Alerts window.
#[derive(Debug, Default)]
pub struct MessagesWindowState {
    pub filter: EventFilter,
    pub search_query: String,
    pub frozen_events: Option<VecDeque<EventItem>>,
    pub copied_feedback: Option<Instant>,
    pub status_message: Option<(String, Instant)>,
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
        return;
    }

    let shadow_alpha = if colors.bg.r() < 128 { 40 } else { 18 };
    Window::new(
        RichText::new("Mesajlar ve Güvenlik Uyarıları")
            .font(FontId::new(16.0, theme::semibold()))
            .color(colors.fg),
    )
    .open(open)
    .default_size([560.0, 460.0])
    .min_width(380.0)
    .min_height(260.0)
    .resizable(true)
    .collapsible(true)
    .anchor(Align2::RIGHT_TOP, [-16.0, 64.0])
    .frame(
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(14))
            .shadow(egui::Shadow {
                offset: [0, 4],
                blur: 16,
                spread: 0,
                color: Color32::from_black_alpha(shadow_alpha),
            }),
    )
    .show(ctx, |ui| {
        render_messages_content(ui, session, snapshot, state, colors);
    });
}

fn render_messages_content(
    ui: &mut Ui,
    session: &Session,
    snapshot: &SessionSnapshot,
    state: &mut MessagesWindowState,
    colors: &ThemeColors,
) {
    // 1. Security Alerts Section (top)
    let undismissed_alerts: Vec<&SecurityAlertItem> =
        snapshot.alerts.iter().filter(|a| !a.dismissed).collect();

    if !undismissed_alerts.is_empty() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Güvenlik Uyarıları ({})", undismissed_alerts.len()))
                    .font(theme::font_body_semibold())
                    .color(colors.danger),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if shared::secondary_button(ui, colors, "Tümünü Temizle").clicked() {
                    session.clear_alerts();
                }
            });
        });

        ui.add_space(4.0);

        ScrollArea::vertical()
            .id_salt("security_alerts_scroll")
            .max_height(140.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                for alert in &undismissed_alerts {
                    render_alert_row(ui, alert, session, colors);
                }
            });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
    }

    // 2. Events Log Toolbar
    render_log_toolbar(ui, snapshot, state, colors);

    ui.add_space(6.0);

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
                "Henüz olay veya mesaj yok."
            } else {
                "Filtreye uygun mesaj bulunamadı."
            };
            ui.label(RichText::new(msg).size(12.5).color(colors.fg_muted));
        });
        return;
    }

    ScrollArea::vertical()
        .id_salt("events_log_scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
            for event in filtered_events {
                render_event_row(ui, event, colors);
            }
        });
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
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                // Indicator strip on the left (3 px)
                let (rect, _) = ui.allocate_exact_size(vec2(3.0, 22.0), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(2), bar_color);

                // Time (mono font)
                ui.label(
                    RichText::new(&time_str)
                        .font(theme::font_value_small())
                        .color(colors.fg_muted),
                );

                // Title
                ui.label(
                    RichText::new(&alert.title)
                        .font(theme::font_body_semibold())
                        .color(title_color),
                );

                // Repeat badge
                if alert.count > 1 {
                    Frame::NONE
                        .fill(colors.border)
                        .corner_radius(CornerRadius::same(255))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("×{}", alert.count))
                                    .font(FontId::new(11.5, theme::mono()))
                                    .color(colors.fg_muted),
                            );
                        });
                }

                // Hint if any
                if !alert.hint.is_empty() {
                    ui.label(
                        RichText::new(&alert.hint)
                            .font(theme::font_meta())
                            .italics()
                            .color(colors.fg_muted),
                    );
                }

                // Dismiss button on right
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let close_btn = egui::Button::new(
                        RichText::new(icons::CLOSE)
                            .size(13.0)
                            .color(colors.fg_muted),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(14))
                    .min_size(vec2(26.0, 26.0));
                    if ui
                        .add(close_btn)
                        .on_hover_text("Bu uyarıyı kapat")
                        .clicked()
                    {
                        session.dismiss_alert(alert.id);
                    }
                });
            });
        });
}

fn render_log_toolbar(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    state: &mut MessagesWindowState,
    colors: &ThemeColors,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);

        // Filter chips -> shared segmented pill tab_bar
        let filters = [
            (EventFilter::All, "Tümü"),
            (EventFilter::Crit, "Kritik"),
            (EventFilter::Warn, "Uyarı"),
            (EventFilter::Info, "Bilgi"),
            (EventFilter::Gcs, "GCS"),
        ];
        shared::tab_bar(ui, colors, &mut state.filter, &filters);

        // Search text edit (surface2 rounded)
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 0))
            .show(ui, |ui| {
                ui.set_height(32.0);
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    ui.label(
                        RichText::new(icons::SEARCH)
                            .size(14.0)
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.search_query)
                            .frame(false)
                            .hint_text(
                                RichText::new("Ara… (ör. PreArm)")
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            )
                            .desired_width(120.0)
                            .vertical_align(egui::Align::Center),
                    );
                });
            });

        // Freeze / Unfreeze button
        let is_frozen = state.is_frozen();
        let freeze_resp = if is_frozen {
            let freeze_btn = egui::Button::new(
                RichText::new(format!("{} Devam", icons::PLAY))
                    .font(theme::font_body_semibold())
                    .color(colors.warn),
            )
            .fill(colors.warn_bg)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(6))
            .min_size(vec2(0.0, 32.0));
            ui.add(freeze_btn)
        } else {
            shared::secondary_button(ui, colors, format!("{} Dondur", icons::PAUSE))
        };

        if freeze_resp
            .on_hover_text(if is_frozen {
                "Akışı devam ettir"
            } else {
                "Listeyi dondur (okurken kaymasın)"
            })
            .clicked()
        {
            if is_frozen {
                state.frozen_events = None;
            } else {
                state.frozen_events = Some(snapshot.events.clone());
            }
        }

        // Copy button
        let copied_recent = state
            .copied_feedback
            .map(|t| t.elapsed().as_millis() < 1500)
            .unwrap_or(false);

        let copy_label = if copied_recent {
            format!("{} Kopyalandı", icons::CHECK)
        } else {
            format!("{} Kopyala", icons::COPY)
        };

        if shared::secondary_button(ui, colors, copy_label)
            .on_hover_text("Görünen satırları panoya kopyala")
            .clicked()
        {
            let text = format_current_events(snapshot, state);
            ui.ctx().copy_text(text);
            state.copied_feedback = Some(Instant::now());
        }

        // Save button
        if shared::secondary_button(ui, colors, format!("{} Kaydet", icons::SAVE))
            .on_hover_text("Görünen satırları .txt olarak kaydet")
            .clicked()
        {
            let text = format_current_events(snapshot, state);
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Metin", &["txt"])
                .set_file_name("lunaruav-olaylar.txt")
                .save_file()
            {
                if let Err(e) = std::fs::write(&path, text) {
                    state.status_message = Some((format!("Kaydedilemedi: {e}"), Instant::now()));
                } else {
                    state.status_message =
                        Some(("Dosya başarıyla kaydedildi".to_string(), Instant::now()));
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
            EventSource::Vehicle => "Araç",
            EventSource::Gcs => "GCS",
        };
        let level = match e.severity {
            EventSeverity::Emergency | EventSeverity::Alert | EventSeverity::Critical => "Kritik",
            EventSeverity::Error | EventSeverity::Warning => "Uyarı",
            EventSeverity::Notice | EventSeverity::Info => "Bilgi",
            EventSeverity::Debug => "Ayrıntı",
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

fn render_event_row(ui: &mut Ui, event: &EventItem, colors: &ThemeColors) {
    let (level_text, level_color) = match event.severity {
        EventSeverity::Emergency | EventSeverity::Alert | EventSeverity::Critical => {
            ("Kritik", colors.danger)
        }
        EventSeverity::Error | EventSeverity::Warning => ("Uyarı", colors.warn),
        EventSeverity::Notice | EventSeverity::Info => ("Bilgi", colors.info),
        EventSeverity::Debug => ("Ayrıntı", colors.fg_muted),
    };

    let source_str = match event.source {
        EventSource::Vehicle => "Araç",
        EventSource::Gcs => "GCS",
    };

    let time_str = format_system_time(event.time);

    Frame::NONE
        .fill(colors.surface2)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 6))
        .stroke(Stroke::NONE)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

                // Timestamp (mono font)
                ui.label(
                    RichText::new(&time_str)
                        .font(theme::font_value_small())
                        .color(colors.fg_muted),
                );

                // Source tag
                ui.label(
                    RichText::new(source_str)
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );

                // Level badge
                ui.label(
                    RichText::new(level_text)
                        .font(FontId::new(11.5, theme::semibold()))
                        .color(level_color),
                );

                // Message text
                ui.label(
                    RichText::new(&event.text)
                        .font(theme::font_body())
                        .color(colors.fg),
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
