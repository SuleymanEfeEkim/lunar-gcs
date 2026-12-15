//! Floating vehicle card on the top-left of the map: vehicle facts (profile, arm status,
//! position) and a 2-column grid of flight action buttons.

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};
use lunar_app::health::{self, HealthLevel};
use lunar_app::session::{SessionSnapshot, SessionStatus};
use lunar_app::settings::{AppSettings, FlyLayoutProfile};

use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared;

pub enum FlyToolAction {
    Arm,
    Disarm,
    Takeoff,
    Land,
    Rtl,
    StartMission,
    Pause,
    OpenModeMenu { btn_rect: Rect },
}

pub fn render_vehicle_card(
    ui: &mut Ui,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    is_busy: bool,
    collapsed: &mut bool,
    map_height: f32,
    colors: &ThemeColors,
) -> Option<FlyToolAction> {
    let mut action = None;
    let is_connected = snapshot.status == SessionStatus::Connected;
    let age_ms = snapshot
        .telemetry_at
        .map(|t| t.elapsed().as_millis() as u64);
    let is_fresh = health::fresh(HealthLevel::Ok, age_ms) != HealthLevel::Unknown;
    let armed = snapshot.telemetry.armed.unwrap_or(false);
    let current_mode_name = snapshot.telemetry.mode_name.unwrap_or("Mod");

    let disabled_reason_conn = if !is_connected {
        Some("Önce araca bağlanın")
    } else if is_busy {
        Some("Komut gönderiliyor…")
    } else {
        None
    };

    let mission_disabled_reason = if !is_connected {
        Some("Önce araca bağlanın")
    } else if !armed {
        Some("Araç arm değil")
    } else if is_busy {
        Some("Komut gönderiliyor…")
    } else {
        None
    };

    shared::float_card_frame(colors).show(ui, |ui| {
        let inner_w = 216.0_f32;
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let content_top = ui.cursor().min.y;

        // Header row: accent icon + "Araç" 14 semibold, right: system id in mono ("#1") + collapse chevron
        ui.horizontal(|ui| {
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

            ui.label(
                RichText::new(icons::AIRCRAFT)
                    .size(15.0)
                    .color(colors.accent),
            );
            ui.label(
                RichText::new("Araç")
                    .font(FontId::new(14.0, theme::semibold()))
                    .color(colors.fg),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

                let chev_icon = if *collapsed {
                    icons::CARET_DOWN
                } else {
                    icons::CARET_UP
                };
                let chev_btn =
                    egui::Button::new(RichText::new(chev_icon).size(13.0).color(colors.fg_muted))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(22.0, 22.0));
                if ui
                    .add(chev_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if *collapsed { "Genişlet" } else { "Daralt" })
                    .clicked()
                {
                    *collapsed = !*collapsed;
                }

                let sys_id_str = if is_fresh || is_connected {
                    snapshot
                        .telemetry
                        .system_id
                        .map(|id| format!("#{id}"))
                        .unwrap_or_else(|| "—".to_string())
                } else {
                    "—".to_string()
                };
                ui.label(
                    RichText::new(sys_id_str)
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );
            });
        });

        if *collapsed {
            return;
        }

        // 1 px divider under header
        ui.add_space(6.0);
        let (div_rect, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
        ui.painter()
            .rect_filled(div_rect, CornerRadius::ZERO, colors.border);
        ui.add_space(8.0);

        // 2-col facts: Profil, Durum (Arm/Disarm colored)
        let profile_name = match settings.fly_layout {
            FlyLayoutProfile::Default => "Varsayılan",
            FlyLayoutProfile::Teknofest => "TEKNOFEST",
            FlyLayoutProfile::TestFlight => "Test uçuşu",
        };
        let (durum_text, durum_color) = if is_fresh {
            match snapshot.telemetry.armed {
                Some(true) => ("Arm", colors.accent),
                Some(false) => ("Disarm", colors.ok),
                None => ("—", colors.fg_muted),
            }
        } else {
            ("—", colors.fg_muted)
        };

        let half_w = (inner_w - 8.0) * 0.5;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            ui.allocate_ui_with_layout(
                vec2(half_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                    ui.label(
                        RichText::new("Profil")
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(profile_name)
                                .font(theme::font_body_semibold())
                                .color(colors.fg),
                        )
                        .truncate(),
                    );
                },
            );
            ui.allocate_ui_with_layout(
                vec2(half_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                    ui.label(
                        RichText::new("Durum")
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    );
                    ui.label(
                        RichText::new(durum_text)
                            .font(theme::font_body_semibold())
                            .color(durum_color),
                    );
                },
            );
        });

        // Full-width "Konum" lat/lon in mono
        ui.add_space(6.0);
        let pos_text = if is_fresh {
            match (snapshot.telemetry.lat, snapshot.telemetry.lon) {
                (Some(lat), Some(lon)) => format!("{lat:.6}, {lon:.6}"),
                _ => "—".to_string(),
            }
        } else {
            "—".to_string()
        };
        let pos_color = if pos_text == "—" {
            colors.fg_muted
        } else {
            colors.fg
        };
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
            ui.label(
                RichText::new("Konum")
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(&pos_text)
                        .font(FontId::new(11.5, theme::mono()))
                        .color(pos_color),
                )
                .truncate(),
            );
        });

        ui.add_space(10.0);

        // Leave room for bottom-left map controls; only the action grid scrolls when short.
        let header_facts_h = (ui.cursor().min.y - content_top) + 24.0;
        let grid_max_h = (map_height - 72.0 - header_facts_h).max(80.0);
        let btn_gap = 6.0_f32;
        let col_w = (inner_w - btn_gap) * 0.5;

        egui::ScrollArea::vertical()
            .id_salt("fly_vehicle_card_grid_scroll")
            .max_height(grid_max_h)
            .show(ui, |ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                // Row 1: Arm/Disarm (primary when !armed) | Kalkış
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(btn_gap, 0.0);
                    let (arm_icon, arm_label, arm_primary, arm_icon_color) = if armed {
                        (icons::POWER, "Disarm", false, Some(colors.danger))
                    } else {
                        (icons::POWER, "Arm", true, None)
                    };
                    if render_grid_button(
                        ui,
                        col_w,
                        arm_icon,
                        arm_label,
                        arm_primary,
                        arm_icon_color,
                        disabled_reason_conn,
                        colors,
                    )
                    .0
                    {
                        action = Some(if armed {
                            FlyToolAction::Disarm
                        } else {
                            FlyToolAction::Arm
                        });
                    }

                    if render_grid_button(
                        ui,
                        col_w,
                        icons::TAKEOFF,
                        "Kalkış",
                        false,
                        None,
                        disabled_reason_conn,
                        colors,
                    )
                    .0
                    {
                        action = Some(FlyToolAction::Takeoff);
                    }
                });

                ui.add_space(btn_gap);

                // Row 2: İniş | RTL
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(btn_gap, 0.0);
                    if render_grid_button(
                        ui,
                        col_w,
                        icons::LAND,
                        "İniş",
                        false,
                        None,
                        disabled_reason_conn,
                        colors,
                    )
                    .0
                    {
                        action = Some(FlyToolAction::Land);
                    }

                    if render_grid_button(
                        ui,
                        col_w,
                        icons::HOME,
                        "RTL",
                        false,
                        None,
                        disabled_reason_conn,
                        colors,
                    )
                    .0
                    {
                        action = Some(FlyToolAction::Rtl);
                    }
                });

                ui.add_space(btn_gap);

                // Row 3: Görev | Duraklat
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(btn_gap, 0.0);
                    if render_grid_button(
                        ui,
                        col_w,
                        icons::PLAY,
                        "Görev",
                        false,
                        None,
                        mission_disabled_reason,
                        colors,
                    )
                    .0
                    {
                        action = Some(FlyToolAction::StartMission);
                    }

                    if render_grid_button(
                        ui,
                        col_w,
                        icons::PAUSE,
                        "Duraklat",
                        false,
                        None,
                        mission_disabled_reason,
                        colors,
                    )
                    .0
                    {
                        action = Some(FlyToolAction::Pause);
                    }
                });

                ui.add_space(btn_gap);

                // Row 4: Uçuş Modu (spans full grid width so long mode names fit cleanly)
                let (mode_clicked, mode_rect) = render_grid_button(
                    ui,
                    inner_w,
                    icons::MODE,
                    current_mode_name,
                    false,
                    Some(colors.accent),
                    disabled_reason_conn,
                    colors,
                );
                if mode_clicked {
                    action = Some(FlyToolAction::OpenModeMenu {
                        btn_rect: mode_rect,
                    });
                }
            });
    });

    action
}

#[allow(clippy::too_many_arguments)]
fn render_grid_button(
    ui: &mut Ui,
    width: f32,
    icon: &str,
    label: &str,
    is_primary: bool,
    custom_icon_color: Option<Color32>,
    disabled_reason: Option<&str>,
    colors: &ThemeColors,
) -> (bool, Rect) {
    let is_enabled = disabled_reason.is_none();
    let btn_size = vec2(width.max(0.0), 32.0);
    let sense = if is_enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(btn_size, sense);
    let response = if is_enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    if ui.is_rect_visible(rect) {
        let hovered = is_enabled && response.hovered();
        let pressed = is_enabled && response.is_pointer_button_down_on();

        let (fill, stroke, fg, icon_fg) = if !is_enabled {
            let base_fill = if is_primary {
                colors.accent.gamma_multiply(0.30)
            } else {
                colors.surface2.gamma_multiply(0.60)
            };
            let faded_fg = colors.fg_muted.gamma_multiply(0.45);
            (base_fill, Stroke::NONE, faded_fg, faded_fg)
        } else if is_primary {
            let fill = if pressed || hovered {
                colors.accent.gamma_multiply(0.88)
            } else {
                colors.accent
            };
            (fill, Stroke::NONE, colors.accent_fg, colors.accent_fg)
        } else {
            let fill = if pressed || hovered {
                colors.surface_hover
            } else {
                colors.surface2
            };
            let stroke = if hovered {
                Stroke::new(1.0_f32, colors.border)
            } else {
                Stroke::NONE
            };
            (
                fill,
                stroke,
                colors.fg,
                custom_icon_color.unwrap_or(colors.fg),
            )
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(6),
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );

        let label_font = if is_primary {
            theme::font_body_semibold()
        } else {
            theme::font_body()
        };
        let icon_font = FontId::new(14.0, egui::FontFamily::Proportional);

        let icon_galley = painter.layout_no_wrap(icon.to_string(), icon_font, icon_fg);
        let icon_w = icon_galley.size().x;
        let max_label_w = (rect.width() - icon_w - 22.0).max(0.0);
        let label_galley = painter.layout(label.to_string(), label_font, fg, max_label_w);

        let gap = 6.0_f32;
        let total_w = icon_w + gap + label_galley.size().x;
        let start_x = (rect.center().x - total_w * 0.5).max(rect.min.x + 8.0);

        let icon_pos = Pos2::new(start_x, rect.center().y - icon_galley.size().y * 0.5);
        painter.galley(icon_pos, icon_galley, icon_fg);

        let label_x = start_x + icon_w + gap;
        let label_y = rect.center().y - label_galley.size().y * 0.5;
        painter.with_clip_rect(rect.shrink2(vec2(6.0, 0.0))).galley(
            Pos2::new(label_x, label_y),
            label_galley,
            fg,
        );

        if response.has_focus() {
            painter.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(2.0_f32, colors.accent),
                egui::StrokeKind::Inside,
            );
        }
    }

    let response = if let Some(reason) = disabled_reason {
        response
            .on_disabled_hover_text(reason)
            .on_hover_text(reason)
    } else {
        response
    };

    (response.clicked(), rect)
}
