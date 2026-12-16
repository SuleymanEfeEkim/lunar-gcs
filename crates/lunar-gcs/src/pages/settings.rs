//! Ayarlar (Settings) page: Genel, Bağlantı Profilleri, İmza Anahtarları, Harita, Hakkında.
//!
//! All settings are persisted to ~/.lunaruav/settings.json.
//! Keys are stored securely in ~/.lunaruav/keys with fingerprints displayed, never revealing secrets.

use std::path::{Path, PathBuf};
use std::time::Instant;

use egui::{Color32, CornerRadius, FontId, Pos2, RichText, Sense, Ui, vec2};
use lunar_app::auth::{Role, UserStore};
use lunar_app::keys::{KeyInfo, create_signing_key, delete_signing_key, list_signing_keys};
use lunar_app::session::Session;
use lunar_app::settings::{
    AltUnit, AppSettings, ConnectionProfile, Language, MapLayerSetting, SpeedUnit, ThemeSetting,
};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::video::{VideoStatus, VideoView};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::shared::{self, BadgeTone, non_neg};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Profiles,
    Keys,
    Map,
    Video,
    Users,
    About,
    ChangePassword,
}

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

    // Map Cache
    /// Map tile cache size, computed on a background thread (walking ~10k tiles on the UI
    /// thread froze the first open of Settings). `None` while computing.
    pub cache_size_bytes: std::sync::Arc<std::sync::Mutex<Option<u64>>>,
    pub cache_cleared_toast: Option<Instant>,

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
            cache_size_bytes: std::sync::Arc::new(std::sync::Mutex::new(None)),
            cache_cleared_toast: None,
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
}

pub fn render_settings_page(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    settings: &mut AppSettings,
    session: &Session,
    user_store: &mut UserStore,
    video_view: &VideoView,
    colors: &ThemeColors,
) {
    if !state.initialized {
        state.refresh_keys();
        state.refresh_cache_size(ui.ctx());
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
                                    render_general_tab(ui, settings, session, colors);
                                }
                                SettingsTab::Profiles if !is_mod_or_viewer => {
                                    render_profiles_tab(ui, state, settings, colors);
                                }
                                SettingsTab::Keys if !is_mod_or_viewer => {
                                    render_keys_tab(ui, state, colors);
                                }
                                SettingsTab::Map if !is_mod_or_viewer => {
                                    render_map_tab(ui, state, settings, colors);
                                }
                                SettingsTab::Video if !is_mod_or_viewer => {
                                    render_video_tab(ui, settings, video_view, colors);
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

fn render_keys_tab(ui: &mut Ui, state: &mut SettingsPageState, colors: &ThemeColors) {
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
}

// ---------------------------------------------------------------------------
// Tab 4: Map
// ---------------------------------------------------------------------------

fn render_map_tab(
    ui: &mut Ui,
    state: &mut SettingsPageState,
    settings: &mut AppSettings,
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
    directories::ProjectDirs::from("com", "lunaruav", "LunarUavGCS")
        .map(|p| p.cache_dir().join("map_tiles"))
        .unwrap_or_else(|| std::env::temp_dir().join("lunaruav_gcs_tiles"))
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
