//! Ayarlar (Settings) page: Genel, Bağlantı Profilleri, İmza Anahtarları, Harita, Hakkında.
//!
//! All settings are persisted to ~/.lunaruav/settings.json.
//! Keys are stored securely in ~/.lunaruav/keys with fingerprints displayed, never revealing secrets.

use std::path::{Path, PathBuf};
use std::time::Instant;

use egui::{Color32, CornerRadius, FontId, Pos2, RichText, Sense, Ui, vec2};
use lunar_app::auth::{Role, UserStore};
use lunar_app::keys::{KeyInfo, create_signing_key, delete_signing_key, list_signing_keys};
use lunar_app::session::{Session, SessionStatus};
use lunar_app::settings::{
    AltUnit, AppSettings, ConnectionProfile, Language, MapLayerSetting, RtkSourceKind, ShareMode,
    SpeedUnit, TempUnit, ThemeSetting, WindUnit,
};
use lunar_app::share::parse_target_addr;
use lunar_app::sim::collect_lan_ipv4_addrs;
use lunar_app::telemetry::RtkFixStatus;
use lunar_app::wx::WxLimits;
use lunar_core::link::usb_ids::{SerialPortDescriptor, list_serial_ports};
use lunar_core::rtk::{MountpointEntry, RtkSource, RtkState, fetch_sourcetable};

use crate::i18n::{self, Key};
use crate::icons;
use crate::joystick::{ALL_AXES, JoystickManager, JoystickPollOutcome, default_mode2_mapping};
use crate::offline_tiles::{
    self, DownloadHandle, MAX_ESRI_ZOOM, MAX_OFFLINE_TILES_PER_JOB, MIN_OFFLINE_ZOOM,
    OfflineTileError,
};
use crate::theme::{self, ThemeColors};
use crate::video::{VideoStatus, VideoView};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::map_view::{FlyMapViewport, read_fly_viewport};
use crate::widgets::shared::{self, BadgeTone, non_neg};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Profiles,
    Keys,
    Map,
    Video,
    Joystick,
    Rtk,
    Share,
    Weather,
    Users,
    About,
    ChangePassword,
}

/// Background NTRIP sourcetable fetch result, taken by the UI thread.
type SourcetableSlot =
    std::sync::Arc<std::sync::Mutex<Option<Result<Vec<MountpointEntry>, String>>>>;

pub struct SettingsPageState {
    pub active_tab: SettingsTab,

    // Profile form
    pub profile_form_open: bool,
    pub editing_profile_id: Option<String>,
    pub form_profile_name: String,
    pub form_profile_kind: String,
    pub form_profile_address: String,
    pub form_profile_baud: u32,

    // Keys
    pub keys: Vec<KeyInfo>,
    pub new_key_name: String,
    pub new_key_passphrase: String,
    pub key_form_open: bool,
    pub key_error: Option<String>,
    pub signing_ports: crate::widgets::signing_ports::SigningPortsUiState,

    // Map Cache
    /// Map tile cache size, computed on a background thread (walking ~10k tiles on the UI
    /// thread froze the first open of Settings). `None` while computing.
    pub cache_size_bytes: std::sync::Arc<std::sync::Mutex<Option<u64>>>,
    pub cache_cleared_toast: Option<Instant>,

    // Offline Map
    /// Offline satellite tile directory size, computed on a background thread. `None` while computing.
    pub offline_size_bytes: std::sync::Arc<std::sync::Mutex<Option<u64>>>,
    pub offline_deleted_toast: Option<Instant>,
    pub offline_zmin: u8,
    pub offline_zmax: u8,
    pub offline_synced_viewport: Option<FlyMapViewport>,
    pub offline_download: Option<DownloadHandle>,
    pub offline_download_was_running: bool,
    pub offline_error: Option<String>,

    // Common
    pub confirm_dialog: ConfirmDialogState,
    pub pending_delete_profile: Option<String>,
    pub pending_delete_key: Option<String>,
    pub initialized: bool,

    // Users tab
    pub auth_toggle_error: Option<String>,
    pub user_form_open: bool,
    pub new_user_name: String,
    pub new_user_role: Role,
    pub new_user_password: String,
    pub new_user_password2: String,
    pub user_action_error: Option<String>,
    pub resetting_password_user: Option<String>,
    pub reset_password_pw1: String,
    pub reset_password_pw2: String,
    pub pending_delete_user: Option<String>,

    // Change password tab (for Moderator/Viewer)
    pub change_password_pw1: String,
    pub change_password_pw2: String,
    pub change_password_error: Option<String>,
    pub change_password_success: Option<String>,

    // RTK tab
    pub rtk_port_text: String,
    pub rtk_port_synced: bool,
    pub rtk_show_password: bool,
    pub rtk_sourcetable: Vec<MountpointEntry>,
    pub rtk_sourcetable_fetching: bool,
    pub rtk_sourcetable_error: Option<String>,
    pub rtk_sourcetable_open: bool,
    pub rtk_sourcetable_result: SourcetableSlot,
    pub rtk_action_error: Option<String>,
    pub rtk_serial_ports: Vec<SerialPortDescriptor>,
    pub rtk_ports_loaded: bool,

    // Share tab
    pub share_port_text: String,
    pub share_port_synced: bool,
    pub share_port_error: Option<String>,
    pub share_target_input: String,
    pub share_target_error: Option<String>,
    pub share_action_error: Option<String>,
    pub share_lan_ips: Vec<std::net::Ipv4Addr>,
    pub share_ips_loaded: bool,
    pub share_copied_chip: Option<(String, Instant)>,
}

impl Default for SettingsPageState {
    fn default() -> Self {
        Self {
            active_tab: SettingsTab::General,
            profile_form_open: false,
            editing_profile_id: None,
            form_profile_name: String::new(),
            form_profile_kind: "serial".to_string(),
            form_profile_address: String::new(),
            form_profile_baud: 115_200,
            keys: Vec::new(),
            new_key_name: String::new(),
            new_key_passphrase: String::new(),
            key_form_open: false,
            key_error: None,
            signing_ports: crate::widgets::signing_ports::SigningPortsUiState::default(),
            cache_size_bytes: std::sync::Arc::new(std::sync::Mutex::new(None)),
            cache_cleared_toast: None,
            offline_size_bytes: std::sync::Arc::new(std::sync::Mutex::new(None)),
            offline_deleted_toast: None,
            offline_zmin: 10,
            offline_zmax: 13,
            offline_synced_viewport: None,
            offline_download: None,
            offline_download_was_running: false,
            offline_error: None,
            confirm_dialog: ConfirmDialogState::default(),
            pending_delete_profile: None,
            pending_delete_key: None,
            initialized: false,
            auth_toggle_error: None,
            user_form_open: false,
            new_user_name: String::new(),
            new_user_role: Role::Viewer,
            new_user_password: String::new(),
            new_user_password2: String::new(),
            user_action_error: None,
            resetting_password_user: None,
            reset_password_pw1: String::new(),
            reset_password_pw2: String::new(),
            pending_delete_user: None,
            change_password_pw1: String::new(),
            change_password_pw2: String::new(),
            change_password_error: None,
            change_password_success: None,
            rtk_port_text: "2101".to_string(),
            rtk_port_synced: false,
            rtk_show_password: false,
            rtk_sourcetable: Vec::new(),
            rtk_sourcetable_fetching: false,
            rtk_sourcetable_error: None,
            rtk_sourcetable_open: false,
            rtk_sourcetable_result: std::sync::Arc::new(std::sync::Mutex::new(None)),
            rtk_action_error: None,
            rtk_serial_ports: Vec::new(),
            rtk_ports_loaded: false,
            share_port_text: lunar_app::settings::DEFAULT_SHARE_PORT.to_string(),
            share_port_synced: false,
            share_port_error: None,
            share_target_input: String::new(),
            share_target_error: None,
            share_action_error: None,
            share_lan_ips: Vec::new(),
            share_ips_loaded: false,
            share_copied_chip: None,
        }
    }
}

impl SettingsPageState {
    pub fn refresh_keys(&mut self) {
        self.keys = list_signing_keys().unwrap_or_default();
    }

    pub fn refresh_cache_size(&mut self, ctx: &egui::Context) {
        let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        self.cache_size_bytes = slot.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let size = dir_size(&get_map_cache_dir());
            if let Ok(mut s) = slot.lock() {
                *s = Some(size);
            }
            ctx.request_repaint();
        });
    }

    pub fn refresh_offline_size(&mut self, ctx: &egui::Context) {
        let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        self.offline_size_bytes = slot.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let size = dir_size(&offline_tiles::offline_esri_dir());
            if let Ok(mut s) = slot.lock() {
                *s = Some(size);
            }
            ctx.request_repaint();
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_settings_page(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    settings: &mut AppSettings,
    session: &Session,
    user_store: &mut UserStore,
    video_view: &VideoView,
    joystick: &JoystickManager,
    joystick_poll: &JoystickPollOutcome,
    update_ui: &mut shared::UpdateUiState,
    is_armed: bool,
    toasts: &mut shared::ToastQueue,
    colors: &ThemeColors,
) {
    if !state.initialized {
        state.refresh_keys();
        state.refresh_cache_size(ui.ctx());
        state.refresh_offline_size(ui.ctx());
        state.initialized = true;
    }

    let current_role = session
        .current_user()
        .as_ref()
        .map(|u| u.role)
        .or_else(|| session.actor().map(|(_, r)| r));

    let is_mod_or_viewer = matches!(current_role, Some(Role::Moderator | Role::Viewer));

    if is_mod_or_viewer {
        if state.active_tab != SettingsTab::About && state.active_tab != SettingsTab::ChangePassword
        {
            state.active_tab = SettingsTab::ChangePassword;
        }
    } else if state.active_tab == SettingsTab::ChangePassword {
        state.active_tab = SettingsTab::General;
    }

    shared::set_map_traffic_prefs(
        ui.ctx(),
        shared::MapTrafficPrefs {
            show_traffic: settings.map_show_traffic,
            alt_unit: settings.alt_unit,
            speed_unit: settings.speed_unit,
        },
    );

    let avail_h = ui.available_height();
    ui.horizontal(|ui| {
        ui.set_height(avail_h);
        ui.spacing_mut().item_spacing = vec2(16.0, 0.0);

        // 1. Left Section Menu: 200 px wide, 34 px items, active = accent text on 12% accent fill, radius 6
        ui.allocate_ui_with_layout(
            vec2(200.0, non_neg(avail_h)),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                shared::card_frame(colors).show(ui, |ui| {
                    ui.set_width(174.0);
                    ui.set_height(non_neg(ui.available_height()));

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);

                        ui.label(
                            RichText::new(i18n::t(Key::SettingsTitle))
                                .font(FontId::new(16.0, theme::semibold()))
                                .color(colors.fg),
                        );
                        ui.add_space(8.0);

                        let tabs: &[(SettingsTab, &str, &str)] = if is_mod_or_viewer {
                            &[
                                (
                                    SettingsTab::ChangePassword,
                                    i18n::t(Key::SettingsTabChangePassword),
                                    icons::KEY,
                                ),
                                (
                                    SettingsTab::About,
                                    i18n::t(Key::SettingsTabAbout),
                                    icons::INFO,
                                ),
                            ]
                        } else {
                            &[
                                (
                                    SettingsTab::General,
                                    i18n::t(Key::SettingsTabGeneral),
                                    icons::SLIDERS,
                                ),
                                (
                                    SettingsTab::Profiles,
                                    i18n::t(Key::SettingsTabProfiles),
                                    icons::CPU,
                                ),
                                (SettingsTab::Keys, i18n::t(Key::SettingsTabKeys), icons::KEY),
                                (
                                    SettingsTab::Map,
                                    i18n::t(Key::SettingsTabMap),
                                    icons::MAP_PIN,
                                ),
                                (
                                    SettingsTab::Video,
                                    i18n::t(Key::SettingsTabVideo),
                                    icons::VIDEO_CAMERA,
                                ),
                                (
                                    SettingsTab::Joystick,
                                    i18n::t(Key::SettingsTabJoystick),
                                    egui_phosphor::regular::GAME_CONTROLLER,
                                ),
                                (SettingsTab::Rtk, i18n::t(Key::SettingsTabRtk), icons::GPS),
                                (
                                    SettingsTab::Share,
                                    i18n::t(Key::SettingsTabShare),
                                    icons::LINK,
                                ),
                                (
                                    SettingsTab::Weather,
                                    i18n::t(Key::SettingsTabWeather),
                                    egui_phosphor::regular::CLOUD_SUN,
                                ),
                                (
                                    SettingsTab::Users,
                                    i18n::t(Key::SettingsTabUsers),
                                    icons::USER,
                                ),
                                (
                                    SettingsTab::About,
                                    i18n::t(Key::SettingsTabAbout),
                                    icons::INFO,
                                ),
                            ]
                        };

                        let accent_12 = Color32::from_rgba_unmultiplied(
                            colors.accent.r(),
                            colors.accent.g(),
                            colors.accent.b(),
                            31,
                        );

                        for &(tab, label, icon) in tabs {
                            let is_active = state.active_tab == tab;
                            let item_w = non_neg(ui.available_width());
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(item_w, 34.0), Sense::click());
                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

                            if resp.clicked() {
                                state.active_tab = tab;
                            }

                            if ui.is_rect_visible(rect) {
                                let bg = if is_active {
                                    accent_12
                                } else if resp.hovered() {
                                    colors.surface2
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let fg = if is_active {
                                    colors.accent
                                } else if resp.hovered() {
                                    colors.fg
                                } else {
                                    colors.fg_muted
                                };

                                if bg != Color32::TRANSPARENT {
                                    ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
                                }

                                let icon_font = FontId::new(14.0, egui::FontFamily::Proportional);
                                ui.painter().text(
                                    Pos2::new(rect.min.x + 16.0, rect.center().y),
                                    egui::Align2::CENTER_CENTER,
                                    icon,
                                    icon_font,
                                    fg,
                                );

                                let font = if is_active {
                                    theme::font_body_semibold()
                                } else {
                                    theme::font_body()
                                };
                                let galley =
                                    ui.painter().layout_no_wrap(label.to_string(), font, fg);
                                let text_pos = Pos2::new(
                                    rect.min.x + 32.0,
                                    rect.center().y - galley.size().y * 0.5,
                                );
                                ui.painter().galley(text_pos, galley, fg);
                            }
                        }
                    });
                });
            },
        );

        // 2. Main Content Area (max width 760, left-aligned next to section menu)
        let right_width = non_neg(ui.available_width());
        ui.allocate_ui_with_layout(
            vec2(right_width, non_neg(avail_h)),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(right_width);
                ui.set_height(non_neg(avail_h));

                egui::ScrollArea::vertical()
                    .id_salt("settings_main_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let content_w = non_neg(ui.available_width()).min(760.0);
                        ui.vertical(|ui| {
                            ui.set_width(content_w);
                            ui.set_max_width(content_w);
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                            match state.active_tab {
                                SettingsTab::General if !is_mod_or_viewer => {
                                    render_general_tab(
                                        ui, settings, session, update_ui, is_armed, toasts, colors,
                                    );
                                }
                                SettingsTab::Profiles if !is_mod_or_viewer => {
                                    render_profiles_tab(ui, state, settings, colors);
                                }
                                SettingsTab::Keys if !is_mod_or_viewer => {
                                    render_keys_tab(ui, state, session, current_role, colors);
                                }
                                SettingsTab::Map if !is_mod_or_viewer => {
                                    render_map_tab(ui, state, settings, session, colors);
                                }
                                SettingsTab::Video if !is_mod_or_viewer => {
                                    render_video_tab(ui, settings, video_view, colors);
                                }
                                SettingsTab::Joystick if !is_mod_or_viewer => {
                                    render_joystick_tab(
                                        ui,
                                        settings,
                                        session,
                                        joystick,
                                        joystick_poll,
                                        toasts,
                                        colors,
                                    );
                                }
                                SettingsTab::Rtk if !is_mod_or_viewer => {
                                    render_rtk_tab(ui, state, settings, session, toasts, colors);
                                }
                                SettingsTab::Share if !is_mod_or_viewer => {
                                    render_share_tab(
                                        ui, state, settings, session, is_armed, toasts, colors,
                                    );
                                }
                                SettingsTab::Weather if !is_mod_or_viewer => {
                                    render_weather_tab(ui, settings, colors);
                                }
                                SettingsTab::Users if !is_mod_or_viewer => {
                                    render_users_tab(
                                        ui, state, settings, session, user_store, colors,
                                    );
                                }
                                SettingsTab::About => {
                                    render_about_tab(ui, colors);
                                }
                                SettingsTab::ChangePassword => {
                                    render_change_password_tab(
                                        ui, state, session, user_store, colors,
                                    );
                                }
                                _ => {
                                    render_about_tab(ui, colors);
                                }
                            }
                        });
                    });
            },
        );
    });

    // Handle Confirm Dialogs for deleting profile, key, or user
    match render_confirm_dialog(ui.ctx(), &mut state.confirm_dialog, colors) {
        DialogResult::Confirmed {
            action_id: "delete_profile",
            ..
        } => {
            if let Some(id) = state.pending_delete_profile.take() {
                settings.delete_connection_profile(&id);
                let _ = settings.save();
            }
        }
        DialogResult::Confirmed {
            action_id: "delete_key",
            ..
        } => {
            if let Some(name) = state.pending_delete_key.take() {
                let _ = delete_signing_key(&name);
                state.refresh_keys();
            }
        }
        DialogResult::Confirmed {
            action_id: "delete_user",
            ..
        } => {
            if let Some(name) = state.pending_delete_user.take() {
                if let Err(err) = session.admin_delete_user(user_store, &name) {
                    state.user_action_error = Some(err);
                } else {
                    state.user_action_error = None;
                }
            }
        }
        DialogResult::Confirmed {
            action_id: "delete_offline_map",
            ..
        } => {
            let dir = offline_tiles::offline_esri_dir();
            let _ = std::fs::remove_dir_all(&dir);
            offline_tiles::bump_clear_generation();
            offline_tiles::bump_tile_generation();
            state.refresh_offline_size(ui.ctx());
            state.offline_deleted_toast = Some(Instant::now());
        }
        DialogResult::Confirmed {
            action_id: "enable_share_full_control",
            ..
        } => {
            let mut next = settings.share.clone();
            next.mode = ShareMode::FullControl;
            match session.set_share_config(next.clone()) {
                Ok(()) => {
                    settings.share = next;
                    let _ = settings.save();
                    state.share_action_error = None;
                }
                Err(err) => {
                    state.share_action_error = Some(err.clone());
                    toasts.push(true, err);
                }
            }
        }
        DialogResult::Confirmed {
            action_id: crate::widgets::signing_ports::ACTION_CLEAR_UNSIGNED,
            ..
        } => {
            state.signing_ports.execute_pending_write(session, ui.ctx());
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Tab 1: General
// ---------------------------------------------------------------------------

fn render_section_header(ui: &mut Ui, colors: &ThemeColors, title: &str, subtitle: &str) {
    ui.label(
        RichText::new(title)
            .font(theme::font_page_title())
            .color(colors.fg),
    );
    ui.add_space(2.0);
    ui.label(
        RichText::new(subtitle)
            .font(theme::font_body())
            .color(colors.fg_muted),
    );
    ui.add_space(16.0);
}

fn render_theme_preview_tile(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    swatch: &ThemeColors,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(96.0, 60.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let border_stroke = if selected {
            egui::Stroke::new(2.0_f32, colors.accent)
        } else if response.hovered() {
            egui::Stroke::new(1.0_f32, colors.fg_muted)
        } else {
            egui::Stroke::new(1.0_f32, colors.border)
        };

        ui.painter().rect(
            rect,
            CornerRadius::same(6),
            swatch.bg,
            border_stroke,
            egui::StrokeKind::Inside,
        );

        // Mini GCS top bar inside swatch
        let top_rect = egui::Rect::from_min_max(
            Pos2::new(rect.min.x + 6.0, rect.min.y + 6.0),
            Pos2::new(rect.max.x - 6.0, rect.min.y + 13.0),
        );
        ui.painter()
            .rect_filled(top_rect, CornerRadius::same(2), swatch.surface);
        ui.painter().circle_filled(
            Pos2::new(top_rect.min.x + 4.0, top_rect.center().y),
            1.8,
            swatch.accent,
        );

        // Mini left panel
        let side_rect = egui::Rect::from_min_max(
            Pos2::new(rect.min.x + 6.0, rect.min.y + 16.0),
            Pos2::new(rect.min.x + 26.0, rect.min.y + 38.0),
        );
        ui.painter()
            .rect_filled(side_rect, CornerRadius::same(2), swatch.surface);

        // Mini content panel
        let main_rect = egui::Rect::from_min_max(
            Pos2::new(rect.min.x + 29.0, rect.min.y + 16.0),
            Pos2::new(rect.max.x - 6.0, rect.min.y + 38.0),
        );
        ui.painter()
            .rect_filled(main_rect, CornerRadius::same(2), swatch.surface);
        ui.painter().line_segment(
            [
                Pos2::new(main_rect.min.x + 4.0, main_rect.min.y + 5.0),
                Pos2::new(main_rect.max.x - 14.0, main_rect.min.y + 5.0),
            ],
            egui::Stroke::new(2.0_f32, swatch.fg),
        );
        ui.painter().line_segment(
            [
                Pos2::new(main_rect.min.x + 4.0, main_rect.min.y + 10.0),
                Pos2::new(main_rect.max.x - 8.0, main_rect.min.y + 10.0),
            ],
            egui::Stroke::new(1.5_f32, swatch.fg_muted),
        );
        let pill_rect = egui::Rect::from_min_size(
            Pos2::new(main_rect.max.x - 15.0, main_rect.max.y - 7.0),
            vec2(11.0, 4.0),
        );
        ui.painter()
            .rect_filled(pill_rect, CornerRadius::same(2), swatch.accent);

        // Radio strip at bottom of the 96x60 swatch
        let radio_y = rect.max.y - 10.5;
        let radio_center = Pos2::new(rect.min.x + 13.0, radio_y);
        if selected {
            ui.painter().circle_stroke(
                radio_center,
                5.0,
                egui::Stroke::new(1.5_f32, colors.accent),
            );
            ui.painter().circle_filled(radio_center, 2.5, colors.accent);
        } else {
            ui.painter().circle_stroke(
                radio_center,
                5.0,
                egui::Stroke::new(1.25_f32, swatch.fg_muted),
            );
        }

        let lbl_font = if selected {
            FontId::new(11.5, theme::semibold())
        } else {
            theme::font_meta()
        };
        ui.painter().text(
            Pos2::new(rect.min.x + 22.0, radio_y),
            egui::Align2::LEFT_CENTER,
            label,
            lbl_font,
            swatch.fg,
        );
    }

    response
}

fn render_general_tab(
    ui: &mut Ui,
    settings: &mut AppSettings,
    session: &Session,
    update_ui: &mut shared::UpdateUiState,
    is_armed: bool,
    toasts: &mut shared::ToastQueue,
    colors: &ThemeColors,
) {
    render_section_header(
        ui,
        colors,
        i18n::t(Key::SettingsGeneralTitle),
        i18n::t(Key::SettingsGeneralSubtitle),
    );

    // Group: Appearance
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsGroupAppearance));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsThemeLabel),
        i18n::t(Key::SettingsThemeDesc),
        |ui| {
            let prev = settings.theme;
            // Right-to-left order: Light on right, Dark on left
            if render_theme_preview_tile(
                ui,
                colors,
                i18n::t(Key::SettingsThemeLight),
                &theme::LIGHT_COLORS,
                settings.theme == ThemeSetting::Light,
            )
            .clicked()
            {
                settings.theme = ThemeSetting::Light;
            }
            if render_theme_preview_tile(
                ui,
                colors,
                i18n::t(Key::SettingsThemeDark),
                &theme::DARK_COLORS,
                settings.theme == ThemeSetting::Dark,
            )
            .clicked()
            {
                settings.theme = ThemeSetting::Dark;
            }
            if settings.theme != prev {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsPanelOpacityLabel),
        i18n::t(Key::SettingsPanelOpacityDesc),
        |ui| {
            let mut opacity_pct =
                (settings.panel_opacity * 100.0).round().clamp(40.0, 100.0) as u32;
            ui.allocate_ui_with_layout(
                vec2(44.0, 20.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(format!("{opacity_pct}%"))
                            .font(FontId::new(13.0, theme::mono()))
                            .color(colors.fg),
                    );
                },
            );

            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 20.0;
                ui.spacing_mut().slider_width = 180.0;
                ui.visuals_mut().slider_trailing_fill = true;
                ui.visuals_mut().selection.bg_fill = colors.accent;

                let slider = egui::Slider::new(&mut opacity_pct, 40..=100)
                    .show_value(false)
                    .trailing_fill(true)
                    .step_by(1.0);
                if ui.add(slider).changed() {
                    settings.panel_opacity = (opacity_pct as f32 / 100.0).clamp(0.40, 1.00);
                    theme::set_panel_opacity(settings.panel_opacity);
                    let _ = settings.save();
                }
            });
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsReduceMotionLabel),
        i18n::t(Key::SettingsReduceMotionDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.reduce_motion).changed() {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsLangLabel),
        i18n::t(Key::SettingsLangDesc),
        |ui| {
            let prev = settings.language;
            shared::segmented_control(
                ui,
                colors,
                &mut settings.language,
                &[(Language::Tr, "Türkçe"), (Language::En, "English")],
            );
            if settings.language != prev {
                i18n::set_lang(settings.language.into());
                let _ = settings.save();
            }
        },
    );

    ui.add_space(16.0);

    // Group: Units
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsGroupUnits));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsAltUnitLabel),
        i18n::t(Key::SettingsAltUnitDesc),
        |ui| {
            let prev = settings.alt_unit;
            shared::segmented_control(
                ui,
                colors,
                &mut settings.alt_unit,
                &[
                    (AltUnit::Meters, i18n::t(Key::SettingsAltUnitMeters)),
                    (AltUnit::Feet, i18n::t(Key::SettingsAltUnitFeet)),
                ],
            );
            if settings.alt_unit != prev {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsSpeedUnitLabel),
        i18n::t(Key::SettingsSpeedUnitDesc),
        |ui| {
            let prev = settings.speed_unit;
            shared::segmented_control(
                ui,
                colors,
                &mut settings.speed_unit,
                &[
                    (SpeedUnit::MetersPerSecond, "m/s"),
                    (SpeedUnit::KilometersPerHour, "km/h"),
                ],
            );
            if settings.speed_unit != prev {
                let _ = settings.save();
            }
        },
    );

    ui.add_space(16.0);

    // Group: Audio alerts
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsGroupAudio));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsVolumeLabel),
        i18n::t(Key::SettingsVolumeDesc),
        |ui| {
            // Right-to-left order: Test button, mono %, slider
            if shared::ghost_button(ui, colors, icons::BELL, i18n::t(Key::SettingsVolumeTest))
                .clicked()
            {
                session.sound().set_volume(settings.alert_volume);
                session.sound().play_caution();
            }

            let mut vol_pct = (settings.alert_volume * 100.0).round() as u32;
            ui.allocate_ui_with_layout(
                vec2(40.0, 20.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(format!("{vol_pct}%"))
                            .font(FontId::new(13.0, theme::mono()))
                            .color(colors.fg),
                    );
                },
            );

            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 20.0;
                ui.spacing_mut().slider_width = 180.0;
                ui.visuals_mut().slider_trailing_fill = true;
                ui.visuals_mut().selection.bg_fill = colors.accent;

                let slider = egui::Slider::new(&mut vol_pct, 0..=100)
                    .show_value(false)
                    .trailing_fill(true)
                    .step_by(5.0);
                if ui.add(slider).changed() {
                    settings.alert_volume = vol_pct as f32 / 100.0;
                    session.sound().set_volume(settings.alert_volume);
                    let _ = settings.save();
                }
            });
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsPluginAlertToastsLabel),
        i18n::t(Key::SettingsPluginAlertToastsDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.plugin_alert_toasts).changed() {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsPluginAlertVoiceLabel),
        i18n::t(Key::SettingsPluginAlertVoiceDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.plugin_alert_voice).changed() {
                let _ = settings.save();
            }
        },
    );

    ui.add_space(16.0);

    // Group: Telemetry recording
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsGroupRecording));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsTlogLabel),
        i18n::t(Key::SettingsTlogDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.tlog_enabled).changed() {
                session.set_tlog_enabled(settings.tlog_enabled);
                let _ = settings.save();
            }
        },
    );

    ui.add_space(16.0);

    // Group: Updates
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsGroupUpdates));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsUpdateCheckLabel),
        i18n::t(Key::SettingsUpdateCheckDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.check_updates).changed() {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsUpdatePrereleaseLabel),
        i18n::t(Key::SettingsUpdatePrereleaseDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.include_prereleases).changed() {
                let _ = settings.save();
            }
        },
    );

    let status_desc = match &update_ui.state {
        shared::UpdateCheckState::Idle => {
            i18n::settings_update_current_version(env!("CARGO_PKG_VERSION"))
        }
        shared::UpdateCheckState::Checking => i18n::t(Key::SettingsUpdateChecking).to_string(),
        shared::UpdateCheckState::UpToDate => {
            i18n::settings_update_up_to_date(env!("CARGO_PKG_VERSION"))
        }
        shared::UpdateCheckState::Available(info) => i18n::settings_update_available(&info.version),
        shared::UpdateCheckState::Error(err) => i18n::settings_update_error(err),
    };
    let is_checking = matches!(update_ui.state, shared::UpdateCheckState::Checking);
    let has_available = update_ui.available_info().is_some();

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsUpdateNowLabel),
        &status_desc,
        |ui| {
            if has_available
                && shared::primary_button(ui, colors, i18n::t(Key::SettingsUpdateViewBtn)).clicked()
            {
                update_ui.request_open_modal(is_armed, toasts);
            }
            ui.add_enabled_ui(!is_checking, |ui| {
                if shared::secondary_button(ui, colors, i18n::t(Key::SettingsUpdateCheckNowBtn))
                    .clicked()
                {
                    update_ui.start_check(
                        session.runtime_handle(),
                        settings.include_prereleases,
                        true,
                        ui.ctx(),
                    );
                }
            });
        },
    );
}

// ---------------------------------------------------------------------------
// Tab 2: Connection Profiles
// ---------------------------------------------------------------------------

fn render_profiles_tab(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    settings: &mut AppSettings,
    colors: &ThemeColors,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(i18n::t(Key::SettingsTabProfiles))
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(i18n::t(Key::SettingsProfilesSubtitle))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if shared::primary_button(ui, colors, i18n::plus_label(Key::SettingsProfilesAddBtn))
                .clicked()
            {
                state.profile_form_open = true;
                state.editing_profile_id = None;
                state.form_profile_name = i18n::t(Key::SettingsProfilesNewDefault).to_string();
                state.form_profile_kind = "udp".to_string();
                state.form_profile_address = "0.0.0.0:14550".to_string();
                state.form_profile_baud = 115_200;
            }
        });
    });

    ui.add_space(14.0);

    // Add / Edit Profile Form inside a single section_card when active
    if state.profile_form_open {
        let form_title = if state.editing_profile_id.is_some() {
            i18n::t(Key::SettingsProfilesEditTitle)
        } else {
            i18n::t(Key::SettingsProfilesCreateTitle)
        };
        shared::section_card(ui, colors, Some(form_title), |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::SettingsProfilesNameLabel))
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.form_profile_name)
                            .desired_width(220.0),
                    );
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::SettingsProfilesKindLabel))
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    let mut current_kind = state.form_profile_kind.as_str();
                    shared::segmented_control(
                        ui,
                        colors,
                        &mut current_kind,
                        &[
                            ("udp", i18n::t(Key::SettingsProfilesKindUdp)),
                            ("udpout", i18n::t(Key::SettingsProfilesKindUdpOut)),
                            ("tcp", i18n::t(Key::SettingsProfilesKindTcp)),
                            ("serial", i18n::t(Key::SettingsProfilesKindSerial)),
                        ],
                    );
                    if current_kind != state.form_profile_kind {
                        state.form_profile_kind = current_kind.to_string();
                    }
                });

                ui.horizontal(|ui| {
                    let addr_label = if state.form_profile_kind == "serial" {
                        i18n::t(Key::SettingsProfilesPortLabel)
                    } else {
                        i18n::t(Key::SettingsProfilesAddrLabel)
                    };
                    ui.label(
                        RichText::new(addr_label)
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.form_profile_address)
                            .desired_width(220.0),
                    );
                });

                if state.form_profile_kind == "serial" {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SettingsProfilesBaudLabel))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        shared::segmented_control(
                            ui,
                            colors,
                            &mut state.form_profile_baud,
                            &[(115_200, "115200"), (57_600, "57600"), (921_600, "921600")],
                        );
                    });
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    if shared::primary_button(ui, colors, i18n::t(Key::Save)).clicked() {
                        let name = state.form_profile_name.trim();
                        let addr = state.form_profile_address.trim();
                        if !name.is_empty() && !addr.is_empty() {
                            if let Some(edit_id) = &state.editing_profile_id {
                                let prof = ConnectionProfile {
                                    id: edit_id.clone(),
                                    name: name.to_string(),
                                    kind: state.form_profile_kind.clone(),
                                    address: addr.to_string(),
                                    baud: if state.form_profile_kind == "serial" {
                                        Some(state.form_profile_baud)
                                    } else {
                                        None
                                    },
                                };
                                settings.update_connection_profile(prof);
                            } else {
                                let id = format!("prof_{}", Instant::now().elapsed().as_micros());
                                let prof = ConnectionProfile {
                                    id,
                                    name: name.to_string(),
                                    kind: state.form_profile_kind.clone(),
                                    address: addr.to_string(),
                                    baud: if state.form_profile_kind == "serial" {
                                        Some(state.form_profile_baud)
                                    } else {
                                        None
                                    },
                                };
                                settings.add_connection_profile(prof);
                            }
                            let _ = settings.save();
                            state.profile_form_open = false;
                        }
                    }

                    if shared::secondary_button(ui, colors, i18n::t(Key::Cancel)).clicked() {
                        state.profile_form_open = false;
                    }
                });
            });
        });
    }

    // Profiles List (row pattern with 1 px dividers)
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsProfilesSavedGroup));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    if settings.connection_profiles.is_empty() {
        shared::empty_state(
            ui,
            colors,
            Some(icons::CPU),
            i18n::t(Key::SettingsProfilesEmpty),
            None,
            None,
        );
    } else {
        for prof in &settings.connection_profiles {
            let prof_id = prof.id.clone();
            let detail = if let Some(b) = prof.baud {
                format!("{}:{} · {} baud", prof.kind, prof.address, b)
            } else {
                format!("{}:{}", prof.kind, prof.address)
            };

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    ui.label(
                        RichText::new(&prof.name)
                            .font(theme::font_body_semibold())
                            .color(colors.fg),
                    );
                    ui.label(
                        RichText::new(detail)
                            .font(FontId::new(12.0, theme::mono()))
                            .color(colors.fg_muted),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    if shared::danger_button(ui, colors, i18n::t(Key::Delete)).clicked() {
                        state.confirm_dialog.open(
                            "delete_profile",
                            i18n::settings_profile_delete_title(&prof.name),
                            i18n::t(Key::SettingsProfilesDeleteDesc),
                            false,
                        );
                        state.pending_delete_profile = Some(prof_id.clone());
                    }

                    if shared::secondary_button(ui, colors, i18n::t(Key::Edit)).clicked() {
                        state.profile_form_open = true;
                        state.editing_profile_id = Some(prof.id.clone());
                        state.form_profile_name = prof.name.clone();
                        state.form_profile_kind = prof.kind.clone();
                        state.form_profile_address = prof.address.clone();
                        state.form_profile_baud = prof.baud.unwrap_or(115_200);
                    }
                });
            });
            ui.add_space(10.0);
            shared::hairline_divider(ui, colors);
        }
    }
}

// ---------------------------------------------------------------------------
// Tab 3: Signing Keys
// ---------------------------------------------------------------------------

fn render_keys_tab(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    session: &Session,
    current_role: Option<Role>,
    colors: &ThemeColors,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(i18n::t(Key::SettingsTabKeys))
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(i18n::t(Key::SettingsKeysSubtitle))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if shared::primary_button(ui, colors, i18n::plus_label(Key::SettingsKeysAddBtn))
                .clicked()
            {
                state.key_form_open = true;
                state.new_key_name = String::new();
                state.new_key_passphrase = String::new();
                state.key_error = None;
            }
        });
    });

    ui.add_space(12.0);

    // Security Notice Banner
    shared::callout(
        ui,
        colors,
        BadgeTone::Info,
        icons::LOCK,
        i18n::t(Key::SettingsKeysSecurityNotice),
    );
    ui.add_space(12.0);

    // Create Key Form inside section_card when active
    if state.key_form_open {
        shared::section_card(
            ui,
            colors,
            Some(i18n::t(Key::SettingsKeysCreateTitle)),
            |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SettingsKeysNameLabel))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_key_name)
                                .desired_width(220.0)
                                .hint_text(i18n::t(Key::SettingsKeysNameHint)),
                        );
                    });

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SettingsKeysPassphraseLabel))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_key_passphrase)
                                .password(true)
                                .desired_width(220.0)
                                .hint_text(i18n::t(Key::SettingsKeysPassphraseHint)),
                        );
                    });

                    if let Some(err) = &state.key_error {
                        ui.label(
                            RichText::new(err)
                                .font(theme::font_meta())
                                .color(colors.danger),
                        );
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                        if shared::primary_button(ui, colors, i18n::t(Key::SettingsKeysCreateSave))
                            .clicked()
                        {
                            let name = state.new_key_name.trim();
                            if name.is_empty() {
                                state.key_error =
                                    Some(i18n::t(Key::SettingsKeysEmptyNameErr).to_string());
                            } else {
                                let pass_opt = if state.new_key_passphrase.trim().is_empty() {
                                    None
                                } else {
                                    Some(state.new_key_passphrase.trim())
                                };
                                match create_signing_key(name, pass_opt) {
                                    Ok(_) => {
                                        state.key_form_open = false;
                                        state.key_error = None;
                                        state.refresh_keys();
                                    }
                                    Err(err) => {
                                        state.key_error = Some(err);
                                    }
                                }
                            }
                        }

                        if shared::secondary_button(ui, colors, i18n::t(Key::Cancel)).clicked() {
                            state.key_form_open = false;
                        }
                    });
                });
            },
        );
    }

    // Keys List (row pattern with 1 px dividers)
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsKeysSavedGroup));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    if state.keys.is_empty() {
        shared::empty_state(
            ui,
            colors,
            Some(icons::KEY),
            i18n::t(Key::SettingsKeysEmpty),
            None,
            None,
        );
    } else {
        for key in &state.keys {
            let key_name = key.name.clone();
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                        ui.label(RichText::new(icons::KEY).size(14.0).color(colors.accent));
                        ui.label(
                            RichText::new(&key.name)
                                .font(theme::font_body_semibold())
                                .color(colors.fg),
                        );
                    });
                    ui.label(
                        RichText::new(i18n::settings_key_fingerprint(&key.fingerprint))
                            .font(FontId::new(12.0, theme::mono()))
                            .color(colors.fg_muted),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if shared::danger_button(ui, colors, i18n::t(Key::Delete)).clicked() {
                        state.confirm_dialog.open(
                            "delete_key",
                            i18n::settings_key_delete_title(&key.name),
                            i18n::t(Key::SettingsKeysDeleteDesc),
                            false,
                        );
                        state.pending_delete_key = Some(key_name);
                    }
                });
            });
            ui.add_space(10.0);
            shared::hairline_divider(ui, colors);
        }
    }

    ui.add_space(16.0);
    let snapshot = session.snapshot();
    let can_write_params = current_role
        .map(|r| lunar_app::auth::allows(r, lunar_app::auth::Permission::VehicleConfig))
        .unwrap_or(false)
        && session.param_client().is_some();
    crate::widgets::signing_ports::render_signing_ports_card(
        ui,
        &mut state.signing_ports,
        &mut state.confirm_dialog,
        session,
        &snapshot,
        can_write_params,
        colors,
    );
}

// ---------------------------------------------------------------------------
// Tab 4: Map
// ---------------------------------------------------------------------------

fn render_map_tab(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    settings: &mut AppSettings,
    session: &Session,
    colors: &ThemeColors,
) {
    render_section_header(
        ui,
        colors,
        i18n::t(Key::SettingsMapTitle),
        i18n::t(Key::SettingsMapSubtitle),
    );

    // Group: Display and tracking
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsMapGroupDisplay));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsMapDefaultLayerLabel),
        i18n::t(Key::SettingsMapDefaultLayerDesc),
        |ui| {
            let prev = settings.map_default_layer;
            shared::segmented_control(
                ui,
                colors,
                &mut settings.map_default_layer,
                &[
                    (
                        MapLayerSetting::Satellite,
                        i18n::t(Key::SettingsMapLayerSatellite),
                    ),
                    (
                        MapLayerSetting::Street,
                        i18n::t(Key::SettingsMapLayerStreet),
                    ),
                    (
                        MapLayerSetting::Terrain,
                        i18n::t(Key::SettingsMapLayerTerrain),
                    ),
                ],
            );
            if settings.map_default_layer != prev {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsMapAutoFollowLabel),
        i18n::t(Key::SettingsMapAutoFollowDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.map_follow_vehicle).changed() {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsMapShowTrafficLabel),
        i18n::t(Key::SettingsMapShowTrafficDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.map_show_traffic).changed() {
                shared::set_map_traffic_prefs(
                    ui.ctx(),
                    shared::MapTrafficPrefs {
                        show_traffic: settings.map_show_traffic,
                        alt_unit: settings.alt_unit,
                        speed_unit: settings.speed_unit,
                    },
                );
                let _ = settings.save();
            }
        },
    );

    ui.add_space(16.0);

    // Group: Offline cache
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsMapGroupCache));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsMapTileCacheLabel),
        i18n::t(Key::SettingsMapTileCacheDesc),
        |ui| {
            if shared::secondary_button(ui, colors, i18n::t(Key::SettingsMapClearCache)).clicked() {
                let cache_dir = get_map_cache_dir();
                let _ = std::fs::remove_dir_all(&cache_dir);
                let _ = std::fs::create_dir_all(&cache_dir);
                state.refresh_cache_size(ui.ctx());
                state.cache_cleared_toast = Some(Instant::now());
            }

            if let Some(at) = state.cache_cleared_toast {
                if at.elapsed().as_secs_f32() < 3.0 {
                    shared::status_badge(
                        ui,
                        colors,
                        BadgeTone::Ok,
                        i18n::t(Key::SettingsMapCacheCleared),
                    );
                } else {
                    state.cache_cleared_toast = None;
                }
            }

            let size_text = match state.cache_size_bytes.lock().ok().and_then(|s| *s) {
                Some(bytes) => format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0)),
                None => "…".to_string(),
            };
            ui.label(
                RichText::new(size_text)
                    .font(FontId::new(13.0, theme::mono()))
                    .color(colors.fg_muted),
            );
        },
    );

    ui.add_space(16.0);

    // Group: Offline map (Esri satellite area downloader)
    let is_downloading = state
        .offline_download
        .as_ref()
        .is_some_and(DownloadHandle::is_running);

    if let Some(handle) = &state.offline_download {
        let running = handle.is_running();
        if state.offline_download_was_running && !running {
            state.offline_download_was_running = false;
            state.refresh_offline_size(ui.ctx());
        } else if running {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    let fly_viewport = read_fly_viewport(ui.ctx());
    if let Some(vp) = fly_viewport
        && !is_downloading
        && state.offline_synced_viewport != Some(vp)
    {
        state.offline_synced_viewport = Some(vp);
        state.offline_zmin = vp.zoom.clamp(MIN_OFFLINE_ZOOM, MAX_ESRI_ZOOM);
        state.offline_zmax = state.offline_zmin.saturating_add(3).min(MAX_ESRI_ZOOM);
    }

    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsMapGroupOffline));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);
    ui.add_space(10.0);

    shared::callout(
        ui,
        colors,
        BadgeTone::Info,
        icons::INFO,
        i18n::t(Key::SettingsMapOfflinePolicyNotice),
    );
    ui.add_space(10.0);

    // Visible area row
    if let Some(vp) = fly_viewport {
        let area_coords = format!(
            "{:.4}..{:.4}, {:.4}..{:.4}",
            vp.bounds.min_lat, vp.bounds.max_lat, vp.bounds.min_lon, vp.bounds.max_lon
        );
        shared::definition_row(
            ui,
            colors,
            i18n::t(Key::SettingsMapOfflineAreaLabel),
            160.0,
            |ui| {
                ui.label(
                    RichText::new(area_coords)
                        .font(FontId::new(12.5, theme::mono()))
                        .color(colors.fg),
                );
            },
        );
    } else {
        shared::callout(
            ui,
            colors,
            BadgeTone::Muted,
            icons::MAP_PIN,
            i18n::t(Key::SettingsMapOfflineAreaNoBounds),
        );
        ui.add_space(6.0);
    }

    // Zoom range picker row
    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsMapOfflineZoomRangeLabel),
        i18n::t(Key::SettingsMapOfflineZoomRangeDesc),
        |ui| {
            ui.add_enabled_ui(!is_downloading, |ui| {
                // Right-to-left layout: Max control on right, Min control on left.
                zoom_stepper(
                    ui,
                    colors,
                    i18n::t(Key::SettingsMapOfflineZoomMax),
                    &mut state.offline_zmax,
                    state.offline_zmin,
                    MAX_ESRI_ZOOM,
                );
                ui.add_space(8.0);
                zoom_stepper(
                    ui,
                    colors,
                    i18n::t(Key::SettingsMapOfflineZoomMin),
                    &mut state.offline_zmin,
                    MIN_OFFLINE_ZOOM,
                    state.offline_zmax,
                );
            });
        },
    );

    ui.add_space(10.0);

    // Pre-download estimate, validation, and action button
    let tile_count = fly_viewport
        .map(|vp| offline_tiles::count_tiles(vp.bounds, state.offline_zmin, state.offline_zmax))
        .unwrap_or(0);
    let too_many_tiles = tile_count > MAX_OFFLINE_TILES_PER_JOB;

    if fly_viewport.is_some() {
        let est_bytes = offline_tiles::estimate_bytes(tile_count);
        let est_text = i18n::settings_map_offline_estimate(tile_count, &format_size(est_bytes));
        ui.label(
            RichText::new(est_text)
                .font(FontId::new(12.5, theme::mono()))
                .color(if too_many_tiles {
                    colors.warn
                } else {
                    colors.fg_muted
                }),
        );
        ui.add_space(8.0);
    }

    if too_many_tiles {
        shared::callout(
            ui,
            colors,
            BadgeTone::Warn,
            icons::WARNING,
            i18n::t(Key::SettingsMapOfflineTooManyTiles),
        );
        ui.add_space(8.0);
    }

    if let Some(err) = &state.offline_error {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
        ui.add_space(8.0);
    }

    let can_start_download =
        !is_downloading && fly_viewport.is_some() && tile_count > 0 && !too_many_tiles;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        let dl_btn = ui
            .add_enabled_ui(can_start_download, |ui| {
                shared::primary_button(
                    ui,
                    colors,
                    format!(
                        "{} {}",
                        icons::DOWNLOAD,
                        i18n::t(Key::SettingsMapOfflineDownloadBtn)
                    ),
                )
            })
            .inner;

        if dl_btn.clicked()
            && can_start_download
            && let Some(vp) = fly_viewport
        {
            match session.runtime_handle() {
                Some(rt) => {
                    match offline_tiles::start_esri_download(
                        &rt,
                        ui.ctx().clone(),
                        offline_tiles::offline_esri_dir(),
                        vp.bounds,
                        state.offline_zmin,
                        state.offline_zmax,
                    ) {
                        Ok(handle) => {
                            state.offline_download = Some(handle);
                            state.offline_download_was_running = true;
                            state.offline_error = None;
                        }
                        Err(OfflineTileError::TooManyTiles { .. }) => {
                            state.offline_error =
                                Some(i18n::t(Key::SettingsMapOfflineTooManyTiles).to_string());
                        }
                        Err(err) => {
                            state.offline_error = Some(err.to_string());
                        }
                    }
                }
                None => {
                    state.offline_error =
                        Some(i18n::t(Key::SettingsMapOfflineRuntimeUnavailable).to_string());
                }
            }
        }

        if let Some(handle) = &state.offline_download
            && handle.is_running()
            && shared::secondary_button(ui, colors, i18n::t(Key::Cancel)).clicked()
        {
            handle.request_cancel();
        }
    });

    if let Some(handle) = &state.offline_download {
        let snap = handle.snapshot();
        ui.add_space(8.0);
        let frac = if snap.total > 0 {
            (snap.done as f32 / snap.total as f32).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let bar_w = non_neg(ui.available_width()).min(420.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 4.0);
            ui.add(
                egui::ProgressBar::new(frac)
                    .desired_width(bar_w)
                    .animate(!snap.finished),
            );
            ui.label(
                RichText::new(i18n::settings_map_offline_progress(
                    snap.done,
                    snap.total,
                    snap.failed,
                ))
                .font(FontId::new(12.5, theme::mono()))
                .color(if snap.failed > 0 {
                    colors.warn
                } else {
                    colors.fg_muted
                }),
            );
        });

        if snap.finished {
            ui.add_space(6.0);
            if !snap.cancelled && snap.failed == 0 {
                let msg = i18n::settings_map_offline_done_ok(snap.downloaded, snap.skipped);
                shared::status_badge(ui, colors, BadgeTone::Ok, &msg);
            } else {
                let msg = i18n::settings_map_offline_done_warn(
                    snap.downloaded,
                    snap.skipped,
                    snap.failed,
                    snap.cancelled,
                );
                shared::status_badge(ui, colors, BadgeTone::Warn, &msg);
                if let Some(err) = &snap.last_error {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(err)
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                }
            }
        }
    }

    ui.add_space(8.0);
    shared::hairline_divider(ui, colors);

    // Stored offline map size and delete button
    let offline_bytes = state.offline_size_bytes.lock().ok().and_then(|s| *s);
    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsMapOfflineStoredLabel),
        i18n::t(Key::SettingsMapOfflineStoredDesc),
        |ui| {
            let can_delete = !is_downloading && offline_bytes.is_some_and(|b| b > 0);
            if ui
                .add_enabled_ui(can_delete, |ui| {
                    shared::danger_button(ui, colors, i18n::t(Key::SettingsMapOfflineDeleteBtn))
                })
                .inner
                .clicked()
            {
                state.confirm_dialog.open(
                    "delete_offline_map",
                    i18n::t(Key::SettingsMapOfflineDeleteTitle),
                    i18n::t(Key::SettingsMapOfflineDeleteDesc),
                    false,
                );
            }

            if let Some(at) = state.offline_deleted_toast {
                if at.elapsed().as_secs_f32() < 3.0 {
                    shared::status_badge(
                        ui,
                        colors,
                        BadgeTone::Ok,
                        i18n::t(Key::SettingsMapOfflineDeletedBadge),
                    );
                } else {
                    state.offline_deleted_toast = None;
                }
            }

            let size_text = match offline_bytes {
                Some(bytes) => format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0)),
                None => "…".to_string(),
            };
            ui.label(
                RichText::new(size_text)
                    .font(FontId::new(13.0, theme::mono()))
                    .color(colors.fg_muted),
            );
        },
    );
}

fn zoom_stepper(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    value: &mut u8,
    min_val: u8,
    max_val: u8,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        if ui
            .add_enabled_ui(*value < max_val, |ui| {
                shared::icon_button(ui, colors, icons::PLUS)
            })
            .inner
            .clicked()
        {
            *value = value.saturating_add(1).min(max_val);
        }

        ui.allocate_ui_with_layout(
            vec2(36.0, 32.0),
            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
            |ui| {
                ui.label(
                    RichText::new(format!("Z{}", *value))
                        .font(FontId::new(13.0, theme::mono()))
                        .color(colors.fg),
                );
            },
        );

        if ui
            .add_enabled_ui(*value > min_val, |ui| {
                shared::icon_button(ui, colors, icons::MINUS)
            })
            .inner
            .clicked()
        {
            *value = value.saturating_sub(1).max(min_val);
        }

        ui.label(
            RichText::new(label)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
    });
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        let kb = (bytes as f64 / 1024.0).round() as u64;
        format!("{kb} KB")
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

// ---------------------------------------------------------------------------
// Tab: Video
// ---------------------------------------------------------------------------

fn render_video_tab(
    ui: &mut Ui,
    settings: &mut AppSettings,
    video_view: &VideoView,
    colors: &ThemeColors,
) {
    render_section_header(
        ui,
        colors,
        i18n::t(Key::SettingsTabVideo),
        i18n::t(Key::SettingsVideoSubtitle),
    );

    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsVideoGroupStream));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsVideoEnableLabel),
        i18n::t(Key::SettingsVideoEnableDesc),
        |ui| {
            let mut enabled = settings.video_enabled;
            if shared::toggle_switch(ui, colors, &mut enabled).changed() {
                settings.video_enabled = enabled;
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsVideoUrlLabel),
        i18n::t(Key::SettingsVideoUrlDesc),
        |ui| {
            let mut url = settings.video_url.clone();
            let edit = egui::TextEdit::singleline(&mut url)
                .hint_text("udp://0.0.0.0:5600")
                .font(FontId::new(12.5, theme::mono()))
                .desired_width(280.0);
            if ui.add(edit).changed() {
                settings.video_url = url;
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsVideoStatusLabel),
        i18n::t(Key::SettingsVideoStatusDesc),
        |ui| {
            let status = video_view.status();
            let (status_text, status_tone) = match status {
                VideoStatus::Off => (i18n::t(Key::SettingsVideoOff).to_string(), BadgeTone::Muted),
                VideoStatus::Waiting => (
                    i18n::t(Key::SettingsVideoWaiting).to_string(),
                    BadgeTone::Warn,
                ),
                VideoStatus::Live { fps, width, height } => {
                    (i18n::settings_video_live(fps, width, height), BadgeTone::Ok)
                }
                VideoStatus::Stalled => (
                    i18n::t(Key::SettingsVideoStalled).to_string(),
                    BadgeTone::Warn,
                ),
                VideoStatus::Error(err) => (i18n::settings_video_error(&err), BadgeTone::Danger),
            };
            shared::status_badge(ui, colors, status_tone, &status_text);
        },
    );
}

// ---------------------------------------------------------------------------
// Tab: Joystick
// ---------------------------------------------------------------------------

fn render_joystick_tab(
    ui: &mut Ui,
    settings: &mut AppSettings,
    session: &Session,
    joystick: &JoystickManager,
    poll: &JoystickPollOutcome,
    toasts: &mut shared::ToastQueue,
    colors: &ThemeColors,
) {
    render_section_header(
        ui,
        colors,
        i18n::t(Key::SettingsTabJoystick),
        i18n::t(Key::JoystickSubtitle),
    );

    if !joystick.is_supported() {
        let mut msg = i18n::t(Key::JoystickNotSupported).to_string();
        if let Some(err) = joystick.init_error() {
            msg = format!("{msg} ({err})");
        }
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, &msg);
        return;
    }

    // 1. Enable gate & session toggle
    let is_active = session.is_manual_control_active();
    let gate_reason = poll.gate_blocker.map(|b| b.message());
    let can_toggle = is_active || gate_reason.is_none();

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::JoystickControlTitle),
        i18n::t(Key::JoystickControlDesc),
        |ui| {
            if is_active {
                shared::status_badge(
                    ui,
                    colors,
                    BadgeTone::Ok,
                    &format!("JOYSTICK · {}", i18n::t(Key::JoystickControlActive)),
                );
            }
            let mut desired = is_active;
            let resp = ui
                .add_enabled_ui(can_toggle, |ui| {
                    shared::toggle_switch(ui, colors, &mut desired)
                })
                .inner;
            if let Some(reason) = gate_reason.filter(|_| !is_active) {
                resp.on_disabled_hover_text(reason).on_hover_text(reason);
            }
            if desired != is_active && can_toggle {
                if desired {
                    if let Some(axes) = poll.mapped_axes {
                        session.set_manual_axes(axes.roll, axes.pitch, axes.thr, axes.yaw);
                    }
                    if session.start_manual_control() {
                        toasts.push(false, i18n::t(Key::JoystickToastEnabled));
                    } else {
                        toasts.push(true, i18n::t(Key::FlyPermissionDenied));
                    }
                } else {
                    session.stop_manual_control();
                }
            }
        },
    );

    if !is_active && let Some(reason) = gate_reason {
        ui.add_space(8.0);
        shared::callout(ui, colors, BadgeTone::Warn, icons::WARNING, reason);
    }

    ui.add_space(16.0);

    // 2. Device list (name, connected)
    shared::setting_group_label(ui, colors, i18n::t(Key::JoystickDevicesGroup));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    let devices = joystick.devices();
    let active_name = poll.active_device_name.as_deref();
    if devices.is_empty() {
        ui.add_space(10.0);
        ui.label(
            RichText::new(i18n::t(Key::JoystickNoDevices))
                .font(theme::font_body())
                .color(colors.fg_muted),
        );
        ui.add_space(10.0);
    } else {
        for dev in devices {
            let is_selected = active_name == Some(dev.name.as_str());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.set_width(non_neg(ui.available_width()));
                let select_lbl = if is_selected {
                    RichText::new(&dev.name)
                        .font(theme::font_body_semibold())
                        .color(colors.accent)
                } else {
                    RichText::new(&dev.name)
                        .font(theme::font_body())
                        .color(colors.fg)
                };
                if ui
                    .selectable_label(is_selected, select_lbl)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    settings.joystick_selected_device = Some(dev.name.clone());
                    let _ = settings.save();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (tone, label) = if dev.is_connected {
                        (BadgeTone::Ok, i18n::t(Key::JoystickDeviceConnected))
                    } else {
                        (BadgeTone::Muted, i18n::t(Key::JoystickDeviceDisconnected))
                    };
                    shared::status_badge(ui, colors, tone, label);
                });
            });
            ui.add_space(8.0);
            shared::hairline_divider(ui, colors);
        }
    }

    ui.add_space(16.0);

    // 3. Per-function axis mapping (Roll, Pitch, Throttle, Yaw) persisted by device name
    let selected_dev = joystick.resolve_active_device(settings);
    let mapping_device_name = selected_dev
        .map(|d| d.name.clone())
        .or_else(|| settings.joystick_selected_device.clone());

    shared::setting_group_label(ui, colors, i18n::t(Key::JoystickMappingGroup));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    let Some(dev_name) = mapping_device_name else {
        ui.add_space(10.0);
        ui.label(
            RichText::new(i18n::t(Key::JoystickSelectDeviceHint))
                .font(theme::font_body())
                .color(colors.fg_muted),
        );
        return;
    };

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&dev_name)
                .font(theme::font_body_semibold())
                .color(colors.fg),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            if shared::secondary_button(ui, colors, i18n::t(Key::JoystickClearMapping)).clicked() {
                settings.joystick_mappings.remove(&dev_name);
                let _ = settings.save();
            }
            if shared::secondary_button(ui, colors, i18n::t(Key::JoystickApplyMode2)).clicked() {
                settings
                    .joystick_mappings
                    .insert(dev_name.clone(), default_mode2_mapping());
                settings.joystick_selected_device = Some(dev_name.clone());
                let _ = settings.save();
            }
        });
    });
    ui.add_space(6.0);

    let mut mapping = settings
        .joystick_mappings
        .get(&dev_name)
        .cloned()
        .unwrap_or_default();
    let mut mapping_changed = false;

    let mapped_out = selected_dev
        .filter(|d| d.is_connected)
        .map(|d| d.map_axes(&mapping));

    let functions: [(
        &str,
        &str,
        &mut lunar_app::settings::JoystickAxisConfig,
        Option<f32>,
    ); 4] = [
        (
            "roll",
            i18n::t(Key::JoystickRoll),
            &mut mapping.roll,
            mapped_out.map(|a| a.roll),
        ),
        (
            "pitch",
            i18n::t(Key::JoystickPitch),
            &mut mapping.pitch,
            mapped_out.map(|a| a.pitch),
        ),
        (
            "throttle",
            i18n::t(Key::JoystickThrottle),
            &mut mapping.throttle,
            mapped_out.map(|a| a.thr),
        ),
        (
            "yaw",
            i18n::t(Key::JoystickYaw),
            &mut mapping.yaw,
            mapped_out.map(|a| a.yaw),
        ),
    ];

    for (id_tag, label, cfg, mapped_val) in functions {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 6.0);
            ui.allocate_ui_with_layout(
                vec2(120.0, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(label)
                            .font(theme::font_body_semibold())
                            .color(colors.fg),
                    );
                },
            );

            let selected_text = cfg
                .axis
                .as_deref()
                .unwrap_or_else(|| i18n::t(Key::JoystickAxisNotMapped));
            egui::ComboBox::from_id_salt(format!("joy_axis_combo_{id_tag}"))
                .width(130.0)
                .selected_text(selected_text)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(cfg.axis.is_none(), i18n::t(Key::JoystickAxisNotMapped))
                        .clicked()
                    {
                        cfg.axis = None;
                        mapping_changed = true;
                    }
                    for &(_, key) in ALL_AXES {
                        let is_sel = cfg.axis.as_deref() == Some(key);
                        if ui.selectable_label(is_sel, key).clicked() {
                            cfg.axis = Some(key.to_string());
                            mapping_changed = true;
                        }
                    }
                });

            if ui
                .checkbox(&mut cfg.invert, i18n::t(Key::JoystickInvertLabel))
                .changed()
            {
                mapping_changed = true;
            }

            ui.label(
                RichText::new(i18n::t(Key::JoystickDeadbandLabel))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
            let mut db = cfg.deadband;
            ui.scope(|ui| {
                ui.spacing_mut().slider_width = 90.0;
                ui.visuals_mut().slider_trailing_fill = true;
                ui.visuals_mut().selection.bg_fill = colors.accent;
                if ui
                    .add(
                        egui::Slider::new(&mut db, 0.0..=0.50)
                            .step_by(0.01)
                            .show_value(false),
                    )
                    .changed()
                {
                    cfg.deadband = lunar_app::settings::clamp_joystick_deadband(db);
                    mapping_changed = true;
                }
            });
            ui.label(
                RichText::new(format!("{:.2}", cfg.deadband))
                    .font(FontId::new(12.0, theme::mono()))
                    .color(colors.fg),
            );

            render_centered_axis_bar(ui, 110.0, mapped_val, colors.accent, colors);
        });
        ui.add_space(6.0);
        shared::hairline_divider(ui, colors);
    }

    if mapping_changed {
        mapping.sanitize();
        settings.joystick_mappings.insert(dev_name.clone(), mapping);
        settings.joystick_selected_device = Some(dev_name);
        let _ = settings.save();
    }

    // 4. Live raw gilrs axes and button states
    if let Some(dev) = selected_dev.filter(|d| d.is_connected) {
        ui.add_space(16.0);
        shared::setting_group_label(ui, colors, i18n::t(Key::JoystickLiveMonitorGroup));
        ui.add_space(4.0);
        shared::hairline_divider(ui, colors);
        ui.add_space(8.0);

        ui.label(
            RichText::new(i18n::t(Key::JoystickLiveAxesLabel))
                .font(theme::font_body_semibold())
                .color(colors.fg_muted),
        );
        ui.add_space(6.0);

        for &(_, key, val) in &dev.axes {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                ui.allocate_ui_with_layout(
                    vec2(110.0, 20.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new(key)
                                .font(FontId::new(12.0, theme::mono()))
                                .color(colors.fg),
                        );
                    },
                );
                let bar_w = (ui.available_width() - 70.0).clamp(120.0, 360.0);
                render_centered_axis_bar(ui, bar_w, val, colors.info, colors);
            });
            ui.add_space(4.0);
        }

        ui.add_space(10.0);
        ui.label(
            RichText::new(i18n::t(Key::JoystickLiveButtonsLabel))
                .font(theme::font_body_semibold())
                .color(colors.fg_muted),
        );
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for &(btn_label, pressed) in &dev.buttons {
                let (fill, stroke_c, fg) = if pressed {
                    (colors.ok_bg, colors.ok, colors.ok)
                } else {
                    (colors.surface2, colors.border, colors.fg_muted)
                };
                egui::Frame::NONE
                    .fill(fill)
                    .stroke(egui::Stroke::new(1.0_f32, stroke_c))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        let font = if pressed {
                            theme::font_body_semibold()
                        } else {
                            theme::font_meta()
                        };
                        ui.label(RichText::new(btn_label).font(font).color(fg));
                    });
            }
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new(i18n::t(Key::JoystickButtonsReadOnlyNote))
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
    }
}

fn render_centered_axis_bar(
    ui: &mut Ui,
    bar_width: f32,
    value: Option<f32>,
    fill_color: Color32,
    colors: &ThemeColors,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(bar_width, 12.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect(
            rect,
            CornerRadius::same(4),
            colors.surface2,
            egui::Stroke::new(1.0_f32, colors.border),
            egui::StrokeKind::Inside,
        );
        let cx = rect.center().x;
        if let Some(v) = value.filter(|v| v.is_finite()) {
            let clamped = v.clamp(-1.0, 1.0);
            let half_w = (rect.width() - 2.0) * 0.5;
            let end_x = cx + clamped * half_w;
            let (x0, x1) = if end_x >= cx {
                (cx, end_x)
            } else {
                (end_x, cx)
            };
            if x1 - x0 >= 1.0 {
                let fill_rect = egui::Rect::from_min_max(
                    Pos2::new(x0, rect.min.y + 1.0),
                    Pos2::new(x1, rect.max.y - 1.0),
                );
                ui.painter()
                    .rect_filled(fill_rect, CornerRadius::same(2), fill_color);
            }
        }
        ui.painter().vline(
            cx,
            egui::Rangef::new(rect.min.y + 1.0, rect.max.y - 1.0),
            egui::Stroke::new(1.0_f32, colors.fg_muted.gamma_multiply(0.6)),
        );
    }

    let text = match value {
        Some(v) if v.is_finite() => {
            if v.abs() < 0.005 {
                "+0.00".to_string()
            } else {
                format!("{v:+.2}")
            }
        }
        _ => "—".to_string(),
    };
    let text_color = if value.is_some() {
        colors.fg
    } else {
        colors.fg_muted
    };
    ui.allocate_ui_with_layout(
        vec2(48.0, 16.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.label(
                RichText::new(text)
                    .font(FontId::new(12.0, theme::mono()))
                    .color(text_color),
            );
        },
    );
}

// ---------------------------------------------------------------------------
// Tab: RTK
// ---------------------------------------------------------------------------

fn render_rtk_tab(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    settings: &mut AppSettings,
    session: &Session,
    toasts: &mut shared::ToastQueue,
    colors: &ThemeColors,
) {
    if !state.rtk_port_synced {
        state.rtk_port_text = settings.rtk.ntrip_port.to_string();
        state.rtk_port_synced = true;
    }
    if !state.rtk_ports_loaded {
        state.rtk_serial_ports = list_serial_ports();
        state.rtk_ports_loaded = true;
    }

    // Poll async sourcetable result if any
    if state.rtk_sourcetable_fetching
        && let Ok(mut slot) = state.rtk_sourcetable_result.lock()
        && let Some(res) = slot.take()
    {
        state.rtk_sourcetable_fetching = false;
        match res {
            Ok(list) => {
                state.rtk_sourcetable = list;
                state.rtk_sourcetable_error = None;
                state.rtk_sourcetable_open = true;
            }
            Err(err) => {
                state.rtk_sourcetable_error = Some(err);
                state.rtk_sourcetable_open = false;
            }
        }
    }

    let snapshot = session.snapshot();
    let is_injecting = snapshot.rtk_active;
    if is_injecting || state.rtk_sourcetable_fetching {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }

    render_section_header(
        ui,
        colors,
        i18n::t(Key::SettingsTabRtk),
        i18n::t(Key::RtkSubtitle),
    );

    // Source kind picker
    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::RtkSourceLabel),
        i18n::t(Key::RtkSourceDesc),
        |ui| {
            ui.add_enabled_ui(!is_injecting, |ui| {
                let prev = settings.rtk.source_kind;
                shared::segmented_control(
                    ui,
                    colors,
                    &mut settings.rtk.source_kind,
                    &[
                        (RtkSourceKind::Ntrip, i18n::t(Key::RtkSourceNtrip)),
                        (RtkSourceKind::Serial, i18n::t(Key::RtkSourceSerial)),
                    ],
                );
                if settings.rtk.source_kind != prev {
                    state.rtk_action_error = None;
                    let _ = settings.save();
                }
            });
        },
    );

    ui.add_space(12.0);

    match settings.rtk.source_kind {
        RtkSourceKind::Ntrip => {
            shared::setting_group_label(ui, colors, i18n::t(Key::RtkNtripGroup));
            ui.add_space(4.0);
            shared::hairline_divider(ui, colors);

            shared::setting_row(
                ui,
                colors,
                i18n::t(Key::RtkHostLabel),
                i18n::t(Key::RtkHostDesc),
                |ui| {
                    ui.add_enabled_ui(!is_injecting, |ui| {
                        let edit = egui::TextEdit::singleline(&mut settings.rtk.ntrip_host)
                            .hint_text("rtk2go.com")
                            .desired_width(240.0);
                        if ui.add(edit).changed() {
                            let _ = settings.save();
                        }
                    });
                },
            );

            shared::setting_row(
                ui,
                colors,
                i18n::t(Key::RtkPortLabel),
                i18n::t(Key::RtkPortDesc),
                |ui| {
                    ui.add_enabled_ui(!is_injecting, |ui| {
                        let edit = egui::TextEdit::singleline(&mut state.rtk_port_text)
                            .font(FontId::new(13.0, theme::mono()))
                            .desired_width(90.0);
                        if ui.add(edit).changed()
                            && let Ok(p) = state.rtk_port_text.trim().parse::<u16>()
                            && p > 0
                        {
                            settings.rtk.ntrip_port = p;
                            let _ = settings.save();
                        }
                    });
                },
            );

            shared::setting_row(
                ui,
                colors,
                i18n::t(Key::RtkMountpointLabel),
                i18n::t(Key::RtkMountpointDesc),
                |ui| {
                    let list_btn_text = if state.rtk_sourcetable_fetching {
                        i18n::t(Key::RtkMountpointFetching)
                    } else {
                        i18n::t(Key::RtkMountpointListBtn)
                    };
                    let can_fetch = !state.rtk_sourcetable_fetching
                        && !settings.rtk.ntrip_host.trim().is_empty()
                        && settings.rtk.ntrip_port > 0;
                    if ui
                        .add_enabled_ui(can_fetch, |ui| {
                            shared::secondary_button(ui, colors, list_btn_text)
                        })
                        .inner
                        .clicked()
                    {
                        if let Some(rt) = session.runtime_handle() {
                            let host = settings.rtk.ntrip_host.trim().to_string();
                            let port = settings.rtk.ntrip_port;
                            let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
                            state.rtk_sourcetable_result = slot.clone();
                            state.rtk_sourcetable_fetching = true;
                            state.rtk_sourcetable_error = None;
                            let ctx = ui.ctx().clone();
                            rt.spawn(async move {
                                let res = fetch_sourcetable(&host, port)
                                    .await
                                    .map_err(|e| e.to_string());
                                if let Ok(mut g) = slot.lock() {
                                    *g = Some(res);
                                }
                                ctx.request_repaint();
                            });
                        } else {
                            state.rtk_sourcetable_error = Some(
                                i18n::t(Key::SettingsMapOfflineRuntimeUnavailable).to_string(),
                            );
                        }
                    }

                    ui.add_enabled_ui(!is_injecting, |ui| {
                        let edit = egui::TextEdit::singleline(&mut settings.rtk.ntrip_mountpoint)
                            .desired_width(140.0);
                        if ui.add(edit).changed() {
                            let _ = settings.save();
                        }
                    });
                },
            );

            if let Some(err) = &state.rtk_sourcetable_error {
                ui.add_space(8.0);
                shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
                ui.add_space(4.0);
            }

            if state.rtk_sourcetable_open {
                ui.add_space(8.0);
                let meta_count = format!("{}", state.rtk_sourcetable.len());
                shared::section_card_with_meta(
                    ui,
                    colors,
                    Some(i18n::t(Key::RtkMountpointListBtn)),
                    Some(&meta_count),
                    |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        if state.rtk_sourcetable.is_empty() {
                            ui.label(
                                RichText::new(i18n::t(Key::RtkMountpointEmpty))
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            );
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("rtk_sourcetable_scroll")
                                .max_height(150.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                    let entries = state.rtk_sourcetable.clone();
                                    for entry in entries {
                                        let is_selected =
                                            settings.rtk.ntrip_mountpoint == entry.mountpoint;
                                        let detail = [
                                            entry.format.as_str(),
                                            entry.nav_system.as_str(),
                                            if entry.nmea { "GGA" } else { "" },
                                        ]
                                        .into_iter()
                                        .filter(|s| !s.is_empty())
                                        .collect::<Vec<_>>()
                                        .join(" · ");
                                        let row_label = if detail.is_empty() {
                                            entry.mountpoint.clone()
                                        } else {
                                            format!("{} — {}", entry.mountpoint, detail)
                                        };
                                        let resp = ui
                                            .selectable_label(is_selected, row_label)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if resp.clicked() && !is_injecting {
                                            settings.rtk.ntrip_mountpoint = entry.mountpoint;
                                            if entry.nmea {
                                                settings.rtk.send_gga = true;
                                            }
                                            let _ = settings.save();
                                            state.rtk_sourcetable_open = false;
                                        }
                                    }
                                });
                        }
                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if shared::secondary_button(ui, colors, i18n::t(Key::Close)).clicked() {
                                state.rtk_sourcetable_open = false;
                            }
                        });
                    },
                );
            }

            shared::setting_row(ui, colors, i18n::t(Key::RtkUsernameLabel), "", |ui| {
                ui.add_enabled_ui(!is_injecting, |ui| {
                    let edit = egui::TextEdit::singleline(&mut settings.rtk.ntrip_username)
                        .desired_width(220.0);
                    if ui.add(edit).changed() {
                        let _ = settings.save();
                    }
                });
            });

            shared::setting_row(ui, colors, i18n::t(Key::RtkPasswordLabel), "", |ui| {
                if ui
                    .checkbox(
                        &mut settings.rtk.remember_password,
                        i18n::t(Key::RtkRememberPasswordLabel),
                    )
                    .changed()
                {
                    let _ = settings.save();
                }

                let eye_icon = if state.rtk_show_password {
                    icons::EYE_SLASH
                } else {
                    icons::EYE
                };
                if shared::icon_button(ui, colors, eye_icon).clicked() {
                    state.rtk_show_password = !state.rtk_show_password;
                }

                ui.add_enabled_ui(!is_injecting, |ui| {
                    let edit = egui::TextEdit::singleline(&mut settings.rtk.ntrip_password)
                        .password(!state.rtk_show_password)
                        .desired_width(150.0);
                    if ui.add(edit).changed() && settings.rtk.remember_password {
                        let _ = settings.save();
                    }
                });
            });

            shared::setting_row(
                ui,
                colors,
                i18n::t(Key::RtkSendGgaLabel),
                i18n::t(Key::RtkSendGgaDesc),
                |ui| {
                    ui.add_enabled_ui(!is_injecting, |ui| {
                        if shared::toggle_switch(ui, colors, &mut settings.rtk.send_gga).changed() {
                            let _ = settings.save();
                        }
                    });
                },
            );
        }
        RtkSourceKind::Serial => {
            shared::setting_group_label(ui, colors, i18n::t(Key::RtkSerialGroup));
            ui.add_space(4.0);
            shared::hairline_divider(ui, colors);

            shared::setting_row(
                ui,
                colors,
                i18n::t(Key::RtkSerialPortLabel),
                i18n::t(Key::RtkSerialPortDesc),
                |ui| {
                    if shared::icon_button(ui, colors, icons::REFRESH).clicked() {
                        state.rtk_serial_ports = list_serial_ports();
                    }

                    ui.add_enabled_ui(!is_injecting, |ui| {
                        let combo_text = if settings.rtk.serial_port.trim().is_empty() {
                            i18n::t(Key::RtkSerialPortSelect).to_string()
                        } else {
                            settings.rtk.serial_port.clone()
                        };
                        egui::ComboBox::from_id_salt("rtk_serial_port_combo")
                            .width(170.0)
                            .selected_text(combo_text)
                            .show_ui(ui, |ui| {
                                for p in &state.rtk_serial_ports {
                                    if ui
                                        .selectable_label(
                                            settings.rtk.serial_port == p.name,
                                            &p.label,
                                        )
                                        .clicked()
                                    {
                                        settings.rtk.serial_port = p.name.clone();
                                        let _ = settings.save();
                                    }
                                }
                            });

                        let edit = egui::TextEdit::singleline(&mut settings.rtk.serial_port)
                            .hint_text("COM8")
                            .font(FontId::new(13.0, theme::mono()))
                            .desired_width(100.0);
                        if ui.add(edit).changed() {
                            let _ = settings.save();
                        }
                    });
                },
            );

            shared::setting_row(
                ui,
                colors,
                i18n::t(Key::RtkSerialBaudLabel),
                i18n::t(Key::RtkSerialBaudDesc),
                |ui| {
                    ui.add_enabled_ui(!is_injecting, |ui| {
                        let mut baud = settings.rtk.serial_baud;
                        egui::ComboBox::from_id_salt("rtk_serial_baud_combo")
                            .width(120.0)
                            .selected_text(format!("{baud}"))
                            .show_ui(ui, |ui| {
                                for &b in &[
                                    9_600, 19_200, 38_400, 57_600, 115_200, 230_400, 460_800,
                                    921_600,
                                ] {
                                    ui.selectable_value(&mut baud, b, format!("{b}"));
                                }
                            });
                        if baud != settings.rtk.serial_baud {
                            settings.rtk.serial_baud = baud;
                            let _ = settings.save();
                        }
                    });
                },
            );
        }
    }

    ui.add_space(12.0);

    // Start / Stop button row
    let is_connected = snapshot.status == SessionStatus::Connected;
    let can_flight_control = session.can_flight_control();
    let can_start = is_connected && can_flight_control;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 6.0);
        if is_injecting {
            if shared::secondary_button(ui, colors, i18n::t(Key::RtkStopBtn)).clicked() {
                session.stop_rtk();
                state.rtk_action_error = None;
            }
        } else {
            let disabled_reason = if !can_flight_control {
                Some(i18n::t(Key::RtkDisabledNoPermission))
            } else if !is_connected {
                Some(i18n::t(Key::RtkDisabledNoVehicle))
            } else {
                None
            };

            let resp = ui
                .add_enabled_ui(can_start, |ui| {
                    shared::primary_button(ui, colors, i18n::t(Key::RtkStartBtn))
                })
                .inner;
            if let Some(reason) = disabled_reason {
                resp.on_disabled_hover_text(reason).on_hover_text(reason);
                ui.label(
                    RichText::new(reason)
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
            } else if resp.clicked() {
                let source = match settings.rtk.source_kind {
                    RtkSourceKind::Ntrip => RtkSource::Ntrip {
                        host: settings.rtk.ntrip_host.trim().to_string(),
                        port: settings.rtk.ntrip_port,
                        mountpoint: settings.rtk.ntrip_mountpoint.trim().to_string(),
                        username: settings.rtk.ntrip_username.trim().to_string(),
                        password: settings.rtk.ntrip_password.clone(),
                        send_gga: settings.rtk.send_gga,
                    },
                    RtkSourceKind::Serial => RtkSource::Serial {
                        port: settings.rtk.serial_port.trim().to_string(),
                        baud: settings.rtk.serial_baud,
                    },
                };
                match session.start_rtk(source) {
                    Ok(()) => {
                        state.rtk_action_error = None;
                    }
                    Err(err) => {
                        state.rtk_action_error = Some(err.clone());
                        toasts.push(true, err);
                    }
                }
            }
        }
    });

    if let Some(err) = &state.rtk_action_error {
        ui.add_space(8.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    ui.add_space(14.0);

    // Live status card
    let rtk = &snapshot.rtk_status;
    shared::section_card(ui, colors, Some(i18n::t(Key::RtkStatusCardTitle)), |ui| {
        ui.set_width(non_neg(ui.available_width()));

        shared::definition_row(ui, colors, i18n::t(Key::RtkStateLabel), 180.0, |ui| {
            let (tone, text, err_detail) = match &rtk.state {
                RtkState::Stopped => (BadgeTone::Muted, i18n::t(Key::RtkStateStopped), None),
                RtkState::Connecting => (BadgeTone::Warn, i18n::t(Key::RtkStateConnecting), None),
                RtkState::Streaming => (BadgeTone::Ok, i18n::t(Key::RtkStateStreaming), None),
                RtkState::Error(e) => (
                    BadgeTone::Danger,
                    i18n::t(Key::RtkStateError),
                    Some(e.as_str()),
                ),
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                shared::status_badge(ui, colors, tone, text);
                if let Some(detail) = err_detail {
                    ui.label(
                        RichText::new(detail)
                            .font(theme::font_meta())
                            .color(colors.danger),
                    );
                }
            });
        });

        shared::definition_row(ui, colors, i18n::t(Key::RtkVehicleFixLabel), 180.0, |ui| {
            let (fix_tone, fix_text) = match snapshot.telemetry.rtk_fix_status() {
                RtkFixStatus::Fixed => (BadgeTone::Ok, i18n::t(Key::RtkFixFixed)),
                RtkFixStatus::Float => (BadgeTone::Warn, i18n::t(Key::RtkFixFloat)),
                RtkFixStatus::NoRtk => (BadgeTone::Muted, i18n::t(Key::RtkFixNoRtk)),
                RtkFixStatus::NoData => (BadgeTone::Muted, i18n::t(Key::NoData)),
            };
            shared::status_badge(ui, colors, fix_tone, fix_text);
        });

        shared::definition_row(ui, colors, i18n::t(Key::RtkDataRateLabel), 180.0, |ui| {
            let rate_str = i18n::format_rtk_rate(rtk.bytes_per_s);
            ui.label(
                RichText::new(rate_str)
                    .font(FontId::new(13.0, theme::mono()))
                    .color(colors.fg),
            );
        });

        shared::definition_row(ui, colors, i18n::t(Key::RtkTotalBytesLabel), 180.0, |ui| {
            let total_str = if rtk.total_bytes < 1024 {
                format!("{} B", rtk.total_bytes)
            } else {
                format_size(rtk.total_bytes)
            };
            ui.label(
                RichText::new(total_str)
                    .font(FontId::new(13.0, theme::mono()))
                    .color(colors.fg),
            );
        });

        shared::definition_row(ui, colors, i18n::t(Key::RtkDroppedLabel), 180.0, |ui| {
            ui.label(
                RichText::new(format!("{}", rtk.dropped))
                    .font(FontId::new(13.0, theme::mono()))
                    .color(if rtk.dropped > 0 {
                        colors.warn
                    } else {
                        colors.fg
                    }),
            );
        });

        shared::definition_row(ui, colors, i18n::t(Key::RtkRtcmTypesLabel), 180.0, |ui| {
            if rtk.frames_by_type.is_empty() {
                ui.label(
                    RichText::new(i18n::t(Key::NoData))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                    for (msg_type, count) in &rtk.frames_by_type {
                        egui::Frame::NONE
                            .fill(colors.surface2)
                            .stroke(egui::Stroke::new(1.0_f32, colors.border))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{msg_type} · {count}"))
                                        .font(FontId::new(12.0, theme::mono()))
                                        .color(colors.fg),
                                );
                            });
                    }
                });
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Tab 5: About
// ---------------------------------------------------------------------------

fn render_about_tab(ui: &mut Ui, colors: &ThemeColors) {
    render_section_header(
        ui,
        colors,
        i18n::t(Key::SettingsTabAbout),
        i18n::t(Key::SettingsAboutSubtitle),
    );

    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsAboutGroupApp));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        "Lunar GCS",
        i18n::t(Key::SettingsAboutAppDesc),
        |ui| {
            ui.label(
                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .font(FontId::new(13.0, theme::mono()))
                    .color(colors.fg_muted),
            );
        },
    );

    ui.add_space(16.0);

    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsAboutGroupComponents));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    let components = [
        (i18n::t(Key::SettingsAboutRustStd), "MIT / Apache 2.0"),
        ("egui & eframe (Emil Ernerfeldt)", "MIT / Apache 2.0"),
        (i18n::t(Key::SettingsAboutWalkers), "MIT / Apache 2.0"),
        (i18n::t(Key::SettingsAboutEguiPlot), "MIT / Apache 2.0"),
        (i18n::t(Key::SettingsAboutMavlink), "MIT / Apache 2.0"),
        (
            i18n::t(Key::SettingsAboutPhosphor),
            i18n::t(Key::SettingsAboutMitLicense),
        ),
    ];

    for (comp, lic) in components {
        shared::definition_row(ui, colors, comp, 260.0, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(lic)
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            });
        });
    }

    ui.add_space(16.0);

    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsAboutGroupMapSources));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    let attributions = [
        ("OpenStreetMap", i18n::t(Key::SettingsAboutOsmAttr)),
        ("Esri World Imagery", i18n::t(Key::SettingsAboutEsriAttr)),
        ("OpenTopoMap", i18n::t(Key::SettingsAboutOpenTopoAttr)),
    ];
    for (source, attr) in attributions {
        shared::definition_row(ui, colors, source, 180.0, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(attr)
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                )
                .wrap(),
            );
        });
    }
}

fn get_map_cache_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        lunar_core::paths::lunaruav_home().join("map_cache")
    }
    #[cfg(not(target_os = "android"))]
    {
        directories::ProjectDirs::from("com", "lunaruav", "LunarUavGCS")
            .map(|p| p.cache_dir().join("map_tiles"))
            .unwrap_or_else(|| std::env::temp_dir().join("lunaruav_gcs_tiles"))
    }
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_dir() {
                    total += dir_size(&entry.path());
                } else {
                    total += meta.len();
                }
            }
        }
    }
    total
}

// ---------------------------------------------------------------------------
// Tab 5: Users (Admin only)
// ---------------------------------------------------------------------------

fn format_epoch_date(secs: u64) -> String {
    if secs == 0 {
        return "—".to_string();
    }
    let days = (secs / 86400) as i64;
    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn render_users_tab(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    settings: &mut AppSettings,
    session: &Session,
    user_store: &mut UserStore,
    colors: &ThemeColors,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(i18n::t(Key::SettingsTabUsers))
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(i18n::t(Key::SettingsUsersSubtitle))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if shared::primary_button(ui, colors, i18n::plus_label(Key::SettingsUsersAddBtn))
                .clicked()
            {
                state.user_form_open = !state.user_form_open;
                state.new_user_name.clear();
                state.new_user_password.clear();
                state.new_user_password2.clear();
                state.new_user_role = Role::Viewer;
                state.user_action_error = None;
            }
        });
    });

    ui.add_space(14.0);

    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsUsersGroupSecurity));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsUsersRequireAuthLabel),
        i18n::t(Key::SettingsUsersRequireAuthDesc),
        |ui| {
            let mut auth_req = settings.auth_required;
            if shared::toggle_switch(ui, colors, &mut auth_req).changed() {
                match session.set_auth_required(auth_req, user_store) {
                    Ok(()) => {
                        settings.auth_required = auth_req;
                        let _ = settings.save();
                        state.auth_toggle_error = None;
                    }
                    Err(err) => {
                        state.auth_toggle_error = Some(err.to_string());
                    }
                }
            }
        },
    );

    if let Some(err) = &state.auth_toggle_error {
        ui.add_space(8.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    ui.add_space(14.0);

    // Add user form inside section_card when active
    if state.user_form_open {
        shared::section_card(
            ui,
            colors,
            Some(i18n::t(Key::SettingsUsersAddFormTitle)),
            |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SettingsUsersUsernameLabel))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_user_name)
                                .desired_width(180.0),
                        );
                    });

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SettingsUsersRoleLabel))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        egui::ComboBox::from_id_salt("new_user_role_combo")
                            .selected_text(i18n::role_label(state.new_user_role))
                            .show_ui(ui, |ui| {
                                for &r in &[Role::Admin, Role::Moderator, Role::Viewer] {
                                    ui.selectable_value(
                                        &mut state.new_user_role,
                                        r,
                                        i18n::role_label(r),
                                    );
                                }
                            });
                    });

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SettingsUsersPasswordLabel))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_user_password)
                                .password(true)
                                .desired_width(180.0),
                        );
                    });

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::SettingsUsersPasswordConfirmLabel))
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_user_password2)
                                .password(true)
                                .desired_width(180.0),
                        );
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                        if shared::primary_button(ui, colors, i18n::t(Key::Save)).clicked() {
                            if state.new_user_password != state.new_user_password2 {
                                state.user_action_error =
                                    Some(i18n::t(Key::LoginPasswordsMismatch).to_string());
                            } else {
                                match session.admin_create_user(
                                    user_store,
                                    state.new_user_name.trim(),
                                    state.new_user_role,
                                    &state.new_user_password,
                                ) {
                                    Ok(()) => {
                                        state.new_user_name.clear();
                                        state.new_user_password.clear();
                                        state.new_user_password2.clear();
                                        state.user_action_error = None;
                                        state.user_form_open = false;
                                    }
                                    Err(err) => {
                                        state.user_action_error = Some(err);
                                    }
                                }
                            }
                        }

                        if shared::secondary_button(ui, colors, i18n::t(Key::Cancel)).clicked() {
                            state.user_form_open = false;
                            state.new_user_name.clear();
                            state.new_user_password.clear();
                            state.new_user_password2.clear();
                        }
                    });
                });
            },
        );
    }

    if let Some(err) = &state.user_action_error {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
        ui.add_space(10.0);
    }

    // Users list (row pattern with 1 px dividers)
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsUsersRegisteredGroup));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    let users = user_store.users().to_vec();
    if users.is_empty() {
        shared::empty_state(
            ui,
            colors,
            Some(icons::USER),
            i18n::t(Key::SettingsUsersEmpty),
            None,
            None,
        );
    } else {
        for user in users {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    ui.label(
                        RichText::new(&user.username)
                            .font(theme::font_body_semibold())
                            .color(colors.fg),
                    );
                    ui.label(
                        RichText::new(i18n::settings_user_created(&format_epoch_date(
                            user.created_at,
                        )))
                        .font(FontId::new(12.0, theme::mono()))
                        .color(colors.fg_muted),
                    );
                });

                ui.add_space(16.0);

                let mut role_choice = user.role;
                egui::ComboBox::from_id_salt(format!("user_role_combo_{}", user.username))
                    .selected_text(i18n::role_label(role_choice))
                    .show_ui(ui, |ui| {
                        for &r in &[Role::Admin, Role::Moderator, Role::Viewer] {
                            if ui
                                .selectable_value(&mut role_choice, r, i18n::role_label(r))
                                .clicked()
                                && role_choice != user.role
                            {
                                if let Err(err) = session.admin_change_role(
                                    user_store,
                                    &user.username,
                                    role_choice,
                                ) {
                                    state.user_action_error = Some(err);
                                } else {
                                    state.user_action_error = None;
                                }
                            }
                        }
                    });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    if shared::danger_button(ui, colors, i18n::t(Key::Delete)).clicked() {
                        state.pending_delete_user = Some(user.username.clone());
                        state.confirm_dialog.open(
                            "delete_user",
                            i18n::settings_user_delete_title(&user.username),
                            i18n::t(Key::SettingsUsersDeleteDesc),
                            false,
                        );
                    }

                    let is_resetting =
                        state.resetting_password_user.as_deref() == Some(&user.username);
                    let reset_btn_text = if is_resetting {
                        i18n::t(Key::Close)
                    } else {
                        i18n::t(Key::SettingsUsersResetPassword)
                    };
                    if shared::secondary_button(ui, colors, reset_btn_text).clicked() {
                        if is_resetting {
                            state.resetting_password_user = None;
                            state.reset_password_pw1.clear();
                            state.reset_password_pw2.clear();
                        } else {
                            state.resetting_password_user = Some(user.username.clone());
                            state.reset_password_pw1.clear();
                            state.reset_password_pw2.clear();
                        }
                    }
                });
            });

            if state.resetting_password_user.as_deref() == Some(&user.username) {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                    ui.label(
                        RichText::new(i18n::t(Key::SettingsUsersNewPasswordLabel))
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.reset_password_pw1)
                            .password(true)
                            .desired_width(120.0),
                    );
                    ui.label(
                        RichText::new(i18n::t(Key::SettingsUsersRepeatLabel))
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.reset_password_pw2)
                            .password(true)
                            .desired_width(120.0),
                    );

                    if shared::primary_button(ui, colors, i18n::t(Key::SettingsUsersUpdatePassword))
                        .clicked()
                    {
                        if state.reset_password_pw1 != state.reset_password_pw2 {
                            state.user_action_error =
                                Some(i18n::t(Key::LoginPasswordsMismatch).to_string());
                        } else {
                            match session.admin_reset_password(
                                user_store,
                                &user.username,
                                &state.reset_password_pw1,
                            ) {
                                Ok(()) => {
                                    state.resetting_password_user = None;
                                    state.reset_password_pw1.clear();
                                    state.reset_password_pw2.clear();
                                    state.user_action_error = None;
                                }
                                Err(err) => {
                                    state.user_action_error = Some(err);
                                }
                            }
                        }
                    }
                });
            }

            ui.add_space(10.0);
            shared::hairline_divider(ui, colors);
        }
    }
}

// ---------------------------------------------------------------------------
// Tab 6: Change password (Moderator / Viewer)
// ---------------------------------------------------------------------------

fn render_change_password_tab(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    session: &Session,
    user_store: &mut UserStore,
    colors: &ThemeColors,
) {
    render_section_header(
        ui,
        colors,
        i18n::t(Key::SettingsTabChangePassword),
        i18n::t(Key::SettingsChangePwSubtitle),
    );

    let current_username = session
        .current_user()
        .map(|u| u.username)
        .or_else(|| session.actor().map(|(u, _)| u.to_string()))
        .unwrap_or_else(|| i18n::t(Key::SettingsChangePwFallbackUser).to_string());

    shared::setting_group_label(
        ui,
        colors,
        &i18n::settings_account_header(&current_username),
    );
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsChangePwNewLabel),
        i18n::t(Key::SettingsChangePwNewDesc),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.change_password_pw1)
                    .password(true)
                    .desired_width(240.0),
            );
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsChangePwConfirmLabel),
        i18n::t(Key::SettingsChangePwConfirmDesc),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.change_password_pw2)
                    .password(true)
                    .desired_width(240.0),
            );
        },
    );

    if let Some(err) = &state.change_password_error {
        ui.add_space(10.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    if let Some(succ) = &state.change_password_success {
        ui.add_space(10.0);
        shared::callout(ui, colors, BadgeTone::Ok, icons::CHECK, succ);
    }

    ui.add_space(14.0);
    if shared::primary_button(ui, colors, i18n::t(Key::SettingsUsersUpdatePassword)).clicked() {
        if state.change_password_pw1 != state.change_password_pw2 {
            state.change_password_error = Some(i18n::t(Key::LoginPasswordsMismatch).to_string());
            state.change_password_success = None;
        } else {
            match session.change_own_password(user_store, &state.change_password_pw1) {
                Ok(()) => {
                    state.change_password_pw1.clear();
                    state.change_password_pw2.clear();
                    state.change_password_error = None;
                    state.change_password_success =
                        Some(i18n::t(Key::SettingsChangePwSuccess).to_string());
                }
                Err(err) => {
                    state.change_password_error = Some(err);
                    state.change_password_success = None;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tab: MAVLink Network Sharing
// ---------------------------------------------------------------------------

fn render_share_tab(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    settings: &mut AppSettings,
    session: &Session,
    is_armed: bool,
    toasts: &mut shared::ToastQueue,
    colors: &ThemeColors,
) {
    if !state.share_port_synced {
        state.share_port_text = settings.share.port.to_string();
        state.share_port_synced = true;
    }
    if !state.share_ips_loaded {
        state.share_lan_ips = collect_lan_ipv4_addrs();
        state.share_ips_loaded = true;
    }
    if let Some((_, at)) = &state.share_copied_chip
        && at.elapsed().as_secs_f32() >= 2.0
    {
        state.share_copied_chip = None;
    }

    let snapshot = session.snapshot();
    if snapshot.share.running {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
    }

    render_section_header(
        ui,
        colors,
        i18n::t(Key::SettingsTabShare),
        i18n::t(Key::ShareSubtitle),
    );

    if let Some(err) = &snapshot.share.error {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
        ui.add_space(8.0);
    }
    if let Some(err) = &state.share_action_error {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
        ui.add_space(8.0);
    }
    if settings.share.enabled && !snapshot.share.running && snapshot.share.error.is_none() {
        shared::callout(
            ui,
            colors,
            BadgeTone::Info,
            icons::INFO,
            i18n::t(Key::ShareWaitingConnectNotice),
        );
        ui.add_space(8.0);
    }
    if snapshot.is_signing {
        shared::callout(
            ui,
            colors,
            BadgeTone::Info,
            icons::LOCK,
            i18n::t(Key::ShareSigningNotice),
        );
        ui.add_space(8.0);
    }
    if settings.share.mode == ShareMode::ReadOnly {
        shared::callout(
            ui,
            colors,
            BadgeTone::Info,
            icons::INFO,
            i18n::t(Key::ShareReadOnlySysidNotice),
        );
        ui.add_space(12.0);
    }

    // Group 1: Sharing config
    shared::setting_group_label(ui, colors, i18n::t(Key::ShareGroupConfig));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    let can_config = session.can_vehicle_config();
    let can_flight = session.can_flight_control();

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::ShareEnableLabel),
        i18n::t(Key::ShareEnableDesc),
        |ui| {
            ui.add_enabled_ui(can_config, |ui| {
                let mut enabled = settings.share.enabled;
                if shared::toggle_switch(ui, colors, &mut enabled).changed() {
                    let mut next = settings.share.clone();
                    next.enabled = enabled;
                    match session.set_share_config(next.clone()) {
                        Ok(()) => {
                            settings.share = next;
                            let _ = settings.save();
                            state.share_action_error = None;
                        }
                        Err(err) => {
                            state.share_action_error = Some(err.clone());
                            toasts.push(true, err);
                        }
                    }
                }
            });
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SharePortLabel),
        i18n::t(Key::SharePortDesc),
        |ui| {
            ui.add_enabled_ui(can_config, |ui| {
                let edit = egui::TextEdit::singleline(&mut state.share_port_text)
                    .font(FontId::new(13.0, theme::mono()))
                    .desired_width(90.0);
                if ui.add(edit).changed() {
                    match state.share_port_text.trim().parse::<u16>() {
                        Ok(p) if p > 0 => {
                            state.share_port_error = None;
                            if p != settings.share.port {
                                let mut next = settings.share.clone();
                                next.port = p;
                                match session.set_share_config(next.clone()) {
                                    Ok(()) => {
                                        settings.share = next;
                                        let _ = settings.save();
                                        state.share_action_error = None;
                                    }
                                    Err(err) => {
                                        state.share_action_error = Some(err);
                                    }
                                }
                            }
                        }
                        _ => {
                            state.share_port_error =
                                Some(i18n::t(Key::SharePortInvalid).to_string());
                        }
                    }
                }
            });
        },
    );
    if let Some(err) = &state.share_port_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::ShareGcsSysidLabel),
        i18n::t(Key::ShareGcsSysidDesc),
        |ui| {
            ui.add_enabled_ui(can_config, |ui| {
                let mut sysid = settings.share.gcs_system_id.max(1);
                let resp = ui.add(egui::DragValue::new(&mut sysid).range(1..=255));
                if resp.changed() && sysid != settings.share.gcs_system_id {
                    let mut next = settings.share.clone();
                    next.gcs_system_id = sysid;
                    match session.set_share_config(next.clone()) {
                        Ok(()) => {
                            settings.share = next;
                            let _ = settings.save();
                            state.share_action_error = None;
                        }
                        Err(err) => state.share_action_error = Some(err),
                    }
                }
            });
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::ShareModeLabel),
        i18n::t(Key::ShareModeDesc),
        |ui| {
            ui.add_enabled_ui(can_config, |ui| {
                let mut ui_mode = settings.share.mode;
                shared::segmented_control(
                    ui,
                    colors,
                    &mut ui_mode,
                    &[
                        (ShareMode::ReadOnly, i18n::t(Key::ShareModeReadOnly)),
                        (ShareMode::FullControl, i18n::t(Key::ShareModeFullControl)),
                    ],
                );
                if ui_mode != settings.share.mode {
                    match ui_mode {
                        ShareMode::ReadOnly => {
                            // Switching back to ReadOnly is always allowed instantly.
                            let mut next = settings.share.clone();
                            next.mode = ShareMode::ReadOnly;
                            match session.set_share_config(next.clone()) {
                                Ok(()) => {
                                    settings.share = next;
                                    let _ = settings.save();
                                    state.share_action_error = None;
                                }
                                Err(err) => {
                                    state.share_action_error = Some(err);
                                }
                            }
                        }
                        ShareMode::FullControl => {
                            if !can_flight {
                                let msg = i18n::t(Key::ShareModeNoPermTooltip).to_string();
                                state.share_action_error = Some(msg.clone());
                                toasts.push(true, msg);
                            } else if is_armed {
                                let msg = i18n::t(Key::ShareModeArmedTooltip).to_string();
                                state.share_action_error = Some(msg.clone());
                                toasts.push(true, msg);
                            } else {
                                state.confirm_dialog.open(
                                    "enable_share_full_control",
                                    i18n::t(Key::ShareFullControlConfirmTitle),
                                    i18n::t(Key::ShareFullControlConfirmDesc),
                                    false,
                                );
                                state.confirm_dialog.propeller_warning = true;
                            }
                        }
                    }
                }
            });
        },
    );

    ui.add_space(16.0);

    // Group 2: LAN IPv4 addresses & help
    shared::setting_group_label(ui, colors, i18n::t(Key::ShareGroupAddresses));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    let active_port = snapshot.share.bound_port.unwrap_or(settings.share.port);
    shared::setting_row(ui, colors, i18n::t(Key::ShareLanIpsLabel), "", |ui| {
        if shared::icon_button(ui, colors, icons::REFRESH).clicked() {
            state.share_lan_ips = collect_lan_ipv4_addrs();
        }
        if state.share_lan_ips.is_empty() {
            ui.label(
                RichText::new(i18n::t(Key::ShareNoLanIp))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for ip in state.share_lan_ips.clone() {
                    let udp_label = format!("udp {ip}:{active_port}");
                    let copy_val = format!("{ip}:{active_port}");
                    render_share_copy_chip(ui, colors, state, &udp_label, &copy_val);
                    let lunar_uri = format!("udpout:{ip}:{active_port}");
                    render_share_copy_chip(ui, colors, state, &lunar_uri, &lunar_uri);
                }
            });
        }
    });

    ui.add_space(8.0);
    shared::callout(
        ui,
        colors,
        BadgeTone::Info,
        icons::INFO,
        i18n::t(Key::ShareHelpText),
    );

    ui.add_space(16.0);

    // Group 3: Extra push targets (ip:port)
    shared::setting_group_label(ui, colors, i18n::t(Key::ShareGroupTargets));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);
    ui.add_space(8.0);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        ui.add_enabled_ui(can_config, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.share_target_input)
                    .hint_text(i18n::t(Key::ShareTargetHint))
                    .font(FontId::new(13.0, theme::mono()))
                    .desired_width(220.0),
            );
            if shared::secondary_button(ui, colors, i18n::t(Key::ShareTargetAddBtn)).clicked() {
                match parse_target_addr(&state.share_target_input) {
                    Ok(addr) => {
                        state.share_target_error = None;
                        let canonical = addr.to_string();
                        if !settings.share.targets.contains(&canonical) {
                            let mut next = settings.share.clone();
                            next.targets.push(canonical);
                            match session.set_share_config(next.clone()) {
                                Ok(()) => {
                                    settings.share = next;
                                    let _ = settings.save();
                                    state.share_target_input.clear();
                                    state.share_action_error = None;
                                }
                                Err(err) => {
                                    state.share_action_error = Some(err);
                                }
                            }
                        } else {
                            state.share_target_input.clear();
                        }
                    }
                    Err(err) => {
                        state.share_target_error = Some(err);
                    }
                }
            }
        });
    });

    if let Some(err) = &state.share_target_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    ui.add_space(8.0);
    if settings.share.targets.is_empty() {
        ui.label(
            RichText::new(i18n::t(Key::ShareTargetEmpty))
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
    } else {
        let mut remove_idx = None;
        for (idx, target) in settings.share.targets.iter().enumerate() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.label(
                    RichText::new(target)
                        .font(FontId::new(13.0, theme::mono()))
                        .color(colors.fg),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(can_config, |ui| {
                        if shared::danger_button(ui, colors, i18n::t(Key::ShareTargetRemoveBtn))
                            .clicked()
                        {
                            remove_idx = Some(idx);
                        }
                    });
                });
            });
            ui.add_space(6.0);
            shared::hairline_divider(ui, colors);
        }
        if let Some(idx) = remove_idx {
            let mut next = settings.share.clone();
            if idx < next.targets.len() {
                next.targets.remove(idx);
                match session.set_share_config(next.clone()) {
                    Ok(()) => {
                        settings.share = next;
                        let _ = settings.save();
                        state.share_action_error = None;
                    }
                    Err(err) => {
                        state.share_action_error = Some(err);
                    }
                }
            }
        }
    }

    ui.add_space(16.0);

    // Group 4: Connected clients table with Kick
    let client_count_str = format!("{}", snapshot.share.clients.len());
    shared::section_card_with_meta(
        ui,
        colors,
        Some(i18n::t(Key::ShareGroupClients)),
        Some(&client_count_str),
        |ui| {
            ui.set_width(non_neg(ui.available_width()));
            if !settings.share.enabled {
                ui.label(
                    RichText::new(i18n::t(Key::ShareClientsDisabled))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            } else if snapshot.share.clients.is_empty() {
                ui.label(
                    RichText::new(i18n::t(Key::ShareClientsEmpty))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            } else {
                egui::Grid::new("share_clients_table")
                    .num_columns(6)
                    .spacing([14.0, 6.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for col_key in [
                            Key::ShareClientsColAddr,
                            Key::ShareClientsColSysid,
                            Key::ShareClientsColInOut,
                            Key::ShareClientsColDropped,
                            Key::ShareClientsColLastSeen,
                            Key::ShareClientsColAction,
                        ] {
                            ui.label(
                                RichText::new(i18n::t(col_key))
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                        }
                        ui.end_row();

                        for client in &snapshot.share.clients {
                            ui.label(
                                RichText::new(client.addr.to_string())
                                    .font(FontId::new(12.5, theme::mono()))
                                    .color(colors.fg),
                            );
                            let sysid_str = client
                                .sysid
                                .map(|id| format!("#{id}"))
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                RichText::new(sysid_str)
                                    .font(FontId::new(12.5, theme::mono()))
                                    .color(colors.fg),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} / {}",
                                    client.packets_in, client.packets_out
                                ))
                                .font(FontId::new(12.5, theme::mono()))
                                .color(colors.fg),
                            );
                            ui.label(
                                RichText::new(format!("{}", client.dropped_count))
                                    .font(FontId::new(12.5, theme::mono()))
                                    .color(if client.dropped_count > 0 {
                                        colors.warn
                                    } else {
                                        colors.fg
                                    }),
                            );
                            let secs = client.last_seen.elapsed().as_secs();
                            ui.label(
                                RichText::new(i18n::share_last_seen_ago(secs))
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                            ui.add_enabled_ui(can_config, |ui| {
                                if shared::danger_button(ui, colors, i18n::t(Key::ShareKickBtn))
                                    .clicked()
                                {
                                    session.kick_share_client(client.addr);
                                }
                            });
                            ui.end_row();
                        }
                    });
            }
        },
    );
}

fn render_share_copy_chip(
    ui: &mut Ui,
    colors: &ThemeColors,
    state: &mut SettingsPageState,
    label: &str,
    copy_value: &str,
) {
    let is_copied = state
        .share_copied_chip
        .as_ref()
        .is_some_and(|(v, _)| v == copy_value);
    let text = if is_copied {
        format!("{} {label}", icons::CHECK)
    } else {
        format!("{} {label}", icons::COPY)
    };
    let resp = shared::secondary_button(ui, colors, text);
    if resp.clicked() {
        ui.ctx().copy_text(copy_value.to_string());
        state.share_copied_chip = Some((copy_value.to_string(), Instant::now()));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsWxPreset {
    Teknofest,
    SmallQuad,
    Custom,
}

impl SettingsWxPreset {
    fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "small_quad" => Self::SmallQuad,
            "custom" => Self::Custom,
            _ => Self::Teknofest,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Teknofest => "teknofest",
            Self::SmallQuad => "small_quad",
            Self::Custom => "custom",
        }
    }
}

fn render_weather_tab(ui: &mut Ui, settings: &mut AppSettings, colors: &ThemeColors) {
    render_section_header(
        ui,
        colors,
        i18n::t(Key::SettingsTabWeather),
        i18n::t(Key::SettingsWeatherSubtitle),
    );

    // Group 1: Network & data access
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsWeatherGroupAccess));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherEnableLabel),
        i18n::t(Key::SettingsWeatherEnableDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.wx_enabled).changed() {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherAirspaceLabel),
        i18n::t(Key::SettingsWeatherAirspaceDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.airspace_enabled).changed() {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherAutoDlLabel),
        i18n::t(Key::SettingsWeatherAutoDlDesc),
        |ui| {
            if shared::toggle_switch(ui, colors, &mut settings.airspace_auto_download).changed() {
                let _ = settings.save();
            }
        },
    );

    ui.add_space(14.0);

    // Group 2: Units & profile
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsWeatherGroupUnits));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherWindUnitLabel),
        i18n::t(Key::SettingsWeatherWindUnitDesc),
        |ui| {
            let prev = settings.wind_unit;
            shared::segmented_control(
                ui,
                colors,
                &mut settings.wind_unit,
                &[
                    (WindUnit::Ms, "m/s"),
                    (WindUnit::Kmh, "km/h"),
                    (WindUnit::Kn, "kn"),
                ],
            );
            if settings.wind_unit != prev {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherTempUnitLabel),
        i18n::t(Key::SettingsWeatherTempUnitDesc),
        |ui| {
            let prev = settings.temp_unit;
            shared::segmented_control(
                ui,
                colors,
                &mut settings.temp_unit,
                &[(TempUnit::C, "°C"), (TempUnit::F, "°F")],
            );
            if settings.temp_unit != prev {
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::WxFlightAltLabel),
        i18n::t(Key::SettingsWeatherFlightAltDesc),
        |ui| {
            let resp = ui.add(
                egui::DragValue::new(&mut settings.wx_flight_alt_m)
                    .range(0.0..=500.0)
                    .speed(1.0)
                    .suffix(" m")
                    .max_decimals(0),
            );
            if resp.changed() {
                settings.wx_flight_alt_m = settings.wx_flight_alt_m.clamp(0.0, 500.0);
                let _ = settings.save();
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::WxPresetLabel),
        i18n::t(Key::WxAdvisoryNotice),
        |ui| {
            let mut preset = SettingsWxPreset::from_str(&settings.wx_limits_preset);
            let prev = preset;
            shared::segmented_control(
                ui,
                colors,
                &mut preset,
                &[
                    (SettingsWxPreset::Teknofest, i18n::t(Key::WxPresetTeknofest)),
                    (SettingsWxPreset::SmallQuad, i18n::t(Key::WxPresetSmallQuad)),
                    (SettingsWxPreset::Custom, i18n::t(Key::WxPresetCustom)),
                ],
            );
            if preset != prev {
                if preset == SettingsWxPreset::Custom && settings.wx_limits.is_none() {
                    settings.wx_limits = Some(match prev {
                        SettingsWxPreset::SmallQuad => WxLimits::small_quad(),
                        _ => WxLimits::teknofest(),
                    });
                }
                settings.wx_limits_preset = preset.as_str().to_string();
                let _ = settings.save();
            }
        },
    );

    ui.add_space(14.0);

    // Group 3: Flight limits
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsWeatherGroupLimits));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);

    let preset_now = SettingsWxPreset::from_str(&settings.wx_limits_preset);
    let mut lim = match preset_now {
        SettingsWxPreset::SmallQuad => WxLimits::small_quad(),
        SettingsWxPreset::Custom => settings.wx_limits.unwrap_or_else(WxLimits::teknofest),
        SettingsWxPreset::Teknofest => WxLimits::teknofest(),
    };
    let mut lim_changed = false;

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherLimitMaxWind),
        "m/s",
        |ui| {
            let resp = ui.add(
                egui::DragValue::new(&mut lim.max_wind_ms)
                    .range(0.0..=50.0)
                    .speed(0.5)
                    .suffix(" m/s")
                    .max_decimals(1),
            );
            if resp.changed() {
                lim.max_wind_ms = lim.max_wind_ms.clamp(0.0, 50.0);
                lim_changed = true;
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherLimitMaxGust),
        "m/s",
        |ui| {
            let resp = ui.add(
                egui::DragValue::new(&mut lim.max_gust_ms)
                    .range(0.0..=70.0)
                    .speed(0.5)
                    .suffix(" m/s")
                    .max_decimals(1),
            );
            if resp.changed() {
                lim.max_gust_ms = lim.max_gust_ms.clamp(0.0, 70.0);
                lim_changed = true;
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherLimitMaxRain),
        "%",
        |ui| {
            let resp = ui.add(
                egui::DragValue::new(&mut lim.max_precip_prob_pct)
                    .range(0.0..=100.0)
                    .speed(1.0)
                    .suffix("%")
                    .max_decimals(0),
            );
            if resp.changed() {
                lim.max_precip_prob_pct = lim.max_precip_prob_pct.clamp(0.0, 100.0);
                lim_changed = true;
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherLimitMinTemp),
        "°C",
        |ui| {
            let resp = ui.add(
                egui::DragValue::new(&mut lim.min_temp_c)
                    .range(-40.0..=50.0)
                    .speed(0.5)
                    .suffix(" °C")
                    .max_decimals(1),
            );
            if resp.changed() {
                lim.min_temp_c = lim.min_temp_c.clamp(-40.0, 50.0);
                lim_changed = true;
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherLimitMaxTemp),
        "°C",
        |ui| {
            let resp = ui.add(
                egui::DragValue::new(&mut lim.max_temp_c)
                    .range(-20.0..=65.0)
                    .speed(0.5)
                    .suffix(" °C")
                    .max_decimals(1),
            );
            if resp.changed() {
                lim.max_temp_c = lim.max_temp_c.clamp(-20.0, 65.0);
                lim_changed = true;
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherLimitMinVis),
        "m",
        |ui| {
            let resp = ui.add(
                egui::DragValue::new(&mut lim.min_visibility_m)
                    .range(0.0..=20_000.0)
                    .speed(100.0)
                    .suffix(" m")
                    .max_decimals(0),
            );
            if resp.changed() {
                lim.min_visibility_m = lim.min_visibility_m.clamp(0.0, 20_000.0);
                lim_changed = true;
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherLimitMaxKp),
        "0 - 9",
        |ui| {
            let resp = ui.add(
                egui::DragValue::new(&mut lim.max_kp)
                    .range(0.0..=9.0)
                    .speed(0.2)
                    .max_decimals(1),
            );
            if resp.changed() {
                lim.max_kp = lim.max_kp.clamp(0.0, 9.0);
                lim_changed = true;
            }
        },
    );

    shared::setting_row(
        ui,
        colors,
        i18n::t(Key::SettingsWeatherLimitMinSats),
        ">= 0",
        |ui| {
            let resp = ui.add(
                egui::DragValue::new(&mut lim.min_sats)
                    .range(0..=30)
                    .speed(1.0),
            );
            if resp.changed() {
                lim.min_sats = lim.min_sats.min(30);
                lim_changed = true;
            }
        },
    );

    if lim_changed {
        settings.wx_limits_preset = "custom".to_string();
        settings.wx_limits = Some(lim);
        let _ = settings.save();
    }

    ui.add_space(14.0);

    // Group 4: Attributions
    shared::setting_group_label(ui, colors, i18n::t(Key::SettingsWeatherGroupSources));
    ui.add_space(4.0);
    shared::hairline_divider(ui, colors);
    ui.add_space(6.0);

    for (title, url) in [
        ("Open-Meteo (CC BY 4.0)", "https://open-meteo.com"),
        (
            "MET Norway Locationforecast (CC BY 4.0)",
            "https://www.met.no",
        ),
        ("NOAA SWPC Planetary K-index", "https://www.swpc.noaa.gov"),
        ("CelesTrak GNSS TLE", "https://celestrak.org"),
        ("© openAIP (CC BY-NC 4.0)", "https://www.openaip.net"),
    ] {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            ui.label(
                RichText::new(title)
                    .font(theme::font_body())
                    .color(colors.fg),
            );
            ui.hyperlink_to(
                RichText::new(url)
                    .font(theme::font_meta())
                    .color(colors.info),
                url,
            );
        });
        ui.add_space(2.0);
    }
}
