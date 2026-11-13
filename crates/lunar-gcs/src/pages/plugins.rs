//! Eklentiler (Plugins) page: list from lunar_plugin_host, state badges,
//! manifests, permissions, dependency tree, and enable/disable with confirmation.

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui, vec2};
use lunar_app::plugins::{PluginDetail, PluginManager};

use crate::icons;
use crate::theme::ThemeColors;
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::shared::non_neg;

pub struct PluginsPageState {
    pub manager: PluginManager,
    pub plugins: Vec<PluginDetail>,
    pub selected_plugin_id: Option<String>,
    pub search: String,
    pub confirm_dialog: ConfirmDialogState,
    pub pending_toggle: Option<(String, bool)>,
    pub initialized: bool,
}

impl Default for PluginsPageState {
    fn default() -> Self {
        let manager = PluginManager::new();
        let plugins = manager.list();
        let selected_plugin_id = plugins.first().map(|p| p.id.clone());

        Self {
            manager,
            plugins,
            selected_plugin_id,
            search: String::new(),
            confirm_dialog: ConfirmDialogState::default(),
            pending_toggle: None,
            initialized: true,
        }
    }
}

impl PluginsPageState {
    pub fn reload(&mut self) {
        self.plugins = self.manager.list();
        if self.selected_plugin_id.is_none() {
            self.selected_plugin_id = self.plugins.first().map(|p| p.id.clone());
        }
    }
}

pub fn render_plugins_page(ui: &mut Ui, state: &mut PluginsPageState, colors: &ThemeColors) {
    if !state.initialized {
        state.reload();
        state.initialized = true;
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
                                                                .min_size(vec2(54.0, 26.0))
                                                                .fill(colors.surface)
                                                                .stroke(Stroke::new(1.0_f32, colors.border));

                                                                if ui.add(btn).clicked() {
                                                                    if plugin.enabled {
                                                                        // Disabling: check active dependents
                                                                        let active_deps = state
                                                                            .manager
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
                                                                            state
                                                                                .manager
                                                                                .toggle_enable(&plugin.id, false);
                                                                            state.reload();
                                                                        }
                                                                    } else {
                                                                        state.manager.toggle_enable(&plugin.id, true);
                                                                        state.reload();
                                                                    }
                                                                }

                                                                // State badge
                                                                let (badge_text, badge_col) = if plugin.enabled {
                                                                    ("Aktif", colors.ok)
                                                                } else {
                                                                    ("Devre dışı", colors.fg_muted)
                                                                };
                                                                Frame::NONE
                                                                    .fill(colors.surface2)
                                                                    .corner_radius(CornerRadius::same(3))
                                                                    .inner_margin(Margin::symmetric(6, 2))
                                                                    .show(ui, |ui| {
                                                                        ui.label(
                                                                            RichText::new(badge_text)
                                                                                .size(10.0)
                                                                                .strong()
                                                                                .color(badge_col),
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
                                    render_plugin_details(ui, plugin, &state.plugins, colors);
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
        state.manager.toggle_enable(&pid, false);
        state.reload();
    }
}

fn render_plugin_details(
    ui: &mut Ui,
    plugin: &PluginDetail,
    all_plugins: &[PluginDetail],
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
                    ui.horizontal_wrapped(|ui| {
                        for perm in &plugin.permissions {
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
            });
        });
}
