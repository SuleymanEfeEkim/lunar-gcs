//! Top-level application state and layout rendering.

use std::time::Instant;

use eframe::{App, CreationContext, Frame};
use egui::{CentralPanel, Context, SidePanel, TopBottomPanel};
use lunar_app::session::Session;

use crate::theme::{self, Theme};
use crate::widgets::instrument_panel::render_instrument_panel;
use crate::widgets::map_view::{MapState, render_map};
use crate::widgets::messages_window::render_messages_window;
use crate::widgets::tools_strip::render_tools_strip;
use crate::widgets::top_bar::render_top_bar;

pub struct LunarGcsApp {
    session: Session,
    map_state: MapState,
    link_input: String,
    show_messages: bool,
    theme: Theme,
    armed_since: Option<Instant>,
}

impl LunarGcsApp {
    pub fn new(cc: &CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx, Theme::Dark);
        let ctx = cc.egui_ctx.clone();
        let session = Session::new(move || {
            ctx.request_repaint();
        });
        let map_state = MapState::new(&cc.egui_ctx);
        // lunaruav-gcs-native --connect udp:0.0.0.0:14550 opens the link at start-up
        // (shortcuts, field laptops, automated checks).
        let mut args = std::env::args().skip(1);
        let mut link_input = "udp:0.0.0.0:14550".to_string();
        while let Some(arg) = args.next() {
            if arg == "--connect"
                && let Some(link) = args.next()
            {
                session.connect(&link);
                link_input = link;
            }
        }
        Self {
            session,
            map_state,
            link_input,
            show_messages: false,
            theme: Theme::Dark,
            armed_since: None,
        }
    }
}

impl App for LunarGcsApp {
    fn update(&mut self, ctx: &Context, _frame: &mut Frame) {
        let colors = self.theme.colors();
        let snapshot = self.session.snapshot();

        // Track flight time since armed
        if snapshot.telemetry.armed == Some(true) {
            if self.armed_since.is_none() {
                self.armed_since = Some(Instant::now());
            }
        } else {
            self.armed_since = None;
        }

        // 1. Top bar panel (56 px)
        TopBottomPanel::top("top_bar")
            .exact_height(56.0)
            .frame(
                egui::Frame::NONE
                    .fill(colors.surface)
                    .stroke(egui::Stroke::new(1.0_f32, colors.border))
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                render_top_bar(
                    ui,
                    &self.session,
                    &snapshot,
                    &mut self.link_input,
                    &mut self.show_messages,
                    colors,
                );
            });

        // 2. Left tools strip (60 px)
        SidePanel::left("tools_strip")
            .exact_width(60.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(colors.surface)
                    .stroke(egui::Stroke::new(1.0_f32, colors.border))
                    .inner_margin(egui::Margin::symmetric(4, 10)),
            )
            .show(ctx, |ui| {
                render_tools_strip(ui, colors);
            });

        // 3. Central area: Full map with instrument panel overlay
        CentralPanel::default()
            .frame(egui::Frame::NONE.fill(colors.bg))
            .show(ctx, |ui| {
                // Map widget
                render_map(ui, &mut self.map_state, &snapshot, colors);

                // Instrument panel at bottom-right of map
                let screen_rect = ui.available_rect_before_wrap();
                let panel_w = 440.0;
                let panel_h = 300.0;
                let panel_pos = egui::pos2(
                    (screen_rect.max.x - panel_w - 16.0).max(screen_rect.min.x + 16.0),
                    (screen_rect.max.y - panel_h - 16.0).max(screen_rect.min.y + 16.0),
                );
                let panel_rect = egui::Rect::from_min_size(panel_pos, egui::vec2(panel_w, panel_h));

                let mut panel_ui = ui.new_child(egui::UiBuilder::new().max_rect(panel_rect));
                render_instrument_panel(&mut panel_ui, &snapshot, self.armed_since, colors);
            });

        // 4. Collapsible Messages window
        render_messages_window(ctx, &snapshot, &mut self.show_messages, colors);
    }
}
