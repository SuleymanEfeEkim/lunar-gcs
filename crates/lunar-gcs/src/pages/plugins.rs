//! Eklentiler (Plugins) page: list from lunar_plugin_host, state badges,
//! manifests, permissions, dependency tree, and enable/disable with confirmation.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui, vec2};
use lunar_app::plugins::{PluginDetail, PluginManager, PluginState};
use lunar_app::session::Session;

use crate::icons;
use crate::theme::ThemeColors;
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::remote_access::{RemoteAccess, can_toggle};
use crate::widgets::shared::non_neg;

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
    badge_fg: Color32,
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
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 4.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Günlük (son 200 satır)")
                            .size(11.0)
                            .color(colors.fg_muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let copy_btn = egui::Button::new(
                            RichText::new(format!("{} Kopyala", icons::COPY))
                                .size(11.0)
                                .color(colors.info),
                        )
                        .fill(colors.surface)
                        .stroke(Stroke::new(1.0_f32, colors.border));

                        if ui.add(copy_btn).clicked() {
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
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            );
                        } else {
                            ui.label(RichText::new(&log_text).size(12.0).color(colors.fg));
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
    let frame = Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10));

    frame.show(ui, |ui| {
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
                        .size(13.0)
                        .strong()
                        .color(colors.fg),
                );
                // Badge: "Yerleşik"
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.label(RichText::new("Yerleşik").size(10.0).color(colors.info));
                    });
                // Status badge: "Açık" (green), "Kapalı" (muted), or "Başlatılıyor…" (warn)
                let (status_text, status_fg, status_bg) = if is_starting {
                    ("Başlatılıyor…", colors.warn, colors.warn_bg)
                } else if is_running {
                    ("Açık", colors.ok, colors.ok_bg)
                } else {
                    ("Kapalı", colors.fg_muted, colors.surface2)
                };
                Frame::NONE
                    .fill(status_bg)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(status_text)
                                .size(10.0)
                                .strong()
                                .color(status_fg),
                        );
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (btn_label, btn_col) = if is_starting {
                        ("Başlatılıyor…", colors.warn)
                    } else if is_running {
                        ("Kapat", colors.danger)
                    } else {
                        ("Aç", colors.ok)
                    };

                    let btn = egui::Button::new(
                        RichText::new(btn_label)
                            .size(11.0)
                            .strong()
                            .color(btn_col),
                    )
                    .min_size(vec2(64.0, 24.0))
                    .fill(colors.surface)
                    .stroke(Stroke::new(1.0_f32, colors.border));

                    let enabled = is_admin && !is_starting;
                    let resp = ui.add_enabled(enabled, btn);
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
                .size(12.0)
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
                                    .size(11.0)
                                    .strong()
                                    .color(colors.fg),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&addr.url).size(11.0).color(colors.info),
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
                        .size(11.0)
                        .strong()
                        .color(colors.fg),
                );

                if clients.is_empty() {
                    ui.label(
                        RichText::new("Bağlı kullanıcı yok")
                            .size(11.0)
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
                                    .size(11.0)
                                    .strong()
                                    .color(colors.fg),
                            );
                            ui.label(
                                RichText::new(format!("({role_label})"))
                                    .size(11.0)
                                    .color(colors.info),
                            );
                            ui.label(
                                RichText::new(peer_ip)
                                    .size(11.0)
                                    .color(colors.fg_muted),
                            );
                            ui.label(
                                RichText::new(time_str)
                                    .size(11.0)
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
                ui.label(
                    RichText::new(
                        "Önce Ayarlar > Kullanıcılar'dan bir Yönetici hesabı oluşturun. \
                         Uzaktan erişim açılınca bu hesapla giriş yapılır.",
                    )
                    .size(11.0)
                    .color(colors.warn),
                );
            } else if !is_running
                && !is_starting
                && let Some(err) = remote.last_error()
            {
                ui.label(RichText::new(err).size(11.0).color(colors.warn));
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
                ui.label(RichText::new("Eklentiler").size(20.0).strong().color(colors.fg));
                ui.label(
                    RichText::new("Uzantı ve eklenti paketlerini yönetin, izinleri ve bağımlılıkları inceleyin")
                        .size(12.0)
                        .color(colors.fg_muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let active_count = state.plugins.iter().filter(|p| p.enabled).count();
                let total_count = state.plugins.len();
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{active_count} / {total_count} aktif"))
                                .size(12.0)
                                .strong()
                                .color(colors.info),
                        );
                    });

                // Search Box
                ui.add(
                    egui::TextEdit::singleline(&mut state.search)
                        .desired_width(200.0)
                        .hint_text("Eklenti ara..."),
                );
            });
        });

        ui.separator();

        // Content split: left column list, right column detail panel
        let avail_h = ui.available_height();
        let list_width = 460.0_f32;

        ui.horizontal(|ui| {
            ui.set_height(avail_h);
            ui.spacing_mut().item_spacing = vec2(12.0, 0.0);

            // Left Pane: Plugin Cards List (~460 px, vertical list)
            ui.allocate_ui_with_layout(
                vec2(list_width, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(list_width);
                    ui.set_height(avail_h);

                    Frame::NONE
                        .fill(colors.surface)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.set_height(non_neg(ui.available_height()));

                            egui::ScrollArea::vertical()
                                .id_salt("plugins_list_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(non_neg(ui.available_width()));
                                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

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
                                        ui.add_space(20.0);
                                        let empty_msg = if state.plugins.is_empty() {
                                            "Yüklü eklenti bulunmuyor."
                                        } else {
                                            "Aramayla eşleşen eklenti bulunamadı."
                                        };
                                        ui.label(RichText::new(empty_msg).size(12.0).color(colors.fg_muted));
                                    } else {
                                        for plugin in filtered_plugins {
                                            let is_selected = state.selected_plugin_id == Some(plugin.id.clone());
                                            let card_bg = if is_selected {
                                                colors.surface2
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            let stroke_c = if is_selected { colors.info } else { colors.border };

                                            let frame = Frame::NONE
                                                .fill(card_bg)
                                                .stroke(Stroke::new(1.0_f32, stroke_c))
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(Margin::same(10));

                                            let frame_resp = frame.show(ui, |ui| {
                                                ui.set_width(non_neg(ui.available_width()));
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

                                                    let current_state = state.states.get(&plugin.id).unwrap_or(&plugin.state);
                                                    let state_info = resolve_plugin_state_info(
                                                        Some(current_state),
                                                        plugin.enabled,
                                                        colors,
                                                    );

                                                    // Row 1: Title + version on one line, state badge and toggle right-aligned
                                                    ui.horizontal(|ui| {
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(egui::Align::Center),
                                                            |ui| {
                                                                // Toggle switch button
                                                                let toggle_label = if plugin.enabled {
                                                                    "Açık"
                                                                } else {
                                                                    "Kapalı"
                                                                };
                                                                let toggle_col = if plugin.enabled {
                                                                    colors.ok
                                                                } else {
                                                                    colors.fg_muted
                                                                };

                                                                let btn = egui::Button::new(
                                                                    RichText::new(toggle_label)
                                                                        .size(11.0)
                                                                        .strong()
                                                                        .color(toggle_col),
                                                                )
                                                                .min_size(vec2(52.0, 24.0))
                                                                .fill(colors.surface)
                                                                .stroke(Stroke::new(1.0_f32, colors.border));

                                                                if ui.add(btn).clicked() {
                                                                    if plugin.enabled {
                                                                        // Disabling: check active dependents
                                                                        let active_deps = manager
                                                                            .active_dependents_of(&plugin.id);
                                                                        if !active_deps.is_empty() {
                                                                            let dependents_str =
                                                                                active_deps.join(", ");
                                                                            state.confirm_dialog.open(
                                                                                "disable_plugin",
                                                                                format!(
                                                                                    "'{}' eklentisini kapat?",
                                                                                    plugin.name
                                                                                ),
                                                                                format!("Bu eklentiye bağımlı olan ve şu an çalışan şu eklentiler de devre dışı kalacaktır: {dependents_str}"),
                                                                                false,
                                                                            );
                                                                            state.pending_toggle =
                                                                                Some((plugin.id.clone(), false));
                                                                        } else {
                                                                            match manager.toggle_enable(session, &plugin.id, false) {
                                                                                Ok(_) => {
                                                                                    state.action_errors.remove(&plugin.id);
                                                                                    state.reload(manager);
                                                                                }
                                                                                Err(err) => {
                                                                                    state.action_errors.insert(plugin.id.clone(), err);
                                                                                }
                                                                            }
                                                                        }
                                                                    } else {
                                                                        match manager.toggle_enable(session, &plugin.id, true) {
                                                                            Ok(_) => {
                                                                                state.action_errors.remove(&plugin.id);
                                                                                state.reload(manager);
                                                                            }
                                                                            Err(err) => {
                                                                                state.action_errors.insert(plugin.id.clone(), err);
                                                                            }
                                                                        }
                                                                    }
                                                                }

                                                                // State badge (2 px radius, 12 px, sentence case)
                                                                Frame::NONE
                                                                    .fill(state_info.badge_bg)
                                                                    .corner_radius(CornerRadius::same(2))
                                                                    .inner_margin(Margin::symmetric(6, 2))
                                                                    .show(ui, |ui| {
                                                                        ui.label(
                                                                            RichText::new(state_info.badge_text)
                                                                                .size(12.0)
                                                                                .strong()
                                                                                .color(state_info.badge_fg),
                                                                        );
                                                                    });

                                                                // Left side: Name and Version
                                                                ui.with_layout(
                                                                    egui::Layout::left_to_right(egui::Align::Center),
                                                                    |ui| {
                                                                        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                                                        ui.add(
                                                                            egui::Label::new(
                                                                                RichText::new(&plugin.name)
                                                                                    .size(13.0)
                                                                                    .strong()
                                                                                    .color(colors.fg),
                                                                            )
                                                                            .truncate(),
                                                                        );
                                                                        ui.label(
                                                                            RichText::new(format!("v{}", plugin.version))
                                                                                .size(11.0)
                                                                                .color(colors.fg_muted),
                                                                        );
                                                                    },
                                                                );
                                                            },
                                                        );
                                                    });

                                                    // Row 2: Description below
                                                    ui.add_space(2.0);
                                                    ui.label(
                                                        RichText::new(&plugin.description)
                                                            .size(11.0)
                                                            .color(colors.fg_muted),
                                                    );

                                                    // Reason line for Error/Crashed/Waiting/MissingDeps under description
                                                    if let Some(detail) = &state_info.detail_text {
                                                        let text_col = if state_info.badge_text == "Hata" || state_info.badge_text == "Çöktü" {
                                                            colors.danger
                                                        } else {
                                                            colors.fg_muted
                                                        };
                                                        ui.label(
                                                            RichText::new(detail)
                                                                .size(12.0)
                                                                .color(text_col),
                                                        );
                                                    }

                                                    // Row 3: Buttons "Başlat" / "Durdur" and collapsible "Günlük"
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                                                        let start_btn = egui::Button::new(
                                                            RichText::new("Başlat")
                                                                .size(12.0)
                                                                .color(if state_info.can_start { colors.fg } else { colors.fg_muted }),
                                                        )
                                                        .min_size(vec2(54.0, 26.0))
                                                        .fill(colors.surface)
                                                        .stroke(Stroke::new(1.0_f32, colors.border));

                                                        if ui.add_enabled(state_info.can_start, start_btn).clicked() {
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

                                                        let stop_btn = egui::Button::new(
                                                            RichText::new("Durdur")
                                                                .size(12.0)
                                                                .color(if state_info.can_stop { colors.fg } else { colors.fg_muted }),
                                                        )
                                                        .min_size(vec2(54.0, 26.0))
                                                        .fill(colors.surface)
                                                        .stroke(Stroke::new(1.0_f32, colors.border));

                                                        if ui.add_enabled(state_info.can_stop, stop_btn).clicked() {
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
                                                        let log_btn = egui::Button::new(
                                                            RichText::new(format!("{log_arrow} Günlük"))
                                                                .size(12.0)
                                                                .color(colors.fg_muted),
                                                        )
                                                        .min_size(vec2(60.0, 26.0))
                                                        .fill(colors.surface)
                                                        .stroke(Stroke::new(1.0_f32, colors.border));

                                                        if ui.add(log_btn).clicked() {
                                                            if is_log_open {
                                                                state.expanded_logs.remove(&plugin.id);
                                                            } else {
                                                                state.expanded_logs.insert(plugin.id.clone());
                                                            }
                                                        }
                                                    });

                                                    // Inline error from call
                                                    if let Some(err_msg) = state.action_errors.get(&plugin.id) {
                                                        ui.label(
                                                            RichText::new(format!("{} {err_msg}", icons::WARNING))
                                                                .size(12.0)
                                                                .color(colors.danger),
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
                        });
                },
            );

            // Right Pane: Selected Plugin Details Panel
            let right_width = ui.available_width();
            ui.allocate_ui_with_layout(
                vec2(right_width, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right_width);
                    ui.set_height(avail_h);

                    Frame::NONE
                        .fill(colors.surface)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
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
                                    ui.label(
                                        RichText::new("Eklenti seçilmedi")
                                            .size(13.0)
                                            .color(colors.fg_muted),
                                    );
                                }
                            } else {
                                ui.label(
                                    RichText::new("Ayrıntıları görüntülemek için soldan bir eklenti seçin.")
                                        .size(13.0)
                                        .color(colors.fg_muted),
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
                            .size(16.0)
                            .strong()
                            .color(colors.fg),
                    );
                    ui.label(
                        RichText::new(format!("  v{}", plugin.version))
                            .size(13.0)
                            .color(colors.fg_muted),
                    );
                });

                ui.label(
                    RichText::new(format!("ID: {}", plugin.id))
                        .size(11.0)
                        .color(colors.fg_muted),
                );

                let state_info = resolve_plugin_state_info(plugin_state, plugin.enabled, colors);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Durum: ").size(12.0).color(colors.fg_muted));
                    Frame::NONE
                        .fill(state_info.badge_bg)
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(state_info.badge_text)
                                    .size(12.0)
                                    .strong()
                                    .color(state_info.badge_fg),
                            );
                        });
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
                                Frame::NONE
                                    .fill(colors.surface2)
                                    .stroke(Stroke::new(1.0_f32, colors.border))
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::symmetric(6, 3))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("{} {perm}", icons::LOCK))
                                                .size(11.0)
                                                .color(colors.info),
                                        );
                                    });
                                ui.label(RichText::new(desc).size(12.0).color(colors.fg));
                            });
                        }
                    });
                }

                ui.separator();

                // Capabilities
                ui.label(
                    RichText::new("Yetenekler")
                        .size(12.0)
                        .strong()
                        .color(colors.fg_muted),
                );
                if plugin.capabilities.is_empty() {
                    ui.label(
                        RichText::new("Tanımlanmış yetenek yok.")
                            .size(12.0)
                            .color(colors.fg_muted),
                    );
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for cap in &plugin.capabilities {
                            Frame::NONE
                                .fill(colors.surface2)
                                .stroke(Stroke::new(1.0_f32, colors.border))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(6, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("{} {cap}", icons::ACTIVITY))
                                            .size(11.0)
                                            .color(colors.ok),
                                    );
                                });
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
