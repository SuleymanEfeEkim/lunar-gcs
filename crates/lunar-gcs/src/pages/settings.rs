//! Ayarlar (Settings) page: Genel, Bağlantı Profilleri, İmza Anahtarları, Harita, Hakkında.
//!
//! All settings are persisted to ~/.lunaruav/settings.json.
//! Keys are stored securely in ~/.lunaruav/keys with fingerprints displayed, never revealing secrets.

use std::path::{Path, PathBuf};
use std::time::Instant;

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui, vec2};
use lunar_app::keys::{KeyInfo, create_signing_key, delete_signing_key, list_signing_keys};
use lunar_app::session::Session;
use lunar_app::settings::{
    AltUnit, AppSettings, ConnectionProfile, MapLayerSetting, SpeedUnit, ThemeSetting,
};

use crate::icons;
use crate::theme::ThemeColors;
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::shared::non_neg;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Profiles,
    Keys,
    Map,
    About,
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
    colors: &ThemeColors,
) {
    if !state.initialized {
        state.refresh_keys();
        state.refresh_cache_size();
        state.initialized = true;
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

                    let tabs = [
                        (SettingsTab::General, "Genel", icons::SLIDERS),
                        (SettingsTab::Profiles, "Bağlantı profilleri", icons::CPU),
                        (SettingsTab::Keys, "İmza anahtarları", icons::KEY),
                        (SettingsTab::Map, "Harita", icons::MAP_PIN),
                        (SettingsTab::About, "Hakkında", icons::INFO),
                    ];

                    for (tab, label, icon) in tabs {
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
        let right_width = ui.available_width();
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
                        ui.set_width(non_neg(right_width - 32.0));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 16.0);

                            match state.active_tab {
                                SettingsTab::General => {
                                    render_general_tab(ui, settings, session, colors);
                                }
                                SettingsTab::Profiles => {
                                    render_profiles_tab(ui, state, settings, colors);
                                }
                                SettingsTab::Keys => {
                                    render_keys_tab(ui, state, colors);
                                }
                                SettingsTab::Map => {
                                    render_map_tab(ui, state, settings, colors);
                                }
                                SettingsTab::About => {
                                    render_about_tab(ui, colors);
                                }
                            }
                        });
                    });
            });
    });

    // Handle Confirm Dialogs for deleting profile or key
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
        if ui
            .selectable_label(settings.theme == ThemeSetting::Dark, "Koyu tema (önerilen)")
            .clicked()
        {
            settings.theme = ThemeSetting::Dark;
            let _ = settings.save();
        }
        if ui
            .selectable_label(settings.theme == ThemeSetting::Light, "Açık tema")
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
        if ui
            .selectable_label(settings.alt_unit == AltUnit::Meters, "Metre (m)")
            .clicked()
        {
            settings.alt_unit = AltUnit::Meters;
            let _ = settings.save();
        }
        if ui
            .selectable_label(settings.alt_unit == AltUnit::Feet, "Feet (ft)")
            .clicked()
        {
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
        if ui
            .selectable_label(
                settings.speed_unit == SpeedUnit::MetersPerSecond,
                "m/s (Metre / Saniye)",
            )
            .clicked()
        {
            settings.speed_unit = SpeedUnit::MetersPerSecond;
            let _ = settings.save();
        }
        if ui
            .selectable_label(
                settings.speed_unit == SpeedUnit::KilometersPerHour,
                "km/h (Kilometre / Saat)",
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
        if ui
            .add(
                egui::Slider::new(&mut vol_pct, 0..=100)
                    .text("%")
                    .step_by(5.0),
            )
            .changed()
        {
            settings.alert_volume = vol_pct as f32 / 100.0;
            session.sound().set_volume(settings.alert_volume);
            let _ = settings.save();
        }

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
        if ui
            .selectable_label(
                settings.map_default_layer == MapLayerSetting::Satellite,
                "Uydu (Esri World Imagery)",
            )
            .clicked()
        {
            settings.map_default_layer = MapLayerSetting::Satellite;
            let _ = settings.save();
        }
        if ui
            .selectable_label(
                settings.map_default_layer == MapLayerSetting::Street,
                "Sokak (OpenStreetMap)",
            )
            .clicked()
        {
            settings.map_default_layer = MapLayerSetting::Street;
            let _ = settings.save();
        }
        if ui
            .selectable_label(
                settings.map_default_layer == MapLayerSetting::Terrain,
                "Arazi (OpenTopoMap)",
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
