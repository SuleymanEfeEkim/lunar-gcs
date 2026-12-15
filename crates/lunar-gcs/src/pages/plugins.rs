//! Eklentiler (Plugins) page: list from lunar_plugin_host, state badges,
//! manifests, permissions, dependency tree, and enable/disable with confirmation.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Color32, CornerRadius, FontId, Frame, Margin, RichText, Stroke, Ui, vec2};
use lunar_app::plugins::{PluginDetail, PluginManager, PluginState};
use lunar_app::session::Session;

use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::remote_access::{RemoteAccess, can_toggle};
use crate::widgets::shared::{self, BadgeTone, non_neg};

#[derive(Default)]
pub struct PluginsPageState {
    pub plugins: Vec<PluginDetail>,
    pub selected_plugin_id: Option<String>,
    pub search: String,
    pub confirm_dialog: ConfirmDialogState,
    pub pending_toggle: Option<(String, bool)>,
    pub initialized: bool,
    pub states: HashMap<String, PluginState>,
    pub last_states_refresh: Option<Instant>,
    pub action_errors: HashMap<String, String>,
    pub expanded_logs: HashSet<String>,
}

impl PluginsPageState {
    pub fn reload(&mut self, manager: &PluginManager) {
        self.plugins = manager.list();
        self.states = manager.states();
        self.last_states_refresh = Some(Instant::now());
        if self.selected_plugin_id.is_none() {
            self.selected_plugin_id = self.plugins.first().map(|p| p.id.clone());
        }
    }
}

struct PluginStateInfo {
    badge_text: &'static str,
    #[allow(dead_code)]
    badge_fg: Color32,
    #[allow(dead_code)]
    badge_bg: Color32,
    detail_text: Option<String>,
    can_start: bool,
    can_stop: bool,
}

fn resolve_plugin_state_info(
    state_opt: Option<&PluginState>,
    is_enabled: bool,
    colors: &ThemeColors,
) -> PluginStateInfo {
    match state_opt {
        Some(PluginState::Running) => PluginStateInfo {
            badge_text: "Çalışıyor",
            badge_fg: colors.ok,
            badge_bg: colors.ok_bg,
            detail_text: None,
            can_start: false,
            can_stop: true,
        },
        Some(PluginState::Starting) => PluginStateInfo {
            badge_text: "Başlatılıyor",
            badge_fg: colors.warn,
            badge_bg: colors.warn_bg,
            detail_text: None,
            can_start: false,
            can_stop: true,
        },
        Some(PluginState::Waiting(deps)) => PluginStateInfo {
            badge_text: "Bekliyor",
            badge_fg: colors.warn,
            badge_bg: colors.warn_bg,
            detail_text: if deps.is_empty() {
                None
            } else {
                Some(format!("Bağımlılıklar: {}", deps.join(", ")))
            },
            can_start: false,
            can_stop: true,
        },
        Some(PluginState::Ready) => PluginStateInfo {
            badge_text: "Hazır",
            badge_fg: colors.fg_muted,
            badge_bg: colors.surface2,
            detail_text: None,
            can_start: true,
            can_stop: false,
        },
        Some(PluginState::Crashed(reason)) => PluginStateInfo {
            badge_text: "Çöktü",
            badge_fg: colors.danger,
            badge_bg: colors.danger_bg,
            detail_text: Some(reason.clone()),
            can_start: true,
            can_stop: false,
        },
        Some(PluginState::Error(err)) => PluginStateInfo {
            badge_text: "Hata",
            badge_fg: colors.danger,
            badge_bg: colors.danger_bg,
            detail_text: Some(err.clone()),
            can_start: true,
            can_stop: false,
        },
        Some(PluginState::Disabled) => PluginStateInfo {
            badge_text: "Kapalı",
            badge_fg: colors.fg_muted,
            badge_bg: colors.surface2,
            detail_text: None,
            can_start: false,
            can_stop: false,
        },
        Some(PluginState::MissingDeps(deps)) => PluginStateInfo {
            badge_text: "Eksik bağımlılık",
            badge_fg: colors.fg_muted,
            badge_bg: colors.surface2,
            detail_text: Some(format!("Eksik: {}", deps.join(", "))),
            can_start: false,
            can_stop: false,
        },
        None => {
            if is_enabled {
                PluginStateInfo {
                    badge_text: "Hazır",
                    badge_fg: colors.fg_muted,
                    badge_bg: colors.surface2,
                    detail_text: None,
                    can_start: true,
                    can_stop: false,
                }
            } else {
                PluginStateInfo {
                    badge_text: "Kapalı",
                    badge_fg: colors.fg_muted,
                    badge_bg: colors.surface2,
                    detail_text: None,
                    can_start: false,
                    can_stop: false,
                }
            }
        }
    }
}

fn render_plugin_log_section(
    ui: &mut Ui,
    manager: &PluginManager,
    plugin_id: &str,
    colors: &ThemeColors,
) {
    let tail = manager.stderr_tail(plugin_id);
    let tail_200 = if tail.len() > 200 {
        tail[tail.len() - 200..].to_vec()
    } else {
        tail
    };
    let log_text = tail_200.join("\n");

    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Günlük (son 200 satır)")
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if shared::secondary_button(ui, colors, format!("{} Kopyala", icons::COPY))
                            .clicked()
                        {
                            ui.ctx().copy_text(log_text.clone());
                        }
                    });
                });

                egui::ScrollArea::vertical()
                    .id_salt(format!("plugin_log_scroll_{plugin_id}"))
                    .max_height(200.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        if log_text.trim().is_empty() {
                            ui.label(
                                RichText::new("Bu eklenti henüz bir şey yazmadı")
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            );
                        } else {
                            ui.label(
                                RichText::new(&log_text)
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );
                        }
                    });
            });
        });
}

fn render_remote_access_card(
    ui: &mut Ui,
    remote: &mut RemoteAccess,
    session: &Arc<Session>,
    user_store: &Arc<std::sync::Mutex<lunar_app::UserStore>>,
    colors: &ThemeColors,
) {
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

            let is_admin = can_toggle(session.actor().as_ref());
            let is_starting = remote.is_starting();
            let is_running = remote.is_running();

            // Row 1: Title + badges on left, Action toggle button on right
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new("Uzaktan erişim")
                        .font(FontId::new(14.0, theme::semibold()))
                        .color(colors.fg),
                );
                // Badge: "Yerleşik"
                shared::status_badge(ui, colors, BadgeTone::Muted, "Yerleşik");
                // Status badge: "Açık" (green), "Kapalı" (muted), or "Başlatılıyor…" (warn)
                let (status_text, status_tone) = if is_starting {
                    ("Başlatılıyor…", BadgeTone::Warn)
                } else if is_running {
                    ("Açık", BadgeTone::Ok)
                } else {
                    ("Kapalı", BadgeTone::Muted)
                };
                shared::status_badge(ui, colors, status_tone, status_text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let enabled = is_admin && !is_starting;
                    let resp = if !enabled {
                        let btn_label = if is_starting {
                            "Başlatılıyor…"
                        } else if is_running {
                            "Kapat"
                        } else {
                            "Aç"
                        };
                        let disabled_btn = egui::Button::new(
                            RichText::new(btn_label)
                                .font(theme::font_body())
                                .color(colors.fg_muted.gamma_multiply(0.55)),
                        )
                        .fill(colors.surface2.gamma_multiply(0.60))
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(64.0, 32.0));
                        ui.add_enabled(false, disabled_btn)
                    } else if is_running {
                        shared::danger_button(ui, colors, "Kapat")
                    } else {
                        shared::primary_button(ui, colors, "Aç")
                    };

                    if !is_admin {
                        resp.clone().on_hover_text("Yalnız Yönetici");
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

            // Description
            ui.label(
                RichText::new(
                    "Hotspot ve aynı yerel ağdaki cihazlar kullanıcı adı ve şifreyle bağlanır.",
                )
                .font(theme::font_body())
                .color(colors.fg_muted),
            );

            // If running: addresses + clients
            if is_running {
                ui.add_space(2.0);
                let addrs = remote.addresses();
                if !addrs.is_empty() {
                    for addr in addrs {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{}:", addr.label))
                                    .font(FontId::new(11.5, theme::semibold()))
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&addr.url)
                                        .font(FontId::new(11.5, theme::mono()))
                                        .color(colors.fg),
                                )
                                .selectable(true),
                            );
                        });
                    }
                }

                ui.add_space(2.0);
                let clients = remote.clients();
                ui.label(
                    RichText::new(format!("Bağlı kullanıcılar ({}/8)", clients.len()))
                        .font(FontId::new(11.5, theme::semibold()))
                        .color(colors.fg),
                );

                if clients.is_empty() {
                    ui.label(
                        RichText::new("Bağlı kullanıcı yok")
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                } else {
                    for client in &clients {
                        let role_label = client.role.label();
                        let peer_ip = client.peer.ip().to_string();
                        let secs = std::time::SystemTime::now()
                            .duration_since(client.connected_at)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        let time_str = if secs < 60 {
                            format!("{secs} sn'dir bağlı")
                        } else if secs < 3600 {
                            format!("{} dk'dır bağlı", secs / 60)
                        } else {
                            format!("{} sa {} dk'dır bağlı", secs / 3600, (secs / 60) % 60)
                        };

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&client.username)
                                    .font(FontId::new(11.5, theme::semibold()))
                                    .color(colors.fg),
                            );
                            ui.label(
                                RichText::new(format!("({role_label})"))
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                            ui.label(
                                RichText::new(peer_ip)
                                    .font(FontId::new(11.5, theme::mono()))
                                    .color(colors.fg_muted),
                            );
                            ui.label(
                                RichText::new(time_str)
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                        });
                    }
                }
            }

            // If off: explain the missing admin account first, then last_error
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
                    "Önce Ayarlar > Kullanıcılar'dan bir Yönetici hesabı oluşturun. \
                     Uzaktan erişim açılınca bu hesapla giriş yapılır.",
                );
            } else if !is_running
                && !is_starting
                && let Some(err) = remote.last_error()
            {
                shared::callout(ui, colors, BadgeTone::Warn, icons::WARNING, err);
            }

            // Small muted note
            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    "Açılınca kullanıcı girişi zorunlu olur. Windows güvenlik duvarı izin sorabilir.",
                )
                .size(10.0)
                .color(colors.fg_muted),
            );
        });
    });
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

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // Header
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Eklentiler")
                        .font(theme::font_page_title())
                        .color(colors.fg),
                );
                ui.label(
                    RichText::new("Uzantı ve eklenti paketlerini yönetin, izinleri ve bağımlılıkları inceleyin")
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 0.0);

                // Search Box (surface2 rounded)
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(8))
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
                                    .desired_width(180.0)
                                    .hint_text(
                                        RichText::new("Eklenti ara...")
                                            .font(theme::font_body())
                                            .color(colors.fg_muted),
                                    )
                                    .vertical_align(egui::Align::Center),
                            );
                        });
                    });

                let active_count = state
                    .plugins
                    .iter()
                    .filter(|p| {
                        let s = state.states.get(&p.id).unwrap_or(&p.state);
                        matches!(s, PluginState::Running)
                    })
                    .count();
                let total_count = state.plugins.len();
                ui.label(
                    RichText::new(format!("{active_count} / {total_count} aktif"))
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );
            });
        });

        ui.add_space(2.0);

        // Content split: left column list, right column detail panel
        let avail_h = ui.available_height();
        let avail_w = ui.available_width();
        let list_width = (avail_w * 0.45).clamp(360.0, 460.0);

        ui.horizontal(|ui| {
            ui.set_height(avail_h);
            ui.spacing_mut().item_spacing = vec2(12.0, 0.0);

            // Left Pane: Plugin Cards List
            ui.allocate_ui_with_layout(
                vec2(list_width, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(list_width);
                    ui.set_height(avail_h);

                    egui::ScrollArea::vertical()
                        .id_salt("plugins_list_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                            // Built-in remote access card (always at the top of plugin list)
                            render_remote_access_card(ui, remote, session, user_store, colors);

                            let q = state.search.trim().to_lowercase();
                            let filtered_plugins: Vec<PluginDetail> = state
                                .plugins
                                .iter()
                                .filter(|p| {
                                    if q.is_empty() {
                                        true
                                    } else {
                                        p.name.to_lowercase().contains(&q)
                                            || p.id.to_lowercase().contains(&q)
                                            || p.description.to_lowercase().contains(&q)
                                    }
                                })
                                .cloned()
                                .collect();

                            if filtered_plugins.is_empty() {
                                let empty_msg = if state.plugins.is_empty() {
                                    "Yüklü eklenti bulunmuyor."
                                } else {
                                    "Aramayla eşleşen eklenti bulunamadı."
                                };
                                shared::card_frame(colors).show(ui, |ui| {
                                    ui.set_width(non_neg(ui.available_width()));
                                    shared::empty_state(
                                        ui,
                                        colors,
                                        Some(icons::PLUGINS),
                                        empty_msg,
                                        None,
                                        None,
                                    );
                                });
                            } else {
                                for plugin in filtered_plugins {
                                    let is_selected = state.selected_plugin_id == Some(plugin.id.clone());
                                    let card_frame = if is_selected {
                                        shared::card_frame(colors)
                                            .fill(colors.surface_hover)
                                            .stroke(Stroke::new(1.5_f32, colors.accent))
                                    } else {
                                        shared::card_frame(colors)
                                    };

                                    let frame_resp = card_frame.show(ui, |ui| {
                                        ui.set_width(non_neg(ui.available_width()));
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

                                            let current_state = state.states.get(&plugin.id).unwrap_or(&plugin.state);
                                            let state_info = resolve_plugin_state_info(
                                                Some(current_state),
                                                plugin.enabled,
                                                colors,
                                            );

                                            // Row 1: Title + version on one line, state badge right-aligned
                                            ui.horizontal(|ui| {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        let tone = match state_info.badge_text {
                                                            "Çalışıyor" => BadgeTone::Ok,
                                                            "Başlatılıyor" | "Bekliyor" => BadgeTone::Warn,
                                                            "Çöktü" | "Hata" => BadgeTone::Danger,
                                                            _ => BadgeTone::Muted,
                                                        };
                                                        shared::status_badge(ui, colors, tone, state_info.badge_text);

                                                        // Left side: Name (14 semibold) and Version (mono meta)
                                                        ui.with_layout(
                                                            egui::Layout::left_to_right(egui::Align::Center),
                                                            |ui| {
                                                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(&plugin.name)
                                                                            .font(FontId::new(14.0, theme::semibold()))
                                                                            .color(if is_selected {
                                                                                colors.accent
                                                                            } else {
                                                                                colors.fg
                                                                            }),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                                ui.label(
                                                                    RichText::new(format!("v{}", plugin.version))
                                                                        .font(FontId::new(11.5, theme::mono()))
                                                                        .color(colors.fg_muted),
                                                                );
                                                            },
                                                        );
                                                    },
                                                );
                                            });

                                            // Row 2: Description below
                                            ui.label(
                                                RichText::new(&plugin.description)
                                                    .font(theme::font_meta())
                                                    .color(colors.fg_muted),
                                            );

                                            // Capability chips as status_badge pills
                                            if !plugin.capabilities.is_empty() {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                                    for cap in &plugin.capabilities {
                                                        shared::status_badge(ui, colors, BadgeTone::Muted, cap);
                                                    }
                                                });
                                            }

                                            // Reason line for Error/Crashed/Waiting/MissingDeps under description
                                            if let Some(detail) = &state_info.detail_text {
                                                let text_col = if state_info.badge_text == "Hata" || state_info.badge_text == "Çöktü" {
                                                    colors.danger
                                                } else {
                                                    colors.fg_muted
                                                };
                                                ui.label(
                                                    RichText::new(detail)
                                                        .font(theme::font_meta())
                                                        .color(text_col),
                                                );
                                            }

                                            // Row 3: Actions via shared secondary / danger buttons
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                                                let start_clicked = if state_info.can_start {
                                                    shared::secondary_button(ui, colors, "Başlat").clicked()
                                                } else {
                                                    let disabled_btn = egui::Button::new(
                                                        RichText::new("Başlat")
                                                            .font(theme::font_body())
                                                            .color(colors.fg_muted.gamma_multiply(0.55)),
                                                    )
                                                    .fill(colors.surface2.gamma_multiply(0.60))
                                                    .stroke(Stroke::NONE)
                                                    .corner_radius(CornerRadius::same(6))
                                                    .min_size(vec2(0.0, 32.0));
                                                    ui.add_enabled(false, disabled_btn).clicked()
                                                };

                                                if start_clicked {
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

                                                let stop_clicked = if state_info.can_stop {
                                                    shared::danger_button(ui, colors, "Durdur").clicked()
                                                } else {
                                                    let disabled_btn = egui::Button::new(
                                                        RichText::new("Durdur")
                                                            .font(theme::font_body())
                                                            .color(colors.fg_muted.gamma_multiply(0.55)),
                                                    )
                                                    .fill(colors.surface2.gamma_multiply(0.60))
                                                    .stroke(Stroke::NONE)
                                                    .corner_radius(CornerRadius::same(6))
                                                    .min_size(vec2(0.0, 32.0));
                                                    ui.add_enabled(false, disabled_btn).clicked()
                                                };

                                                if stop_clicked {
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

                                                let is_log_open = state.expanded_logs.contains(&plugin.id);
                                                let log_arrow = if is_log_open {
                                                    icons::CARET_DOWN
                                                } else {
                                                    icons::CARET_RIGHT
                                                };
                                                if shared::secondary_button(
                                                    ui,
                                                    colors,
                                                    format!("{log_arrow} Günlük"),
                                                )
                                                .clicked()
                                                {
                                                    if is_log_open {
                                                        state.expanded_logs.remove(&plugin.id);
                                                    } else {
                                                        state.expanded_logs.insert(plugin.id.clone());
                                                    }
                                                }
                                            });

                                            // Inline error from call
                                            if let Some(err_msg) = state.action_errors.get(&plugin.id) {
                                                shared::callout(
                                                    ui,
                                                    colors,
                                                    BadgeTone::Danger,
                                                    icons::WARNING,
                                                    err_msg,
                                                );
                                            }

                                            // Collapsible "Günlük" section
                                            if state.expanded_logs.contains(&plugin.id) {
                                                render_plugin_log_section(ui, manager, &plugin.id, colors);
                                            }
                                        });
                                    });

                                    let card_resp = ui.interact(
                                        frame_resp.response.rect,
                                        egui::Id::new("plugin_card_select").with(&plugin.id),
                                        egui::Sense::click(),
                                    );
                                    if card_resp.clicked() {
                                        state.selected_plugin_id = Some(plugin.id.clone());
                                    }
                                }
                            }
                        });
                },
            );

            // Right Pane: Selected Plugin Details Panel inside card_frame
            let right_width = ui.available_width();
            ui.allocate_ui_with_layout(
                vec2(right_width, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right_width);
                    ui.set_height(avail_h);

                    shared::card_frame(colors).show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.set_height(non_neg(ui.available_height()));

                        if let Some(sel_id) = &state.selected_plugin_id {
                            if let Some(plugin) = state.plugins.iter().find(|p| &p.id == sel_id) {
                                render_plugin_details(
                                    ui,
                                    plugin,
                                    &state.plugins,
                                    state.states.get(&plugin.id).or(Some(&plugin.state)),
                                    manager,
                                    colors,
                                );
                            } else {
                                shared::empty_state(
                                    ui,
                                    colors,
                                    Some(icons::PLUGINS),
                                    "Eklenti seçilmedi",
                                    None,
                                    None,
                                );
                            }
                        } else {
                            shared::empty_state(
                                ui,
                                colors,
                                Some(icons::PLUGINS),
                                "Ayrıntıları görüntülemek için soldan bir eklenti seçin.",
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

fn render_plugin_details(
    ui: &mut Ui,
    plugin: &PluginDetail,
    all_plugins: &[PluginDetail],
    plugin_state: Option<&PluginState>,
    manager: &PluginManager,
    colors: &ThemeColors,
) {
    egui::ScrollArea::vertical()
        .id_salt("plugin_details_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                // Title & Version
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&plugin.name)
                            .font(FontId::new(16.0, theme::semibold()))
                            .color(colors.fg),
                    );
                    ui.label(
                        RichText::new(format!("v{}", plugin.version))
                            .font(FontId::new(13.0, theme::mono()))
                            .color(colors.fg_muted),
                    );
                });

                ui.label(
                    RichText::new(format!("ID: {}", plugin.id))
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );

                let state_info = resolve_plugin_state_info(plugin_state, plugin.enabled, colors);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Durum: ").size(12.0).color(colors.fg_muted));
                    let tone = match state_info.badge_text {
                        "Çalışıyor" => BadgeTone::Ok,
                        "Başlatılıyor" | "Bekliyor" => BadgeTone::Warn,
                        "Çöktü" | "Hata" => BadgeTone::Danger,
                        _ => BadgeTone::Muted,
                    };
                    shared::status_badge(ui, colors, tone, state_info.badge_text);
                    if let Some(detail) = &state_info.detail_text {
                        let text_col = if state_info.badge_text == "Hata"
                            || state_info.badge_text == "Çöktü"
                        {
                            colors.danger
                        } else {
                            colors.fg_muted
                        };
                        ui.label(RichText::new(detail).size(12.0).color(text_col));
                    }
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Etkinleştirme: ")
                            .size(12.0)
                            .color(colors.fg_muted),
                    );
                    let (en_text, en_col) = if plugin.enabled {
                        ("Açık", colors.ok)
                    } else {
                        ("Kapalı", colors.fg_muted)
                    };
                    ui.label(RichText::new(en_text).size(12.0).strong().color(en_col));
                });

                ui.separator();

                // Description
                ui.label(
                    RichText::new("Açıklama")
                        .size(12.0)
                        .strong()
                        .color(colors.fg_muted),
                );
                ui.label(
                    RichText::new(&plugin.description)
                        .size(13.0)
                        .color(colors.fg),
                );

                ui.add_space(6.0);

                // Authors & License
                if !plugin.authors.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Geliştirici: ")
                                .size(11.0)
                                .color(colors.fg_muted),
                        );
                        ui.label(
                            RichText::new(plugin.authors.join(", "))
                                .size(11.0)
                                .color(colors.fg),
                        );
                    });
                }

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Konum: ").size(11.0).color(colors.fg_muted));
                    ui.label(RichText::new(&plugin.path).size(11.0).color(colors.fg));
                });

                ui.separator();

                // Permissions
                ui.label(
                    RichText::new("İzinler")
                        .size(12.0)
                        .strong()
                        .color(colors.fg_muted),
                );
                if plugin.permissions.is_empty() {
                    ui.label(
                        RichText::new("Özel bir izin talep edilmedi.")
                            .size(12.0)
                            .color(colors.fg_muted),
                    );
                } else {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                        for perm in &plugin.permissions {
                            let desc = match perm.as_str() {
                                "telemetry_read" => "Telemetriyi okuyabilir",
                                "param_read" => "Parametreleri okuyabilir",
                                "vehicle_command" => {
                                    "Araca komut göndermek ister (şu an her zaman reddedilir)"
                                }
                                "param_write" => {
                                    "Parametre yazmak ister (şu an her zaman reddedilir)"
                                }
                                other => other,
                            };
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                let perm_tone = match perm.as_str() {
                                    "vehicle_command" | "param_write" => BadgeTone::Warn,
                                    _ => BadgeTone::Muted,
                                };
                                shared::status_badge(ui, colors, perm_tone, perm);
                                ui.label(
                                    RichText::new(desc)
                                        .font(theme::font_body())
                                        .color(colors.fg),
                                );
                            });
                        }
                    });
                }

                ui.separator();

                // Capabilities
                ui.label(
                    RichText::new("Yetenekler")
                        .font(FontId::new(12.0, theme::semibold()))
                        .color(colors.fg_muted),
                );
                if plugin.capabilities.is_empty() {
                    ui.label(
                        RichText::new("Tanımlanmış yetenek yok.")
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for cap in &plugin.capabilities {
                            shared::status_badge(ui, colors, BadgeTone::Muted, cap);
                        }
                    });
                }

                ui.separator();

                // Dependency Tree
                ui.label(
                    RichText::new("Bağımlılık ağacı")
                        .size(12.0)
                        .strong()
                        .color(colors.fg_muted),
                );

                ui.label(
                    RichText::new("Bu eklentinin ihtiyaç duyduğu bağımlılıklar:")
                        .size(11.0)
                        .color(colors.fg_muted),
                );
                if plugin.dependencies.is_empty() {
                    ui.label(
                        RichText::new("— Bağımlılık yok")
                            .size(12.0)
                            .color(colors.fg_muted),
                    );
                } else {
                    for dep in &plugin.dependencies {
                        ui.label(
                            RichText::new(format!("- {dep}"))
                                .size(12.0)
                                .color(colors.fg),
                        );
                    }
                }

                ui.add_space(4.0);
                ui.label(
                    RichText::new("Bu eklentiye bağımlı olan diğer eklentiler:")
                        .size(11.0)
                        .color(colors.fg_muted),
                );
                if plugin.dependents.is_empty() {
                    ui.label(
                        RichText::new("— Bağımlı eklenti yok")
                            .size(12.0)
                            .color(colors.fg_muted),
                    );
                } else {
                    for dep in &plugin.dependents {
                        let is_active = all_plugins
                            .iter()
                            .find(|p| &p.id == dep)
                            .map(|p| p.enabled)
                            .unwrap_or(false);
                        let tag = if is_active {
                            " (çalışıyor)"
                        } else {
                            " (kapalı)"
                        };
                        let col = if is_active {
                            colors.warn
                        } else {
                            colors.fg_muted
                        };
                        ui.label(RichText::new(format!("- {dep}{tag}")).size(12.0).color(col));
                    }
                }

                ui.separator();
                ui.label(
                    RichText::new("Günlük")
                        .size(12.0)
                        .strong()
                        .color(colors.fg_muted),
                );
                render_plugin_log_section(ui, manager, &plugin.id, colors);
            });
        });
}
