//! Top-level application state, navigation routing, and layout rendering.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::{App, CreationContext, Frame};
use egui::{CentralPanel, Context, TopBottomPanel};
use lunar_app::auth::{Role, UserStore};
use lunar_app::layout::LayoutStore;
use lunar_app::plugins::{NoticeLevel, PluginAlertLimiter, PluginManager};
use lunar_app::session::{ManualControlStopReason, Session, SessionStatus};
use lunar_app::settings::{AppSettings, ThemeSetting};
use lunar_app::sim::SimManager;

use crate::i18n::{self, Key};
use crate::joystick::{JoystickManager, JoystickPollOutcome};
use crate::pages::Page;
use crate::pages::analysis::{AnalysisPageState, render_analysis_page};
use crate::pages::fly::{FlyPageState, render_fly_page};
use crate::pages::parameters::{ParametersPageState, render_parameters_page};
use crate::pages::plan::{PlanPageState, render_plan_page};
use crate::pages::plugins::{PluginsPageState, render_plugins_page};
use crate::pages::settings::{SettingsPageState, render_settings_page};
use crate::pages::setup::{SetupPageState, render_setup_page};
use crate::pages::simulation::{SimulationPageState, render_simulation_page};
use crate::pages::weather::render_weather_page;
use crate::theme::{self, Theme, ThemeColors};
use crate::video::VideoView;
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::connection_bar::ConnectionBarState;
use crate::widgets::login_screen::{LoginScreenState, render_login_screen};
use crate::widgets::map_view::MapState;
use crate::widgets::messages_window::{MessagesWindowState, render_messages_window};
use crate::widgets::remote_access::RemoteAccess;
use crate::widgets::splash::SplashState;
use crate::widgets::top_bar::{
    TopBarPopup, render_kpi_strip, render_top_bar, render_window_controls,
};

const THEME_TRANSITION_SECS: f32 = 0.280;
const PAGE_TRANSITION_SECS: f64 = 0.280;
const PAGE_SLIDE_PX: f32 = 36.0;
const PAGE_SCALE_START: f32 = 0.985;
const RESIZE_EDGE_PX: f32 = 6.0;

#[derive(Clone, Copy)]
struct ThemeTransition {
    from: ThemeColors,
    to: ThemeColors,
    started_at: f64,
    from_dark: bool,
    target_dark: bool,
}

#[derive(Clone, Copy)]
struct PageTransitionState {
    started_at: f64,
    start_opacity: f32,
    start_dx: f32,
    start_scale: f32,
    tab_x: Option<f32>,
}

use crate::theme::ease_in_out_cubic;
#[cfg(test)]
use crate::theme::ease_out_cubic;

const fn page_index(page: Page) -> usize {
    match page {
        Page::Fly => 0,
        Page::Plan => 1,
        Page::Weather => 2,
        Page::Setup => 3,
        Page::Parameters => 4,
        Page::Analysis => 5,
        Page::Simulation => 6,
        Page::Plugins => 7,
        Page::Settings => 8,
    }
}

/// Parsed command-line arguments for `lunaruav-gcs-native`.
#[derive(Debug, Clone, PartialEq)]
pub struct CliArgs {
    pub connect: Option<String>,
    /// Signing key name for `--connect` (same as picking a key in the connection menu).
    pub connect_key: Option<String>,
    pub page: Option<Page>,
    pub screenshot: Option<PathBuf>,
    pub screenshot_delay: Duration,
    pub size: Option<(f32, f32)>,
    pub login: Option<String>,
    pub video: Option<String>,
    /// Theme override for this run only (`--theme light|dark`), e.g. for screenshots.
    pub theme: Option<ThemeSetting>,
    /// Language override for this run only (`--lang tr|en`), e.g. for screenshots.
    pub lang: Option<lunar_app::settings::Language>,
    /// Open the setup page at this wizard step (`--setup-step 1..=12` or step name), e.g. for screenshots.
    pub setup_step: Option<usize>,
    /// `--settings-tab map|joystick|...`: open Settings on that tab (screenshots).
    pub settings_tab: Option<crate::pages::settings::SettingsTab>,
    /// `--plugin <id>`: open the Plugins page with this plugin selected (screenshots).
    pub plugin: Option<String>,
    /// `--plugin-tab general|rules|settings|logs`: detail tab for `--plugin`.
    pub plugin_tab: Option<crate::pages::plugins::PluginDetailTab>,
    /// `--analysis-tab inspector|plot|log-charts|replay|logs|files|logbook`: open Analysis on that tab.
    pub analysis_tab: Option<crate::pages::analysis::AnalysisTab>,
    /// `--plan FILE`: load a QGC `.plan` into the Plan page draft at startup (not uploaded).
    pub plan_file: Option<std::path::PathBuf>,
    /// `--edit-layout`: open the Fly page screen editor at startup, e.g. for screenshots.
    pub edit_layout: bool,
    /// `--tuning`: open Parameters in the PID Tuning view at startup, e.g. for screenshots.
    pub tuning: bool,
    /// `--log FILE`: open a `.bin` log (Log charts) or a `.tlog` (Replay) in Analysis at startup.
    pub log_file: Option<std::path::PathBuf>,
    /// `--no-splash`: skip the startup splash overlay.
    pub no_splash: bool,
    /// Start with the messages/alerts window open (for screenshots).
    pub open_messages: bool,
    /// `--record DIR`: off-screen deterministic PNG frame recording output directory.
    pub record: Option<PathBuf>,
    /// `--record-fps N`: virtual framerate for `--record` (default 30).
    pub record_fps: u32,
    /// `--record-secs S`: virtual recording duration in seconds for `--record` (default 10).
    pub record_secs: f64,
    /// Tracks whether `--record-secs` was explicitly passed on the CLI.
    pub record_secs_explicit: bool,
    /// `--demo NAME`: built-in demo script (`widgets`, `theme`, `tour`).
    pub demo: Option<crate::demo::DemoScript>,
    /// `--demo-delay S`: wait S seconds (virtual time in `--record`) before the demo script starts,
    /// e.g. so map tiles and telemetry have loaded. Added to the default recording length.
    pub demo_delay: f64,
}

impl Default for CliArgs {
    fn default() -> Self {
        Self {
            connect: None,
            connect_key: None,
            page: None,
            screenshot: None,
            screenshot_delay: Duration::from_secs(8),
            size: None,
            login: None,
            video: None,
            theme: None,
            lang: None,
            setup_step: None,
            settings_tab: None,
            plugin: None,
            plugin_tab: None,
            analysis_tab: None,
            edit_layout: false,
            tuning: false,
            log_file: None,
            plan_file: None,
            no_splash: false,
            open_messages: false,
            record: None,
            record_fps: 30,
            record_secs: 10.0,
            record_secs_explicit: false,
            demo: None,
            demo_delay: 0.0,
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
        "weather" | "wx" => Page::Weather,
        "setup" => Page::Setup,
        "params" => Page::Parameters,
        "analysis" => Page::Analysis,
        "sim" | "simulation" => Page::Simulation,
        "plugins" => Page::Plugins,
        "settings" => Page::Settings,
        _ => Page::Fly,
    }
}

fn parse_analysis_tab_arg(name: &str) -> Option<crate::pages::analysis::AnalysisTab> {
    use crate::pages::analysis::AnalysisTab;
    match name.trim().to_ascii_lowercase().as_str() {
        "inspector" => Some(AnalysisTab::Inspector),
        "plot" => Some(AnalysisTab::Plot),
        "log-charts" | "logcharts" | "charts" => Some(AnalysisTab::LogCharts),
        "replay" => Some(AnalysisTab::Replay),
        "logs" => Some(AnalysisTab::Logs),
        "files" => Some(AnalysisTab::Files),
        "logbook" | "ucus-defteri" => Some(AnalysisTab::Logbook),
        _ => None,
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
        } else if arg_str == "--connect-key" {
            if let Some(next) = iter.next() {
                result.connect_key = Some(next.as_ref().to_string());
            }
        } else if arg_str == "--plan" {
            if let Some(next) = iter.next() {
                result.plan_file = Some(std::path::PathBuf::from(next.as_ref()));
            }
        } else if arg_str == "--log" {
            if let Some(next) = iter.next() {
                result.log_file = Some(std::path::PathBuf::from(next.as_ref()));
                result.page.get_or_insert(Page::Analysis);
            }
        } else if arg_str == "--tuning" {
            result.tuning = true;
            result.page.get_or_insert(Page::Parameters);
        } else if arg_str == "--edit-layout" {
            result.edit_layout = true;
        } else if arg_str == "--analysis-tab" {
            if let Some(next) = iter.next() {
                result.analysis_tab = parse_analysis_tab_arg(next.as_ref());
                result.page.get_or_insert(Page::Analysis);
            }
        } else if let Some(val) = arg_str.strip_prefix("--analysis-tab=") {
            result.analysis_tab = parse_analysis_tab_arg(val);
            result.page.get_or_insert(Page::Analysis);
        } else if arg_str == "--settings-tab" {
            if let Some(next) = iter.next() {
                use crate::pages::settings::SettingsTab;
                result.settings_tab = match next.as_ref().trim().to_ascii_lowercase().as_str() {
                    "map" => Some(SettingsTab::Map),
                    "joystick" => Some(SettingsTab::Joystick),
                    "video" => Some(SettingsTab::Video),
                    "keys" => Some(SettingsTab::Keys),
                    "profiles" => Some(SettingsTab::Profiles),
                    "rtk" => Some(SettingsTab::Rtk),
                    "share" | "sharing" => Some(SettingsTab::Share),
                    "weather" | "wx" => Some(SettingsTab::Weather),
                    "about" => Some(SettingsTab::About),
                    _ => Some(SettingsTab::General),
                };
                result.page.get_or_insert(Page::Settings);
            }
        } else if arg_str == "--plugin" {
            if let Some(next) = iter.next() {
                result.plugin = Some(next.as_ref().trim().to_string());
                result.page.get_or_insert(Page::Plugins);
            }
        } else if arg_str == "--plugin-tab" {
            if let Some(next) = iter.next() {
                use crate::pages::plugins::PluginDetailTab;
                result.plugin_tab = match next.as_ref().trim().to_ascii_lowercase().as_str() {
                    "rules" => Some(PluginDetailTab::Rules),
                    "settings" => Some(PluginDetailTab::Settings),
                    "logs" => Some(PluginDetailTab::Logs),
                    "permissions" => Some(PluginDetailTab::Permissions),
                    "dependencies" => Some(PluginDetailTab::Dependencies),
                    _ => Some(PluginDetailTab::General),
                };
            }
        } else if arg_str == "--setup-step" {
            if let Some(next) = iter.next() {
                result.setup_step = parse_setup_step_arg(next.as_ref());
            }
        } else if let Some(val) = arg_str.strip_prefix("--setup-step=") {
            result.setup_step = parse_setup_step_arg(val);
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
        } else if arg_str == "--no-splash" {
            result.no_splash = true;
        } else if arg_str == "--messages" {
            result.open_messages = true;
        } else if arg_str == "--record" {
            if let Some(next) = iter.next() {
                result.record = Some(PathBuf::from(next.as_ref()));
            }
        } else if let Some(val) = arg_str.strip_prefix("--record=") {
            result.record = Some(PathBuf::from(val));
        } else if arg_str == "--record-fps" {
            if let Some(next) = iter.next()
                && let Ok(fps) = next.as_ref().trim().parse::<u32>()
                && fps > 0
            {
                result.record_fps = fps;
            }
        } else if let Some(val) = arg_str.strip_prefix("--record-fps=") {
            if let Ok(fps) = val.trim().parse::<u32>()
                && fps > 0
            {
                result.record_fps = fps;
            }
        } else if arg_str == "--record-secs" {
            if let Some(next) = iter.next()
                && let Ok(secs) = next.as_ref().trim().parse::<f64>()
                && secs > 0.0
                && secs.is_finite()
            {
                result.record_secs = secs;
                result.record_secs_explicit = true;
            }
        } else if let Some(val) = arg_str.strip_prefix("--record-secs=") {
            if let Ok(secs) = val.trim().parse::<f64>()
                && secs > 0.0
                && secs.is_finite()
            {
                result.record_secs = secs;
                result.record_secs_explicit = true;
            }
        } else if arg_str == "--demo-delay" {
            if let Some(next) = iter.next()
                && let Ok(secs) = next.as_ref().trim().parse::<f64>()
                && secs >= 0.0
                && secs.is_finite()
            {
                result.demo_delay = secs;
            }
        } else if arg_str == "--demo" {
            if let Some(next) = iter.next() {
                result.demo = crate::demo::DemoScript::from_name(next.as_ref());
            }
        } else if let Some(val) = arg_str.strip_prefix("--demo=") {
            result.demo = crate::demo::DemoScript::from_name(val);
        } else if arg_str == "--lang" {
            result.lang = match iter
                .next()
                .map(|v| v.as_ref().to_ascii_lowercase())
                .as_deref()
            {
                Some("tr") => Some(lunar_app::settings::Language::Tr),
                Some("en") => Some(lunar_app::settings::Language::En),
                _ => None,
            };
        }
    }

    result
}

struct RecordState {
    frame_index: u64,
    total_frames: u64,
    fps: u32,
    awaiting_screenshot: bool,
    finished: bool,
    writer: crate::demo::FrameWriter,
}

pub struct LunarGcsApp {
    session: Arc<Session>,
    plugin_manager: PluginManager,
    plugin_alert_limiter: PluginAlertLimiter,
    sim_manager: SimManager,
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
    simulation_page_state: SimulationPageState,
    plugins_page_state: PluginsPageState,
    settings_page_state: SettingsPageState,
    messages_window_state: MessagesWindowState,
    current_page: Page,
    prev_page: Page,
    page_transition: Option<PageTransitionState>,
    connection_bar_state: ConnectionBarState,
    settings: AppSettings,
    layout_store: LayoutStore,
    video_view: VideoView,
    current_video_enabled: bool,
    current_video_url: String,
    joystick: JoystickManager,
    last_joystick_poll: JoystickPollOutcome,
    show_messages: bool,
    topbar_popup: Option<TopBarPopup>,
    theme: Theme,
    current_colors: ThemeColors,
    theme_anim: Option<ThemeTransition>,
    close_confirm_dialog: ConfirmDialogState,
    close_confirmed: bool,
    reboot_confirm_dialog: ConfirmDialogState,
    update_ui: crate::widgets::shared::UpdateUiState,
    wx_ui: crate::widgets::shared::WxUiState,
    armed_since: Option<Instant>,
    first_frame: bool,
    cli: CliArgs,
    splash: SplashState,
    screenshot_start: Option<Instant>,
    screenshot_requested: bool,
    record_state: Option<RecordState>,
    demo_runner: Option<crate::demo::DemoRunner>,
    demo_wall_start: Option<Instant>,
    window_corners_applied: bool,
}

impl LunarGcsApp {
    pub fn new(cc: &CreationContext<'_>, mut cli: CliArgs) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        #[cfg(lunar_has_icon)]
        if let Ok(icon) =
            eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png"))
        {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(icon))));
        }

        let no_save = cli.record.is_some() || cli.demo.is_some();
        let settings = {
            let mut s = AppSettings::load();
            s.no_save = no_save;
            if let Some(t) = cli.theme {
                s.theme = t;
            }
            if let Some(l) = cli.lang {
                s.language = l;
            }
            s
        };
        i18n::set_lang(settings.language.into());
        theme::set_panel_opacity(settings.panel_opacity);
        let layout_store = LayoutStore::load();
        let theme = match settings.theme {
            ThemeSetting::Light => Theme::Light,
            ThemeSetting::Dark => Theme::Dark,
        };
        theme::apply(&cc.egui_ctx, theme);
        let current_colors = *theme.colors();

        let ctx = cc.egui_ctx.clone();
        let session = Arc::new(Session::new(move || {
            ctx.request_repaint();
        }));
        session.sound().set_volume(settings.alert_volume);
        // The library default is off (tests must not write into ~/.lunaruav/tlogs); the app opts in.
        session.set_tlog_enabled(settings.tlog_enabled);
        session.init_share_config(settings.share.clone());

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
                            let (target, resolved_opt) = resolve_startup_connect_link(&link);
                            if let Some(resolved) = resolved_opt {
                                cli.connect = Some(resolved);
                            }
                            session.connect(&target, cli.connect_key.as_deref());
                        }
                    }
                    Err(err) => {
                        tracing::error!(%err, user = %user, "CLI login failed");
                    }
                }
            }
        } else if let Some(link) = cli.connect.clone() {
            let (target, resolved_opt) = resolve_startup_connect_link(&link);
            if let Some(resolved) = resolved_opt {
                cli.connect = Some(resolved);
            }
            session.connect(&target, cli.connect_key.as_deref());
        }

        // Draft only: nothing is sent to the vehicle until the user presses Upload.
        if let Some(path) = &cli.plan_file {
            match std::fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|s| lunar_app::mission::parse_plan_json(&s).map_err(|e| e.to_string()))
            {
                Ok(draft) => session.set_mission_draft(draft),
                Err(err) => {
                    tracing::warn!(%err, path = %path.display(), "Could not load --plan file")
                }
            }
        }

        let map_state = MapState::new(&cc.egui_ctx);
        let plan_page_state = PlanPageState::new(&cc.egui_ctx);
        let mut connection_bar_state = ConnectionBarState::default();
        #[cfg(target_os = "android")]
        {
            connection_bar_state.selected_port_key = "udp".to_string();
            connection_bar_state.network_address = "0.0.0.0:14550".to_string();
        }
        connection_bar_state.initialize_from_settings(&settings);

        let start_page = cli.page.unwrap_or(Page::Fly);

        let plugin_manager = if let Some(handle) = session.runtime_handle() {
            PluginManager::with_handle(handle)
        } else {
            PluginManager::new()
        };
        plugin_manager.start_telemetry_pump(session.snapshot_source());
        #[cfg(not(target_os = "android"))]
        plugin_manager.start_all();

        let sim_repaint_ctx = cc.egui_ctx.clone();
        let sim_manager = SimManager::new(session.runtime_handle(), move || {
            sim_repaint_ctx.request_repaint();
        });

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

        let joystick = JoystickManager::new();
        let skip_splash = cli.screenshot.is_some() || cli.record.is_some() || cli.no_splash;

        crate::demo::set_active(cli.demo.is_some());
        let record_state = cli.record.clone().map(|dir| {
            let fps = cli.record_fps.max(1);
            let secs = if cli.record_secs_explicit {
                cli.record_secs
            } else if let Some(demo_script) = cli.demo {
                demo_script.duration_secs() + cli.demo_delay
            } else {
                cli.record_secs
            };
            let total_frames = ((secs * fps as f64).ceil() as u64).max(1);
            RecordState {
                frame_index: 0,
                total_frames,
                fps,
                awaiting_screenshot: false,
                finished: false,
                writer: crate::demo::FrameWriter::new(dir),
            }
        });
        let demo_runner = cli.demo.map(crate::demo::DemoRunner::new);

        let mut update_ui = crate::widgets::shared::UpdateUiState::default();
        if cli.screenshot.is_none()
            && cli.record.is_none()
            && lunar_app::updates::should_auto_check(
                settings.check_updates,
                settings.last_update_check,
                lunar_app::updates::current_epoch_secs(),
            )
        {
            update_ui.start_check(
                session.runtime_handle(),
                settings.include_prereleases,
                false,
                &cc.egui_ctx,
            );
        }

        Self {
            session,
            plugin_manager,
            plugin_alert_limiter: PluginAlertLimiter::new(),
            sim_manager,
            user_store,
            remote,
            login_state: LoginScreenState::default(),
            pre_login_zoom: None,
            pending_connect,
            map_state,
            fly_page_state: FlyPageState {
                edit_mode: cli.edit_layout,
                ..FlyPageState::default()
            },
            plan_page_state,
            setup_page_state: {
                let mut s = SetupPageState::default();
                if let Some(&step) = cli
                    .setup_step
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|i| lunar_app::SetupStep::ALL.get(i))
                {
                    s.active_step = step;
                }
                s
            },
            params_page_state: ParametersPageState {
                view: if cli.tuning {
                    crate::pages::parameters::ParametersView::Tuning
                } else {
                    crate::pages::parameters::ParametersView::List
                },
                ..ParametersPageState::default()
            },
            analysis_page_state: {
                let mut s = AnalysisPageState::default();
                if let Some(tab) = cli.analysis_tab {
                    s.active_tab = tab;
                }
                s.pending_open = cli.log_file.clone();
                s
            },
            simulation_page_state: SimulationPageState::default(),
            plugins_page_state: PluginsPageState {
                selected_plugin_id: cli.plugin.clone(),
                detail_tab: cli.plugin_tab.unwrap_or_default(),
                ..PluginsPageState::default()
            },
            settings_page_state: SettingsPageState {
                active_tab: cli.settings_tab.unwrap_or_default(),
                ..SettingsPageState::default()
            },
            messages_window_state: MessagesWindowState::default(),
            current_page: start_page,
            prev_page: start_page,
            page_transition: None,
            connection_bar_state,
            settings,
            layout_store,
            video_view,
            current_video_enabled: video_enabled,
            current_video_url: video_url,
            joystick,
            last_joystick_poll: JoystickPollOutcome::default(),
            show_messages: cli.open_messages,
            topbar_popup: None,
            theme,
            current_colors,
            theme_anim: None,
            close_confirm_dialog: ConfirmDialogState::default(),
            close_confirmed: false,
            reboot_confirm_dialog: ConfirmDialogState::default(),
            update_ui,
            wx_ui: crate::widgets::shared::WxUiState::default(),
            armed_since: None,
            first_frame: true,
            cli,
            splash: SplashState::new(skip_splash),
            screenshot_start: None,
            screenshot_requested: false,
            record_state,
            demo_runner,
            demo_wall_start: None,
            window_corners_applied: false,
        }
    }
}

/// The UI is laid out for at least 1024x600 points. Phones report a high density
/// (often ~2.6 px per point), which leaves only ~770x350 points in landscape, so
/// shrink the zoom until the screen gives the UI that much room (never above 1x).
fn fit_phone_screen(ctx: &Context) {
    let Some(native_ppp) = ctx.native_pixels_per_point() else {
        return;
    };
    #[allow(deprecated)]
    let physical = ctx.screen_rect().size() * ctx.pixels_per_point();
    if physical.x <= 0.0 || physical.y <= 0.0 || native_ppp <= 0.0 {
        return;
    }
    let target_ppp = (physical.x / 1024.0)
        .min(physical.y / 600.0)
        .clamp(1.0, native_ppp);
    let zoom = target_ppp / native_ppp;
    if (ctx.zoom_factor() - zoom).abs() > 0.01 {
        ctx.set_zoom_factor(zoom);
        ctx.request_repaint();
    }
}

impl App for LunarGcsApp {
    fn raw_input_hook(&mut self, ctx: &Context, raw_input: &mut egui::RawInput) {
        let screen_rect = raw_input
            .screen_rect
            .filter(|r| r.is_positive())
            .unwrap_or_else(|| {
                let r = ctx.content_rect();
                if r.is_positive() {
                    r
                } else {
                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))
                }
            });

        if let Some(rec) = &mut self.record_state {
            if self.demo_runner.is_some() {
                raw_input.events.retain(|e| {
                    !matches!(
                        e,
                        egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }
                    )
                });
            }

            if rec.finished {
                raw_input.time = Some(rec.frame_index as f64 / rec.fps as f64);
                raw_input.predicted_dt = 1.0 / rec.fps as f32;
                return;
            }

            let mut captured = None;
            for ev in &raw_input.events {
                if let egui::Event::Screenshot { image, .. } = ev {
                    captured = Some(Arc::clone(image));
                }
            }

            if rec.awaiting_screenshot {
                if let Some(image) = captured {
                    let frame_number = rec.frame_index + 1;
                    rec.writer.send_frame(frame_number, image);
                    rec.frame_index += 1;
                    rec.awaiting_screenshot = false;
                    if rec.frame_index >= rec.total_frames {
                        rec.finished = true;
                        rec.writer.finish();
                        self.close_confirmed = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        raw_input.time = Some(rec.frame_index as f64 / rec.fps as f64);
                        raw_input.predicted_dt = 1.0 / rec.fps as f32;
                        return;
                    }
                } else {
                    raw_input.time = Some(rec.frame_index as f64 / rec.fps as f64);
                    raw_input.predicted_dt = 1.0 / rec.fps as f32;
                    return;
                }
            }

            let virtual_t = rec.frame_index as f64 / rec.fps as f64;
            raw_input.time = Some(virtual_t);
            raw_input.predicted_dt = 1.0 / rec.fps as f32;
            let demo_t = virtual_t - self.cli.demo_delay;
            if demo_t >= 0.0
                && let Some(demo) = &mut self.demo_runner
            {
                demo.step(ctx, demo_t, screen_rect, &mut raw_input.events);
            }
        } else if let Some(demo) = &mut self.demo_runner {
            let start = *self.demo_wall_start.get_or_insert_with(Instant::now);
            let t_s = start.elapsed().as_secs_f64() - self.cli.demo_delay;
            if t_s >= 0.0 {
                demo.step(ctx, t_s, screen_rect, &mut raw_input.events);
            }
        }
    }

    fn update(&mut self, ctx: &Context, frame: &mut Frame) {
        crate::widgets::shared::begin_frame(ctx);
        crate::demo::begin_frame(ctx);
        if cfg!(target_os = "android") {
            fit_phone_screen(ctx);
        }
        let motion_disabled = if self.cli.record.is_some() {
            false
        } else {
            self.settings.reduce_motion || self.cli.screenshot.is_some()
        };
        theme::sync_motion_style(ctx, motion_disabled);

        if !self.window_corners_applied {
            crate::window_corners::apply_rounded_corners(frame);
            self.window_corners_applied = true;
        }
        self.remote.poll(&self.session);
        if self.remote.is_starting() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.remote.is_running() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        // Drain pending host calls from running plugins each frame
        self.plugin_manager.drain_host_calls(&self.session);
        let notices = self.plugin_manager.take_ui_notices();
        if !notices.is_empty() {
            let now = Instant::now();
            for notice in notices {
                let decision = self.plugin_alert_limiter.admit(&notice, now);
                if self.settings.plugin_alert_toasts && decision.toast {
                    let kind = match notice.level {
                        NoticeLevel::Info => crate::widgets::shared::ToastKind::Success,
                        NoticeLevel::Warning => crate::widgets::shared::ToastKind::Warning,
                        NoticeLevel::Error => crate::widgets::shared::ToastKind::Error,
                    };
                    self.fly_page_state
                        .toasts
                        .push_kind(kind, format!("{}: {}", notice.plugin_name, notice.text));
                }
                if self.settings.plugin_alert_voice && decision.speak {
                    self.session.sound().speak(&notice.text);
                }
            }
        }

        // Connect GCS automatically when the built-in SITL simulator becomes ready
        if let Some(sim_link) = self.sim_manager.take_pending_connect() {
            self.session.connect(&sim_link, None);
        }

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

            // Unattended screenshot run: skip the "vehicle is armed" close guard, which
            // otherwise kept the process (and its .tlog recording) running after the capture.
            self.close_confirmed = true;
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

        // Keep floating map panel opacity synchronized with current settings
        theme::set_panel_opacity(self.settings.panel_opacity);

        // Apply dynamic theme changes if altered in Settings or Top Bar
        let theme_now = ctx.input(|i| i.time);
        let desired_theme = match self.settings.theme {
            ThemeSetting::Light => Theme::Light,
            ThemeSetting::Dark => Theme::Dark,
        };
        if self.theme != desired_theme {
            let target_dark = desired_theme == Theme::Dark;
            if motion_disabled {
                self.theme = desired_theme;
                self.current_colors = *desired_theme.colors();
                self.theme_anim = None;
                theme::apply_colors(ctx, &self.current_colors, target_dark);
            } else {
                let from_dark = self.theme == Theme::Dark;
                self.theme = desired_theme;
                self.theme_anim = Some(ThemeTransition {
                    from: self.current_colors,
                    to: *desired_theme.colors(),
                    started_at: theme_now,
                    from_dark,
                    target_dark,
                });
            }
        }

        if let Some(anim) = self.theme_anim {
            let raw_t = ((theme_now - anim.started_at).max(0.0) as f32 / THEME_TRANSITION_SECS)
                .clamp(0.0, 1.0);
            if raw_t >= 1.0 {
                self.current_colors = anim.to;
                theme::apply_colors(ctx, &self.current_colors, anim.target_dark);
                self.theme_anim = None;
            } else {
                let eased = ease_in_out_cubic(raw_t);
                let dark = if raw_t >= 0.5 {
                    anim.target_dark
                } else {
                    anim.from_dark
                };
                self.current_colors = theme::lerp_colors(&anim.from, &anim.to, eased);
                theme::apply_colors(ctx, &self.current_colors, dark);
                ctx.request_repaint();
            }
        }

        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        paint_moonlight_background(ctx, &self.current_colors);
        let mut snapshot = self.session.snapshot();

        // Poll joystick every frame, feed live axes to the 20 Hz session task, and handle auto-stops.
        let joy_poll = self.joystick.poll(
            &self.settings,
            snapshot.status == SessionStatus::Connected,
            self.session.can_flight_control(),
        );
        if self.session.is_manual_control_active() {
            if joy_poll.active_device_disconnected {
                self.session
                    .stop_manual_control_reason(ManualControlStopReason::DeviceDisconnected);
            } else if let Some(axes) = joy_poll.mapped_axes {
                self.session
                    .set_manual_axes(axes.roll, axes.pitch, axes.thr, axes.yaw);
            } else {
                self.session
                    .stop_manual_control_reason(ManualControlStopReason::DeviceDisconnected);
            }
        } else if let Some(axes) = joy_poll.mapped_axes {
            self.session
                .set_manual_axes(axes.roll, axes.pitch, axes.thr, axes.yaw);
        }

        for stop_reason in self.session.poll_manual_control_stops() {
            let (is_err, msg_key) = match stop_reason {
                ManualControlStopReason::UserDisabled => (false, Key::JoystickToastDisabled),
                ManualControlStopReason::DeviceDisconnected => {
                    (true, Key::JoystickToastDeviceDisconnected)
                }
                ManualControlStopReason::LinkLost => (true, Key::JoystickToastLinkLost),
                ManualControlStopReason::Disconnected => {
                    (true, Key::JoystickToastVehicleDisconnected)
                }
                ManualControlStopReason::VehicleChanged => (true, Key::JoystickToastVehicleChanged),
                ManualControlStopReason::AxesStale => (true, Key::JoystickToastAxesStale),
                ManualControlStopReason::SendFailed => (true, Key::JoystickToastSendFailed),
            };
            self.fly_page_state.add_toast(is_err, i18n::t(msg_key));
            snapshot.manual_control_active = false;
        }

        let joy_active = self.session.is_manual_control_active();
        snapshot.manual_control_active = joy_active;
        crate::widgets::shared::set_joystick_ui_state(
            ctx,
            crate::widgets::shared::JoystickUiState {
                active: joy_active,
                gate_blocker: joy_poll.gate_blocker.map(|b| b.message().to_string()),
            },
        );
        self.last_joystick_poll = joy_poll;

        if joy_active {
            ctx.request_repaint_after(Duration::from_millis(25));
        } else if self.current_page == Page::Settings
            && self.settings_page_state.active_tab == crate::pages::settings::SettingsTab::Joystick
        {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.last_joystick_poll.active_device_connected {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        let is_connected_and_armed =
            snapshot.status == SessionStatus::Connected && snapshot.telemetry.armed == Some(true);
        let is_vehicle_armed = snapshot.telemetry.armed == Some(true);
        self.update_ui.poll(&mut self.settings, is_vehicle_armed);

        if crate::widgets::shared::take_airspace_toggle_request(ctx) {
            self.settings.airspace_enabled = !self.settings.airspace_enabled;
            let _ = self.settings.save();
        }
        self.wx_ui.poll_and_maybe_refresh(
            &self.settings,
            &snapshot,
            self.session.runtime_handle(),
            ctx,
        );
        crate::widgets::shared::set_map_airspace_context(
            ctx,
            crate::widgets::shared::MapAirspaceContext {
                store: self.wx_ui.airspace_store.clone(),
                wx_enabled: self.settings.wx_enabled,
                airspace_enabled: self.settings.airspace_enabled,
                has_fix: self.wx_ui.has_fix(),
                offline: self.wx_ui.offline,
            },
        );

        if ctx.input(|i| i.viewport().close_requested())
            && !self.close_confirmed
            && is_connected_and_armed
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            open_close_guard_dialog(&mut self.close_confirm_dialog);
        }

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
            if self.pre_login_zoom.is_none() && !cfg!(target_os = "android") {
                self.pre_login_zoom = Some(ctx.zoom_factor());
            }
            // On Android `fit_phone_screen` owns the zoom.
            if !cfg!(target_os = "android") && (ctx.zoom_factor() - target).abs() > 0.01 {
                ctx.set_zoom_factor(target);
                ctx.request_repaint();
            }

            let mut logged_in_now = false;
            CentralPanel::default()
                .frame(egui::Frame::NONE.fill(egui::Color32::TRANSPARENT))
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
                        &self.current_colors,
                    );
                });

            // Frameless drag strip and window controls on the login screen.
            let content_rect = ctx.content_rect();
            let drag_w = (content_rect.width() - 120.0).max(0.0);
            if drag_w > 0.0 {
                egui::Area::new(egui::Id::new("login_drag_strip"))
                    .order(egui::Order::Background)
                    .fixed_pos(content_rect.min)
                    .show(ctx, |ui| {
                        let (_, drag_resp) = ui.allocate_exact_size(
                            egui::vec2(drag_w, 44.0),
                            egui::Sense::click_and_drag(),
                        );
                        if drag_resp.double_clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                        } else if drag_resp.drag_started()
                            && ctx.input(|i| i.pointer.primary_down())
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                    });
            }

            let mut login_close_clicked = false;
            egui::Area::new(egui::Id::new("login_window_controls"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-10.0, 10.0))
                .show(ctx, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if render_window_controls(ui, is_maximized, &self.current_colors) {
                            login_close_clicked = true;
                        }
                    });
                });
            if login_close_clicked {
                if is_connected_and_armed {
                    open_close_guard_dialog(&mut self.close_confirm_dialog);
                } else {
                    self.close_confirmed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }

            render_window_resize_and_border(ctx, is_maximized, &self.current_colors);
            handle_close_confirm_dialog(
                ctx,
                &mut self.close_confirm_dialog,
                &mut self.close_confirmed,
                &self.current_colors,
            );

            if logged_in_now {
                let is_admin =
                    self.session.current_user().as_ref().map(|u| u.role) == Some(Role::Admin);
                if is_admin && let Some(link) = self.pending_connect.take() {
                    let (target, resolved_opt) = resolve_startup_connect_link(&link);
                    if let Some(resolved) = resolved_opt {
                        self.cli.connect = Some(resolved);
                    }
                    self.session
                        .connect(&target, self.cli.connect_key.as_deref());
                }
                ctx.request_repaint();
            }

            self.splash.render(
                ctx,
                &self.current_colors,
                motion_disabled,
                matches!(
                    snapshot.status,
                    SessionStatus::Connecting | SessionStatus::Waiting
                ),
            );
            self.finish_demo_and_record_frame(ctx);

            return;
        }

        if let Some(z) = self.pre_login_zoom.take() {
            ctx.set_zoom_factor(z);
        }

        let colors = &self.current_colors;

        let multi_sysid = (snapshot.vehicles.len() > 1)
            .then_some(snapshot.active_vehicle_id)
            .flatten();
        crate::widgets::shared::set_multi_vehicle_active_sysid(ctx, multi_sysid);
        for (is_err, msg) in crate::widgets::shared::take_pending_toasts(ctx) {
            self.fly_page_state.add_toast(is_err, msg);
        }
        if let Some(notice) = crate::widgets::file_dialog::take_android_notice() {
            self.fly_page_state.add_toast(false, notice);
        }

        // Track flight time since armed
        if snapshot.telemetry.armed == Some(true) {
            if self.armed_since.is_none() {
                self.armed_since = Some(Instant::now());
            }
            if self.current_page != Page::Fly && self.fly_page_state.edit_mode {
                self.fly_page_state.edit_mode = false;
                self.fly_page_state.editor_state.reset_transient();
                if !self.settings.no_save
                    && let Err(err) = self.layout_store.save()
                {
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
            alert_strip_text = i18n::alert_link_lost(secs);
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
        let mut close_clicked = false;
        let top_panel_resp = TopBottomPanel::top("top_bar")
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin {
                        left: 10,
                        right: 10,
                        top: 10,
                        bottom: 8,
                    }),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

                if render_top_bar(
                    ui,
                    &self.session,
                    &snapshot,
                    &mut self.connection_bar_state,
                    &mut self.settings,
                    &mut self.current_page,
                    &mut self.show_messages,
                    self.cli.connect.as_deref(),
                    is_maximized,
                    colors,
                ) {
                    close_clicked = true;
                }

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
                                        let close_resp = crate::widgets::shared::animated_button(
                                            ui,
                                            i18n::t(Key::Close),
                                            crate::widgets::shared::AnimatedButtonStyle {
                                                fill: colors.surface,
                                                hover_fill: colors.surface_hover,
                                                stroke: egui::Stroke::new(1.0_f32, colors.border),
                                                hover_stroke: egui::Stroke::new(
                                                    1.0_f32,
                                                    colors.border,
                                                ),
                                                fg: colors.fg,
                                                hover_fg: colors.fg,
                                                ripple_color: colors.fg,
                                                font: crate::theme::font_meta(),
                                                corner_radius_px: 255.0,
                                                min_size: egui::vec2(0.0, 22.0),
                                                padding: egui::vec2(10.0, 3.0),
                                                enabled: true,
                                            },
                                        );
                                        if close_resp.clicked() {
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

                if let Some(reason) = &snapshot.reboot_required {
                    ui.add_space(8.0);
                    let reboot_text = i18n::reboot_required_banner(reason);
                    let btn_text = i18n::t(Key::RebootNowBtn);
                    let is_connected = snapshot.status == SessionStatus::Connected;
                    let is_armed = snapshot.telemetry.armed == Some(true);
                    let can_reboot = is_connected && !is_armed;
                    let disabled_tip = if is_armed {
                        i18n::t(Key::RebootDisarmFirst)
                    } else {
                        i18n::t(Key::FlyConnectFirst)
                    };

                    egui::Frame::NONE
                        .fill(colors.warn_bg)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(12, 0))
                        .show(ui, |ui| {
                            let full_w = crate::widgets::shared::non_neg(ui.available_width());
                            ui.set_width(full_w);
                            ui.set_height(32.0);
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                                let btn_w = ui
                                    .painter()
                                    .layout_no_wrap(
                                        btn_text.to_string(),
                                        crate::theme::font_meta(),
                                        colors.fg,
                                    )
                                    .size()
                                    .x
                                    + 24.0;
                                let left_w = (full_w - btn_w - 8.0).max(0.0);

                                ui.allocate_ui_with_layout(
                                    egui::vec2(left_w, 32.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_clip_rect(ui.max_rect());
                                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                                        ui.label(
                                            egui::RichText::new(crate::icons::WARNING)
                                                .size(15.0)
                                                .color(colors.warn),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&reboot_text)
                                                    .font(crate::theme::font_body())
                                                    .color(colors.fg),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(&reboot_text);
                                    },
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (fill, hover_fill, stroke, fg) = if can_reboot {
                                            (
                                                colors.surface,
                                                colors.surface_hover,
                                                egui::Stroke::new(1.0_f32, colors.border),
                                                colors.fg,
                                            )
                                        } else {
                                            (
                                                colors.surface.gamma_multiply(0.55),
                                                colors.surface.gamma_multiply(0.55),
                                                egui::Stroke::new(
                                                    1.0_f32,
                                                    colors.border.gamma_multiply(0.55),
                                                ),
                                                colors.fg_muted.gamma_multiply(0.45),
                                            )
                                        };
                                        let mut reboot_resp =
                                            crate::widgets::shared::animated_button(
                                                ui,
                                                btn_text,
                                                crate::widgets::shared::AnimatedButtonStyle {
                                                    fill,
                                                    hover_fill,
                                                    stroke,
                                                    hover_stroke: stroke,
                                                    fg,
                                                    hover_fg: fg,
                                                    ripple_color: fg,
                                                    font: crate::theme::font_meta(),
                                                    corner_radius_px: 255.0,
                                                    min_size: egui::vec2(0.0, 22.0),
                                                    padding: egui::vec2(10.0, 3.0),
                                                    enabled: can_reboot,
                                                },
                                            );
                                        if !can_reboot {
                                            reboot_resp = reboot_resp
                                                .on_disabled_hover_text(disabled_tip)
                                                .on_hover_text(disabled_tip);
                                        }
                                        if reboot_resp.clicked() && can_reboot {
                                            self.reboot_confirm_dialog.open(
                                                "reboot_autopilot",
                                                i18n::t(Key::RebootConfirmTitle),
                                                i18n::t(Key::RebootConfirmDesc),
                                                false,
                                            );
                                        }
                                    },
                                );
                            });
                        });
                }

                if let Some(update_info) = self.update_ui.available_info().cloned()
                    && !self.update_ui.banner_dismissed
                {
                    ui.add_space(8.0);
                    let update_text = i18n::update_banner_title(&update_info.version);
                    let view_label = i18n::t(Key::SettingsUpdateViewBtn);
                    let close_label = i18n::t(Key::Close);
                    egui::Frame::NONE
                        .fill(colors.info_bg)
                        .stroke(egui::Stroke::new(1.0_f32, colors.border))
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(12, 0))
                        .show(ui, |ui| {
                            ui.set_width(crate::widgets::shared::non_neg(ui.available_width()));
                            ui.set_height(32.0);
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                                ui.label(
                                    egui::RichText::new(crate::icons::DOWNLOAD)
                                        .size(15.0)
                                        .color(colors.info),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&update_text)
                                            .font(crate::theme::font_body())
                                            .color(colors.fg),
                                    )
                                    .truncate(),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
                                        let close_resp = crate::widgets::shared::animated_button(
                                            ui,
                                            close_label,
                                            crate::widgets::shared::AnimatedButtonStyle {
                                                fill: colors.surface,
                                                hover_fill: colors.surface_hover,
                                                stroke: egui::Stroke::new(1.0_f32, colors.border),
                                                hover_stroke: egui::Stroke::new(
                                                    1.0_f32,
                                                    colors.border,
                                                ),
                                                fg: colors.fg,
                                                hover_fg: colors.fg,
                                                ripple_color: colors.fg,
                                                font: crate::theme::font_meta(),
                                                corner_radius_px: 255.0,
                                                min_size: egui::vec2(0.0, 22.0),
                                                padding: egui::vec2(10.0, 3.0),
                                                enabled: true,
                                            },
                                        );
                                        if close_resp.clicked() {
                                            self.update_ui.banner_dismissed = true;
                                        }

                                        let view_resp = crate::widgets::shared::animated_button(
                                            ui,
                                            view_label,
                                            crate::widgets::shared::AnimatedButtonStyle {
                                                fill: colors.accent,
                                                hover_fill: theme::lerp_color(
                                                    colors.accent,
                                                    egui::Color32::WHITE,
                                                    0.08,
                                                ),
                                                stroke: egui::Stroke::NONE,
                                                hover_stroke: egui::Stroke::NONE,
                                                fg: colors.accent_fg,
                                                hover_fg: colors.accent_fg,
                                                ripple_color: colors.accent_fg,
                                                font: crate::theme::font_meta(),
                                                corner_radius_px: 255.0,
                                                min_size: egui::vec2(0.0, 22.0),
                                                padding: egui::vec2(10.0, 3.0),
                                                enabled: true,
                                            },
                                        );
                                        if view_resp.clicked() {
                                            self.update_ui.request_open_modal(
                                                is_vehicle_armed,
                                                &mut self.fly_page_state.toasts,
                                            );
                                        }
                                    },
                                );
                            });
                        });
                }
            });

        // 3. Central area: active page routing (10 px side/bottom margins on all pages)
        let now_time = ctx.input(|i| i.time);
        let in_flight = if motion_disabled {
            self.page_transition = None;
            None
        } else if let Some(tr) = self.page_transition {
            let elapsed = (now_time - tr.started_at).max(0.0);
            if elapsed < PAGE_TRANSITION_SECS {
                let raw_t = (elapsed / PAGE_TRANSITION_SECS) as f32;
                let eased = theme::ease_out_quint(raw_t);
                Some((
                    tr.start_opacity + (1.0 - tr.start_opacity) * eased,
                    tr.start_dx * (1.0 - eased),
                    tr.start_scale + (1.0 - tr.start_scale) * eased,
                ))
            } else {
                self.page_transition = None;
                None
            }
        } else {
            None
        };

        if self.current_page != self.prev_page {
            let new_idx = page_index(self.current_page);
            let old_idx = page_index(self.prev_page);
            let dir = if new_idx > old_idx { 1.0_f32 } else { -1.0_f32 };
            self.prev_page = self.current_page;
            if motion_disabled {
                self.page_transition = None;
            } else {
                let tab_x = ctx.data(|d| {
                    d.get_temp::<f32>(crate::widgets::nav_rail::nav_tab_x_id(self.current_page))
                });
                let (start_opacity, start_dx, start_scale) = match in_flight {
                    Some((op, dx, sc)) => (op, dx, sc),
                    None => (0.0, dir * PAGE_SLIDE_PX, PAGE_SCALE_START),
                };
                self.page_transition = Some(PageTransitionState {
                    started_at: now_time,
                    start_opacity,
                    start_dx,
                    start_scale,
                    tab_x,
                });
            }
        }

        let page_transition = if motion_disabled {
            self.page_transition = None;
            None
        } else if let Some(tr) = self.page_transition {
            let elapsed = (now_time - tr.started_at).max(0.0);
            if elapsed < PAGE_TRANSITION_SECS {
                let raw_t = (elapsed / PAGE_TRANSITION_SECS) as f32;
                let eased = theme::ease_out_quint(raw_t);
                let opacity = tr.start_opacity + (1.0 - tr.start_opacity) * eased;
                let dx = tr.start_dx * (1.0 - eased);
                let scale = tr.start_scale + (1.0 - tr.start_scale) * eased;

                // Soft 2 px accent sweep on the header bottom edge from clicked tab toward center.
                let top_rect = top_panel_resp.response.rect;
                if top_rect.is_positive() {
                    let origin_x = tr.tab_x.unwrap_or_else(|| top_rect.center().x);
                    let center_x = top_rect.center().x;
                    let delta = center_x - origin_x;
                    let (x0, x1) = if delta.abs() < 4.0 {
                        (origin_x - 72.0 * eased, origin_x + 72.0 * eased)
                    } else {
                        let s = delta.signum();
                        let head = origin_x + (delta + s * 48.0) * eased;
                        let tail = origin_x + (delta - s * 48.0) * (raw_t * raw_t);
                        (head.min(tail), head.max(tail))
                    };
                    let x0 = x0.clamp(top_rect.min.x, top_rect.max.x);
                    let x1 = x1.clamp(top_rect.min.x, top_rect.max.x);
                    let fade = (1.0 - raw_t).clamp(0.0, 1.0) * 0.85;
                    if x1 > x0 && fade > 0.005 {
                        let sweep_rect = egui::Rect::from_min_max(
                            egui::pos2(x0, top_rect.max.y - 2.0),
                            egui::pos2(x1, top_rect.max.y),
                        );
                        let sweep_painter = ctx.layer_painter(egui::LayerId::new(
                            egui::Order::Foreground,
                            egui::Id::new("page_transition_sweep"),
                        ));
                        sweep_painter.rect_filled(
                            sweep_rect,
                            egui::CornerRadius::same(1),
                            self.current_colors.accent.gamma_multiply(fade),
                        );
                    }
                }

                ctx.request_repaint();
                Some((opacity, dx, scale))
            } else {
                self.page_transition = None;
                None
            }
        } else {
            None
        };

        let frame = egui::Frame::NONE
            .fill(egui::Color32::TRANSPARENT)
            .inner_margin(egui::Margin {
                left: 10,
                right: 10,
                top: 0,
                bottom: 10,
            });
        CentralPanel::default().frame(frame).show(ctx, |ui| {
            if let Some((opacity, dx, scale)) = page_transition {
                let orig_rect = ui.available_rect_before_wrap();
                ui.set_clip_rect(orig_rect);
                let center = orig_rect.center();
                let transform = egui::emath::TSTransform::new(
                    center.to_vec2() * (1.0 - scale) + egui::vec2(dx, 0.0),
                    scale,
                );
                ui.scope(|ui| {
                    ui.set_clip_rect(orig_rect);
                    ui.multiply_opacity(opacity);
                    ui.with_visual_transform(transform, |ui| {
                        self.render_active_page(ui, ctx, &snapshot);
                    });
                });
            } else {
                self.render_active_page(ui, ctx, &snapshot);
            }
        });

        if matches!(self.current_page, Page::Fly | Page::Plan) {
            self.splash.mark_map_frame_drawn();
        }

        if self.current_page != self.prev_page {
            ctx.request_repaint();
        }

        // 4. Collapsible Messages window
        render_messages_window(
            ctx,
            &self.session,
            &snapshot,
            &mut self.messages_window_state,
            &mut self.show_messages,
            &self.current_colors,
        );

        if self.current_page != Page::Fly {
            self.fly_page_state.prune_toasts();
            crate::widgets::shared::render_toasts(
                ctx,
                egui::Id::new("app_toast_notification_layer"),
                &mut self.fly_page_state.toasts,
                ctx.content_rect(),
                &self.current_colors,
            );
        }

        if close_clicked {
            if is_connected_and_armed {
                open_close_guard_dialog(&mut self.close_confirm_dialog);
            } else {
                self.close_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        render_window_resize_and_border(ctx, is_maximized, &self.current_colors);
        handle_close_confirm_dialog(
            ctx,
            &mut self.close_confirm_dialog,
            &mut self.close_confirmed,
            &self.current_colors,
        );
        if let DialogResult::Confirmed {
            action_id: "reboot_autopilot",
            ..
        } = render_confirm_dialog(ctx, &mut self.reboot_confirm_dialog, &self.current_colors)
            && snapshot.status == SessionStatus::Connected
            && snapshot.telemetry.armed != Some(true)
        {
            self.session.setup_reboot_autopilot();
        }

        if self.update_ui.modal_open
            && !is_vehicle_armed
            && let Some(update_info) = self.update_ui.available_info().cloned()
        {
            render_update_modal(
                ctx,
                &update_info,
                &mut self.update_ui,
                &mut self.settings,
                &self.current_colors,
            );
        }

        self.splash.render(
            ctx,
            &self.current_colors,
            motion_disabled,
            matches!(
                snapshot.status,
                SessionStatus::Connecting | SessionStatus::Waiting
            ),
        );
        self.finish_demo_and_record_frame(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(rec) = &mut self.record_state {
            rec.writer.finish();
        }
        crate::demo::set_active(false);
        self.session.stop_manual_control();
        if !self.settings.no_save {
            let _ = self.layout_store.save();
        }
        self.sim_manager.stop_blocking(Duration::from_millis(500));
        self.video_view.stop();
        self.remote.stop_server(&self.session);
        self.plugin_manager.stop_all();
    }
}

impl LunarGcsApp {
    fn finish_demo_and_record_frame(&mut self, ctx: &Context) {
        if let Some(demo) = &self.demo_runner {
            demo.draw_cursor_overlay(ctx, &self.current_colors);
            if self.record_state.is_none() && !demo.is_finished() {
                ctx.request_repaint();
            }
        }
        if let Some(rec) = &mut self.record_state {
            if rec.finished {
                self.close_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if !rec.awaiting_screenshot {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                rec.awaiting_screenshot = true;
                ctx.request_repaint();
            } else {
                ctx.request_repaint();
            }
        }
    }

    fn render_active_page(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        snapshot: &lunar_app::session::SessionSnapshot,
    ) {
        let colors = &self.current_colors;
        match self.current_page {
            Page::Fly => {
                let video_enabled = self.cli.video.is_some() || self.settings.video_enabled;
                render_fly_page(
                    ui,
                    &mut self.fly_page_state,
                    &mut self.layout_store,
                    &self.session,
                    snapshot,
                    &mut self.map_state,
                    self.armed_since,
                    &self.settings,
                    &mut self.wx_ui,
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
                    snapshot,
                    &self.settings,
                    &self.wx_ui,
                    colors,
                );
            }
            Page::Weather => {
                render_weather_page(
                    ui,
                    &mut self.wx_ui,
                    &mut self.settings,
                    &self.session,
                    snapshot,
                    colors,
                );
            }
            Page::Setup => {
                render_setup_page(
                    ui,
                    &mut self.setup_page_state,
                    &self.session,
                    snapshot,
                    colors,
                    ctx,
                );
            }
            Page::Parameters => {
                render_parameters_page(
                    ui,
                    &mut self.params_page_state,
                    &self.session,
                    snapshot,
                    colors,
                );
            }
            Page::Analysis => {
                render_analysis_page(
                    ui,
                    &mut self.analysis_page_state,
                    &self.session,
                    snapshot,
                    &self.settings,
                    &mut self.map_state,
                    &self.plugin_manager,
                    colors,
                );
            }
            Page::Simulation => {
                render_simulation_page(
                    ui,
                    &mut self.simulation_page_state,
                    &self.sim_manager,
                    &self.session,
                    snapshot,
                    &mut self.map_state,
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
                    &mut self.settings,
                    &mut self.fly_page_state.toasts,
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
                    &self.joystick,
                    &self.last_joystick_poll,
                    &mut self.update_ui,
                    snapshot.telemetry.armed == Some(true),
                    &mut self.fly_page_state.toasts,
                    colors,
                );
            }
        }
    }
}

impl Drop for LunarGcsApp {
    fn drop(&mut self) {
        if let Some(rec) = &mut self.record_state {
            rec.writer.finish();
        }
        crate::demo::set_active(false);
        self.session.stop_rtk();
        self.session.stop_manual_control();
        self.sim_manager.stop_blocking(Duration::from_millis(500));
        self.video_view.stop();
        self.remote.stop_server(&self.session);
        self.plugin_manager.stop_all();
    }
}

fn build_moonlight_glow_mesh(rect: egui::Rect, moon_soft: egui::Color32) -> Option<egui::Mesh> {
    if !rect.is_positive() || moon_soft.a() == 0 {
        return None;
    }

    let origin = egui::pos2(rect.max.x, rect.min.y);
    let radius = rect.width().max(rect.height()) * 0.65;
    if radius <= 1.0 {
        return None;
    }

    const SEGMENTS: usize = 16;
    const RINGS: [(f32, f32); 3] = [(0.35, 0.45), (0.70, 0.12), (1.0, 0.0)];

    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(origin, moon_soft);

    for &(r_frac, alpha_scale) in &RINGS {
        let r = radius * r_frac;
        let col = if alpha_scale <= 0.0 {
            egui::Color32::TRANSPARENT
        } else {
            moon_soft.gamma_multiply(alpha_scale)
        };
        for i in 0..=SEGMENTS {
            let t = i as f32 / SEGMENTS as f32;
            let angle = std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_2 * t;
            let pos = egui::pos2(origin.x + angle.cos() * r, origin.y + angle.sin() * r);
            mesh.colored_vertex(pos, col);
        }
    }

    let ring_stride = (SEGMENTS + 1) as u32;
    for i in 0..SEGMENTS as u32 {
        mesh.add_triangle(0, 1 + i, 1 + i + 1);
    }
    for ring_idx in 0..2_u32 {
        let r0 = 1 + ring_idx * ring_stride;
        let r1 = 1 + (ring_idx + 1) * ring_stride;
        for i in 0..SEGMENTS as u32 {
            let a = r0 + i;
            let b = r0 + i + 1;
            let c = r1 + i;
            let d = r1 + i + 1;
            mesh.add_triangle(a, c, b);
            mesh.add_triangle(b, c, d);
        }
    }

    Some(mesh)
}

fn paint_moonlight_background(ctx: &Context, colors: &ThemeColors) {
    let rect = ctx.content_rect();
    if !rect.is_positive() {
        return;
    }
    let painter = ctx
        .layer_painter(egui::LayerId::background())
        .with_clip_rect(rect);

    painter.rect_filled(rect, egui::CornerRadius::ZERO, colors.bg);
    if let Some(mesh) = build_moonlight_glow_mesh(rect, colors.moon_soft) {
        painter.add(egui::Shape::mesh(Arc::new(mesh)));
    }
}

fn resolve_startup_connect_link(link: &str) -> (String, Option<String>) {
    match lunar_app::session::resolve_auto_serial_link(link) {
        Ok(resolved) => {
            if resolved != link {
                (resolved.clone(), Some(resolved))
            } else {
                (resolved, None)
            }
        }
        Err(_) => (link.to_string(), None),
    }
}

fn open_close_guard_dialog(dialog: &mut ConfirmDialogState) {
    // `confirm_dialog.rs` styles `delete_*` actions with `danger_solid`.
    dialog.open(
        "delete_close_app",
        i18n::t(Key::CloseGuardTitle),
        i18n::t(Key::CloseGuardConsequence),
        false,
    );
}

fn handle_close_confirm_dialog(
    ctx: &Context,
    dialog: &mut ConfirmDialogState,
    close_confirmed: &mut bool,
    colors: &ThemeColors,
) {
    if let DialogResult::Confirmed {
        action_id: "delete_close_app",
        ..
    } = render_confirm_dialog(ctx, dialog, colors)
    {
        *close_confirmed = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn render_update_modal(
    ctx: &Context,
    info: &lunar_app::updates::UpdateInfo,
    update_ui: &mut crate::widgets::shared::UpdateUiState,
    settings: &mut AppSettings,
    colors: &ThemeColors,
) {
    let title = i18n::update_banner_title(&info.version);
    let mut close_modal = false;

    let res = crate::widgets::shared::modal_with(
        ctx,
        colors,
        &crate::widgets::shared::ModalSpec {
            id: egui::Id::new("app_update_notes_modal"),
            title: &title,
            width: 480.0,
            tone: crate::widgets::shared::ModalTone::Neutral,
            action_label: None,
            action_enabled: true,
            allow_enter_confirm: false,
        },
        |ui| {
            let notes = info.notes_md.trim();
            egui::ScrollArea::vertical()
                .id_salt("app_update_notes_scroll")
                .max_height(240.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(crate::widgets::shared::non_neg(ui.available_width()));
                    if notes.is_empty() {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(i18n::t(Key::UpdateNoNotes))
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            )
                            .wrap(),
                        );
                    } else {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(notes)
                                    .font(theme::font_body())
                                    .color(colors.fg),
                            )
                            .wrap(),
                        );
                    }
                });

            if let Some(err) = &update_ui.browser_error {
                ui.add_space(10.0);
                crate::widgets::shared::callout(
                    ui,
                    colors,
                    crate::widgets::shared::BadgeTone::Danger,
                    crate::icons::WARNING,
                    err,
                );
            }

            ui.add_space(16.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);

                if crate::widgets::shared::primary_button(
                    ui,
                    colors,
                    i18n::t(Key::UpdateOpenReleasePage),
                )
                .clicked()
                {
                    #[cfg(not(target_os = "android"))]
                    match crate::widgets::shared::open_external_url(&info.html_url) {
                        Ok(()) => {
                            update_ui.browser_error = None;
                        }
                        Err(err) => {
                            update_ui.browser_error = Some(err);
                        }
                    }
                    #[cfg(target_os = "android")]
                    {
                        update_ui.browser_error =
                            Some(i18n::android_browser_unsupported().to_string());
                    }
                }

                if crate::widgets::shared::secondary_button(
                    ui,
                    colors,
                    i18n::t(Key::UpdateSkipVersion),
                )
                .clicked()
                {
                    settings.skipped_update_version = Some(info.version.clone());
                    let _ = settings.save();
                    update_ui.banner_dismissed = true;
                    close_modal = true;
                }

                if crate::widgets::shared::secondary_button(ui, colors, i18n::t(Key::Close))
                    .clicked()
                {
                    close_modal = true;
                }
            });
        },
    );

    if close_modal || res == crate::widgets::shared::ModalResult::Cancelled {
        update_ui.modal_open = false;
        update_ui.browser_error = None;
    }
}

fn render_window_resize_and_border(ctx: &Context, is_maximized: bool, colors: &ThemeColors) {
    if is_maximized {
        return;
    }

    let rect = ctx.content_rect();
    let border_painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("frameless_window_border"),
    ));
    border_painter.rect_stroke(
        rect,
        egui::CornerRadius::ZERO,
        egui::Stroke::new(1.0_f32, colors.border),
        egui::StrokeKind::Inside,
    );

    let e = RESIZE_EDGE_PX;
    if rect.width() <= e * 2.0 || rect.height() <= e * 2.0 {
        return;
    }

    let zones = [
        (
            egui::ResizeDirection::NorthWest,
            egui::CursorIcon::ResizeNorthWest,
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.min.x + e, rect.min.y + e)),
        ),
        (
            egui::ResizeDirection::NorthEast,
            egui::CursorIcon::ResizeNorthEast,
            egui::Rect::from_min_max(
                egui::pos2(rect.max.x - e, rect.min.y),
                egui::pos2(rect.max.x, rect.min.y + e),
            ),
        ),
        (
            egui::ResizeDirection::SouthWest,
            egui::CursorIcon::ResizeSouthWest,
            egui::Rect::from_min_max(
                egui::pos2(rect.min.x, rect.max.y - e),
                egui::pos2(rect.min.x + e, rect.max.y),
            ),
        ),
        (
            egui::ResizeDirection::SouthEast,
            egui::CursorIcon::ResizeSouthEast,
            egui::Rect::from_min_max(egui::pos2(rect.max.x - e, rect.max.y - e), rect.max),
        ),
        (
            egui::ResizeDirection::North,
            egui::CursorIcon::ResizeNorth,
            egui::Rect::from_min_max(
                egui::pos2(rect.min.x + e, rect.min.y),
                egui::pos2(rect.max.x - e, rect.min.y + e),
            ),
        ),
        (
            egui::ResizeDirection::South,
            egui::CursorIcon::ResizeSouth,
            egui::Rect::from_min_max(
                egui::pos2(rect.min.x + e, rect.max.y - e),
                egui::pos2(rect.max.x - e, rect.max.y),
            ),
        ),
        (
            egui::ResizeDirection::West,
            egui::CursorIcon::ResizeWest,
            egui::Rect::from_min_max(
                egui::pos2(rect.min.x, rect.min.y + e),
                egui::pos2(rect.min.x + e, rect.max.y - e),
            ),
        ),
        (
            egui::ResizeDirection::East,
            egui::CursorIcon::ResizeEast,
            egui::Rect::from_min_max(
                egui::pos2(rect.max.x - e, rect.min.y + e),
                egui::pos2(rect.max.x, rect.max.y - e),
            ),
        ),
    ];

    egui::Area::new(egui::Id::new("frameless_resize_zones"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            for (idx, (dir, cursor, zone_rect)) in zones.into_iter().enumerate() {
                let resp = ui
                    .interact(
                        zone_rect,
                        ui.id().with(("resize_zone", idx)),
                        egui::Sense::click_and_drag(),
                    )
                    .on_hover_cursor(cursor);
                if resp.drag_started() && ctx.input(|i| i.pointer.primary_down()) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                }
            }
        });
}

fn parse_setup_step_arg(raw: &str) -> Option<usize> {
    let trimmed = raw.trim();
    if let Ok(num) = trimmed.parse::<usize>() {
        return Some(num);
    }
    let step = match trimmed.to_ascii_lowercase().as_str() {
        "firmware" => lunar_app::SetupStep::Firmware,
        "frame" => lunar_app::SetupStep::Frame,
        "accel" | "accelerometer" => lunar_app::SetupStep::Accel,
        "level" | "sensors" => lunar_app::SetupStep::Level,
        "compass" => lunar_app::SetupStep::Compass,
        "rc" | "radio" => lunar_app::SetupStep::Rc,
        "flight-modes" | "flight_modes" | "fltmode" => lunar_app::SetupStep::FlightModes,
        "battery" | "power" => lunar_app::SetupStep::Battery,
        "servo" | "servos" | "servo-outputs" | "servo_outputs" => {
            lunar_app::SetupStep::ServoOutputs
        }
        "failsafe" => lunar_app::SetupStep::Failsafe,
        "motor" | "motor-test" | "motor_test" => lunar_app::SetupStep::MotorTest,
        "esc" => lunar_app::SetupStep::Esc,
        _ => return None,
    };
    Some(step.index() + 1)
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
        assert!(!args_none.no_splash);

        let args_no_splash = parse_cli_args(["--no-splash"]);
        assert!(args_no_splash.no_splash);

        let args_rtk = parse_cli_args(["--settings-tab", "rtk"]);
        assert_eq!(args_rtk.page, Some(Page::Settings));
        assert_eq!(
            args_rtk.settings_tab,
            Some(crate::pages::settings::SettingsTab::Rtk)
        );

        let args_share = parse_cli_args(["--settings-tab", "share"]);
        assert_eq!(args_share.page, Some(Page::Settings));
        assert_eq!(
            args_share.settings_tab,
            Some(crate::pages::settings::SettingsTab::Share)
        );
    }

    #[test]
    fn test_ease_in_out_cubic() {
        assert_eq!(ease_in_out_cubic(-0.5), 0.0);
        assert_eq!(ease_in_out_cubic(0.0), 0.0);
        assert!((ease_in_out_cubic(0.5) - 0.5).abs() < 1e-6);
        assert_eq!(ease_in_out_cubic(1.0), 1.0);
        assert_eq!(ease_in_out_cubic(1.5), 1.0);
        assert!(ease_in_out_cubic(0.25) < 0.25);
        assert!(ease_in_out_cubic(0.75) > 0.75);
    }

    #[test]
    fn test_ease_out_cubic_and_page_order() {
        assert_eq!(ease_out_cubic(-0.5), 0.0);
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert!((ease_out_cubic(0.5) - 0.875).abs() < 1e-6);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_out_cubic(1.5), 1.0);
        assert!(ease_out_cubic(0.25) > 0.25);

        assert!(page_index(Page::Fly) < page_index(Page::Plan));
        assert!(page_index(Page::Plan) < page_index(Page::Weather));
        assert!(page_index(Page::Weather) < page_index(Page::Settings));
        assert_eq!(parse_page_name("weather"), Page::Weather);
        assert_eq!(parse_page_name("wx"), Page::Weather);
    }

    #[test]
    fn test_build_moonlight_glow_mesh() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
        let mesh = build_moonlight_glow_mesh(rect, theme::DARK_COLORS.moon_soft)
            .expect("glow mesh should be generated for non-empty rect");
        assert_eq!(mesh.vertices.len(), 52);
        assert_eq!(mesh.indices.len(), 240);
        for &idx in &mesh.indices {
            assert!((idx as usize) < mesh.vertices.len());
        }
        assert!(
            build_moonlight_glow_mesh(egui::Rect::ZERO, theme::DARK_COLORS.moon_soft).is_none()
        );
    }

    #[test]
    fn test_parse_cli_args_setup_step() {
        assert_eq!(parse_cli_args(["--setup-step", "9"]).setup_step, Some(9));
        assert_eq!(parse_cli_args(["--setup-step=12"]).setup_step, Some(12));
        assert_eq!(
            parse_cli_args(["--setup-step", "servo-outputs"]).setup_step,
            Some(lunar_app::SetupStep::ServoOutputs.index() + 1)
        );
        assert_eq!(
            parse_cli_args(["--setup-step=esc"]).setup_step,
            Some(lunar_app::SetupStep::Esc.index() + 1)
        );
    }

    #[test]
    fn test_parse_cli_args_analysis_tab() {
        let parsed = parse_cli_args(["--analysis-tab", "files"]);
        assert_eq!(parsed.page, Some(Page::Analysis));
        assert_eq!(
            parsed.analysis_tab,
            Some(crate::pages::analysis::AnalysisTab::Files)
        );

        let parsed_eq = parse_cli_args(["--analysis-tab=logs"]);
        assert_eq!(parsed_eq.page, Some(Page::Analysis));
        assert_eq!(
            parsed_eq.analysis_tab,
            Some(crate::pages::analysis::AnalysisTab::Logs)
        );

        let parsed_logbook = parse_cli_args(["--analysis-tab", "logbook"]);
        assert_eq!(parsed_logbook.page, Some(Page::Analysis));
        assert_eq!(
            parsed_logbook.analysis_tab,
            Some(crate::pages::analysis::AnalysisTab::Logbook)
        );
    }

    #[test]
    fn test_parse_cli_args_record_and_demo() {
        let defaults = parse_cli_args(Vec::<String>::new());
        assert_eq!(defaults.record, None);
        assert_eq!(defaults.record_fps, 30);
        assert!((defaults.record_secs - 10.0).abs() < 1e-9);
        assert!(!defaults.record_secs_explicit);
        assert_eq!(defaults.demo, None);
        assert!(defaults.demo_delay.abs() < 1e-9);
        let delayed = parse_cli_args(["--demo-delay", "2.5"]);
        assert!((delayed.demo_delay - 2.5).abs() < 1e-9);
        let bad = parse_cli_args(["--demo-delay", "-1"]);
        assert!(bad.demo_delay.abs() < 1e-9);

        let args = parse_cli_args([
            "--record",
            "out_dir",
            "--record-fps",
            "60",
            "--record-secs",
            "12.5",
            "--demo",
            "widgets",
        ]);
        assert_eq!(args.record, Some(PathBuf::from("out_dir")));
        assert_eq!(args.record_fps, 60);
        assert!((args.record_secs - 12.5).abs() < 1e-9);
        assert!(args.record_secs_explicit);
        assert_eq!(args.demo, Some(crate::demo::DemoScript::Widgets));

        let eq_args = parse_cli_args([
            "--record=frames",
            "--record-fps=24",
            "--record-secs=9",
            "--demo=tour",
        ]);
        assert_eq!(eq_args.record, Some(PathBuf::from("frames")));
        assert_eq!(eq_args.record_fps, 24);
        assert!((eq_args.record_secs - 9.0).abs() < 1e-9);
        assert!(eq_args.record_secs_explicit);
        assert_eq!(eq_args.demo, Some(crate::demo::DemoScript::Tour));

        let invalid = parse_cli_args([
            "--record-fps",
            "0",
            "--record-secs",
            "-3",
            "--demo",
            "bogus",
        ]);
        assert_eq!(invalid.record_fps, 30);
        assert!((invalid.record_secs - 10.0).abs() < 1e-9);
        assert!(!invalid.record_secs_explicit);
        assert_eq!(invalid.demo, None);
    }
}
