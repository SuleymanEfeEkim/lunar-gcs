//! Eklentiler (Plugins) page: master/detail plugin manager with built-in Remote Access,
//! status filters, initials avatars, permissions risk tags, dependencies, and logs.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Ui, vec2,
};
use egui_extras::{Column, TableBuilder};
use lunar_app::agent_client::{
    AgentClient, AgentError, AgentPluginInfo, AgentPluginState, StatusResult,
};
use lunar_app::auth::Role;
use lunar_app::plugins::{PluginDetail, PluginManager, PluginState};
use lunar_app::session::Session;
use lunar_app::settings::AppSettings;

use crate::i18n::{self, Key, Lang};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::remote_access::{RemoteAccess, can_toggle};
use crate::widgets::shared::{self, BadgeTone, non_neg};

const LIST_WIDTH: f32 = 360.0;
const LIST_ROW_HEIGHT: f32 = 64.0;
const REMOTE_ACCESS_TILE_ID: &str = "__remote_access__";
const AGENT_REFRESH_INTERVAL: Duration = Duration::from_secs(2);
const AGENT_LOGS_TAIL_LINES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginsSection {
    #[default]
    Gcs,
    DroneAgent,
}

/// Checks whether a role may start, stop, or enable/disable Lunar Agent plugins.
/// Only Moderator and Admin roles are permitted; Viewer is read-only.
pub fn can_manage_agent_plugins(role: Option<Role>) -> bool {
    matches!(role, Some(Role::Admin | Role::Moderator))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginFilter {
    #[default]
    All,
    Running,
    Error,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginDetailTab {
    #[default]
    General,
    Permissions,
    Dependencies,
    Logs,
    Rules,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

impl RiskLevel {
    pub fn label(&self) -> &'static str {
        self.label_for(i18n::current_lang())
    }

    pub fn label_for(&self, lang: Lang) -> &'static str {
        match self {
            Self::Low => i18n::t_for(Key::RiskLow, lang),
            Self::Medium => i18n::t_for(Key::RiskMedium, lang),
            Self::High => i18n::t_for(Key::RiskHigh, lang),
        }
    }

    pub fn tone(&self) -> BadgeTone {
        match self {
            Self::Low => BadgeTone::Ok,
            Self::Medium => BadgeTone::Warn,
            Self::High => BadgeTone::Danger,
        }
    }
}

pub struct PermissionPresentation {
    pub icon: &'static str,
    pub sentence: String,
    pub risk: RiskLevel,
}

/// Maps an existing plugin permission string to an icon, localized description, and risk level.
pub fn permission_presentation(perm: &str) -> PermissionPresentation {
    match perm {
        "telemetry_read" => PermissionPresentation {
            icon: icons::ACTIVITY,
            sentence: i18n::t(Key::PermTelemetryRead).to_string(),
            risk: RiskLevel::Low,
        },
        "param_read" => PermissionPresentation {
            icon: icons::SLIDERS,
            sentence: i18n::t(Key::PermParamRead).to_string(),
            risk: RiskLevel::Low,
        },
        "vehicle_command" => PermissionPresentation {
            icon: icons::SHIELD_WARNING,
            sentence: i18n::t(Key::PermVehicleCommand).to_string(),
            risk: RiskLevel::High,
        },
        "param_write" => PermissionPresentation {
            icon: icons::SHIELD_WARNING,
            sentence: i18n::t(Key::PermParamWrite).to_string(),
            risk: RiskLevel::High,
        },
        other => {
            let lower = other.to_ascii_lowercase();
            let risk = if lower.contains("command")
                || lower.contains("write")
                || lower.contains("control")
            {
                RiskLevel::High
            } else {
                RiskLevel::Medium
            };
            PermissionPresentation {
                icon: icons::SHIELD,
                sentence: other.to_string(),
                risk,
            }
        }
    }
}

/// Checks whether a plugin state matches the active header filter.
pub fn matches_filter(state: &PluginState, has_action_error: bool, filter: PluginFilter) -> bool {
    match filter {
        PluginFilter::All => true,
        PluginFilter::Running => matches!(state, PluginState::Running | PluginState::Starting),
        PluginFilter::Error => {
            has_action_error
                || matches!(
                    state,
                    PluginState::Error(_) | PluginState::Crashed(_) | PluginState::MissingDeps(_)
                )
        }
        PluginFilter::Stopped => matches!(
            state,
            PluginState::Ready | PluginState::Disabled | PluginState::Waiting(_)
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentActionKind {
    Start,
    Stop,
    Enable(bool),
}

enum AgentUiEvent {
    Connected {
        seq: u64,
        addr: String,
        result: Result<AgentClient, AgentError>,
    },
    Refreshed {
        seq: u64,
        status: Result<StatusResult, AgentError>,
        plugins: Option<Result<Vec<AgentPluginInfo>, AgentError>>,
    },
    ActionFinished {
        seq: u64,
        plugin_id: String,
        kind: AgentActionKind,
        result: Result<Vec<String>, AgentError>,
    },
    LogsLoaded {
        seq: u64,
        plugin_id: String,
        result: Result<Vec<String>, AgentError>,
    },
}

/// Session-only state for managing a remote `lunar-agent` instance.
/// Intentionally does not implement `Debug` so the typed password is never logged.
pub struct DroneAgentState {
    pub address: String,
    pub address_initialized: bool,
    pub password: String,
    pub show_password: bool,
    pub client: Option<AgentClient>,
    pub connecting: bool,
    pub connect_error: Option<String>,
    pub conn_seq: u64,

    pub status: Option<StatusResult>,
    pub plugins: Vec<AgentPluginInfo>,
    pub last_refresh: Option<Instant>,
    pub refresh_in_flight: bool,

    pub pending_actions: HashSet<String>,

    pub logs_plugin_id: Option<String>,
    pub logs_lines: Vec<String>,
    pub logs_loading: bool,
    pub logs_last_refresh: Option<Instant>,
    pub logs_auto_scroll: bool,

    events_tx: tokio::sync::mpsc::UnboundedSender<AgentUiEvent>,
    events_rx: tokio::sync::mpsc::UnboundedReceiver<AgentUiEvent>,
}

impl Default for DroneAgentState {
    fn default() -> Self {
        let (events_tx, events_rx) = tokio::sync::mpsc::unbounded_channel();
        Self {
            address: String::new(),
            address_initialized: false,
            password: String::new(),
            show_password: false,
            client: None,
            connecting: false,
            connect_error: None,
            conn_seq: 0,
            status: None,
            plugins: Vec::new(),
            last_refresh: None,
            refresh_in_flight: false,
            pending_actions: HashSet::new(),
            logs_plugin_id: None,
            logs_lines: Vec::new(),
            logs_loading: false,
            logs_last_refresh: None,
            logs_auto_scroll: true,
            events_tx,
            events_rx,
        }
    }
}

impl DroneAgentState {
    fn clear_connected_data(&mut self) {
        self.client = None;
        self.status = None;
        self.plugins.clear();
        self.last_refresh = None;
        self.refresh_in_flight = false;
        self.pending_actions.clear();
        self.logs_plugin_id = None;
        self.logs_lines.clear();
        self.logs_loading = false;
        self.logs_last_refresh = None;
    }

    fn disconnect(&mut self, session: &Session) {
        self.conn_seq = self.conn_seq.wrapping_add(1);
        self.connecting = false;
        self.connect_error = None;
        if let Some(client) = self.client.take()
            && let Some(rt) = session
                .runtime_handle()
                .or_else(|| tokio::runtime::Handle::try_current().ok())
        {
            rt.spawn(async move {
                client.disconnect().await;
            });
        }
        self.clear_connected_data();
    }

    fn start_connect(
        &mut self,
        session: &Session,
        settings: &mut AppSettings,
        ctx: &egui::Context,
    ) {
        let trimmed = self.address.trim().to_string();
        self.address = trimmed.clone();
        settings.agent_address = trimmed.clone();
        let _ = settings.save();

        let Some(rt) = session
            .runtime_handle()
            .or_else(|| tokio::runtime::Handle::try_current().ok())
        else {
            self.connecting = false;
            self.connect_error = Some(i18n::t(Key::RemoteNoRuntime).to_string());
            return;
        };

        self.conn_seq = self.conn_seq.wrapping_add(1);
        let seq = self.conn_seq;
        self.connecting = true;
        self.connect_error = None;
        let password = self.password.clone();
        let tx = self.events_tx.clone();
        let ctx_clone = ctx.clone();

        rt.spawn(async move {
            let result = AgentClient::connect(&trimmed, &password).await;
            let _ = tx.send(AgentUiEvent::Connected {
                seq,
                addr: trimmed,
                result,
            });
            ctx_clone.request_repaint();
        });
    }

    fn spawn_refresh(&mut self, session: &Session, ctx: &egui::Context) {
        let Some(client) = self.client.clone() else {
            return;
        };
        if self.refresh_in_flight {
            return;
        }
        let Some(rt) = session
            .runtime_handle()
            .or_else(|| tokio::runtime::Handle::try_current().ok())
        else {
            return;
        };

        self.refresh_in_flight = true;
        self.last_refresh = Some(Instant::now());
        let seq = self.conn_seq;
        let tx = self.events_tx.clone();
        let ctx_clone = ctx.clone();

        rt.spawn(async move {
            let status = client.status().await;
            let plugins = if status.is_ok() {
                Some(client.plugins_list().await)
            } else {
                None
            };
            let _ = tx.send(AgentUiEvent::Refreshed {
                seq,
                status,
                plugins,
            });
            ctx_clone.request_repaint();
        });
    }

    fn spawn_logs_fetch(&mut self, plugin_id: &str, session: &Session, ctx: &egui::Context) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(rt) = session
            .runtime_handle()
            .or_else(|| tokio::runtime::Handle::try_current().ok())
        else {
            return;
        };

        self.logs_loading = true;
        self.logs_last_refresh = Some(Instant::now());
        let seq = self.conn_seq;
        let pid = plugin_id.to_owned();
        let tx = self.events_tx.clone();
        let ctx_clone = ctx.clone();

        rt.spawn(async move {
            let result = client
                .plugin_logs(&pid, AGENT_LOGS_TAIL_LINES)
                .await
                .map(|res| res.lines);
            let _ = tx.send(AgentUiEvent::LogsLoaded {
                seq,
                plugin_id: pid,
                result,
            });
            ctx_clone.request_repaint();
        });
    }

    fn spawn_plugin_action(
        &mut self,
        plugin_id: &str,
        kind: AgentActionKind,
        session: &Session,
        ctx: &egui::Context,
        toasts: &mut shared::ToastQueue,
    ) {
        if !can_manage_agent_plugins(session.actor().map(|(_, r)| r)) {
            toasts.push(true, i18n::t(Key::AgentPermissionDenied));
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(rt) = session
            .runtime_handle()
            .or_else(|| tokio::runtime::Handle::try_current().ok())
        else {
            toasts.push(true, i18n::t(Key::RemoteNoRuntime));
            return;
        };

        self.pending_actions.insert(plugin_id.to_owned());
        let seq = self.conn_seq;
        let pid = plugin_id.to_owned();
        let tx = self.events_tx.clone();
        let ctx_clone = ctx.clone();

        rt.spawn(async move {
            let result = match kind {
                AgentActionKind::Start => match client.plugin_start(&pid).await {
                    Ok(res) if res.ok => Ok(Vec::new()),
                    Ok(_) => Err(AgentError::Rpc {
                        code: lunar_app::agent_client::ERR_PLUGIN_ACTION,
                        message: i18n::t(Key::AgentActionRejected).to_string(),
                    }),
                    Err(e) => Err(e),
                },
                AgentActionKind::Stop => match client.plugin_stop(&pid).await {
                    Ok(res) if res.ok => Ok(Vec::new()),
                    Ok(_) => Err(AgentError::Rpc {
                        code: lunar_app::agent_client::ERR_PLUGIN_ACTION,
                        message: i18n::t(Key::AgentActionRejected).to_string(),
                    }),
                    Err(e) => Err(e),
                },
                AgentActionKind::Enable(enabled) => match client.plugin_enable(&pid, enabled).await
                {
                    Ok(res) if res.ok => Ok(res.affected_dependents),
                    Ok(_) => Err(AgentError::Rpc {
                        code: lunar_app::agent_client::ERR_PLUGIN_ACTION,
                        message: i18n::t(Key::AgentActionRejected).to_string(),
                    }),
                    Err(e) => Err(e),
                },
            };
            let _ = tx.send(AgentUiEvent::ActionFinished {
                seq,
                plugin_id: pid,
                kind,
                result,
            });
            ctx_clone.request_repaint();
        });
    }

    fn poll(&mut self, session: &Session, ctx: &egui::Context, toasts: &mut shared::ToastQueue) {
        let mut need_immediate_refresh = false;

        while let Ok(ev) = self.events_rx.try_recv() {
            match ev {
                AgentUiEvent::Connected { seq, addr, result } => {
                    if seq != self.conn_seq {
                        continue;
                    }
                    self.connecting = false;
                    match result {
                        Ok(client) => {
                            self.address = client.addr().to_owned();
                            self.client = Some(client);
                            self.connect_error = None;
                            need_immediate_refresh = true;
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            tracing::warn!(%addr, error = %msg, "Lunar Agent connection failed");
                            self.clear_connected_data();
                            self.connect_error = Some(msg);
                        }
                    }
                }
                AgentUiEvent::Refreshed {
                    seq,
                    status,
                    plugins,
                } => {
                    if seq != self.conn_seq {
                        continue;
                    }
                    self.refresh_in_flight = false;
                    match status {
                        Ok(st) => {
                            self.status = Some(st);
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            toasts.push(true, msg.clone());
                            if err.is_connection_lost() {
                                self.clear_connected_data();
                                self.connect_error = Some(msg);
                                continue;
                            }
                        }
                    }
                    if let Some(plugins_res) = plugins {
                        match plugins_res {
                            Ok(list) => {
                                self.plugins = list;
                            }
                            Err(err) => {
                                let msg = err.to_string();
                                toasts.push(true, msg.clone());
                                if err.is_connection_lost() {
                                    self.clear_connected_data();
                                    self.connect_error = Some(msg);
                                }
                            }
                        }
                    }
                }
                AgentUiEvent::ActionFinished {
                    seq,
                    plugin_id,
                    kind,
                    result,
                } => {
                    if seq != self.conn_seq {
                        continue;
                    }
                    self.pending_actions.remove(&plugin_id);
                    match result {
                        Ok(affected) => {
                            let msg = match kind {
                                AgentActionKind::Start => i18n::agent_action_ok(
                                    &plugin_id,
                                    i18n::t(Key::AgentPluginStarted),
                                ),
                                AgentActionKind::Stop => i18n::agent_action_ok(
                                    &plugin_id,
                                    i18n::t(Key::AgentPluginStopped),
                                ),
                                AgentActionKind::Enable(enabled) => {
                                    i18n::agent_enable_result(&plugin_id, enabled, &affected)
                                }
                            };
                            toasts.push(false, msg);
                            need_immediate_refresh = true;
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            toasts.push(true, msg.clone());
                            if err.is_connection_lost() {
                                self.clear_connected_data();
                                self.connect_error = Some(msg);
                            } else {
                                need_immediate_refresh = true;
                            }
                        }
                    }
                }
                AgentUiEvent::LogsLoaded {
                    seq,
                    plugin_id,
                    result,
                } => {
                    if seq != self.conn_seq {
                        continue;
                    }
                    if self.logs_plugin_id.as_deref() != Some(plugin_id.as_str()) {
                        continue;
                    }
                    self.logs_loading = false;
                    match result {
                        Ok(lines) => {
                            self.logs_lines = lines;
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            toasts.push(true, msg.clone());
                            if err.is_connection_lost() {
                                self.clear_connected_data();
                                self.connect_error = Some(msg);
                            }
                        }
                    }
                }
            }
        }

        if need_immediate_refresh && self.client.is_some() {
            self.last_refresh = None;
            self.spawn_refresh(session, ctx);
        }
    }
}

pub struct PluginsPageState {
    pub section: PluginsSection,
    pub plugins: Vec<PluginDetail>,
    pub selected_plugin_id: Option<String>,
    pub selected_remote: bool,
    pub search: String,
    pub filter: PluginFilter,
    pub detail_tab: PluginDetailTab,
    pub log_auto_scroll: bool,
    pub copied_toast: Option<(String, Instant)>,
    pub confirm_dialog: ConfirmDialogState,
    pub pending_toggle: Option<(String, bool)>,
    pub initialized: bool,
    pub states: HashMap<String, PluginState>,
    pub last_states_refresh: Option<Instant>,
    pub action_errors: HashMap<String, String>,
    pub settings_files: HashMap<String, Vec<String>>,
    pub plugin_settings: super::plugin_settings::PluginSettingsState,
    pub drone_agent: DroneAgentState,
}

impl Default for PluginsPageState {
    fn default() -> Self {
        Self {
            section: PluginsSection::Gcs,
            plugins: Vec::new(),
            selected_plugin_id: None,
            selected_remote: false,
            search: String::new(),
            filter: PluginFilter::All,
            detail_tab: PluginDetailTab::General,
            log_auto_scroll: true,
            copied_toast: None,
            confirm_dialog: ConfirmDialogState::default(),
            pending_toggle: None,
            initialized: false,
            states: HashMap::new(),
            last_states_refresh: None,
            action_errors: HashMap::new(),
            settings_files: HashMap::new(),
            plugin_settings: super::plugin_settings::PluginSettingsState::default(),
            drone_agent: DroneAgentState::default(),
        }
    }
}

impl PluginsPageState {
    pub fn reload(&mut self, manager: &PluginManager) {
        self.plugins = manager.list();
        self.states = manager.states();
        self.settings_files = manager.settings_files_map();
        self.last_states_refresh = Some(Instant::now());
        if !self.selected_remote && self.selected_plugin_id.is_none() {
            if let Some(first) = self.plugins.first() {
                self.selected_plugin_id = Some(first.id.clone());
            } else {
                self.selected_remote = true;
            }
        }
    }
}

pub(super) struct PluginStateInfo {
    pub(super) badge_text: &'static str,
    pub(super) tone: BadgeTone,
    pub(super) detail_text: Option<String>,
    pub(super) is_error: bool,
    pub(super) can_start: bool,
    pub(super) can_stop: bool,
}

pub(super) fn resolve_plugin_state_info(
    state_opt: Option<&PluginState>,
    is_enabled: bool,
) -> PluginStateInfo {
    match state_opt {
        Some(PluginState::Running) => PluginStateInfo {
            badge_text: i18n::t(Key::PluginStateRunning),
            tone: BadgeTone::Ok,
            detail_text: None,
            is_error: false,
            can_start: false,
            can_stop: true,
        },
        Some(PluginState::Starting) => PluginStateInfo {
            badge_text: i18n::t(Key::PluginStateStarting),
            tone: BadgeTone::Warn,
            detail_text: None,
            is_error: false,
            can_start: false,
            can_stop: true,
        },
        Some(PluginState::Waiting(deps)) => PluginStateInfo {
            badge_text: i18n::t(Key::PluginStateStarting),
            tone: BadgeTone::Warn,
            detail_text: if deps.is_empty() {
                None
            } else {
                Some(i18n::plugin_waiting_deps(&deps.join(", ")))
            },
            is_error: false,
            can_start: false,
            can_stop: true,
        },
        Some(PluginState::Ready) => PluginStateInfo {
            badge_text: i18n::t(Key::PluginStateReady),
            tone: BadgeTone::Muted,
            detail_text: None,
            is_error: false,
            can_start: true,
            can_stop: false,
        },
        Some(PluginState::Crashed(reason)) => PluginStateInfo {
            badge_text: i18n::t(Key::PluginStateCrashed),
            tone: BadgeTone::Danger,
            detail_text: Some(reason.clone()),
            is_error: true,
            can_start: true,
            can_stop: false,
        },
        Some(PluginState::Error(err)) => PluginStateInfo {
            badge_text: i18n::t(Key::PluginStateError),
            tone: BadgeTone::Danger,
            detail_text: Some(err.clone()),
            is_error: true,
            can_start: true,
            can_stop: false,
        },
        Some(PluginState::Disabled) => PluginStateInfo {
            badge_text: i18n::t(Key::PluginStateDisabled),
            tone: BadgeTone::Muted,
            detail_text: None,
            is_error: false,
            can_start: false,
            can_stop: false,
        },
        Some(PluginState::MissingDeps(deps)) => PluginStateInfo {
            badge_text: i18n::t(Key::PluginStateMissingDeps),
            tone: BadgeTone::Warn,
            detail_text: Some(i18n::plugin_missing_deps(&deps.join(", "))),
            is_error: false,
            can_start: false,
            can_stop: false,
        },
        None => {
            if is_enabled {
                PluginStateInfo {
                    badge_text: i18n::t(Key::PluginStateReady),
                    tone: BadgeTone::Muted,
                    detail_text: None,
                    is_error: false,
                    can_start: true,
                    can_stop: false,
                }
            } else {
                PluginStateInfo {
                    badge_text: i18n::t(Key::PluginStateDisabled),
                    tone: BadgeTone::Muted,
                    detail_text: None,
                    is_error: false,
                    can_start: false,
                    can_stop: false,
                }
            }
        }
    }
}

fn tone_dot_color(tone: BadgeTone, colors: &ThemeColors) -> Color32 {
    let (fg, _) = tone.colors(colors);
    fg
}

/// Renders one 64 px row in the left list (36 px initials tile, name + mono version,
/// one-line description, status dot+text on right, selected = `surface_hover` + 2 px accent left bar).
#[allow(clippy::too_many_arguments)]
fn render_list_row(
    ui: &mut Ui,
    colors: &ThemeColors,
    id: &str,
    name: &str,
    version_tag: Option<&str>,
    description: &str,
    status_text: &str,
    status_tone: BadgeTone,
    selected: bool,
) -> egui::Response {
    let row_w = non_neg(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(vec2(row_w, LIST_ROW_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        if selected || response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), colors.surface_hover);
        }
        if selected {
            let bar_rect = Rect::from_min_size(
                Pos2::new(rect.min.x, rect.min.y + 6.0),
                vec2(2.0, rect.height() - 12.0),
            );
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(1), colors.accent);
        }

        // Bottom 1 px hairline divider
        ui.painter().line_segment(
            [
                Pos2::new(rect.min.x + 8.0, rect.max.y - 0.5),
                Pos2::new(rect.max.x - 8.0, rect.max.y - 0.5),
            ],
            Stroke::new(1.0_f32, colors.border),
        );

        // 36x36 px rounded initials tile on left
        let tile_rect = Rect::from_min_size(
            Pos2::new(rect.min.x + 10.0, rect.center().y - 18.0),
            vec2(36.0, 36.0),
        );
        let (tile_fg, tile_bg) = shared::plugin_tile_colors(id, colors);
        ui.painter().rect(
            tile_rect,
            CornerRadius::same(8),
            tile_bg,
            Stroke::new(1.0_f32, colors.border),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            tile_rect.center(),
            Align2::CENTER_CENTER,
            shared::plugin_initials(name, id),
            FontId::new(13.0, theme::semibold()),
            tile_fg,
        );

        // Status dot + text on right (measure first to bound middle text cleanly)
        let status_fg = tone_dot_color(status_tone, colors);
        let status_galley =
            ui.painter()
                .layout_no_wrap(status_text.to_string(), theme::font_meta(), status_fg);
        let status_total_w = 6.0 + 5.0 + status_galley.size().x;
        let right_pad = 10.0;
        let status_x = rect.max.x - right_pad - status_total_w;

        ui.painter()
            .circle_filled(Pos2::new(status_x + 3.0, rect.min.y + 21.0), 3.0, status_fg);
        ui.painter().galley(
            Pos2::new(
                status_x + 11.0,
                rect.min.y + 21.0 - status_galley.size().y * 0.5,
            ),
            status_galley,
            status_fg,
        );

        // Middle column bounds
        let mid_x = tile_rect.max.x + 10.0;
        let mid_max_x = (status_x - 8.0).max(mid_x + 20.0);
        let mid_w = mid_max_x - mid_x;

        // Top line: name (14 semibold) + version (mono muted)
        let ver_str = version_tag.unwrap_or("");
        let ver_galley = if ver_str.is_empty() {
            None
        } else {
            Some(ui.painter().layout_no_wrap(
                ver_str.to_string(),
                FontId::new(11.5, theme::mono()),
                colors.fg_muted,
            ))
        };
        let ver_w = ver_galley.as_ref().map_or(0.0, |g| g.size().x + 6.0);
        let name_max_w = (mid_w - ver_w).max(20.0);

        let name_galley = ui.painter().layout_no_wrap(
            name.to_string(),
            FontId::new(14.0, theme::semibold()),
            colors.fg,
        );
        let name_y = rect.min.y + 13.0;
        let name_clip = Rect::from_min_max(
            Pos2::new(mid_x, rect.min.y),
            Pos2::new(mid_x + name_max_w, rect.center().y + 4.0),
        );
        ui.painter().with_clip_rect(name_clip).galley(
            Pos2::new(mid_x, name_y),
            name_galley.clone(),
            colors.fg,
        );

        if let Some(vg) = ver_galley {
            let vx = (mid_x + name_galley.size().x + 6.0).min(mid_max_x - vg.size().x);
            let vy = name_y + (name_galley.size().y - vg.size().y) * 0.5;
            ui.painter().galley(Pos2::new(vx, vy), vg, colors.fg_muted);
        }

        // Bottom line: one-line description (12 muted, clipped to row width)
        let desc_max_w = (rect.max.x - right_pad - mid_x).max(20.0);
        let desc_galley = ui.painter().layout_no_wrap(
            description.to_string(),
            FontId::new(12.0, egui::FontFamily::Proportional),
            colors.fg_muted,
        );
        let desc_clip = Rect::from_min_max(
            Pos2::new(mid_x, rect.center().y),
            Pos2::new(mid_x + desc_max_w, rect.max.y - 4.0),
        );
        ui.painter().with_clip_rect(desc_clip).galley(
            Pos2::new(mid_x, rect.min.y + 36.0),
            desc_galley,
            colors.fg_muted,
        );
    }

    response
}

#[allow(clippy::too_many_arguments)]
pub fn render_plugins_page(
    ui: &mut Ui,
    state: &mut PluginsPageState,
    manager: &PluginManager,
    session: &Arc<Session>,
    remote: &mut RemoteAccess,
    user_store: &Arc<std::sync::Mutex<lunar_app::UserStore>>,
    settings: &mut AppSettings,
    toasts: &mut shared::ToastQueue,
    colors: &ThemeColors,
) {
    if !state.initialized {
        state.reload(manager);
        state.initialized = true;
    }

    if !state.drone_agent.address_initialized {
        state.drone_agent.address = settings.agent_address.clone();
        state.drone_agent.address_initialized = true;
    }

    state.drone_agent.poll(session, ui.ctx(), toasts);

    if let Some((_, at)) = &state.copied_toast
        && at.elapsed().as_secs_f32() >= 2.5
    {
        state.copied_toast = None;
    }

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // Header: title + one-line purpose on left; section switcher on right
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(i18n::t(Key::PluginsTitle))
                        .font(theme::font_page_title())
                        .color(colors.fg),
                );
                ui.label(
                    RichText::new(i18n::t(Key::PluginsSubtitle))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                shared::segmented_control(
                    ui,
                    colors,
                    &mut state.section,
                    &[
                        (PluginsSection::Gcs, i18n::t(Key::PluginsSectionGcs)),
                        (
                            PluginsSection::DroneAgent,
                            i18n::t(Key::PluginsSectionDroneAgent),
                        ),
                    ],
                );
            });
        });

        if state.section == PluginsSection::DroneAgent {
            render_drone_agent_section(ui, state, session, settings, toasts, colors);
            return;
        }

        // Refresh local GCS plugin states at most twice per second (every 500 ms)
        let now = Instant::now();
        let should_refresh = match state.last_states_refresh {
            Some(last) => now.duration_since(last) >= Duration::from_millis(500),
            None => true,
        };
        if should_refresh {
            state.states = manager.states();
            state.last_states_refresh = Some(now);
        }

        // GCS toolbar: segmented filter + search box
        ui.horizontal(|ui| {
            ui.set_width(non_neg(ui.available_width()));

            shared::segmented_control(
                ui,
                colors,
                &mut state.filter,
                &[
                    (PluginFilter::All, i18n::t(Key::MessagesFilterAll)),
                    (PluginFilter::Running, i18n::t(Key::PluginsFilterRunning)),
                    (PluginFilter::Error, i18n::t(Key::PluginsFilterError)),
                    (PluginFilter::Stopped, i18n::t(Key::PluginsFilterStopped)),
                ],
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6))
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
                                egui::TextEdit::singleline(&mut state.search)
                                    .frame(false)
                                    .desired_width(170.0)
                                    .hint_text(
                                        RichText::new(i18n::t(Key::PluginsSearchHint))
                                            .font(theme::font_body())
                                            .color(colors.fg_muted),
                                    )
                                    .vertical_align(Align::Center),
                            );
                        });
                    });
            });
        });

        // Content split: Left List (width 360) + Right Detail
        let avail_h = non_neg(ui.available_height());
        let avail_w = non_neg(ui.available_width());
        let list_width = LIST_WIDTH.min((avail_w * 0.42).max(280.0));

        ui.horizontal(|ui| {
            ui.set_height(avail_h);
            ui.spacing_mut().item_spacing = vec2(12.0, 0.0);

            // Left Pane: Built-in + Installed plugins list inside card_frame
            ui.allocate_ui_with_layout(
                vec2(list_width, avail_h),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(list_width);
                    ui.set_height(avail_h);

                    shared::card_frame(colors)
                        .inner_margin(Margin::symmetric(6, 8))
                        .show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.set_height(non_neg(ui.available_height()));

                            egui::ScrollArea::vertical()
                                .id_salt("plugins_list_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(non_neg(ui.available_width()));
                                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                                    let q = state.search.trim().to_lowercase();

                                    // Section: Yerleşik
                                    let remote_matches_q = q.is_empty()
                                        || "uzaktan erişim".contains(&q)
                                        || "remote access".contains(&q)
                                        || "remote".contains(&q)
                                        || "hotspot".contains(&q);
                                    let remote_matches_f = match state.filter {
                                        PluginFilter::All => true,
                                        PluginFilter::Running => {
                                            remote.is_running() || remote.is_starting()
                                        }
                                        PluginFilter::Error => remote.last_error().is_some(),
                                        PluginFilter::Stopped => {
                                            !remote.is_running() && !remote.is_starting()
                                        }
                                    };

                                    if remote_matches_q && remote_matches_f {
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.add_space(10.0);
                                            shared::setting_group_label(
                                                ui,
                                                colors,
                                                i18n::t(Key::PluginsGroupBuiltIn),
                                            );
                                        });
                                        ui.add_space(4.0);

                                        let (r_status, r_tone) = if remote.is_starting() {
                                            (i18n::t(Key::PluginStateStarting), BadgeTone::Warn)
                                        } else if remote.is_running() {
                                            (i18n::t(Key::RemoteOn), BadgeTone::Ok)
                                        } else {
                                            (i18n::t(Key::RemoteOff), BadgeTone::Muted)
                                        };
                                        if render_list_row(
                                            ui,
                                            colors,
                                            REMOTE_ACCESS_TILE_ID,
                                            i18n::t(Key::RemoteTitle),
                                            None,
                                            i18n::t(Key::RemoteShortDesc),
                                            r_status,
                                            r_tone,
                                            state.selected_remote,
                                        )
                                        .clicked()
                                        {
                                            state.selected_remote = true;
                                            state.selected_plugin_id = None;
                                        }
                                        ui.add_space(10.0);
                                    }

                                    // Section: Kurulu eklentiler
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        shared::setting_group_label(
                                            ui,
                                            colors,
                                            i18n::t(Key::PluginsGroupInstalled),
                                        );
                                    });
                                    ui.add_space(4.0);

                                    let filtered_plugins: Vec<PluginDetail> = state
                                        .plugins
                                        .iter()
                                        .filter(|p| {
                                            let matches_q = if q.is_empty() {
                                                true
                                            } else {
                                                p.name.to_lowercase().contains(&q)
                                                    || p.id.to_lowercase().contains(&q)
                                                    || p.description.to_lowercase().contains(&q)
                                            };
                                            let p_state =
                                                state.states.get(&p.id).unwrap_or(&p.state);
                                            let has_err = state.action_errors.contains_key(&p.id);
                                            matches_q
                                                && matches_filter(p_state, has_err, state.filter)
                                        })
                                        .cloned()
                                        .collect();

                                    if state.plugins.is_empty() {
                                        ui.vertical_centered(|ui| {
                                            ui.add_space(24.0);
                                            ui.label(
                                                RichText::new(icons::PLUGINS)
                                                    .color(colors.fg_muted)
                                                    .font(FontId::new(
                                                        28.0,
                                                        egui::FontFamily::Proportional,
                                                    )),
                                            );
                                            ui.add_space(8.0);
                                            ui.label(
                                                RichText::new(i18n::t(Key::PluginsNoneInstalled))
                                                    .font(theme::font_body_semibold())
                                                    .color(colors.fg),
                                            );
                                            ui.add_space(4.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(i18n::t(Key::PluginsDevGuide))
                                                        .font(FontId::new(12.0, theme::mono()))
                                                        .color(colors.info),
                                                )
                                                .wrap(),
                                            );
                                            ui.add_space(2.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(i18n::t(Key::PluginsSearchPaths))
                                                        .font(theme::font_meta())
                                                        .color(colors.fg_muted),
                                                )
                                                .wrap(),
                                            );
                                            ui.add_space(24.0);
                                        });
                                    } else if filtered_plugins.is_empty() {
                                        shared::empty_state(
                                            ui,
                                            colors,
                                            Some(icons::SEARCH),
                                            i18n::t(Key::PluginsNoMatch),
                                            None,
                                            None,
                                        );
                                    } else {
                                        for plugin in filtered_plugins {
                                            let is_selected = !state.selected_remote
                                                && state.selected_plugin_id.as_deref()
                                                    == Some(plugin.id.as_str());
                                            let current_state = state
                                                .states
                                                .get(&plugin.id)
                                                .unwrap_or(&plugin.state);
                                            let state_info = resolve_plugin_state_info(
                                                Some(current_state),
                                                plugin.enabled,
                                            );
                                            let ver = format!("v{}", plugin.version);

                                            if render_list_row(
                                                ui,
                                                colors,
                                                &plugin.id,
                                                &plugin.name,
                                                Some(&ver),
                                                &plugin.description,
                                                state_info.badge_text,
                                                state_info.tone,
                                                is_selected,
                                            )
                                            .clicked()
                                            {
                                                state.selected_remote = false;
                                                state.selected_plugin_id = Some(plugin.id.clone());
                                            }
                                        }
                                    }
                                });
                        });
                },
            );

            // Right Pane: Detail panel inside card_frame
            let right_width = non_neg(ui.available_width());
            ui.allocate_ui_with_layout(
                vec2(right_width, avail_h),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(right_width);
                    ui.set_height(avail_h);

                    shared::card_frame(colors)
                        .inner_margin(Margin::same(16))
                        .show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.set_height(non_neg(ui.available_height()));

                            if state.selected_remote {
                                render_remote_access_detail(
                                    ui, state, remote, session, user_store, colors,
                                );
                            } else if let Some(sel_id) = state.selected_plugin_id.clone() {
                                if let Some(plugin) =
                                    state.plugins.iter().find(|p| p.id == sel_id).cloned()
                                {
                                    render_plugin_details(
                                        ui, state, &plugin, manager, session, colors,
                                    );
                                } else {
                                    shared::empty_state(
                                        ui,
                                        colors,
                                        Some(icons::PLUGINS),
                                        i18n::t(Key::PluginsNoneSelected),
                                        None,
                                        None,
                                    );
                                }
                            } else if state.plugins.is_empty() {
                                shared::empty_state(
                                    ui,
                                    colors,
                                    Some(icons::PLUGINS),
                                    i18n::t(Key::PluginsNoneInstalled),
                                    Some(i18n::t(Key::PluginsDevGuide)),
                                    None,
                                );
                            } else {
                                shared::empty_state(
                                    ui,
                                    colors,
                                    Some(icons::PLUGINS),
                                    i18n::t(Key::PluginsSelectPrompt),
                                    None,
                                    None,
                                );
                            }
                        });
                },
            );
        });
    });

    // Handle Confirm Dialog for disabling plugin with dependents (GCS section)
    if state.section == PluginsSection::Gcs
        && let DialogResult::Confirmed {
            action_id: "disable_plugin",
            ..
        } = render_confirm_dialog(ui.ctx(), &mut state.confirm_dialog, colors)
        && let Some((pid, _)) = state.pending_toggle.take()
    {
        match manager.toggle_enable(session, &pid, false) {
            Ok(_) => {
                state.action_errors.remove(&pid);
                state.reload(manager);
            }
            Err(err) => {
                state.action_errors.insert(pid, err);
            }
        }
    }
}

fn agent_plugin_state_badge(state: AgentPluginState) -> (&'static str, BadgeTone) {
    match state {
        AgentPluginState::Running => (i18n::t(Key::PluginStateRunning), BadgeTone::Ok),
        AgentPluginState::Starting | AgentPluginState::Waiting => {
            (i18n::t(Key::PluginStateStarting), BadgeTone::Warn)
        }
        AgentPluginState::Ready => (i18n::t(Key::PluginStateReady), BadgeTone::Muted),
        AgentPluginState::Crashed => (i18n::t(Key::PluginStateCrashed), BadgeTone::Danger),
        AgentPluginState::Error => (i18n::t(Key::PluginStateError), BadgeTone::Danger),
        AgentPluginState::Disabled => (i18n::t(Key::PluginStateDisabled), BadgeTone::Muted),
        AgentPluginState::MissingDeps => (i18n::t(Key::PluginStateMissingDeps), BadgeTone::Warn),
    }
}

fn render_agent_input_box(
    ui: &mut Ui,
    colors: &ThemeColors,
    width: f32,
    value: &mut String,
    hint: &str,
    password: Option<&mut bool>,
    enabled: bool,
) -> (egui::Response, bool) {
    let is_masked = password.as_ref().is_some_and(|show| !**show);
    let mut submitted = false;
    let frame_resp = Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 0))
        .show(ui, |ui| {
            ui.set_width(width);
            ui.set_height(32.0);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                let text_w = if password.is_some() {
                    non_neg(width - 30.0)
                } else {
                    width
                };
                let mut edit = egui::TextEdit::singleline(value)
                    .frame(false)
                    .desired_width(text_w)
                    .hint_text(
                        RichText::new(hint)
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    )
                    .vertical_align(Align::Center);
                if password.is_some() {
                    edit = edit.password(is_masked);
                }
                let edit_resp = ui.add_enabled(enabled, edit);
                if edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submitted = true;
                }

                if let Some(show_pw) = password {
                    let eye_icon = if *show_pw {
                        icons::EYE_SLASH
                    } else {
                        icons::EYE
                    };
                    let eye_tip = if *show_pw {
                        i18n::t(Key::LoginHidePassword)
                    } else {
                        i18n::t(Key::LoginShowPassword)
                    };
                    let eye_btn = egui::Button::new(
                        RichText::new(eye_icon).size(15.0).color(colors.fg_muted),
                    )
                    .frame(false);
                    if ui
                        .add_enabled(enabled, eye_btn)
                        .on_hover_text(eye_tip)
                        .clicked()
                    {
                        *show_pw = !*show_pw;
                    }
                }
                edit_resp
            })
            .inner
        });

    let edit_resp = frame_resp.inner;
    if edit_resp.has_focus() {
        ui.painter().rect_stroke(
            frame_resp.response.rect,
            CornerRadius::same(6),
            Stroke::new(2.0_f32, colors.moon),
            egui::StrokeKind::Inside,
        );
    }
    (edit_resp, submitted)
}

fn render_drone_agent_section(
    ui: &mut Ui,
    state: &mut PluginsPageState,
    session: &Arc<Session>,
    settings: &mut AppSettings,
    toasts: &mut shared::ToastQueue,
    colors: &ThemeColors,
) {
    let can_manage = can_manage_agent_plugins(session.actor().map(|(_, r)| r));

    // Periodic 2 s refresh for status + plugins list while this section is visible.
    if state.drone_agent.client.is_some() {
        ui.ctx().request_repaint_after(AGENT_REFRESH_INTERVAL);
        let due = state
            .drone_agent
            .last_refresh
            .is_none_or(|last| last.elapsed() >= AGENT_REFRESH_INTERVAL);
        if due {
            state.drone_agent.spawn_refresh(session, ui.ctx());
        }

        if let Some(log_pid) = state.drone_agent.logs_plugin_id.clone() {
            let logs_due = !state.drone_agent.logs_loading
                && state
                    .drone_agent
                    .logs_last_refresh
                    .is_none_or(|last| last.elapsed() >= AGENT_REFRESH_INTERVAL);
            if logs_due {
                state
                    .drone_agent
                    .spawn_logs_fetch(&log_pid, session, ui.ctx());
            }
        }
    }

    // 1. Connect Form / Connection Bar
    shared::card_frame(colors)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));

            if let Some(client) = state.drone_agent.client.clone() {
                ui.horizontal(|ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                    shared::status_badge(
                        ui,
                        colors,
                        BadgeTone::Ok,
                        i18n::t(Key::AgentStatusConnected),
                    );
                    ui.label(
                        RichText::new(client.addr())
                            .font(theme::font_value_small())
                            .color(colors.fg),
                    );

                    if !can_manage {
                        shared::status_badge(
                            ui,
                            colors,
                            BadgeTone::Info,
                            i18n::t(Key::AgentReadOnlyBadge),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                        if shared::secondary_button(
                            ui,
                            colors,
                            format!("{} {}", icons::DISCONNECT, i18n::t(Key::ConnDisconnect)),
                        )
                        .clicked()
                        {
                            state.drone_agent.disconnect(session);
                        }

                        if shared::ghost_button_enabled(
                            ui,
                            colors,
                            icons::REFRESH,
                            i18n::t(Key::AgentRefreshBtn),
                            !state.drone_agent.refresh_in_flight,
                        )
                        .clicked()
                        {
                            state.drone_agent.last_refresh = None;
                            state.drone_agent.spawn_refresh(session, ui.ctx());
                        }
                    });
                });
            } else {
                let mut submit = false;
                let connecting = state.drone_agent.connecting;

                ui.horizontal(|ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                    ui.label(
                        RichText::new(i18n::t(Key::AgentAddressLabel))
                            .font(theme::font_body_semibold())
                            .color(colors.fg_muted),
                    );
                    let mut addr_tmp = state.drone_agent.address.clone();
                    let (addr_resp, addr_enter) = render_agent_input_box(
                        ui,
                        colors,
                        195.0,
                        &mut addr_tmp,
                        i18n::t(Key::AgentAddressPlaceholder),
                        None,
                        !connecting,
                    );
                    if addr_tmp != state.drone_agent.address {
                        state.drone_agent.address = addr_tmp;
                    }
                    if addr_resp.lost_focus() {
                        settings.agent_address = state.drone_agent.address.trim().to_string();
                        let _ = settings.save();
                    }
                    if addr_enter {
                        submit = true;
                    }

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(i18n::t(Key::AgentPasswordLabel))
                            .font(theme::font_body_semibold())
                            .color(colors.fg_muted),
                    );
                    let mut pw_tmp = state.drone_agent.password.clone();
                    let mut show_pw = state.drone_agent.show_password;
                    let (_, pw_enter) = render_agent_input_box(
                        ui,
                        colors,
                        165.0,
                        &mut pw_tmp,
                        "••••••••",
                        Some(&mut show_pw),
                        !connecting,
                    );
                    state.drone_agent.password = pw_tmp;
                    state.drone_agent.show_password = show_pw;
                    if pw_enter {
                        submit = true;
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let btn_label = if connecting {
                            format!("{} {}", icons::CONNECT, i18n::t(Key::AgentConnectingBtn))
                        } else if state.drone_agent.connect_error.is_some() {
                            format!("{} {}", icons::REFRESH, i18n::t(Key::AgentReconnectBtn))
                        } else {
                            format!("{} {}", icons::CONNECT, i18n::t(Key::AgentConnectBtn))
                        };
                        let resp = ui
                            .add_enabled_ui(!connecting, |ui| {
                                shared::primary_button(ui, colors, btn_label)
                            })
                            .inner;
                        if resp.clicked() && !connecting {
                            submit = true;
                        }
                    });
                });

                if submit && !connecting {
                    state.drone_agent.start_connect(session, settings, ui.ctx());
                }

                if let Some(err) = &state.drone_agent.connect_error {
                    ui.add_space(8.0);
                    shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
                }
            }
        });

    if state.drone_agent.client.is_none() {
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.set_height(non_neg(ui.available_height()));
            shared::empty_state(
                ui,
                colors,
                Some(icons::PLUGINS),
                i18n::t(Key::AgentDisconnectedTitle),
                Some(i18n::t(Key::AgentDisconnectedHint)),
                None,
            );
        });
        return;
    }

    // 2. Status Card (version, uptime, vehicle connected + sysid, plugins dir)
    shared::card_frame(colors)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            let st_opt = state.drone_agent.status.as_ref();

            ui.columns(4, |cols| {
                // Version
                cols[0].vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                    ui.label(
                        RichText::new(i18n::t(Key::AgentFieldVersion))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                    let ver_text = match st_opt {
                        Some(s) => format!("v{}", s.version),
                        None => i18n::t(Key::NoData).to_string(),
                    };
                    ui.label(
                        RichText::new(ver_text)
                            .font(theme::font_value_small())
                            .color(colors.fg),
                    );
                });

                // Uptime
                cols[1].vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                    ui.label(
                        RichText::new(i18n::t(Key::AgentFieldUptime))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                    let up_text = match st_opt {
                        Some(s) => i18n::agent_uptime(s.uptime_s),
                        None => i18n::t(Key::NoData).to_string(),
                    };
                    ui.label(
                        RichText::new(up_text)
                            .font(theme::font_value_small())
                            .color(colors.fg),
                    );
                });

                // Vehicle connected yes/no + sysid
                cols[2].vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                    ui.label(
                        RichText::new(i18n::t(Key::AgentFieldVehicle))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                    match st_opt {
                        Some(s) => {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                let (v_lbl, v_tone) = if s.vehicle.connected {
                                    (i18n::t(Key::AgentStatusConnected), BadgeTone::Ok)
                                } else {
                                    (i18n::t(Key::AgentStatusDisconnected), BadgeTone::Muted)
                                };
                                shared::status_badge(ui, colors, v_tone, v_lbl);
                                if let Some(sysid) = s.vehicle.system_id {
                                    ui.label(
                                        RichText::new(format!("sysid {sysid}"))
                                            .font(theme::font_value_small())
                                            .color(colors.fg_muted),
                                    );
                                }
                            });
                        }
                        None => {
                            ui.label(
                                RichText::new(i18n::t(Key::NoData))
                                    .font(theme::font_value_small())
                                    .color(colors.fg_muted),
                            );
                        }
                    }
                });

                // Plugins dir
                cols[3].vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                    ui.label(
                        RichText::new(i18n::t(Key::AgentFieldPluginsDir))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                    match st_opt {
                        Some(s) => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&s.plugins_dir)
                                        .font(FontId::new(12.0, theme::mono()))
                                        .color(colors.fg),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&s.plugins_dir);
                        }
                        None => {
                            ui.label(
                                RichText::new(i18n::t(Key::NoData))
                                    .font(theme::font_value_small())
                                    .color(colors.fg_muted),
                            );
                        }
                    }
                });
            });
        });

    // 3. Plugin Table + optional Logs Panel
    let logs_open = state.drone_agent.logs_plugin_id.is_some();
    let avail_h = non_neg(ui.available_height());
    let table_card_h = if logs_open {
        (avail_h * 0.52).max(130.0).min(non_neg(avail_h - 110.0))
    } else {
        avail_h
    };

    let mut action_to_run: Option<(String, AgentActionKind)> = None;
    let mut logs_to_toggle: Option<String> = None;
    let plugins_snapshot = state.drone_agent.plugins.clone();
    let active_log_pid = state.drone_agent.logs_plugin_id.clone();

    ui.allocate_ui(vec2(non_neg(ui.available_width()), table_card_h), |ui| {
        shared::card_frame(colors)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.set_height(non_neg(ui.available_height()));

                if plugins_snapshot.is_empty() {
                    let msg = if state.drone_agent.status.is_none() {
                        i18n::t(Key::AgentLoading)
                    } else {
                        i18n::t(Key::PluginsNoneInstalled)
                    };
                    shared::empty_state(ui, colors, Some(icons::PLUGINS), msg, None, None);
                    return;
                }

                let header_font = FontId::new(12.0, theme::semibold());
                TableBuilder::new(ui)
                    .id_salt("drone_agent_plugins_table")
                    .striped(false)
                    .resizable(false)
                    .auto_shrink([false, false])
                    .cell_layout(Layout::left_to_right(Align::Center))
                    .column(Column::exact(120.0))
                    .column(Column::remainder().at_least(140.0))
                    .column(Column::exact(72.0))
                    .column(Column::exact(116.0))
                    .column(Column::exact(68.0))
                    .column(Column::exact(204.0))
                    .header(28.0, |mut header| {
                        let draw_border = |ui: &mut Ui| {
                            let rect = ui.max_rect();
                            ui.painter().line_segment(
                                [
                                    Pos2::new(rect.min.x, rect.max.y),
                                    Pos2::new(rect.max.x, rect.max.y),
                                ],
                                Stroke::new(1.0_f32, colors.border),
                            );
                        };
                        for title_key in [
                            Key::PluginsFieldId,
                            Key::AgentColName,
                            Key::AgentColVersion,
                            Key::AgentColState,
                            Key::PluginsFieldEnabled,
                            Key::AgentColActions,
                        ] {
                            header.col(|ui| {
                                draw_border(ui);
                                ui.label(
                                    RichText::new(i18n::t(title_key))
                                        .font(header_font.clone())
                                        .color(colors.fg_muted),
                                );
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(42.0, plugins_snapshot.len(), |mut row| {
                            let Some(plugin) = plugins_snapshot.get(row.index()) else {
                                return;
                            };
                            let is_pending = state.drone_agent.pending_actions.contains(&plugin.id);

                            // ID
                            row.col(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&plugin.id)
                                            .font(theme::font_value_small())
                                            .color(colors.fg),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&plugin.id);
                            });

                            // Name + companion tag + error indicator
                            row.col(|ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&plugin.name)
                                                .font(theme::font_body_semibold())
                                                .color(colors.fg),
                                        )
                                        .truncate(),
                                    );
                                    if plugin.requires_companion {
                                        shared::status_badge(
                                            ui,
                                            colors,
                                            BadgeTone::Info,
                                            i18n::t(Key::AgentCompanionTag),
                                        );
                                    }
                                    if let Some(err) = &plugin.error {
                                        ui.label(
                                            RichText::new(icons::WARNING)
                                                .size(14.0)
                                                .color(colors.warn),
                                        )
                                        .on_hover_text(err);
                                    }
                                });
                            });

                            // Version
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(format!("v{}", plugin.version))
                                        .font(FontId::new(12.0, theme::mono()))
                                        .color(colors.fg_muted),
                                );
                            });

                            // State badge
                            row.col(|ui| {
                                let (lbl, tone) = agent_plugin_state_badge(plugin.state);
                                let badge = shared::status_badge(ui, colors, tone, lbl);
                                if let Some(err) = &plugin.error {
                                    badge.on_hover_text(err);
                                }
                            });

                            // Enabled toggle (no optimistic UI: reads real plugin.enabled)
                            row.col(|ui| {
                                let mut toggled = plugin.enabled;
                                let resp = ui
                                    .add_enabled_ui(can_manage && !is_pending, |ui| {
                                        shared::toggle_switch(ui, colors, &mut toggled)
                                    })
                                    .inner;
                                if !can_manage {
                                    resp.clone().on_hover_text(i18n::t(Key::AgentModAdminOnly));
                                }
                                if resp.changed() && can_manage && !is_pending {
                                    action_to_run =
                                        Some((plugin.id.clone(), AgentActionKind::Enable(toggled)));
                                }
                            });

                            // Actions: Start/Stop + Logs
                            row.col(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                let is_running_like = matches!(
                                    plugin.state,
                                    AgentPluginState::Running
                                        | AgentPluginState::Starting
                                        | AgentPluginState::Waiting
                                );

                                if is_running_like {
                                    let btn = ui
                                        .add_enabled_ui(can_manage && !is_pending, |ui| {
                                            shared::danger_button(
                                                ui,
                                                colors,
                                                format!(
                                                    "{} {}",
                                                    icons::STOP,
                                                    i18n::t(Key::PluginsStopBtn)
                                                ),
                                            )
                                        })
                                        .inner;
                                    if !can_manage {
                                        btn.clone().on_hover_text(i18n::t(Key::AgentModAdminOnly));
                                    }
                                    if btn.clicked() && can_manage && !is_pending {
                                        action_to_run =
                                            Some((plugin.id.clone(), AgentActionKind::Stop));
                                    }
                                } else {
                                    let start_allowed = can_manage
                                        && !is_pending
                                        && plugin.enabled
                                        && plugin.state != AgentPluginState::MissingDeps;
                                    let btn = ui
                                        .add_enabled_ui(start_allowed, |ui| {
                                            shared::primary_button(
                                                ui,
                                                colors,
                                                format!(
                                                    "{} {}",
                                                    icons::PLAY,
                                                    i18n::t(Key::PluginsStartBtn)
                                                ),
                                            )
                                        })
                                        .inner;
                                    if !can_manage {
                                        btn.clone().on_hover_text(i18n::t(Key::AgentModAdminOnly));
                                    } else if !plugin.enabled {
                                        btn.clone()
                                            .on_hover_text(i18n::t(Key::PluginsDisabledReason));
                                    } else if plugin.state == AgentPluginState::MissingDeps {
                                        btn.clone()
                                            .on_hover_text(i18n::t(Key::PluginsMissingDepsReason));
                                    }
                                    if btn.clicked() && start_allowed {
                                        action_to_run =
                                            Some((plugin.id.clone(), AgentActionKind::Start));
                                    }
                                }

                                let is_log_open =
                                    active_log_pid.as_deref() == Some(plugin.id.as_str());
                                let logs_lbl = format!(
                                    "{} {}",
                                    icons::FILE_TEXT,
                                    i18n::t(Key::PluginsTabLogs)
                                );
                                let logs_btn = if is_log_open {
                                    shared::primary_button(ui, colors, logs_lbl)
                                } else {
                                    shared::secondary_button(ui, colors, logs_lbl)
                                };
                                if logs_btn.clicked() {
                                    logs_to_toggle = Some(plugin.id.clone());
                                }
                            });
                        });
                    });
            });
    });

    if let Some((pid, kind)) = action_to_run {
        state
            .drone_agent
            .spawn_plugin_action(&pid, kind, session, ui.ctx(), toasts);
    }

    if let Some(pid) = logs_to_toggle {
        if state.drone_agent.logs_plugin_id.as_deref() == Some(pid.as_str()) {
            state.drone_agent.logs_plugin_id = None;
            state.drone_agent.logs_lines.clear();
            state.drone_agent.logs_loading = false;
            state.drone_agent.logs_last_refresh = None;
        } else {
            state.drone_agent.logs_plugin_id = Some(pid.clone());
            state.drone_agent.logs_lines.clear();
            state.drone_agent.spawn_logs_fetch(&pid, session, ui.ctx());
        }
    }

    // 4. Logs Panel (last 200 stderr lines, refreshed every 2 s while open)
    if let Some(log_pid) = state.drone_agent.logs_plugin_id.clone() {
        let rem_h = non_neg(ui.available_height());
        ui.allocate_ui(vec2(non_neg(ui.available_width()), rem_h), |ui| {
            shared::card_frame(colors)
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    ui.set_height(non_neg(ui.available_height()));

                    let log_text = state.drone_agent.logs_lines.join("\n");
                    let mut close_logs = false;

                    ui.horizontal(|ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.label(
                            RichText::new(i18n::agent_logs_title(&log_pid))
                                .font(theme::font_body_semibold())
                                .color(colors.fg),
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                            if shared::ghost_close_button(ui, colors).clicked() {
                                close_logs = true;
                            }

                            let copy_key = format!("agent_log:{log_pid}");
                            let is_copied = state
                                .copied_toast
                                .as_ref()
                                .is_some_and(|(k, _)| k == &copy_key);
                            let copy_lbl = if is_copied {
                                i18n::t(Key::MessagesCopied)
                            } else {
                                i18n::t(Key::MessagesCopy)
                            };
                            if shared::ghost_button(ui, colors, icons::COPY, copy_lbl).clicked() {
                                ui.ctx().copy_text(log_text.clone());
                                state.copied_toast = Some((copy_key, Instant::now()));
                            }

                            ui.checkbox(
                                &mut state.drone_agent.logs_auto_scroll,
                                i18n::t(Key::PluginsLogsAutoScroll),
                            );
                        });
                    });
                    ui.add_space(6.0);

                    Frame::NONE
                        .fill(colors.surface2)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.set_height(non_neg(ui.available_height()));

                            egui::ScrollArea::vertical()
                                .id_salt(("drone_agent_log_scroll", &log_pid))
                                .auto_shrink([false, false])
                                .stick_to_bottom(state.drone_agent.logs_auto_scroll)
                                .show(ui, |ui| {
                                    ui.set_width(non_neg(ui.available_width()));
                                    if log_text.trim().is_empty() {
                                        let empty_lbl = if state.drone_agent.logs_loading {
                                            i18n::t(Key::AgentLoading)
                                        } else {
                                            i18n::t(Key::PluginsLogsEmpty)
                                        };
                                        ui.label(
                                            RichText::new(empty_lbl)
                                                .font(theme::font_body())
                                                .color(colors.fg_muted),
                                        );
                                    } else {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&log_text)
                                                    .font(FontId::new(12.0, theme::mono()))
                                                    .color(colors.fg),
                                            )
                                            .selectable(true)
                                            .wrap(),
                                        );
                                    }
                                });
                        });

                    if close_logs {
                        state.drone_agent.logs_plugin_id = None;
                        state.drone_agent.logs_lines.clear();
                        state.drone_agent.logs_loading = false;
                        state.drone_agent.logs_last_refresh = None;
                    }
                });
        });
    }
}

fn render_remote_access_detail(
    ui: &mut Ui,
    state: &mut PluginsPageState,
    remote: &mut RemoteAccess,
    session: &Arc<Session>,
    user_store: &Arc<std::sync::Mutex<lunar_app::UserStore>>,
    colors: &ThemeColors,
) {
    let is_admin = can_toggle(session.actor().as_ref());
    let is_starting = remote.is_starting();
    let is_running = remote.is_running();

    let (status_text, status_tone) = if is_starting {
        (i18n::t(Key::RemoteStarting), BadgeTone::Warn)
    } else if is_running {
        (i18n::t(Key::RemoteOn), BadgeTone::Ok)
    } else {
        (i18n::t(Key::RemoteOff), BadgeTone::Muted)
    };

    // Header: 48 px tile + title + badges + description on left; Aç/Kapat action on right
    let header_w = non_neg(ui.available_width());
    let middle_max_w = non_neg(header_w - 48.0 - 14.0 - 120.0);
    ui.horizontal(|ui| {
        ui.set_width(header_w);

        shared::initials_tile(
            ui,
            colors,
            REMOTE_ACCESS_TILE_ID,
            i18n::t(Key::RemoteTitle),
            48.0,
            10,
        );
        ui.add_space(6.0);

        ui.vertical(|ui| {
            ui.set_max_width(middle_max_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                ui.label(
                    RichText::new(i18n::t(Key::RemoteTitle))
                        .font(FontId::new(18.0, theme::semibold()))
                        .color(colors.fg),
                );
                shared::status_badge(
                    ui,
                    colors,
                    BadgeTone::Muted,
                    i18n::t(Key::PluginsGroupBuiltIn),
                );
                shared::status_badge(ui, colors, status_tone, status_text);
            });
            ui.add(
                egui::Label::new(
                    RichText::new(i18n::t(Key::RemoteDetailDesc))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                )
                .wrap(),
            );
        });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let enabled = is_admin && !is_starting;
            let resp = if !enabled {
                let btn_label = if is_starting {
                    i18n::t(Key::RemoteStarting)
                } else if is_running {
                    i18n::t(Key::RemoteTurnOff)
                } else {
                    i18n::t(Key::RemoteTurnOn)
                };
                let disabled_btn = egui::Button::new(
                    RichText::new(btn_label)
                        .font(theme::font_body())
                        .color(colors.fg_muted.gamma_multiply(0.55)),
                )
                .fill(colors.surface2.gamma_multiply(0.60))
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(6))
                .min_size(vec2(72.0, 32.0));
                ui.add_enabled(false, disabled_btn)
            } else if is_running {
                shared::danger_button(
                    ui,
                    colors,
                    format!("{} {}", icons::STOP, i18n::t(Key::RemoteTurnOff)),
                )
            } else {
                shared::primary_button(
                    ui,
                    colors,
                    format!("{} {}", icons::PLAY, i18n::t(Key::RemoteTurnOn)),
                )
            };

            if !is_admin {
                resp.clone().on_hover_text(i18n::t(Key::RemoteAdminOnly));
            }

            if resp.clicked() {
                if is_running {
                    remote.stop(session);
                } else if !is_starting {
                    let _ = remote.start(session, user_store);
                }
            }
        });
    });

    ui.add_space(12.0);

    // Missing admin or last_error callout under header
    let has_admin = user_store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .has_admin();
    if !is_running && !is_starting && !has_admin {
        shared::callout(
            ui,
            colors,
            BadgeTone::Warn,
            icons::WARNING,
            i18n::t(Key::RemoteCreateAdminNotice),
        );
        ui.add_space(10.0);
    } else if !is_running
        && !is_starting
        && let Some(err) = remote.last_error()
    {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
        ui.add_space(10.0);
    }

    shared::hairline_divider(ui, colors);
    ui.add_space(12.0);

    egui::ScrollArea::vertical()
        .id_salt("remote_access_detail_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));

            shared::setting_group_label(ui, colors, i18n::t(Key::RemoteAccessAddresses));
            ui.add_space(4.0);
            shared::hairline_divider(ui, colors);

            if is_running {
                let addrs = remote.addresses();
                if addrs.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(i18n::t(Key::RemoteNoAddressFound))
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    ui.add_space(8.0);
                    shared::hairline_divider(ui, colors);
                } else {
                    for addr in addrs {
                        let url_copy = addr.url.clone();
                        shared::definition_row(ui, colors, &addr.label, 140.0, |ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&addr.url)
                                            .font(FontId::new(12.5, theme::mono()))
                                            .color(colors.fg),
                                    )
                                    .selectable(true),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let is_copied = state
                                        .copied_toast
                                        .as_ref()
                                        .is_some_and(|(k, _)| k == &url_copy);
                                    let copy_lbl = if is_copied {
                                        i18n::t(Key::MessagesCopied)
                                    } else {
                                        i18n::t(Key::MessagesCopy)
                                    };
                                    if shared::ghost_button(ui, colors, icons::COPY, copy_lbl)
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(url_copy.clone());
                                        state.copied_toast = Some((url_copy, Instant::now()));
                                    }
                                });
                            });
                        });
                    }
                }
            } else {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(i18n::t(Key::RemoteServerStoppedHint))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
                ui.add_space(8.0);
                shared::hairline_divider(ui, colors);
            }

            ui.add_space(14.0);
            let clients = remote.clients();
            shared::setting_group_label(ui, colors, &i18n::remote_connected_clients(clients.len()));
            ui.add_space(4.0);
            shared::hairline_divider(ui, colors);

            if !is_running || clients.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(i18n::t(Key::RemoteNoClients))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
                ui.add_space(8.0);
                shared::hairline_divider(ui, colors);
            } else {
                for client in &clients {
                    let role_label = i18n::role_label(client.role);
                    let peer_ip = client.peer.ip().to_string();
                    let secs = std::time::SystemTime::now()
                        .duration_since(client.connected_at)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let time_str = i18n::remote_connected_duration(secs);

                    shared::definition_row(ui, colors, &client.username, 140.0, |ui| {
                        ui.horizontal(|ui| {
                            shared::status_badge(ui, colors, BadgeTone::Info, role_label);
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(peer_ip)
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(time_str)
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                );
                            });
                        });
                    });
                }
            }

            ui.add_space(14.0);
            shared::callout(
                ui,
                colors,
                BadgeTone::Info,
                icons::LOCK,
                i18n::t(Key::RemoteFirewallNotice),
            );
        });
}

fn render_plugin_details(
    ui: &mut Ui,
    state: &mut PluginsPageState,
    plugin: &PluginDetail,
    manager: &PluginManager,
    session: &Arc<Session>,
    colors: &ThemeColors,
) {
    let current_state = state.states.get(&plugin.id).unwrap_or(&plugin.state);
    let state_info = resolve_plugin_state_info(Some(current_state), plugin.enabled);

    // 1. Header: 48 px icon tile + name + version + status pill; Başlat / Durdur on right
    let header_w = non_neg(ui.available_width());
    let middle_max_w = non_neg(header_w - 48.0 - 14.0 - 120.0);
    ui.horizontal(|ui| {
        ui.set_width(header_w);

        shared::initials_tile(ui, colors, &plugin.id, &plugin.name, 48.0, 10);
        ui.add_space(6.0);

        ui.vertical(|ui| {
            ui.set_max_width(middle_max_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                ui.label(
                    RichText::new(&plugin.name)
                        .font(FontId::new(18.0, theme::semibold()))
                        .color(colors.fg),
                );
                ui.label(
                    RichText::new(format!("v{}", plugin.version))
                        .font(FontId::new(12.5, theme::mono()))
                        .color(colors.fg_muted),
                );
                shared::status_badge(ui, colors, state_info.tone, state_info.badge_text);
            });
            ui.add(
                egui::Label::new(
                    RichText::new(&plugin.description)
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                )
                .wrap(),
            );
        });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if state_info.can_stop {
                if shared::danger_button(
                    ui,
                    colors,
                    format!("{} {}", icons::STOP, i18n::t(Key::PluginsStopBtn)),
                )
                .clicked()
                {
                    match manager.stop(session, &plugin.id) {
                        Ok(()) => {
                            state.action_errors.remove(&plugin.id);
                            state.states = manager.states();
                            state.last_states_refresh = Some(Instant::now());
                        }
                        Err(err) => {
                            state.action_errors.insert(plugin.id.clone(), err);
                        }
                    }
                }
            } else if state_info.can_start {
                #[cfg(not(target_os = "android"))]
                {
                    if shared::primary_button(
                        ui,
                        colors,
                        format!("{} {}", icons::PLAY, i18n::t(Key::PluginsStartBtn)),
                    )
                    .clicked()
                    {
                        match manager.start(session, &plugin.id) {
                            Ok(()) => {
                                state.action_errors.remove(&plugin.id);
                                state.states = manager.states();
                                state.last_states_refresh = Some(Instant::now());
                            }
                            Err(err) => {
                                state.action_errors.insert(plugin.id.clone(), err);
                            }
                        }
                    }
                }
                #[cfg(target_os = "android")]
                {
                    ui.label(
                        RichText::new(i18n::android_desktop_only_notice())
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                }
            } else {
                let disabled_btn = egui::Button::new(
                    RichText::new(format!("{} {}", icons::PLAY, i18n::t(Key::PluginsStartBtn)))
                        .font(theme::font_body())
                        .color(colors.fg_muted.gamma_multiply(0.55)),
                )
                .fill(colors.surface2.gamma_multiply(0.60))
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(6))
                .min_size(vec2(0.0, 32.0));
                let reason = if !plugin.enabled {
                    i18n::t(Key::PluginsDisabledReason)
                } else {
                    i18n::t(Key::PluginsMissingDepsReason)
                };
                ui.add_enabled(false, disabled_btn).on_hover_text(reason);
            }
        });
    });

    ui.add_space(10.0);

    // Error / Warning callout under header
    if let Some(err_msg) = state.action_errors.get(&plugin.id) {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err_msg);
        ui.add_space(10.0);
    } else if let Some(detail) = &state_info.detail_text {
        let callout_tone = if state_info.is_error {
            BadgeTone::Danger
        } else {
            BadgeTone::Warn
        };
        shared::callout(ui, colors, callout_tone, icons::WARNING, detail);
        ui.add_space(10.0);
    }

    let files = state
        .settings_files
        .get(&plugin.id)
        .cloned()
        .unwrap_or_default();
    let is_alert_rules = plugin.id == super::plugin_settings::ALERT_RULES_PLUGIN_ID;

    if (state.detail_tab == PluginDetailTab::Rules && !is_alert_rules)
        || (state.detail_tab == PluginDetailTab::Settings && files.is_empty())
    {
        state.detail_tab = PluginDetailTab::General;
    }

    // 2. Segmented tabs: Genel / İzinler / Bağımlılıklar / Günlük [/ Kurallar] [/ Ayarlar]
    let mut tabs = vec![
        (PluginDetailTab::General, i18n::t(Key::SettingsTabGeneral)),
        (
            PluginDetailTab::Permissions,
            i18n::t(Key::PluginsTabPermissions),
        ),
        (
            PluginDetailTab::Dependencies,
            i18n::t(Key::PluginsTabDependencies),
        ),
        (PluginDetailTab::Logs, i18n::t(Key::PluginsTabLogs)),
    ];
    if is_alert_rules {
        tabs.push((PluginDetailTab::Rules, i18n::t(Key::PluginsTabRules)));
    }
    if !files.is_empty() {
        tabs.push((PluginDetailTab::Settings, i18n::t(Key::PluginsTabSettings)));
    }
    shared::tab_bar(ui, colors, &mut state.detail_tab, &tabs);
    ui.add_space(12.0);

    // 3. Tab content
    match state.detail_tab {
        PluginDetailTab::General => {
            egui::ScrollArea::vertical()
                .id_salt("plugin_detail_general_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    shared::hairline_divider(ui, colors);

                    let dev_text = if plugin.authors.is_empty() {
                        i18n::t(Key::PluginsDevNotSpecified).to_string()
                    } else {
                        plugin.authors.join(", ")
                    };
                    let dev_col = if plugin.authors.is_empty() {
                        colors.fg_muted
                    } else {
                        colors.fg
                    };
                    shared::definition_row(
                        ui,
                        colors,
                        i18n::t(Key::PluginsFieldDeveloper),
                        130.0,
                        |ui| {
                            ui.label(
                                RichText::new(dev_text)
                                    .font(theme::font_body())
                                    .color(dev_col),
                            );
                        },
                    );

                    shared::definition_row(ui, colors, i18n::t(Key::PluginsFieldId), 130.0, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&plugin.id)
                                    .font(FontId::new(12.5, theme::mono()))
                                    .color(colors.fg),
                            )
                            .selectable(true),
                        );
                    });

                    shared::definition_row(
                        ui,
                        colors,
                        i18n::t(Key::PluginsFieldLocation),
                        130.0,
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let copy_key = format!("path:{}", plugin.id);
                                    let is_copied = state
                                        .copied_toast
                                        .as_ref()
                                        .is_some_and(|(k, _)| k == &copy_key);
                                    let lbl = if is_copied {
                                        i18n::t(Key::MessagesCopied)
                                    } else {
                                        i18n::t(Key::MessagesCopy)
                                    };
                                    if shared::ghost_button(ui, colors, icons::COPY, lbl).clicked()
                                    {
                                        ui.ctx().copy_text(plugin.path.clone());
                                        state.copied_toast = Some((copy_key, Instant::now()));
                                    }

                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&plugin.path)
                                                    .font(FontId::new(12.0, theme::mono()))
                                                    .color(colors.fg),
                                            )
                                            .wrap(),
                                        );
                                    });
                                });
                            });
                        },
                    );

                    shared::definition_row(
                        ui,
                        colors,
                        i18n::t(Key::PluginsFieldEnabled),
                        130.0,
                        |ui| {
                            let (en_text, en_tone) = if plugin.enabled {
                                (i18n::t(Key::RemoteOn), BadgeTone::Ok)
                            } else {
                                (i18n::t(Key::RemoteOff), BadgeTone::Muted)
                            };
                            shared::status_badge(ui, colors, en_tone, en_text);
                        },
                    );

                    shared::definition_row(
                        ui,
                        colors,
                        i18n::t(Key::PluginsFieldCapabilities),
                        130.0,
                        |ui| {
                            if plugin.capabilities.is_empty() {
                                ui.label(
                                    RichText::new(i18n::t(Key::PluginsNoCapabilities))
                                        .font(theme::font_body())
                                        .color(colors.fg_muted),
                                );
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                    for cap in &plugin.capabilities {
                                        Frame::NONE
                                            .fill(colors.surface2)
                                            .stroke(Stroke::new(1.0_f32, colors.border))
                                            .corner_radius(CornerRadius::same(4))
                                            .inner_margin(Margin::symmetric(8, 3))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(cap)
                                                        .font(FontId::new(12.0, theme::mono()))
                                                        .color(colors.fg),
                                                );
                                            });
                                    }
                                });
                            }
                        },
                    );
                });
        }
        PluginDetailTab::Permissions => {
            egui::ScrollArea::vertical()
                .id_salt("plugin_detail_perms_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));

                    if plugin.permissions.is_empty() {
                        shared::empty_state(
                            ui,
                            colors,
                            Some(icons::SHIELD_CHECK),
                            i18n::t(Key::PluginsNoPermissions),
                            None,
                            None,
                        );
                    } else {
                        shared::hairline_divider(ui, colors);
                        for perm in &plugin.permissions {
                            let info = permission_presentation(perm);
                            let (risk_fg, _) = info.risk.tone().colors(colors);

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.set_width(non_neg(ui.available_width()));

                                ui.label(RichText::new(info.icon).size(16.0).color(risk_fg));
                                ui.add_space(4.0);

                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&info.sentence)
                                                .font(theme::font_body())
                                                .color(colors.fg),
                                        )
                                        .wrap(),
                                    );
                                    ui.label(
                                        RichText::new(perm)
                                            .font(FontId::new(11.5, theme::mono()))
                                            .color(colors.fg_muted),
                                    );
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    shared::status_badge(
                                        ui,
                                        colors,
                                        info.risk.tone(),
                                        info.risk.label(),
                                    );
                                });
                            });
                            ui.add_space(10.0);
                            shared::hairline_divider(ui, colors);
                        }
                    }
                });
        }
        PluginDetailTab::Dependencies => {
            egui::ScrollArea::vertical()
                .id_salt("plugin_detail_deps_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));

                    shared::setting_group_label(ui, colors, i18n::t(Key::PluginsDepsNeeds));
                    ui.add_space(4.0);
                    shared::hairline_divider(ui, colors);

                    if plugin.dependencies.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(i18n::t(Key::PluginsDepsNoNeeds))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        ui.add_space(8.0);
                        shared::hairline_divider(ui, colors);
                    } else {
                        for dep_id in &plugin.dependencies {
                            render_dependency_row(
                                ui,
                                dep_id,
                                &state.plugins,
                                &state.states,
                                colors,
                            );
                        }
                    }

                    ui.add_space(18.0);

                    shared::setting_group_label(ui, colors, i18n::t(Key::PluginsDepsDependents));
                    ui.add_space(4.0);
                    shared::hairline_divider(ui, colors);

                    if plugin.dependents.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(i18n::t(Key::PluginsDepsNoDependents))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        ui.add_space(8.0);
                        shared::hairline_divider(ui, colors);
                    } else {
                        for dep_id in &plugin.dependents {
                            render_dependency_row(
                                ui,
                                dep_id,
                                &state.plugins,
                                &state.states,
                                colors,
                            );
                        }
                    }
                });
        }
        PluginDetailTab::Logs => {
            let tail = manager.stderr_tail(&plugin.id);
            let tail_200 = if tail.len() > 200 {
                tail[tail.len() - 200..].to_vec()
            } else {
                tail
            };
            let log_text = tail_200.join("\n");

            ui.horizontal(|ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.label(
                    RichText::new(i18n::t(Key::PluginsLogsHeader))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                    let copy_key = format!("log:{}", plugin.id);
                    let is_copied = state
                        .copied_toast
                        .as_ref()
                        .is_some_and(|(k, _)| k == &copy_key);
                    let copy_lbl = if is_copied {
                        i18n::t(Key::MessagesCopied)
                    } else {
                        i18n::t(Key::MessagesCopy)
                    };
                    if shared::ghost_button(ui, colors, icons::COPY, copy_lbl).clicked() {
                        ui.ctx().copy_text(log_text.clone());
                        state.copied_toast = Some((copy_key, Instant::now()));
                    }

                    ui.checkbox(
                        &mut state.log_auto_scroll,
                        i18n::t(Key::PluginsLogsAutoScroll),
                    );
                });
            });
            ui.add_space(8.0);

            let log_h = non_neg(ui.available_height());
            Frame::NONE
                .fill(colors.surface2)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    ui.set_height(non_neg(log_h - 22.0));

                    egui::ScrollArea::vertical()
                        .id_salt(format!("plugin_log_scroll_{}", plugin.id))
                        .auto_shrink([false, false])
                        .stick_to_bottom(state.log_auto_scroll)
                        .show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            if log_text.trim().is_empty() {
                                ui.label(
                                    RichText::new(i18n::t(Key::PluginsLogsEmpty))
                                        .font(theme::font_body())
                                        .color(colors.fg_muted),
                                );
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&log_text)
                                            .font(FontId::new(12.0, theme::mono()))
                                            .color(colors.fg),
                                    )
                                    .selectable(true)
                                    .wrap(),
                                );
                            }
                        });
                });
        }
        PluginDetailTab::Rules => {
            super::plugin_settings::render_rules_tab(
                ui,
                &mut state.plugin_settings,
                &mut state.action_errors,
                &mut state.states,
                &mut state.last_states_refresh,
                plugin,
                manager,
                session,
                colors,
            );
        }
        PluginDetailTab::Settings => {
            super::plugin_settings::render_settings_tab(
                ui,
                &mut state.plugin_settings,
                &mut state.action_errors,
                &mut state.states,
                &mut state.last_states_refresh,
                plugin,
                &files,
                manager,
                session,
                colors,
            );
        }
    }
}

fn render_dependency_row(
    ui: &mut Ui,
    dep_id: &str,
    all_plugins: &[PluginDetail],
    states: &HashMap<String, PluginState>,
    colors: &ThemeColors,
) {
    let found = all_plugins.iter().find(|p| p.id == dep_id);
    let (display_name, status_text, tone) = match found {
        Some(p) => {
            let st = states.get(&p.id).unwrap_or(&p.state);
            let info = resolve_plugin_state_info(Some(st), p.enabled);
            (p.name.as_str(), info.badge_text, info.tone)
        }
        None => (dep_id, i18n::t(Key::PluginsDepNotFound), BadgeTone::Danger),
    };
    let dot_col = tone_dot_color(tone, colors);

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.set_width(non_neg(ui.available_width()));

        let (dot_rect, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
        if ui.is_rect_visible(dot_rect) {
            ui.painter().circle_filled(dot_rect.center(), 3.5, dot_col);
        }

        ui.label(
            RichText::new(display_name)
                .font(theme::font_body_semibold())
                .color(colors.fg),
        );
        if display_name != dep_id {
            ui.label(
                RichText::new(dep_id)
                    .font(FontId::new(11.5, theme::mono()))
                    .color(colors.fg_muted),
            );
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(status_text)
                    .font(theme::font_meta())
                    .color(dot_col),
            );
        });
    });
    ui.add_space(8.0);
    shared::hairline_divider(ui, colors);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_permission_presentation_risk() {
        let tel = permission_presentation("telemetry_read");
        assert_eq!(tel.risk, RiskLevel::Low);
        assert_eq!(tel.risk.label_for(Lang::Tr), "Düşük");

        let pr = permission_presentation("param_read");
        assert_eq!(pr.risk, RiskLevel::Low);

        let cmd = permission_presentation("vehicle_command");
        assert_eq!(cmd.risk, RiskLevel::High);
        assert_eq!(cmd.risk.label_for(Lang::Tr), "Yüksek");

        let pw = permission_presentation("param_write");
        assert_eq!(pw.risk, RiskLevel::High);

        let custom = permission_presentation("ui_notify");
        assert_eq!(custom.risk, RiskLevel::Medium);
        assert_eq!(custom.risk.label_for(Lang::Tr), "Orta");
    }

    #[test]
    fn test_matches_filter() {
        assert!(matches_filter(
            &PluginState::Running,
            false,
            PluginFilter::All
        ));
        assert!(matches_filter(
            &PluginState::Running,
            false,
            PluginFilter::Running
        ));
        assert!(!matches_filter(
            &PluginState::Running,
            false,
            PluginFilter::Stopped
        ));

        assert!(matches_filter(
            &PluginState::Crashed("boom".into()),
            false,
            PluginFilter::Error
        ));
        assert!(matches_filter(
            &PluginState::Ready,
            true,
            PluginFilter::Error
        ));
        assert!(matches_filter(
            &PluginState::Ready,
            false,
            PluginFilter::Stopped
        ));
        assert!(matches_filter(
            &PluginState::Disabled,
            false,
            PluginFilter::Stopped
        ));
    }

    #[test]
    fn test_can_manage_agent_plugins_roles() {
        assert!(can_manage_agent_plugins(Some(Role::Admin)));
        assert!(can_manage_agent_plugins(Some(Role::Moderator)));
        assert!(!can_manage_agent_plugins(Some(Role::Viewer)));
        assert!(!can_manage_agent_plugins(None));
    }

    #[test]
    fn test_agent_plugin_state_badge_mapping() {
        i18n::set_lang(Lang::Tr);
        assert_eq!(
            agent_plugin_state_badge(AgentPluginState::Running).1,
            BadgeTone::Ok
        );
        assert_eq!(
            agent_plugin_state_badge(AgentPluginState::Starting).1,
            BadgeTone::Warn
        );
        assert_eq!(
            agent_plugin_state_badge(AgentPluginState::Waiting).1,
            BadgeTone::Warn
        );
        assert_eq!(
            agent_plugin_state_badge(AgentPluginState::MissingDeps).1,
            BadgeTone::Warn
        );
        assert_eq!(
            agent_plugin_state_badge(AgentPluginState::Ready).1,
            BadgeTone::Muted
        );
        assert_eq!(
            agent_plugin_state_badge(AgentPluginState::Disabled).1,
            BadgeTone::Muted
        );
        assert_eq!(
            agent_plugin_state_badge(AgentPluginState::Crashed).1,
            BadgeTone::Danger
        );
        assert_eq!(
            agent_plugin_state_badge(AgentPluginState::Error).1,
            BadgeTone::Danger
        );
    }
}
