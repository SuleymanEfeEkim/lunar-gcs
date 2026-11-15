//! Ayarlar (Settings) page: Genel, Bağlantı Profilleri, İmza Anahtarları, Harita, Hakkında.
//!
//! All settings are persisted to ~/.lunaruav/settings.json.
//! Keys are stored securely in ~/.lunaruav/keys with fingerprints displayed, never revealing secrets.

use std::path::{Path, PathBuf};
use std::time::Instant;

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui, vec2};
use lunar_app::auth::{Role, UserStore};
use lunar_app::keys::{KeyInfo, create_signing_key, delete_signing_key, list_signing_keys};
use lunar_app::session::Session;
use lunar_app::settings::{
    AltUnit, AppSettings, ConnectionProfile, MapLayerSetting, SpeedUnit, ThemeSetting,
};

use crate::icons;
use crate::theme::ThemeColors;
use crate::video::{VideoStatus, VideoView};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::shared::non_neg;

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
    pub cache_size_bytes: u64,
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
            cache_size_bytes: 0,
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

    pub fn refresh_cache_size(&mut self) {
        let cache_dir = get_map_cache_dir();
        self.cache_size_bytes = dir_size(&cache_dir);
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
        state.refresh_cache_size();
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

        // 1. Left Navigation Menu (Tab buttons)
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(190.0);
                ui.set_height(non_neg(avail_h));

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 4.0);

                    ui.label(
                        RichText::new("Ayarlar")
                            .size(16.0)
                            .strong()
                            .color(colors.fg),
                    );
                    ui.add_space(8.0);

                    let tabs: &[(SettingsTab, &str, &str)] = if is_mod_or_viewer {
                        &[
                            (SettingsTab::ChangePassword, "Şifremi değiştir", icons::KEY),
                            (SettingsTab::About, "Hakkında", icons::INFO),
                        ]
                    } else {
                        &[
                            (SettingsTab::General, "Genel", icons::SLIDERS),
                            (SettingsTab::Profiles, "Bağlantı profilleri", icons::CPU),
                            (SettingsTab::Keys, "İmza anahtarları", icons::KEY),
                            (SettingsTab::Map, "Harita", icons::MAP_PIN),
                            (SettingsTab::Video, "Video", icons::EYE),
                            (SettingsTab::Users, "Kullanıcılar", icons::USER),
                            (SettingsTab::About, "Hakkında", icons::INFO),
                        ]
                    };

                    for &(tab, label, icon) in tabs {
                        let is_active = state.active_tab == tab;
                        let bg = if is_active {
                            colors.surface2
                        } else {
                            Color32::TRANSPARENT
                        };
                        let fg = if is_active {
                            colors.info
                        } else {
                            colors.fg_muted
                        };

                        let btn = egui::Button::new(
                            RichText::new(format!("{icon}  {label}"))
                                .size(13.0)
                                .strong()
                                .color(fg),
                        )
                        .fill(bg)
                        .min_size(vec2(non_neg(ui.available_width()), 36.0));

                        if ui.add(btn).clicked() {
                            state.active_tab = tab;
                        }
                    }
                });
            });

        // 2. Main Content Area
        let right_width = (ui.available_width() - 34.0).max(0.0);
        Frame::NONE
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(non_neg(right_width));
                ui.set_height(non_neg(avail_h));

                egui::ScrollArea::vertical()
                    .id_salt("settings_main_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(non_neg(right_width));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 16.0);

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
            });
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

fn segmented_option(
    ui: &mut Ui,
    selected: bool,
    text: &str,
    colors: &ThemeColors,
) -> egui::Response {
    let (bg, stroke, text_color) = if selected {
        (
            colors.info_bg,
            Stroke::new(1.0_f32, colors.info),
            colors.info,
        )
    } else {
        (
            colors.surface2,
            Stroke::new(1.0_f32, colors.border),
            colors.fg_muted,
        )
    };
    let btn = egui::Button::new(RichText::new(text).size(12.0).strong().color(text_color))
        .fill(bg)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(4))
        .min_size(vec2(0.0, 32.0));
    ui.add(btn)
}

fn render_general_tab(
    ui: &mut Ui,
    settings: &mut AppSettings,
    session: &Session,
    colors: &ThemeColors,
) {
    ui.label(
        RichText::new("Genel ayarlar")
            .size(18.0)
            .strong()
            .color(colors.fg),
    );
    ui.label(
        RichText::new("Arayüz teması, ölçü birimleri ve sesli bildirim parametreleri")
            .size(12.0)
            .color(colors.fg_muted),
    );
    ui.separator();

    // Theme Setting
    ui.label(
        RichText::new("Arayüz teması")
            .size(13.0)
            .strong()
            .color(colors.fg),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        if segmented_option(
            ui,
            settings.theme == ThemeSetting::Dark,
            "Koyu tema (önerilen)",
            colors,
        )
        .clicked()
        {
            settings.theme = ThemeSetting::Dark;
            let _ = settings.save();
        }
        if segmented_option(
            ui,
            settings.theme == ThemeSetting::Light,
            "Açık tema",
            colors,
        )
        .clicked()
        {
            settings.theme = ThemeSetting::Light;
            let _ = settings.save();
        }
    });

    ui.separator();

    // Altitude Unit Setting
    ui.label(
        RichText::new("İrtifa ölçü birimi")
            .size(13.0)
            .strong()
            .color(colors.fg),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        if segmented_option(
            ui,
            settings.alt_unit == AltUnit::Meters,
            "Metre (m)",
            colors,
        )
        .clicked()
        {
            settings.alt_unit = AltUnit::Meters;
            let _ = settings.save();
        }
        if segmented_option(ui, settings.alt_unit == AltUnit::Feet, "Feet (ft)", colors).clicked() {
            settings.alt_unit = AltUnit::Feet;
            let _ = settings.save();
        }
    });

    ui.separator();

    // Speed Unit Setting
    ui.label(
        RichText::new("Hız ölçü birimi")
            .size(13.0)
            .strong()
            .color(colors.fg),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        if segmented_option(
            ui,
            settings.speed_unit == SpeedUnit::MetersPerSecond,
            "m/s (Metre / Saniye)",
            colors,
        )
        .clicked()
        {
            settings.speed_unit = SpeedUnit::MetersPerSecond;
            let _ = settings.save();
        }
        if segmented_option(
            ui,
            settings.speed_unit == SpeedUnit::KilometersPerHour,
            "km/h (Kilometre / Saat)",
            colors,
        )
        .clicked()
        {
            settings.speed_unit = SpeedUnit::KilometersPerHour;
            let _ = settings.save();
        }
    });

    ui.separator();

    // Alert Volume Slider & Test Button
    ui.label(
        RichText::new("Sesli uyarı düzeyi")
            .size(13.0)
            .strong()
            .color(colors.fg),
    );
    ui.horizontal(|ui| {
        let mut vol_pct = (settings.alert_volume * 100.0).round() as u32;
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 20.0;
            ui.spacing_mut().slider_width = 240.0;
            ui.visuals_mut().slider_trailing_fill = true;
            ui.visuals_mut().selection.bg_fill = colors.info;

            let slider = egui::Slider::new(&mut vol_pct, 0..=100)
                .trailing_fill(true)
                .text("%")
                .step_by(5.0);
            if ui.add(slider).changed() {
                settings.alert_volume = vol_pct as f32 / 100.0;
                session.sound().set_volume(settings.alert_volume);
                let _ = settings.save();
            }
        });

        if ui
            .button(RichText::new(format!("{} Test sesi çal", icons::BELL)).size(12.0))
            .clicked()
        {
            session.sound().set_volume(settings.alert_volume);
            session.sound().play_caution();
        }
    });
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
                RichText::new("Bağlantı profilleri")
                    .size(18.0)
                    .strong()
                    .color(colors.fg),
            );
            ui.label(
                RichText::new(
                    "Hızlı bağlantı için sık kullanılan seri port ve ağ adreslerini kaydedin",
                )
                .size(12.0)
                .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add_btn = egui::Button::new(
                RichText::new(format!("{} Yeni profil ekle", icons::PLUS))
                    .size(12.0)
                    .strong()
                    .color(colors.info),
            )
            .min_size(vec2(120.0, 36.0));

            if ui.add(add_btn).clicked() {
                state.profile_form_open = true;
                state.editing_profile_id = None;
                state.form_profile_name = "Yeni Profil".to_string();
                state.form_profile_kind = "udp".to_string();
                state.form_profile_address = "0.0.0.0:14550".to_string();
                state.form_profile_baud = 115_200;
            }
        });
    });

    ui.separator();

    // Add / Edit Profile Form Modal/Inline
    if state.profile_form_open {
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::new(1.0_f32, colors.info))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    let form_title = if state.editing_profile_id.is_some() {
                        "Profili düzenle"
                    } else {
                        "Yeni profil oluştur"
                    };
                    ui.label(
                        RichText::new(form_title)
                            .size(14.0)
                            .strong()
                            .color(colors.info),
                    );
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Profil adı:")
                                .size(12.0)
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.form_profile_name)
                                .desired_width(180.0),
                        );
                    });

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Bağlantı türü:")
                                .size(12.0)
                                .color(colors.fg_muted),
                        );
                        let kinds = ["udp", "udpout", "tcp", "serial"];
                        for &k in &kinds {
                            let label = match k {
                                "udp" => "UDP dinle",
                                "udpout" => "UDP gönder",
                                "tcp" => "TCP istemci",
                                "serial" => "Seri port",
                                _ => k,
                            };
                            if ui
                                .selectable_label(state.form_profile_kind == k, label)
                                .clicked()
                            {
                                state.form_profile_kind = k.to_string();
                            }
                        }
                    });

                    ui.horizontal(|ui| {
                        let addr_label = if state.form_profile_kind == "serial" {
                            "Port adı:"
                        } else {
                            "Ağ adresi:"
                        };
                        ui.label(RichText::new(addr_label).size(12.0).color(colors.fg_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.form_profile_address)
                                .desired_width(200.0),
                        );
                    });

                    if state.form_profile_kind == "serial" {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Baud hızı:")
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            );
                            for &b in &[115_200, 57_600, 921_600] {
                                if ui
                                    .selectable_label(state.form_profile_baud == b, b.to_string())
                                    .clicked()
                                {
                                    state.form_profile_baud = b;
                                }
                            }
                        });
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let save_btn = egui::Button::new(
                            RichText::new("Kaydet")
                                .size(12.0)
                                .strong()
                                .color(colors.fg_on_solid),
                        )
                        .fill(colors.info)
                        .min_size(vec2(80.0, 36.0));

                        if ui.add(save_btn).clicked() {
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
                                    let id =
                                        format!("prof_{}", Instant::now().elapsed().as_micros());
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

                        let cancel_btn = egui::Button::new(
                            RichText::new("İptal").size(12.0).color(colors.fg_muted),
                        )
                        .min_size(vec2(60.0, 36.0));

                        if ui.add(cancel_btn).clicked() {
                            state.profile_form_open = false;
                        }
                    });
                });
            });
        ui.add_space(8.0);
    }

    // Profiles List
    if settings.connection_profiles.is_empty() {
        ui.label(
            RichText::new(
                "Kayıtlı profil bulunmuyor. Yeni profil eklemek için yukarıdaki butonu kullanın.",
            )
            .size(12.0)
            .color(colors.fg_muted),
        );
    } else {
        for prof in &settings.connection_profiles {
            let prof_id = prof.id.clone();
            Frame::NONE
                .fill(colors.surface2)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&prof.name)
                                    .size(13.0)
                                    .strong()
                                    .color(colors.fg),
                            );
                            let detail = if let Some(b) = prof.baud {
                                format!("{}:{} · {} baud", prof.kind, prof.address, b)
                            } else {
                                format!("{}:{}", prof.kind, prof.address)
                            };
                            ui.label(RichText::new(detail).size(11.0).color(colors.fg_muted));
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // Delete Button
                            if ui
                                .button(RichText::new("Sil").size(11.0).color(colors.danger))
                                .clicked()
                            {
                                state.confirm_dialog.open(
                                    "delete_profile",
                                    format!("'{}' Profili Silinsin mi?", prof.name),
                                    "Bu bağlantı profili silinecektir.",
                                    false,
                                );
                                state.pending_delete_profile = Some(prof_id.clone());
                            }

                            // Edit Button
                            if ui
                                .button(RichText::new("Düzenle").size(11.0).color(colors.info))
                                .clicked()
                            {
                                state.profile_form_open = true;
                                state.editing_profile_id = Some(prof.id.clone());
                                state.form_profile_name = prof.name.clone();
                                state.form_profile_kind = prof.kind.clone();
                                state.form_profile_address = prof.address.clone();
                                state.form_profile_baud = prof.baud.unwrap_or(115_200);
                            }
                        });
                    });
                });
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
                RichText::new("İmza anahtarları")
                    .size(18.0)
                    .strong()
                    .color(colors.fg),
            );
            ui.label(
                RichText::new("MAVLink 2 paket imzalama için gizli anahtarlarınızı yönetin")
                    .size(12.0)
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add_key_btn = egui::Button::new(
                RichText::new(format!("{} Yeni anahtar oluştur", icons::PLUS))
                    .size(12.0)
                    .strong()
                    .color(colors.info),
            )
            .min_size(vec2(140.0, 36.0));

            if ui.add(add_key_btn).clicked() {
                state.key_form_open = true;
                state.new_key_name = String::new();
                state.new_key_passphrase = String::new();
                state.key_error = None;
            }
        });
    });

    ui.separator();

    // Security Notice Banner
    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::LOCK).size(14.0).color(colors.fg_muted));
                ui.label(
                    RichText::new("Güvenlik ilkesi: Anahtarlar SHA-256 parmak izi ile listelenir. Gizli anahtar içeriği arayüzde asla gösterilmez ve loglara yazılmaz.")
                        .size(11.0)
                        .color(colors.fg_muted),
                );
            });
        });

    ui.add_space(4.0);

    // Create Key Form
    if state.key_form_open {
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::new(1.0_f32, colors.info))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Yeni imza anahtarı oluştur")
                            .size(14.0)
                            .strong()
                            .color(colors.info),
                    );
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Anahtar adı:")
                                .size(12.0)
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_key_name)
                                .desired_width(180.0)
                                .hint_text("örnek: uav-pilot-1"),
                        );
                    });

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Parola (isteğe bağlı):")
                                .size(12.0)
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_key_passphrase)
                                .password(true)
                                .desired_width(180.0)
                                .hint_text("Boş bırakılırsa rastgele üretilir"),
                        );
                    });

                    if let Some(err) = &state.key_error {
                        ui.label(RichText::new(err).size(11.0).color(colors.danger));
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let create_btn = egui::Button::new(
                            RichText::new("Oluştur ve kaydet")
                                .size(12.0)
                                .strong()
                                .color(colors.fg_on_solid),
                        )
                        .fill(colors.info)
                        .min_size(vec2(120.0, 36.0));

                        if ui.add(create_btn).clicked() {
                            let name = state.new_key_name.trim();
                            if name.is_empty() {
                                state.key_error = Some("Anahtar adı boş olamaz".to_string());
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

                        let cancel_btn = egui::Button::new(
                            RichText::new("İptal").size(12.0).color(colors.fg_muted),
                        )
                        .min_size(vec2(60.0, 36.0));

                        if ui.add(cancel_btn).clicked() {
                            state.key_form_open = false;
                        }
                    });
                });
            });
        ui.add_space(8.0);
    }

    // Keys List
    if state.keys.is_empty() {
        ui.label(RichText::new("Kayıtlı imza anahtarı bulunmuyor. Yeni bir anahtar oluşturmak için yukarıdaki butonu kullanın.").size(12.0).color(colors.fg_muted));
    } else {
        for key in &state.keys {
            let key_name = key.name.clone();
            Frame::NONE
                .fill(colors.surface2)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(icons::KEY).size(13.0).color(colors.info));
                                ui.label(RichText::new(&key.name).size(13.0).strong().color(colors.fg));
                            });
                            ui.label(
                                RichText::new(format!("Parmak izi: {}", key.fingerprint))
                                    .size(11.0)
                                    .color(colors.fg_muted),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(RichText::new("Sil").size(11.0).color(colors.danger))
                                .clicked()
                            {
                                state.confirm_dialog.open(
                                    "delete_key",
                                    format!("'{}' Anahtarı Silinsin mi?", key.name),
                                    "Bu anahtar kalıcı olarak silinecektir. Araç bu anahtarla imzalanmış paketleri reddedebilir.",
                                    false,
                                );
                                state.pending_delete_key = Some(key_name);
                            }
                        });
                    });
                });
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
    ui.label(
        RichText::new("Harita ayarları")
            .size(18.0)
            .strong()
            .color(colors.fg),
    );
    ui.label(
        RichText::new("Varsayılan harita katmanı, araç takibi ve çevrimdışı karo önbelleği")
            .size(12.0)
            .color(colors.fg_muted),
    );
    ui.separator();

    // Default Layer
    ui.label(
        RichText::new("Varsayılan harita katmanı")
            .size(13.0)
            .strong()
            .color(colors.fg),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        if segmented_option(
            ui,
            settings.map_default_layer == MapLayerSetting::Satellite,
            "Uydu (Esri World Imagery)",
            colors,
        )
        .clicked()
        {
            settings.map_default_layer = MapLayerSetting::Satellite;
            let _ = settings.save();
        }
        if segmented_option(
            ui,
            settings.map_default_layer == MapLayerSetting::Street,
            "Sokak (OpenStreetMap)",
            colors,
        )
        .clicked()
        {
            settings.map_default_layer = MapLayerSetting::Street;
            let _ = settings.save();
        }
        if segmented_option(
            ui,
            settings.map_default_layer == MapLayerSetting::Terrain,
            "Arazi (OpenTopoMap)",
            colors,
        )
        .clicked()
        {
            settings.map_default_layer = MapLayerSetting::Terrain;
            let _ = settings.save();
        }
    });

    ui.separator();

    // Follow Vehicle Toggle
    ui.horizontal(|ui| {
        if ui
            .checkbox(
                &mut settings.map_follow_vehicle,
                "Uçuş sırasında aracı otomatik takip et",
            )
            .changed()
        {
            let _ = settings.save();
        }
    });

    ui.separator();

    // Map Tile Cache Size & Clear Button
    ui.label(
        RichText::new("Karo önbelleği (Tile cache)")
            .size(13.0)
            .strong()
            .color(colors.fg),
    );
    ui.horizontal(|ui| {
        let size_mb = state.cache_size_bytes as f64 / (1024.0 * 1024.0);
        ui.label(
            RichText::new(format!("Kayıtlı önbellek boyutu: {:.2} MB", size_mb))
                .size(12.0)
                .color(colors.fg_muted),
        );

        if ui
            .button(
                RichText::new("Önbelleği temizle")
                    .size(12.0)
                    .color(colors.danger),
            )
            .clicked()
        {
            let cache_dir = get_map_cache_dir();
            let _ = std::fs::remove_dir_all(&cache_dir);
            let _ = std::fs::create_dir_all(&cache_dir);
            state.refresh_cache_size();
            state.cache_cleared_toast = Some(Instant::now());
        }

        if let Some(at) = state.cache_cleared_toast {
            if at.elapsed().as_secs_f32() < 3.0 {
                ui.label(
                    RichText::new(format!("{} Önbellek temizlendi", icons::CHECK))
                        .size(12.0)
                        .color(colors.ok),
                );
            } else {
                state.cache_cleared_toast = None;
            }
        }
    });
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
    ui.label(RichText::new("Video").size(18.0).strong().color(colors.fg));
    ui.label(
        RichText::new("Kamera video akışı ayarları ve canlı bağlantı durumu")
            .size(12.0)
            .color(colors.fg_muted),
    );
    ui.separator();

    let mut enabled = settings.video_enabled;
    if ui
        .checkbox(
            &mut enabled,
            RichText::new("Kamera görüntüsünü göster")
                .size(14.0)
                .color(colors.fg),
        )
        .changed()
    {
        settings.video_enabled = enabled;
        let _ = settings.save();
    }

    ui.add_space(4.0);
    ui.label(
        RichText::new("Video adresi")
            .size(13.0)
            .strong()
            .color(colors.fg),
    );

    let mut url = settings.video_url.clone();
    let edit = egui::TextEdit::singleline(&mut url)
        .hint_text("udp://0.0.0.0:5600 veya rtsp://192.168.144.25:8554/main.264")
        .desired_width(f32::INFINITY);

    if ui.add(edit).changed() {
        settings.video_url = url;
        let _ = settings.save();
    }

    ui.label(
        RichText::new(
            "UDP (RTP H.264) yerel bağlantı noktasını dinler (örn. udp://0.0.0.0:5600); RTSP uzak kameradan çeker (örn. rtsp://192.168.144.25:8554/main.264).",
        )
        .size(12.0)
        .color(colors.fg_muted),
    );

    ui.add_space(8.0);
    let status = video_view.status();
    let (status_text, status_color) = match status {
        VideoStatus::Off => ("Durum: Kapalı".to_string(), colors.fg_muted),
        VideoStatus::Waiting => ("Durum: Video bekleniyor…".to_string(), colors.warn),
        VideoStatus::Live { fps, width, height } => (
            format!("Durum: Canlı · {:.0} fps · {}x{}", fps, width, height),
            colors.ok,
        ),
        VideoStatus::Stalled => ("Durum: Video durdu".to_string(), colors.warn),
        VideoStatus::Error(err) => (format!("Durum: Video hatası: {err}"), colors.danger),
    };

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(status_text)
                .size(13.0)
                .strong()
                .color(status_color),
        );
    });
}

// ---------------------------------------------------------------------------
// Tab 5: About
// ---------------------------------------------------------------------------

fn render_about_tab(ui: &mut Ui, colors: &ThemeColors) {
    ui.label(
        RichText::new("Hakkında")
            .size(18.0)
            .strong()
            .color(colors.fg),
    );
    ui.label(
        RichText::new("LunarUAV Yer Kontrol İstasyonu sürüm ve lisans bilgileri")
            .size(12.0)
            .color(colors.fg_muted),
    );
    ui.separator();

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("LunarUAV GCS Native")
                .size(15.0)
                .strong()
                .color(colors.info),
        );
        ui.label(
            RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                .size(13.0)
                .color(colors.fg_muted),
        );
    });

    ui.label(
        RichText::new("ArduPilot tabanlı insansız hava araçları için modern, güvenli ve hafif yer kontrol istasyonu.")
            .size(12.0)
            .color(colors.fg),
    );

    ui.separator();

    // Bundled Components & Licenses
    ui.label(
        RichText::new("Bileşenler ve lisanslar")
            .size(13.0)
            .strong()
            .color(colors.fg),
    );
    let components = [
        ("Rust Standart Kitaplığı", "MIT / Apache 2.0"),
        ("egui & eframe (Emil Ernerfeldt)", "MIT / Apache 2.0"),
        ("walkers (Harita Motoru)", "MIT / Apache 2.0"),
        ("egui_plot (Grafik Çizim)", "MIT / Apache 2.0"),
        ("mavlink-rust (MAVLink İletişimi)", "MIT / Apache 2.0"),
        ("Phosphor Icons (Simge Seti)", "MIT Lisansı"),
    ];

    for (comp, lic) in components {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("- {comp}:"))
                    .size(12.0)
                    .color(colors.fg),
            );
            ui.label(RichText::new(lic).size(12.0).color(colors.fg_muted));
        });
    }

    ui.separator();

    // Map Attribution
    ui.label(
        RichText::new("Harita kaynakları ve atıflar")
            .size(13.0)
            .strong()
            .color(colors.fg),
    );
    ui.label(
        RichText::new("- OpenStreetMap: (c) OpenStreetMap contributors (ODbL lisansı)")
            .size(11.0)
            .color(colors.fg_muted),
    );
    ui.label(
        RichText::new(
            "- Esri World Imagery: Esri, Maxar, Earthstar Geographics ve CBS Kullanıcı Topluluğu",
        )
        .size(11.0)
        .color(colors.fg_muted),
    );
    ui.label(
        RichText::new("- OpenTopoMap: (c) OpenTopoMap (CC-BY-SA lisansı)")
            .size(11.0)
            .color(colors.fg_muted),
    );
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
                RichText::new("Kullanıcılar")
                    .size(18.0)
                    .strong()
                    .color(colors.fg),
            );
            ui.label(
                RichText::new("Kullanıcı hesapları, yetkiler ve giriş ayarları")
                    .size(12.0)
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add_btn = egui::Button::new(
                RichText::new(format!("{} Kullanıcı ekle", icons::PLUS))
                    .size(12.0)
                    .strong()
                    .color(colors.info),
            )
            .min_size(vec2(120.0, 36.0));

            if ui.add(add_btn).clicked() {
                state.user_form_open = !state.user_form_open;
                state.new_user_name.clear();
                state.new_user_password.clear();
                state.new_user_password2.clear();
                state.new_user_role = Role::Viewer;
                state.user_action_error = None;
            }
        });
    });

    ui.separator();

    // Toggle "Kullanıcı girişini zorunlu yap"
    let mut auth_req = settings.auth_required;
    let chk = ui.checkbox(&mut auth_req, "Kullanıcı girişini zorunlu yap");
    if chk.changed() {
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
    if let Some(err) = &state.auth_toggle_error {
        ui.label(RichText::new(err).size(12.0).color(colors.danger));
    }

    ui.add_space(8.0);

    // Form "Kullanıcı ekle"
    if state.user_form_open {
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::new(1.0_f32, colors.info))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Yeni kullanıcı ekle")
                            .size(14.0)
                            .strong()
                            .color(colors.info),
                    );
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Kullanıcı adı:")
                                .size(12.0)
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_user_name)
                                .desired_width(180.0),
                        );
                    });

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Rol:").size(12.0).color(colors.fg_muted));
                        egui::ComboBox::from_id_salt("new_user_role_combo")
                            .selected_text(state.new_user_role.label())
                            .show_ui(ui, |ui| {
                                for &r in &[Role::Admin, Role::Moderator, Role::Viewer] {
                                    ui.selectable_value(&mut state.new_user_role, r, r.label());
                                }
                            });
                    });

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Şifre:").size(12.0).color(colors.fg_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_user_password)
                                .password(true)
                                .desired_width(180.0),
                        );
                    });

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Şifre (tekrar):")
                                .size(12.0)
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_user_password2)
                                .password(true)
                                .desired_width(180.0),
                        );
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let add_save_btn = egui::Button::new(
                            RichText::new("Kaydet")
                                .size(12.0)
                                .strong()
                                .color(colors.fg_on_solid),
                        )
                        .fill(colors.info)
                        .min_size(vec2(80.0, 36.0));

                        if ui.add(add_save_btn).clicked() {
                            if state.new_user_password != state.new_user_password2 {
                                state.user_action_error = Some("Şifreler aynı değil".to_string());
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

                        let cancel_btn = egui::Button::new(
                            RichText::new("İptal").size(12.0).color(colors.fg_muted),
                        )
                        .min_size(vec2(60.0, 36.0));

                        if ui.add(cancel_btn).clicked() {
                            state.user_form_open = false;
                            state.new_user_name.clear();
                            state.new_user_password.clear();
                            state.new_user_password2.clear();
                        }
                    });
                });
            });
        ui.add_space(8.0);
    }

    // Show action error if any
    if let Some(err) = &state.user_action_error {
        ui.label(RichText::new(err).size(12.0).color(colors.danger));
        ui.add_space(4.0);
    }

    // Users Table
    let users = user_store.users().to_vec();
    if users.is_empty() {
        ui.label(
            RichText::new("Kayıtlı kullanıcı bulunmuyor.")
                .size(12.0)
                .color(colors.fg_muted),
        );
    } else {
        for user in users {
            Frame::NONE
                .fill(colors.surface2)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&user.username)
                                    .size(13.0)
                                    .strong()
                                    .color(colors.fg),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Oluşturulma tarihi: {}",
                                    format_epoch_date(user.created_at)
                                ))
                                .size(11.0)
                                .color(colors.fg_muted),
                            );
                        });

                        ui.add_space(16.0);

                        // Role change combo
                        let mut role_choice = user.role;
                        egui::ComboBox::from_id_salt(format!("user_role_combo_{}", user.username))
                            .selected_text(role_choice.label())
                            .show_ui(ui, |ui| {
                                for &r in &[Role::Admin, Role::Moderator, Role::Viewer] {
                                    if ui
                                        .selectable_value(&mut role_choice, r, r.label())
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
                            // Sil button
                            let del_btn = egui::Button::new(
                                RichText::new("Sil")
                                    .size(11.0)
                                    .strong()
                                    .color(colors.danger),
                            )
                            .min_size(vec2(60.0, 36.0));

                            if ui.add(del_btn).clicked() {
                                state.pending_delete_user = Some(user.username.clone());
                                state.confirm_dialog.open(
                                    "delete_user",
                                    format!("{} silinsin mi?", user.username),
                                    "Bu işlem geri alınamaz.",
                                    false,
                                );
                            }

                            // Şifre sıfırla button
                            let is_resetting =
                                state.resetting_password_user.as_deref() == Some(&user.username);
                            let reset_btn_text = if is_resetting {
                                "Kapat"
                            } else {
                                "Şifre sıfırla"
                            };
                            let reset_btn = egui::Button::new(
                                RichText::new(reset_btn_text)
                                    .size(11.0)
                                    .color(colors.fg_muted),
                            )
                            .min_size(vec2(90.0, 36.0));

                            if ui.add(reset_btn).clicked() {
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

                    // Inline two password fields for resetting password
                    if state.resetting_password_user.as_deref() == Some(&user.username) {
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Yeni şifre:")
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut state.reset_password_pw1)
                                    .password(true)
                                    .desired_width(120.0),
                            );
                            ui.label(RichText::new("Tekrar:").size(12.0).color(colors.fg_muted));
                            ui.add(
                                egui::TextEdit::singleline(&mut state.reset_password_pw2)
                                    .password(true)
                                    .desired_width(120.0),
                            );

                            let update_btn = egui::Button::new(
                                RichText::new("Şifreyi güncelle")
                                    .size(12.0)
                                    .strong()
                                    .color(colors.fg_on_solid),
                            )
                            .fill(colors.info)
                            .min_size(vec2(100.0, 32.0));

                            if ui.add(update_btn).clicked() {
                                if state.reset_password_pw1 != state.reset_password_pw2 {
                                    state.user_action_error =
                                        Some("Şifreler aynı değil".to_string());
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
                });
            ui.add_space(6.0);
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
    ui.label(
        RichText::new("Şifremi değiştir")
            .size(18.0)
            .strong()
            .color(colors.fg),
    );
    ui.label(
        RichText::new("Hesabınızın yeni şifresini belirleyin")
            .size(12.0)
            .color(colors.fg_muted),
    );

    ui.separator();

    let current_username = session
        .current_user()
        .map(|u| u.username)
        .or_else(|| session.actor().map(|(u, _)| u.to_string()))
        .unwrap_or_else(|| "Kullanıcı".to_string());

    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_max_width(360.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(format!("Kullanıcı: {current_username}"))
                        .size(13.0)
                        .strong()
                        .color(colors.fg),
                );
                ui.add_space(12.0);

                ui.label(
                    RichText::new("Yeni şifre")
                        .size(12.0)
                        .color(colors.fg_muted),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::singleline(&mut state.change_password_pw1)
                        .password(true)
                        .min_size(vec2(ui.available_width(), 36.0)),
                );

                ui.add_space(8.0);
                ui.label(
                    RichText::new("Yeni şifre (tekrar)")
                        .size(12.0)
                        .color(colors.fg_muted),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::singleline(&mut state.change_password_pw2)
                        .password(true)
                        .min_size(vec2(ui.available_width(), 36.0)),
                );

                if let Some(err) = &state.change_password_error {
                    ui.add_space(8.0);
                    ui.label(RichText::new(err).size(12.0).color(colors.danger));
                }

                if let Some(succ) = &state.change_password_success {
                    ui.add_space(8.0);
                    ui.label(RichText::new(succ).size(12.0).color(colors.info));
                }

                ui.add_space(16.0);
                let submit_btn = egui::Button::new(
                    RichText::new("Şifreyi güncelle")
                        .size(13.0)
                        .strong()
                        .color(colors.fg_on_solid),
                )
                .fill(colors.info)
                .min_size(vec2(ui.available_width(), 36.0));

                if ui.add(submit_btn).clicked() {
                    if state.change_password_pw1 != state.change_password_pw2 {
                        state.change_password_error = Some("Şifreler aynı değil".to_string());
                        state.change_password_success = None;
                    } else {
                        match session.change_own_password(user_store, &state.change_password_pw1) {
                            Ok(()) => {
                                state.change_password_pw1.clear();
                                state.change_password_pw2.clear();
                                state.change_password_error = None;
                                state.change_password_success =
                                    Some("Şifre başarıyla güncellendi.".to_string());
                            }
                            Err(err) => {
                                state.change_password_error = Some(err);
                                state.change_password_success = None;
                            }
                        }
                    }
                }
            });
        });
}
