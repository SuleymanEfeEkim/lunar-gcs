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
    AltUnit, AppSettings, ConnectionProfile, MapLayerSetting, SpeedUnit, ThemeSetting,
};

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

        // 1. Left Navigation Menu inside a card
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(184.0);
            ui.set_height(non_neg(ui.available_height()));

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 4.0);

                ui.label(
                    RichText::new("Ayarlar")
                        .font(FontId::new(16.0, theme::semibold()))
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

                let accent_15 = Color32::from_rgba_unmultiplied(
                    colors.accent.r(),
                    colors.accent.g(),
                    colors.accent.b(),
                    38,
                );

                for &(tab, label, icon) in tabs {
                    let is_active = state.active_tab == tab;
                    let item_w = non_neg(ui.available_width());
                    let (rect, resp) = ui.allocate_exact_size(vec2(item_w, 34.0), Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

                    if resp.clicked() {
                        state.active_tab = tab;
                    }

                    if ui.is_rect_visible(rect) {
                        let bg = if is_active {
                            accent_15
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
                            ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
                        }

                        let font = if is_active {
                            theme::font_body_semibold()
                        } else {
                            theme::font_body()
                        };
                        let galley =
                            ui.painter()
                                .layout_no_wrap(format!("{icon}  {label}"), font, fg);
                        let text_pos =
                            Pos2::new(rect.min.x + 10.0, rect.center().y - galley.size().y * 0.5);
                        ui.painter().galley(text_pos, galley, fg);
                    }
                }
            });
        });

        // 2. Main Content Area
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
                        ui.set_width(non_neg(ui.available_width()));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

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

fn render_general_tab(
    ui: &mut Ui,
    settings: &mut AppSettings,
    session: &Session,
    colors: &ThemeColors,
) {
    ui.label(
        RichText::new("Genel ayarlar")
            .font(theme::font_page_title())
            .color(colors.fg),
    );
    ui.label(
        RichText::new("Arayüz teması, ölçü birimleri ve sesli bildirim parametreleri")
            .font(theme::font_body())
            .color(colors.fg_muted),
    );
    ui.add_space(4.0);

    // Theme Setting
    shared::section_card(ui, colors, Some("Arayüz teması"), |ui| {
        ui.set_width(non_neg(ui.available_width()));
        let prev = settings.theme;
        shared::tab_bar(
            ui,
            colors,
            &mut settings.theme,
            &[
                (ThemeSetting::Dark, "Koyu tema (önerilen)"),
                (ThemeSetting::Light, "Açık tema"),
            ],
        );
        if settings.theme != prev {
            let _ = settings.save();
        }
    });

    // Altitude Unit Setting
    shared::section_card(ui, colors, Some("İrtifa ölçü birimi"), |ui| {
        ui.set_width(non_neg(ui.available_width()));
        let prev = settings.alt_unit;
        shared::tab_bar(
            ui,
            colors,
            &mut settings.alt_unit,
            &[(AltUnit::Meters, "Metre (m)"), (AltUnit::Feet, "Feet (ft)")],
        );
        if settings.alt_unit != prev {
            let _ = settings.save();
        }
    });

    // Speed Unit Setting
    shared::section_card(ui, colors, Some("Hız ölçü birimi"), |ui| {
        ui.set_width(non_neg(ui.available_width()));
        let prev = settings.speed_unit;
        shared::tab_bar(
            ui,
            colors,
            &mut settings.speed_unit,
            &[
                (SpeedUnit::MetersPerSecond, "m/s (Metre / Saniye)"),
                (SpeedUnit::KilometersPerHour, "km/h (Kilometre / Saat)"),
            ],
        );
        if settings.speed_unit != prev {
            let _ = settings.save();
        }
    });

    // Alert Volume Slider & Test Button
    shared::section_card(ui, colors, Some("Sesli uyarı düzeyi"), |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.horizontal(|ui| {
            let mut vol_pct = (settings.alert_volume * 100.0).round() as u32;
            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 20.0;
                ui.spacing_mut().slider_width = 240.0;
                ui.visuals_mut().slider_trailing_fill = true;
                ui.visuals_mut().selection.bg_fill = colors.accent;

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

            if shared::secondary_button(ui, colors, format!("{} Test sesi çal", icons::BELL))
                .clicked()
            {
                session.sound().set_volume(settings.alert_volume);
                session.sound().play_caution();
            }
        });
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
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.label(
                RichText::new(
                    "Hızlı bağlantı için sık kullanılan seri port ve ağ adreslerini kaydedin",
                )
                .font(theme::font_body())
                .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if shared::primary_button(ui, colors, format!("{} Yeni profil ekle", icons::PLUS))
                .clicked()
            {
                state.profile_form_open = true;
                state.editing_profile_id = None;
                state.form_profile_name = "Yeni Profil".to_string();
                state.form_profile_kind = "udp".to_string();
                state.form_profile_address = "0.0.0.0:14550".to_string();
                state.form_profile_baud = 115_200;
            }
        });
    });

    ui.add_space(4.0);

    // Add / Edit Profile Form inside card_frame
    if state.profile_form_open {
        let form_title = if state.editing_profile_id.is_some() {
            "Profili düzenle"
        } else {
            "Yeni profil oluştur"
        };
        shared::section_card(ui, colors, Some(form_title), |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Profil adı:")
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.form_profile_name)
                            .desired_width(200.0),
                    );
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Bağlantı türü:")
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    let mut current_kind = state.form_profile_kind.as_str();
                    shared::tab_bar(
                        ui,
                        colors,
                        &mut current_kind,
                        &[
                            ("udp", "UDP dinle"),
                            ("udpout", "UDP gönder"),
                            ("tcp", "TCP istemci"),
                            ("serial", "Seri port"),
                        ],
                    );
                    if current_kind != state.form_profile_kind {
                        state.form_profile_kind = current_kind.to_string();
                    }
                });

                ui.horizontal(|ui| {
                    let addr_label = if state.form_profile_kind == "serial" {
                        "Port adı:"
                    } else {
                        "Ağ adresi:"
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
                            RichText::new("Baud hızı:")
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        shared::tab_bar(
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
                    if shared::primary_button(ui, colors, "Kaydet").clicked() {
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

                    if shared::secondary_button(ui, colors, "İptal").clicked() {
                        state.profile_form_open = false;
                    }
                });
            });
        });
    }

    // Profiles List
    if settings.connection_profiles.is_empty() {
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            shared::empty_state(
                ui,
                colors,
                Some(icons::CPU),
                "Kayıtlı profil bulunmuyor. Yeni profil eklemek için yukarıdaki butonu kullanın.",
                None,
                None,
            );
        });
    } else {
        for prof in &settings.connection_profiles {
            let prof_id = prof.id.clone();
            shared::card_frame(colors).show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&prof.name)
                                .font(FontId::new(14.0, theme::semibold()))
                                .color(colors.fg),
                        );
                        let detail = if let Some(b) = prof.baud {
                            format!("{}:{} · {} baud", prof.kind, prof.address, b)
                        } else {
                            format!("{}:{}", prof.kind, prof.address)
                        };
                        ui.label(
                            RichText::new(detail)
                                .font(FontId::new(11.5, theme::mono()))
                                .color(colors.fg_muted),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                        // Delete Button
                        if shared::danger_button(ui, colors, "Sil").clicked() {
                            state.confirm_dialog.open(
                                "delete_profile",
                                format!("'{}' Profili Silinsin mi?", prof.name),
                                "Bu bağlantı profili silinecektir.",
                                false,
                            );
                            state.pending_delete_profile = Some(prof_id.clone());
                        }

                        // Edit Button
                        if shared::secondary_button(ui, colors, "Düzenle").clicked() {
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
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.label(
                RichText::new("MAVLink 2 paket imzalama için gizli anahtarlarınızı yönetin")
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if shared::primary_button(ui, colors, format!("{} Yeni anahtar oluştur", icons::PLUS))
                .clicked()
            {
                state.key_form_open = true;
                state.new_key_name = String::new();
                state.new_key_passphrase = String::new();
                state.key_error = None;
            }
        });
    });

    ui.add_space(4.0);

    // Security Notice Banner
    shared::callout(
        ui,
        colors,
        BadgeTone::Info,
        icons::LOCK,
        "Güvenlik ilkesi: Anahtarlar SHA-256 parmak izi ile listelenir. Gizli anahtar içeriği arayüzde asla gösterilmez ve loglara yazılmaz.",
    );

    // Create Key Form inside section_card
    if state.key_form_open {
        shared::section_card(ui, colors, Some("Yeni imza anahtarı oluştur"), |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Anahtar adı:")
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_key_name)
                            .desired_width(200.0)
                            .hint_text("örnek: uav-pilot-1"),
                    );
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Parola (isteğe bağlı):")
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_key_passphrase)
                            .password(true)
                            .desired_width(200.0)
                            .hint_text("Boş bırakılırsa rastgele üretilir"),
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
                    if shared::primary_button(ui, colors, "Oluştur ve kaydet").clicked() {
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

                    if shared::secondary_button(ui, colors, "İptal").clicked() {
                        state.key_form_open = false;
                    }
                });
            });
        });
    }

    // Keys List
    if state.keys.is_empty() {
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            shared::empty_state(
                ui,
                colors,
                Some(icons::KEY),
                "Kayıtlı imza anahtarı bulunmuyor. Yeni bir anahtar oluşturmak için yukarıdaki butonu kullanın.",
                None,
                None,
            );
        });
    } else {
        for key in &state.keys {
            let key_name = key.name.clone();
            shared::card_frame(colors).show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icons::KEY).size(14.0).color(colors.accent));
                            ui.label(
                                RichText::new(&key.name)
                                    .font(FontId::new(14.0, theme::semibold()))
                                    .color(colors.fg),
                            );
                        });
                        ui.label(
                            RichText::new(format!("Parmak izi: {}", key.fingerprint))
                                .font(FontId::new(11.5, theme::mono()))
                                .color(colors.fg_muted),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if shared::danger_button(ui, colors, "Sil").clicked() {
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
            .font(theme::font_page_title())
            .color(colors.fg),
    );
    ui.label(
        RichText::new("Varsayılan harita katmanı, araç takibi ve çevrimdışı karo önbelleği")
            .font(theme::font_body())
            .color(colors.fg_muted),
    );
    ui.add_space(4.0);

    // Default Layer & Follow Vehicle
    shared::section_card(ui, colors, Some("Varsayılan harita katmanı"), |ui| {
        ui.set_width(non_neg(ui.available_width()));
        let prev = settings.map_default_layer;
        shared::tab_bar(
            ui,
            colors,
            &mut settings.map_default_layer,
            &[
                (MapLayerSetting::Satellite, "Uydu (Esri World Imagery)"),
                (MapLayerSetting::Street, "Sokak (OpenStreetMap)"),
                (MapLayerSetting::Terrain, "Arazi (OpenTopoMap)"),
            ],
        );
        if settings.map_default_layer != prev {
            let _ = settings.save();
        }

        ui.add_space(10.0);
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

    // Map Tile Cache Size & Clear Button
    shared::section_card(ui, colors, Some("Karo önbelleği (Tile cache)"), |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.horizontal(|ui| {
            let size_mb = state.cache_size_bytes as f64 / (1024.0 * 1024.0);
            ui.label(
                RichText::new("Kayıtlı önbellek boyutu:")
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            ui.label(
                RichText::new(format!("{size_mb:.2}"))
                    .font(theme::font_value_small())
                    .color(colors.fg),
            );
            ui.label(
                RichText::new("MB")
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );

            ui.add_space(8.0);
            if shared::secondary_button(ui, colors, "Önbelleği temizle").clicked() {
                let cache_dir = get_map_cache_dir();
                let _ = std::fs::remove_dir_all(&cache_dir);
                let _ = std::fs::create_dir_all(&cache_dir);
                state.refresh_cache_size();
                state.cache_cleared_toast = Some(Instant::now());
            }

            if let Some(at) = state.cache_cleared_toast {
                if at.elapsed().as_secs_f32() < 3.0 {
                    shared::status_badge(ui, colors, BadgeTone::Ok, "Önbellek temizlendi");
                } else {
                    state.cache_cleared_toast = None;
                }
            }
        });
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
    ui.label(
        RichText::new("Video")
            .font(theme::font_page_title())
            .color(colors.fg),
    );
    ui.label(
        RichText::new("Kamera video akışı ayarları ve canlı bağlantı durumu")
            .font(theme::font_body())
            .color(colors.fg_muted),
    );
    ui.add_space(4.0);

    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

            let mut enabled = settings.video_enabled;
            if ui
                .checkbox(
                    &mut enabled,
                    RichText::new("Kamera görüntüsünü göster")
                        .font(theme::font_body_semibold())
                        .color(colors.fg),
                )
                .changed()
            {
                settings.video_enabled = enabled;
                let _ = settings.save();
            }

            ui.label(
                RichText::new("Video adresi")
                    .font(theme::font_body_semibold())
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
                .font(theme::font_meta())
                .color(colors.fg_muted),
            );

            ui.add_space(4.0);
            let status = video_view.status();
            let (status_text, status_tone) = match status {
                VideoStatus::Off => ("Durum: Kapalı".to_string(), BadgeTone::Muted),
                VideoStatus::Waiting => ("Durum: Video bekleniyor…".to_string(), BadgeTone::Warn),
                VideoStatus::Live { fps, width, height } => (
                    format!("Durum: Canlı · {:.0} fps · {}x{}", fps, width, height),
                    BadgeTone::Ok,
                ),
                VideoStatus::Stalled => ("Durum: Video durdu".to_string(), BadgeTone::Warn),
                VideoStatus::Error(err) => {
                    (format!("Durum: Video hatası: {err}"), BadgeTone::Danger)
                }
            };

            ui.horizontal(|ui| {
                shared::status_badge(ui, colors, status_tone, &status_text);
            });
        });
    });
}

// ---------------------------------------------------------------------------
// Tab 5: About
// ---------------------------------------------------------------------------

fn render_about_tab(ui: &mut Ui, colors: &ThemeColors) {
    ui.label(
        RichText::new("Hakkında")
            .font(theme::font_page_title())
            .color(colors.fg),
    );
    ui.label(
        RichText::new("LunarUAV Yer Kontrol İstasyonu sürüm ve lisans bilgileri")
            .font(theme::font_body())
            .color(colors.fg_muted),
    );
    ui.add_space(4.0);

    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("LunarUAV GCS Native")
                        .font(FontId::new(15.0, theme::semibold()))
                        .color(colors.fg),
                );
                ui.label(
                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .font(FontId::new(13.0, theme::mono()))
                        .color(colors.fg_muted),
                );
            });

            ui.label(
                RichText::new("ArduPilot tabanlı insansız hava araçları için modern, güvenli ve hafif yer kontrol istasyonu.")
                    .font(theme::font_body())
                    .color(colors.fg),
            );
        });
    });

    // Bundled Components & Licenses
    shared::section_card(ui, colors, Some("Bileşenler ve lisanslar"), |ui| {
        ui.set_width(non_neg(ui.available_width()));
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
                        .font(theme::font_body())
                        .color(colors.fg),
                );
                ui.label(
                    RichText::new(lic)
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            });
        }
    });

    // Map Attribution
    shared::section_card(ui, colors, Some("Harita kaynakları ve atıflar"), |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.label(
            RichText::new("- OpenStreetMap: (c) OpenStreetMap contributors (ODbL lisansı)")
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
        ui.label(
            RichText::new(
                "- Esri World Imagery: Esri, Maxar, Earthstar Geographics ve CBS Kullanıcı Topluluğu",
            )
            .font(theme::font_meta())
            .color(colors.fg_muted),
        );
        ui.label(
            RichText::new("- OpenTopoMap: (c) OpenTopoMap (CC-BY-SA lisansı)")
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
    });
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
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.label(
                RichText::new("Kullanıcı hesapları, yetkiler ve giriş ayarları")
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if shared::primary_button(ui, colors, format!("{} Kullanıcı ekle", icons::PLUS))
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

    ui.add_space(4.0);

    // Toggle "Kullanıcı girişini zorunlu yap" inside card_frame
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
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
            ui.add_space(4.0);
            shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
        }
    });

    // Form "Kullanıcı ekle" inside section_card
    if state.user_form_open {
        shared::section_card(ui, colors, Some("Yeni kullanıcı ekle"), |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Kullanıcı adı:")
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_user_name).desired_width(180.0),
                    );
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Rol:")
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    egui::ComboBox::from_id_salt("new_user_role_combo")
                        .selected_text(state.new_user_role.label())
                        .show_ui(ui, |ui| {
                            for &r in &[Role::Admin, Role::Moderator, Role::Viewer] {
                                ui.selectable_value(&mut state.new_user_role, r, r.label());
                            }
                        });
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Şifre:")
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
                        RichText::new("Şifre (tekrar):")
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
                    if shared::primary_button(ui, colors, "Kaydet").clicked() {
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

                    if shared::secondary_button(ui, colors, "İptal").clicked() {
                        state.user_form_open = false;
                        state.new_user_name.clear();
                        state.new_user_password.clear();
                        state.new_user_password2.clear();
                    }
                });
            });
        });
    }

    // Show action error if any
    if let Some(err) = &state.user_action_error {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    // Users Table
    let users = user_store.users().to_vec();
    if users.is_empty() {
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            shared::empty_state(
                ui,
                colors,
                Some(icons::USER),
                "Kayıtlı kullanıcı bulunmuyor.",
                None,
                None,
            );
        });
    } else {
        for user in users {
            shared::card_frame(colors).show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&user.username)
                                .font(FontId::new(14.0, theme::semibold()))
                                .color(colors.fg),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Oluşturulma tarihi: {}",
                                format_epoch_date(user.created_at)
                            ))
                            .font(FontId::new(11.5, theme::mono()))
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
                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                        // Sil button
                        if shared::danger_button(ui, colors, "Sil").clicked() {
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

                // Inline two password fields for resetting password
                if state.resetting_password_user.as_deref() == Some(&user.username) {
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                        ui.label(
                            RichText::new("Yeni şifre:")
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.reset_password_pw1)
                                .password(true)
                                .desired_width(120.0),
                        );
                        ui.label(
                            RichText::new("Tekrar:")
                                .font(theme::font_body())
                                .color(colors.fg_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.reset_password_pw2)
                                .password(true)
                                .desired_width(120.0),
                        );

                        if shared::primary_button(ui, colors, "Şifreyi güncelle").clicked() {
                            if state.reset_password_pw1 != state.reset_password_pw2 {
                                state.user_action_error = Some("Şifreler aynı değil".to_string());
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
            .font(theme::font_page_title())
            .color(colors.fg),
    );
    ui.label(
        RichText::new("Hesabınızın yeni şifresini belirleyin")
            .font(theme::font_body())
            .color(colors.fg_muted),
    );
    ui.add_space(4.0);

    let current_username = session
        .current_user()
        .map(|u| u.username)
        .or_else(|| session.actor().map(|(u, _)| u.to_string()))
        .unwrap_or_else(|| "Kullanıcı".to_string());

    shared::card_frame(colors).show(ui, |ui| {
        ui.set_max_width(380.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(format!("Kullanıcı: {current_username}"))
                    .font(FontId::new(14.0, theme::semibold()))
                    .color(colors.fg),
            );
            ui.add_space(12.0);

            ui.label(
                RichText::new("Yeni şifre")
                    .font(theme::font_meta())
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
                    .font(theme::font_meta())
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
                shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
            }

            if let Some(succ) = &state.change_password_success {
                ui.add_space(8.0);
                shared::callout(ui, colors, BadgeTone::Ok, icons::CHECK, succ);
            }

            ui.add_space(14.0);
            if shared::primary_button(ui, colors, "Şifreyi güncelle").clicked() {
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
