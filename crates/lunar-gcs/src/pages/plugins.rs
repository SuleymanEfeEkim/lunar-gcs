//! Eklentiler (Plugins) page: master/detail plugin manager with built-in Remote Access,
//! status filters, initials avatars, permissions risk tags, dependencies, and logs.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Ui, vec2,
};
use lunar_app::plugins::{PluginDetail, PluginManager, PluginState};
use lunar_app::session::Session;

use crate::i18n::{self, Key, Lang};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::remote_access::{RemoteAccess, can_toggle};
use crate::widgets::shared::{self, BadgeTone, non_neg};

const LIST_WIDTH: f32 = 360.0;
const LIST_ROW_HEIGHT: f32 = 64.0;
const REMOTE_ACCESS_TILE_ID: &str = "__remote_access__";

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

pub struct PluginsPageState {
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
}

impl Default for PluginsPageState {
    fn default() -> Self {
        Self {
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
        }
    }
}

impl PluginsPageState {
    pub fn reload(&mut self, manager: &PluginManager) {
        self.plugins = manager.list();
        self.states = manager.states();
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

struct PluginStateInfo {
    badge_text: &'static str,
    tone: BadgeTone,
    detail_text: Option<String>,
    is_error: bool,
    can_start: bool,
    can_stop: bool,
}

fn resolve_plugin_state_info(state_opt: Option<&PluginState>, is_enabled: bool) -> PluginStateInfo {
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

pub fn render_plugins_page(
    ui: &mut Ui,
    state: &mut PluginsPageState,
    manager: &PluginManager,
    session: &Arc<Session>,
    remote: &mut RemoteAccess,
    user_store: &Arc<std::sync::Mutex<lunar_app::UserStore>>,
    colors: &ThemeColors,
) {
    if !state.initialized {
        state.reload(manager);
        state.initialized = true;
    }

    // Refresh states at most twice per second (every 500 ms)
    let now = Instant::now();
    let should_refresh = match state.last_states_refresh {
        Some(last) => now.duration_since(last) >= Duration::from_millis(500),
        None => true,
    };
    if should_refresh {
        state.states = manager.states();
        state.last_states_refresh = Some(now);
    }

    if let Some((_, at)) = &state.copied_toast
        && at.elapsed().as_secs_f32() >= 2.5
    {
        state.copied_toast = None;
    }

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // Header: title + one-line purpose on left; filter segmented + search on right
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
                ui.spacing_mut().item_spacing = vec2(10.0, 0.0);

                // Search Box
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
                                    .desired_width(150.0)
                                    .hint_text(
                                        RichText::new(i18n::t(Key::PluginsSearchHint))
                                            .font(theme::font_body())
                                            .color(colors.fg_muted),
                                    )
                                    .vertical_align(Align::Center),
                            );
                        });
                    });

                // Segmented filter: Tümü / Çalışan / Hata / Durdurulmuş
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

    // Handle Confirm Dialog for disabling plugin with dependents
    if let DialogResult::Confirmed {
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

    // 2. Segmented tabs: Genel / İzinler / Bağımlılıklar / Günlük
    shared::tab_bar(
        ui,
        colors,
        &mut state.detail_tab,
        &[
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
        ],
    );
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
}
