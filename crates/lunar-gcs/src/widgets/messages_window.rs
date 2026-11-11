//! Collapsible messages and event log window.

use egui::{
    Align2, Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui, Window,
};
use lunar_app::session::{EventItem, EventSeverity, EventSource, SessionSnapshot};
use std::time::SystemTime;

use crate::theme::ThemeColors;

pub fn render_messages_window(
    ctx: &egui::Context,
    snapshot: &SessionSnapshot,
    open: &mut bool,
    colors: &ThemeColors,
) {
    if !*open {
        return;
    }

    Window::new("Mesajlar")
        .open(open)
        .default_size([480.0, 360.0])
        .min_width(320.0)
        .min_height(200.0)
        .resizable(true)
        .collapsible(true)
        .anchor(Align2::RIGHT_TOP, [-16.0, 70.0])
        .show(ctx, |ui| {
            render_messages_content(ui, snapshot, colors);
        });
}

fn render_messages_content(ui: &mut Ui, snapshot: &SessionSnapshot, colors: &ThemeColors) {
    if snapshot.events.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(20.0);
            ui.label(
                RichText::new("Henüz olay veya mesaj yok.")
                    .size(13.0)
                    .color(colors.fg_muted),
            );
        });
        return;
    }

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 4.0);

            for event in snapshot.events.iter() {
                render_event_row(ui, event, colors);
            }
        });
}

fn render_event_row(ui: &mut Ui, event: &EventItem, colors: &ThemeColors) {
    let (level_text, level_color) = match event.severity {
        EventSeverity::Emergency | EventSeverity::Alert | EventSeverity::Critical => {
            ("KRİTİK", colors.danger)
        }
        EventSeverity::Error | EventSeverity::Warning => ("UYARI", colors.warn),
        EventSeverity::Notice | EventSeverity::Info => ("BİLGİ", colors.info),
        EventSeverity::Debug => ("AYRINTI", colors.fg_muted),
    };

    let source_str = match event.source {
        EventSource::Vehicle => "ARAÇ",
        EventSource::Gcs => "GCS",
    };

    let time_str = format_system_time(event.time);

    Frame::NONE
        .fill(colors.surface2)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 6))
        .stroke(Stroke::new(0.5_f32, colors.border))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);

                // Timestamp
                ui.label(RichText::new(&time_str).size(11.0).color(colors.fg_muted));

                // Source tag
                ui.label(RichText::new(source_str).size(11.0).color(colors.fg_muted));

                // Level badge
                ui.label(
                    RichText::new(level_text)
                        .size(11.0)
                        .strong()
                        .color(level_color),
                );

                // Message text
                ui.label(
                    RichText::new(&event.text)
                        .size(13.0)
                        .color(Color32::from_white_alpha(230)),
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
