//! Top-level application state, navigation routing, and layout rendering.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::{App, CreationContext, Frame};
use egui::{CentralPanel, Context, TopBottomPanel};
use lunar_app::auth::{Role, UserStore};
use lunar_app::layout::LayoutStore;
use lunar_app::plugins::PluginManager;
use lunar_app::session::{Session, SessionStatus};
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
use crate::video::VideoView;
use crate::widgets::connection_bar::ConnectionBarState;
use crate::widgets::login_screen::{LoginScreenState, render_login_screen};
use crate::widgets::map_view::MapState;
use crate::widgets::messages_window::{MessagesWindowState, render_messages_window};
use crate::widgets::remote_access::RemoteAccess;
use crate::widgets::top_bar::{TopBarPopup, render_kpi_strip, render_top_bar};

/// Parsed command-line arguments for `lunaruav-gcs-native`.
#[derive(Debug, Clone, PartialEq)]
pub struct CliArgs {
    pub connect: Option<String>,
    pub page: Option<Page>,
    pub screenshot: Option<PathBuf>,
    pub screenshot_delay: Duration,
    pub size: Option<(f32, f32)>,
    pub login: Option<String>,
    pub video: Option<String>,
    /// Theme override for this run only (`--theme light|dark`), e.g. for screenshots.
    pub theme: Option<ThemeSetting>,
}

impl Default for CliArgs {
    fn default() -> Self {
        Self {
            connect: None,
            page: None,
            screenshot: None,
            screenshot_delay: Duration::from_secs(8),
            size: None,
            login: None,
            video: None,
            theme: None,
        }
    }
}

/// Parse a window size parameter (e.g. `1280x800` or `--size 1280x800`) into `(width, height)`.
/// Returns `None` if the input is malformed or dimensions are non-positive.
pub fn parse_size(input: &str) -> Option<(f32, f32)> {
    let s = input.trim();
    let s = s.strip_prefix("--size").unwrap_or(s).trim_start();
    let s = s.strip_prefix('=').unwrap_or(s).trim();

    let (w_str, h_str) = s.split_once(['x', 'X'])?;
    let w: f32 = w_str.trim().parse().ok()?;
    let h: f32 = h_str.trim().parse().ok()?;

    if w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() {
        Some((w, h))
    } else {
        None
    }
}

/// Convenience alias for `parse_size`.
#[allow(dead_code)]
pub fn parse_size_arg(input: &str) -> Option<(f32, f32)> {
    parse_size(input)
}

/// Parse a page name into `Page`.
pub fn parse_page_name(name: &str) -> Page {
    match name {
        "plan" => Page::Plan,
        "setup" => Page::Setup,
        "params" => Page::Parameters,
        "analysis" => Page::Analysis,
        "plugins" => Page::Plugins,
        "settings" => Page::Settings,
        _ => Page::Fly,
    }
}

/// Parse command-line arguments into `CliArgs`.
pub fn parse_cli_args<I, S>(args: I) -> CliArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut result = CliArgs::default();
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        let arg_str = arg.as_ref().trim();
        if arg_str == "--connect" {
            if let Some(next) = iter.next() {
                result.connect = Some(next.as_ref().to_string());
            }
        } else if let Some(val) = arg_str.strip_prefix("--connect=") {
            result.connect = Some(val.to_string());
        } else if arg_str == "--page" {
            if let Some(next) = iter.next() {
                result.page = Some(parse_page_name(next.as_ref()));
            }
        } else if let Some(val) = arg_str.strip_prefix("--page=") {
            result.page = Some(parse_page_name(val));
        } else if arg_str == "--screenshot" {
            if let Some(next) = iter.next() {
                result.screenshot = Some(PathBuf::from(next.as_ref()));
            }
        } else if let Some(val) = arg_str.strip_prefix("--screenshot=") {
            result.screenshot = Some(PathBuf::from(val));
        } else if arg_str == "--screenshot-delay" {
            if let Some(next) = iter.next()
                && let Ok(secs) = next.as_ref().parse::<f64>()
                && secs >= 0.0
                && secs.is_finite()
            {
                result.screenshot_delay = Duration::from_secs_f64(secs);
            }
        } else if let Some(val) = arg_str.strip_prefix("--screenshot-delay=") {
            if let Ok(secs) = val.parse::<f64>()
                && secs >= 0.0
                && secs.is_finite()
            {
                result.screenshot_delay = Duration::from_secs_f64(secs);
            }
        } else if arg_str == "--size" {
            if let Some(next) = iter.next() {
                result.size = parse_size(next.as_ref());
            }
        } else if arg_str.starts_with("--size=") || arg_str.starts_with("--size ") {
            result.size = parse_size(arg_str);
        } else if arg_str == "--login" {
            if let Some(next) = iter.next() {
                result.login = Some(next.as_ref().to_string());
            }
        } else if let Some(val) = arg_str.strip_prefix("--login=") {
            result.login = Some(val.to_string());
        } else if arg_str == "--video" {
            if let Some(next) = iter.next() {
                result.video = Some(next.as_ref().to_string());
            }
        } else if let Some(val) = arg_str.strip_prefix("--video=") {
            result.video = Some(val.to_string());
        } else if arg_str == "--theme" {
            result.theme = match iter
                .next()
                .map(|v| v.as_ref().to_ascii_lowercase())
                .as_deref()
            {
                Some("light") => Some(ThemeSetting::Light),
                Some("dark") => Some(ThemeSetting::Dark),
                _ => None,
            };
        }
    }

    result
}

pub struct LunarGcsApp {
    session: Arc<Session>,
    plugin_manager: PluginManager,
    user_store: Arc<std::sync::Mutex<UserStore>>,
    remote: RemoteAccess,
    login_state: LoginScreenState,
    pre_login_zoom: Option<f32>,
    pending_connect: Option<String>,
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
    layout_store: LayoutStore,
    video_view: VideoView,
    current_video_enabled: bool,
    current_video_url: String,
    show_messages: bool,
    topbar_popup: Option<TopBarPopup>,
    theme: Theme,
    armed_since: Option<Instant>,
    first_frame: bool,
    cli: CliArgs,
    screenshot_start: Option<Instant>,
    screenshot_requested: bool,
}

impl LunarGcsApp {
    pub fn new(cc: &CreationContext<'_>, cli: CliArgs) -> Self {
        let settings = {
            let mut s = AppSettings::load();
            if let Some(t) = cli.theme {
                s.theme = t;
            }
            s
        };
        let layout_store = LayoutStore::load();
        let theme = match settings.theme {
            ThemeSetting::Light => Theme::Light,
            ThemeSetting::Dark => Theme::Dark,
        };
        theme::apply(&cc.egui_ctx, theme);

        let ctx = cc.egui_ctx.clone();
        let session = Arc::new(Session::new(move || {
            ctx.request_repaint();
        }));
        session.sound().set_volume(settings.alert_volume);

        let default_user_path = UserStore::default_path();
        let audit_path = default_user_path.parent().map(|p| p.join("audit.log"));
        session.set_audit_path(audit_path);

        let mut user_store = match UserStore::load(default_user_path.clone()) {
            Ok(store) => store,
            Err(err) => {
                // Keep the unreadable file for inspection and start empty.
                let backup = default_user_path.with_extension("json.corrupted");
                let _ = std::fs::rename(&default_user_path, &backup);
                tracing::error!(
                    %err,
                    path = %default_user_path.display(),
                    backup = %backup.display(),
                    "Failed to load user store, starting with an empty store"
                );
                UserStore::empty(default_user_path.clone())
            }
        };

        if settings.auth_required
            && let Err(err) = session.set_auth_required(true, &user_store)
        {
            tracing::warn!(%err, "Could not set auth_required on session (no admin yet)");
        }

        let mut pending_connect = None;
        if settings.auth_required {
            pending_connect = cli.connect.clone();
            if let Some(user) = &cli.login {
                let password = std::env::var("LUNAR_PASSWORD").unwrap_or_default();
                match session.login(&mut user_store, user, &password) {
                    Ok(_) => {
                        tracing::info!(user = %user, "CLI login successful");
                        let is_admin =
                            session.current_user().as_ref().map(|u| u.role) == Some(Role::Admin);
                        if is_admin && let Some(link) = pending_connect.take() {
                            session.connect(&link, None);
                        }
                    }
                    Err(err) => {
                        tracing::error!(%err, user = %user, "CLI login failed");
                    }
                }
            }
        } else if let Some(link) = &cli.connect {
            session.connect(link, None);
        }

        let map_state = MapState::new(&cc.egui_ctx);
        let plan_page_state = PlanPageState::new(&cc.egui_ctx);
        let mut connection_bar_state = ConnectionBarState::default();
        connection_bar_state.initialize_from_settings(&settings);

        let start_page = cli.page.unwrap_or(Page::Fly);

        let plugin_manager = if let Some(handle) = session.runtime_handle() {
            PluginManager::with_handle(handle)
        } else {
            PluginManager::new()
        };
        plugin_manager.start_all();

        let user_store = Arc::new(std::sync::Mutex::new(user_store));
        let remote = RemoteAccess::new();

        let mut video_view = VideoView::new();
        let video_enabled = cli.video.is_some() || settings.video_enabled;
        let video_url = cli
            .video
            .clone()
            .unwrap_or_else(|| settings.video_url.clone());
        if video_enabled && let Some(rt) = session.runtime_handle() {
            video_view.start(&video_url, &rt, &cc.egui_ctx);
        }

        Self {
            session,
            plugin_manager,
            user_store,
            remote,
            login_state: LoginScreenState::default(),
            pre_login_zoom: None,
            pending_connect,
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
            layout_store,
            video_view,
            current_video_enabled: video_enabled,
            current_video_url: video_url,
            show_messages: false,
            topbar_popup: None,
            theme,
            armed_since: None,
            first_frame: true,
            cli,
            screenshot_start: None,
            screenshot_requested: false,
        }
    }
}

impl App for LunarGcsApp {
    fn update(&mut self, ctx: &Context, _frame: &mut Frame) {
        self.remote.poll(&self.session);
        if self.remote.is_starting() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.remote.is_running() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        // Drain pending host calls from running plugins each frame
        self.plugin_manager.drain_host_calls(&self.session);

        // Synchronize video view if settings changed (unless overridden by CLI --video)
        if self.cli.video.is_none() {
            let desired_enabled = self.settings.video_enabled;
            let desired_url = &self.settings.video_url;
            if desired_enabled != self.current_video_enabled
                || desired_url != &self.current_video_url
            {
                self.current_video_enabled = desired_enabled;
                self.current_video_url = desired_url.clone();
                if desired_enabled {
                    if let Some(rt) = self.session.runtime_handle() {
                        self.video_view.start(&self.current_video_url, &rt, ctx);
                    }
                } else {
                    self.video_view.stop();
                }
            }
        }

        // Handle incoming screenshot event from egui viewport
        let mut screenshot_image = None;
        if self.cli.screenshot.is_some() {
            ctx.input(|i| {
                for event in &i.raw.events {
                    if let egui::Event::Screenshot { image, .. } = event {
                        screenshot_image = Some(image.clone());
                    }
                }
            });
        }

        if let Some(image) = screenshot_image
            && let Some(path) = self.cli.screenshot.take()
        {
            let width = u32::try_from(image.size[0]).unwrap_or(0);
            let height = u32::try_from(image.size[1]).unwrap_or(0);

            if width == 0 || height == 0 {
                tracing::error!(
                    width,
                    height,
                    path = %path.display(),
                    "Captured screenshot has invalid dimensions"
                );
            } else {
                let mut raw_pixels = Vec::with_capacity(image.pixels.len() * 4);
                for color in &image.pixels {
                    raw_pixels.extend_from_slice(&color.to_array());
                }

                if let Some(img_buf) = image::RgbaImage::from_raw(width, height, raw_pixels) {
                    if let Some(parent) = path.parent()
                        && !parent.as_os_str().is_empty()
                        && let Err(err) = std::fs::create_dir_all(parent)
                    {
                        tracing::error!(
                            %err,
                            parent = %parent.display(),
                            "Failed to create parent directory for screenshot"
                        );
                    }

                    match img_buf.save_with_format(&path, image::ImageFormat::Png) {
                        Ok(()) => {
                            tracing::info!(
                                path = %path.display(),
                                width,
                                height,
                                "Screenshot saved successfully"
                            );
                        }
                        Err(err) => {
                            tracing::error!(
                                %err,
                                path = %path.display(),
                                "Failed to save screenshot image"
                            );
                        }
                    }
                } else {
                    tracing::error!(
                        path = %path.display(),
                        "Failed to construct RGBA image from raw screenshot buffer"
                    );
                }
            }

            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Section A.2: Window must start maximized on Windows (unless --size was given)
        if self.first_frame {
            self.first_frame = false;
            if self.cli.size.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        }

        // Timer and request trigger for --screenshot
        if self.cli.screenshot.is_some() {
            let start = *self.screenshot_start.get_or_insert_with(Instant::now);
            let elapsed = start.elapsed();

            if elapsed < self.cli.screenshot_delay {
                ctx.request_repaint();
            } else if !self.screenshot_requested {
                self.screenshot_requested = true;
                tracing::info!(
                    delay_secs = self.cli.screenshot_delay.as_secs_f32(),
                    "Triggering viewport screenshot"
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                ctx.request_repaint();
            } else {
                ctx.request_repaint();
            }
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

        let has_admin = self
            .user_store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .has_admin();
        if (self.session.auth_required() && self.session.current_user().is_none())
            || (self.settings.auth_required && !has_admin)
        {
            #[allow(deprecated)]
            let base = ctx.screen_rect().size() * ctx.zoom_factor();
            let target = (base.x / 1024.0).min(base.y / 600.0).clamp(1.0, 1.75);
            if self.pre_login_zoom.is_none() {
                self.pre_login_zoom = Some(ctx.zoom_factor());
            }
            if (ctx.zoom_factor() - target).abs() > 0.01 {
                ctx.set_zoom_factor(target);
                ctx.request_repaint();
            }

            let mut logged_in_now = false;
            CentralPanel::default()
                .frame(egui::Frame::NONE.fill(colors.bg))
                .show(ctx, |ui| {
                    let mut store = self
                        .user_store
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    logged_in_now = render_login_screen(
                        ui,
                        &mut self.login_state,
                        &self.session,
                        &mut store,
                        &self.settings,
                        colors,
                    );
                });

            if logged_in_now {
                let is_admin =
                    self.session.current_user().as_ref().map(|u| u.role) == Some(Role::Admin);
                if is_admin && let Some(link) = self.pending_connect.take() {
                    self.session.connect(&link, None);
                }
                ctx.request_repaint();
            }

            return;
        }

        if let Some(z) = self.pre_login_zoom.take() {
            ctx.set_zoom_factor(z);
        }

        let snapshot = self.session.snapshot();

        // Track flight time since armed
        if snapshot.telemetry.armed == Some(true) {
            if self.armed_since.is_none() {
                self.armed_since = Some(Instant::now());
            }
            if self.current_page != Page::Fly && self.fly_page_state.edit_mode {
                self.fly_page_state.edit_mode = false;
                self.fly_page_state.editor_state.reset_transient();
                if let Err(err) = self.layout_store.save() {
                    self.fly_page_state.add_toast(true, err.to_string());
                }
            }
        } else {
            self.armed_since = None;
        }

        // 1. Alert state evaluation
        let mut show_alert_strip = false;
        let mut alert_strip_text = String::new();
        let mut alert_strip_id = None;

        if snapshot.status == SessionStatus::Lost && !self.fly_page_state.dismissed_lost {
            show_alert_strip = true;
            let secs = snapshot.lost_silent_for_s.unwrap_or(3.0);
            alert_strip_text = format!("Bağlantı koptu ({:.0} sn sessiz)", secs);
        } else if let Some(alert) = &snapshot.newest_danger_alert {
            show_alert_strip = true;
            alert_strip_text = if alert.hint.is_empty() {
                alert.title.clone()
            } else {
                format!("{}: {}", alert.title, alert.hint)
            };
            alert_strip_id = Some(alert.id);
        }

        if snapshot.status != SessionStatus::Lost {
            self.fly_page_state.dismissed_lost = false;
        }

        // 2. Shell header row, KPI strip, and optional rounded alert bar inside 10 px canvas margins
        TopBottomPanel::top("top_bar")
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(colors.bg)
                    .inner_margin(egui::Margin {
                        left: 10,
                        right: 10,
                        top: 10,
                        bottom: 8,
                    }),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

                render_top_bar(
                    ui,
                    &self.session,
                    &snapshot,
                    &mut self.connection_bar_state,
                    &mut self.settings,
                    &mut self.current_page,
                    &mut self.show_messages,
                    self.cli.connect.as_deref(),
                    colors,
                );

                ui.add_space(8.0);

                render_kpi_strip(
                    ui,
                    &snapshot,
                    &self.settings,
                    &self.layout_store.kpi_cards,
                    &mut self.topbar_popup,
                    self.current_page != Page::Fly,
                    colors,
                );

                if show_alert_strip {
                    ui.add_space(8.0);
                    egui::Frame::NONE
                        .fill(colors.danger_bg)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(12, 0))
                        .show(ui, |ui| {
                            ui.set_width(crate::widgets::shared::non_neg(ui.available_width()));
                            ui.set_height(32.0);
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                                ui.label(
                                    egui::RichText::new(crate::icons::WARNING)
                                        .size(15.0)
                                        .color(colors.danger),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&alert_strip_text)
                                            .font(crate::theme::font_body())
                                            .color(colors.fg),
                                    )
                                    .truncate(),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let close_btn = egui::Button::new(
                                            egui::RichText::new("Kapat")
                                                .font(crate::theme::font_meta())
                                                .color(colors.fg),
                                        )
                                        .fill(colors.surface)
                                        .stroke(egui::Stroke::new(1.0_f32, colors.border))
                                        .corner_radius(egui::CornerRadius::same(255))
                                        .min_size(egui::vec2(0.0, 22.0));

                                        if ui.add(close_btn).clicked() {
                                            if let Some(id) = alert_strip_id {
                                                self.session.dismiss_alert(id);
                                            } else {
                                                self.fly_page_state.dismissed_lost = true;
                                            }
                                        }
                                    },
                                );
                            });
                        });
                }
            });

        // 3. Central area: active page routing (10 px side/bottom margins on all pages)
        let frame = egui::Frame::NONE
            .fill(colors.bg)
            .inner_margin(egui::Margin {
                left: 10,
                right: 10,
                top: 0,
                bottom: 10,
            });
        CentralPanel::default()
            .frame(frame)
            .show(ctx, |ui| match self.current_page {
                Page::Fly => {
                    let video_enabled = self.cli.video.is_some() || self.settings.video_enabled;
                    render_fly_page(
                        ui,
                        &mut self.fly_page_state,
                        &mut self.layout_store,
                        &self.session,
                        &snapshot,
                        &mut self.map_state,
                        self.armed_since,
                        &self.settings,
                        &mut self.video_view,
                        video_enabled,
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
                    render_plugins_page(
                        ui,
                        &mut self.plugins_page_state,
                        &self.plugin_manager,
                        &self.session,
                        &mut self.remote,
                        &self.user_store,
                        colors,
                    );
                }
                Page::Settings => {
                    let mut store = self
                        .user_store
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    render_settings_page(
                        ui,
                        &mut self.settings_page_state,
                        &mut self.settings,
                        &self.session,
                        &mut store,
                        &self.video_view,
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

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.layout_store.save();
        self.video_view.stop();
        self.remote.stop_server(&self.session);
        self.plugin_manager.stop_all();
    }
}

impl Drop for LunarGcsApp {
    fn drop(&mut self) {
        self.video_view.stop();
        self.remote.stop_server(&self.session);
        self.plugin_manager.stop_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_size() {
        assert_eq!(parse_size("1280x800"), Some((1280.0, 800.0)));
        assert_eq!(parse_size("--size 1280x800"), Some((1280.0, 800.0)));
        assert_eq!(parse_size("--size=1280x800"), Some((1280.0, 800.0)));
        assert_eq!(parse_size("1920x1080"), Some((1920.0, 1080.0)));
        assert_eq!(parse_size("1024X600"), Some((1024.0, 600.0)));

        assert_eq!(parse_size(""), None);
        assert_eq!(parse_size("--size"), None);
        assert_eq!(parse_size("bad value"), None);
        assert_eq!(parse_size("1280"), None);
        assert_eq!(parse_size("1280x"), None);
        assert_eq!(parse_size("x800"), None);
        assert_eq!(parse_size("0x800"), None);
        assert_eq!(parse_size("1280x0"), None);
        assert_eq!(parse_size("-1280x800"), None);
        assert_eq!(parse_size("1280x-800"), None);
        assert_eq!(parse_size("NaNx800"), None);
    }

    #[test]
    fn test_parse_cli_args() {
        let args = parse_cli_args(["--size", "1280x800"]);
        assert_eq!(args.size, Some((1280.0, 800.0)));
        assert_eq!(args.screenshot, None);
        assert_eq!(args.screenshot_delay, Duration::from_secs(8));

        let bad = parse_cli_args(["--size", "bad"]);
        assert_eq!(bad.size, None);

        let full = parse_cli_args([
            "--connect",
            "udp:0.0.0.0:14550",
            "--page",
            "setup",
            "--screenshot",
            "capture.png",
            "--screenshot-delay",
            "3.5",
            "--size",
            "1024x768",
            "--login",
            "operator1",
        ]);
        assert_eq!(full.connect.as_deref(), Some("udp:0.0.0.0:14550"));
        assert_eq!(full.page, Some(Page::Setup));
        assert_eq!(full.screenshot, Some(PathBuf::from("capture.png")));
        assert_eq!(full.screenshot_delay, Duration::from_millis(3500));
        assert_eq!(full.size, Some((1024.0, 768.0)));
        assert_eq!(full.login.as_deref(), Some("operator1"));

        let defaults = parse_cli_args(Vec::<String>::new());
        assert_eq!(defaults.connect, None);
        assert_eq!(defaults.page, None);
        assert_eq!(defaults.screenshot, None);
        assert_eq!(defaults.screenshot_delay, Duration::from_secs(8));
        assert_eq!(defaults.size, None);
        assert_eq!(defaults.login, None);
    }

    #[test]
    fn test_parse_cli_args_login() {
        let args_space = parse_cli_args(["--login", "admin_user"]);
        assert_eq!(args_space.login.as_deref(), Some("admin_user"));

        let args_equal = parse_cli_args(["--login=admin_user2"]);
        assert_eq!(args_equal.login.as_deref(), Some("admin_user2"));

        let args_none = parse_cli_args(["--page", "fly"]);
        assert_eq!(args_none.login, None);
    }

    #[test]
    fn test_parse_cli_args_video() {
        let args_space = parse_cli_args(["--video", "udp://0.0.0.0:5600"]);
        assert_eq!(args_space.video.as_deref(), Some("udp://0.0.0.0:5600"));

        let args_equal = parse_cli_args(["--video=rtsp://192.168.144.25:8554/main.264"]);
        assert_eq!(
            args_equal.video.as_deref(),
            Some("rtsp://192.168.144.25:8554/main.264")
        );

        let args_none = parse_cli_args(["--page", "fly"]);
        assert_eq!(args_none.video, None);
    }
}
