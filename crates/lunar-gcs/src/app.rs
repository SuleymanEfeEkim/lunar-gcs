//! Top-level application state, navigation routing, and layout rendering.

use std::time::Instant;

use eframe::{App, CreationContext, Frame};
use egui::{CentralPanel, Context, SidePanel, TopBottomPanel};
use lunar_app::session::Session;
use lunar_app::settings::{AppSettings, ThemeSetting};

use crate::pages::Page;
use crate::pages::analysis::{AnalysisPageState, render_analysis_page};
use crate::pages::fly::{FlyPageState, render_fly_page};
use crate::pages::parameters::{ParametersPageState, render_parameters_page};
use crate::pages::plan::{PlanPageState, render_plan_page};
use crate::pages::plugins::{PluginsPageState, render_plugins_page};
use crate::pages::settings::{SettingsPageState, render_settings_page};
use crate::pages::setup::{SetupPageState, render_setup_page};
use crate::theme::{self, Theme};
use crate::widgets::connection_bar::ConnectionBarState;
use crate::widgets::map_view::MapState;
use crate::widgets::messages_window::{MessagesWindowState, render_messages_window};
use crate::widgets::nav_rail::render_nav_rail;
use crate::widgets::top_bar::{TopBarPopup, render_top_bar};

pub struct LunarGcsApp {
    session: Session,
    map_state: MapState,
    fly_page_state: FlyPageState,
    plan_page_state: PlanPageState,
    setup_page_state: SetupPageState,
    params_page_state: ParametersPageState,
    analysis_page_state: AnalysisPageState,
    plugins_page_state: PluginsPageState,
    settings_page_state: SettingsPageState,
    messages_window_state: MessagesWindowState,
    current_page: Page,
    connection_bar_state: ConnectionBarState,
    settings: AppSettings,
    show_messages: bool,
    topbar_popup: Option<TopBarPopup>,
    theme: Theme,
    armed_since: Option<Instant>,
    first_frame: bool,
}

impl LunarGcsApp {
    pub fn new(cc: &CreationContext<'_>) -> Self {
        let settings = AppSettings::load();
        let theme = match settings.theme {
            ThemeSetting::Light => Theme::Light,
            ThemeSetting::Dark => Theme::Dark,
        };
        theme::apply(&cc.egui_ctx, theme);

        let ctx = cc.egui_ctx.clone();
        let session = Session::new(move || {
            ctx.request_repaint();
        });
        session.sound().set_volume(settings.alert_volume);

        let map_state = MapState::new(&cc.egui_ctx);
        let plan_page_state = PlanPageState::new(&cc.egui_ctx);
        let mut connection_bar_state = ConnectionBarState::default();
        connection_bar_state.initialize_from_settings(&settings);

        // lunaruav-gcs-native --connect udp:0.0.0.0:14550 opens the link at start-up
        let mut args = std::env::args().skip(1);
        let mut start_page = Page::Fly;
        while let Some(arg) = args.next() {
            if arg == "--connect"
                && let Some(link) = args.next()
            {
                session.connect(&link, None);
            } else if arg == "--page"
                && let Some(name) = args.next()
            {
                start_page = match name.as_str() {
                    "plan" => Page::Plan,
                    "setup" => Page::Setup,
                    "params" => Page::Parameters,
                    "analysis" => Page::Analysis,
                    "plugins" => Page::Plugins,
                    "settings" => Page::Settings,
                    _ => Page::Fly,
                };
            }
        }

        Self {
            session,
            map_state,
            fly_page_state: FlyPageState::default(),
            plan_page_state,
            setup_page_state: SetupPageState::default(),
            params_page_state: ParametersPageState::default(),
            analysis_page_state: AnalysisPageState::default(),
            plugins_page_state: PluginsPageState::default(),
            settings_page_state: SettingsPageState::default(),
            messages_window_state: MessagesWindowState::default(),
            current_page: start_page,
            connection_bar_state,
            settings,
            show_messages: false,
            topbar_popup: None,
            theme,
            armed_since: None,
            first_frame: true,
        }
    }
}

impl App for LunarGcsApp {
    fn update(&mut self, ctx: &Context, _frame: &mut Frame) {
        // Section A.2: Window must start maximized on Windows
        if self.first_frame {
            self.first_frame = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }

        // Apply dynamic theme changes if altered in Settings
        let desired_theme = match self.settings.theme {
            ThemeSetting::Light => Theme::Light,
            ThemeSetting::Dark => Theme::Dark,
        };
        if self.theme != desired_theme {
            self.theme = desired_theme;
            theme::apply(ctx, self.theme);
        }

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

        // 1. Top bar panel (56 px, stays on every page)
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
                    &mut self.connection_bar_state,
                    &mut self.settings,
                    &mut self.show_messages,
                    &mut self.topbar_popup,
                    colors,
                );
            });

        // 2. Left Navigation Rail (64 px, stays on every page)
        SidePanel::left("nav_rail")
            .exact_width(64.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(colors.surface)
                    .stroke(egui::Stroke::new(1.0_f32, colors.border))
                    .inner_margin(egui::Margin::symmetric(4, 8)),
            )
            .show(ctx, |ui| {
                render_nav_rail(ui, &mut self.current_page, colors);
            });

        // 3. Central area: active page routing (16 px padding on all non-Fly pages)
        let frame = if self.current_page == Page::Fly {
            egui::Frame::NONE.fill(colors.bg)
        } else {
            egui::Frame::NONE
                .fill(colors.bg)
                .inner_margin(egui::Margin::same(16))
        };
        CentralPanel::default()
            .frame(frame)
            .show(ctx, |ui| match self.current_page {
                Page::Fly => {
                    render_fly_page(
                        ui,
                        &mut self.fly_page_state,
                        &self.session,
                        &snapshot,
                        &mut self.map_state,
                        self.armed_since,
                        &self.settings,
                        &mut self.current_page,
                        colors,
                    );
                }
                Page::Plan => {
                    render_plan_page(
                        ui,
                        &mut self.plan_page_state,
                        &self.session,
                        &snapshot,
                        colors,
                    );
                }
                Page::Setup => {
                    render_setup_page(
                        ui,
                        &mut self.setup_page_state,
                        &self.session,
                        &snapshot,
                        colors,
                        ctx,
                    );
                }
                Page::Parameters => {
                    render_parameters_page(
                        ui,
                        &mut self.params_page_state,
                        &self.session,
                        &snapshot,
                        colors,
                    );
                }
                Page::Analysis => {
                    render_analysis_page(
                        ui,
                        &mut self.analysis_page_state,
                        &self.session,
                        &snapshot,
                        &self.settings,
                        colors,
                    );
                }
                Page::Plugins => {
                    render_plugins_page(ui, &mut self.plugins_page_state, colors);
                }
                Page::Settings => {
                    render_settings_page(
                        ui,
                        &mut self.settings_page_state,
                        &mut self.settings,
                        &self.session,
                        colors,
                    );
                }
            });

        // 4. Collapsible Messages window
        render_messages_window(
            ctx,
            &self.session,
            &snapshot,
            &mut self.messages_window_state,
            &mut self.show_messages,
            colors,
        );
    }
}
