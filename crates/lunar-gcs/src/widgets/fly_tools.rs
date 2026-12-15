//! Floating vehicle card on the top-left of the map: vehicle facts as a tight 2-column
//! definition list and grouped 36 px flight action buttons.

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};
use lunar_app::health::{self, HealthLevel};
use lunar_app::session::{SessionSnapshot, SessionStatus};
use lunar_app::settings::{AppSettings, FlyLayoutProfile};

use crate::i18n::{self, Key};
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
    let current_mode_name = snapshot
        .telemetry
        .mode_name
        .unwrap_or_else(|| i18n::t(Key::FlyModeFallback));

    let disabled_reason_conn = if !is_connected {
        Some(i18n::t(Key::FlyConnectFirst))
    } else if is_busy {
        Some(i18n::t(Key::FlySendingCommand))
    } else {
        None
    };

    let mission_disabled_reason = if !is_connected {
        Some(i18n::t(Key::FlyConnectFirst))
    } else if !armed {
        Some(i18n::t(Key::FlyNotArmed))
    } else if is_busy {
        Some(i18n::t(Key::FlySendingCommand))
    } else {
        None
    };

    let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
        let inner_w = 232.0_f32;
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let content_top = ui.cursor().min.y;

        // Header row: neutral icon + "Araç" 13 semibold fg_muted, right: system id in mono + collapse chevron
        ui.horizontal(|ui| {
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

            ui.label(
                RichText::new(icons::AIRCRAFT)
                    .size(14.0)
                    .color(colors.fg_muted),
            );
            ui.label(
                RichText::new(i18n::t(Key::FlyVehicleTitle))
                    .font(theme::font_card_title())
                    .color(colors.fg_muted),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);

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
                    .on_hover_text(if *collapsed {
                        i18n::t(Key::FlyExpand)
                    } else {
                        i18n::t(Key::FlyCollapse)
                    })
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

        // Thin hairline divider under header
        ui.add_space(8.0);
        paint_hairline(ui, inner_w, colors);
        ui.add_space(8.0);

        // Tight 2-col definition list: Profil, Durum, Konum
        let profile_name = match settings.fly_layout {
            FlyLayoutProfile::Default => i18n::t(Key::LayoutDefault),
            FlyLayoutProfile::Teknofest => "TEKNOFEST",
            FlyLayoutProfile::TestFlight => i18n::t(Key::LayoutTestFlight),
        };
        let (durum_text, durum_color) = if is_fresh {
            match snapshot.telemetry.armed {
                Some(true) => (i18n::t(Key::KpiArmedText), colors.warn),
                Some(false) => (i18n::t(Key::KpiDisarmedText), colors.ok),
                None => ("—", colors.fg_muted),
            }
        } else {
            ("—", colors.fg_muted)
        };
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

        definition_row(
            ui,
            inner_w,
            i18n::t(Key::ConnProfileFallback),
            profile_name,
            theme::font_body_semibold(),
            colors.fg,
            colors,
        );
        ui.add_space(4.0);
        definition_row(
            ui,
            inner_w,
            i18n::t(Key::FlyStatusLabel),
            durum_text,
            theme::font_body_semibold(),
            durum_color,
            colors,
        );
        ui.add_space(4.0);
        definition_row(
            ui,
            inner_w,
            i18n::t(Key::FlyPositionLabel),
            &pos_text,
            FontId::new(11.5, theme::mono()),
            pos_color,
            colors,
        );

        ui.add_space(8.0);
        paint_hairline(ui, inner_w, colors);
        ui.add_space(8.0);

        // Leave room for bottom-left map controls; action group scrolls only on very short windows.
        let header_facts_h = (ui.cursor().min.y - content_top) + 24.0;
        let grid_max_h = (map_height - 72.0 - header_facts_h).max(80.0);
        let btn_gap = 4.0_f32;
        let col3_w = (inner_w - btn_gap * 2.0) / 3.0;
        let col2_w = (inner_w - btn_gap) * 0.5;

        egui::ScrollArea::vertical()
            .id_salt("fly_vehicle_card_grid_scroll")
            .max_height(grid_max_h)
            .show(ui, |ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                // Group 1: Top row Arm (primary) full width
                let (arm_icon, arm_label, arm_primary, arm_icon_color) = if armed {
                    (
                        icons::POWER,
                        i18n::t(Key::FlyDisarm),
                        false,
                        Some(colors.danger),
                    )
                } else {
                    (icons::POWER, i18n::t(Key::FlyArm), true, None)
                };
                if render_grid_button(
                    ui,
                    inner_w,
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

                ui.add_space(8.0);

                // Group 2: Kalkış / İniş / RTL
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(btn_gap, 0.0);
                    if render_grid_button(
                        ui,
                        col3_w,
                        icons::TAKEOFF,
                        i18n::t(Key::FlyTakeoff),
                        false,
                        None,
                        disabled_reason_conn,
                        colors,
                    )
                    .0
                    {
                        action = Some(FlyToolAction::Takeoff);
                    }

                    if render_grid_button(
                        ui,
                        col3_w,
                        icons::LAND,
                        i18n::t(Key::ActionLand),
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
                        col3_w,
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

                ui.add_space(8.0);

                // Group 3: Görev / Duraklat
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(btn_gap, 0.0);
                    if render_grid_button(
                        ui,
                        col2_w,
                        icons::PLAY,
                        i18n::t(Key::FlyMission),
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
                        col2_w,
                        icons::PAUSE,
                        i18n::t(Key::ActionPause),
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

                ui.add_space(8.0);
                paint_hairline(ui, inner_w, colors);
                ui.add_space(8.0);

                // Group 4: Mode selector last as a select field
                let (mode_clicked, mode_rect) = render_mode_select_field(
                    ui,
                    inner_w,
                    current_mode_name,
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

    shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);

    action
}

fn paint_hairline(ui: &mut Ui, width: f32, colors: &ThemeColors) {
    let (div_rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(div_rect, CornerRadius::ZERO, colors.border);
}

fn definition_row(
    ui: &mut Ui,
    width: f32,
    term: &str,
    value: &str,
    value_font: FontId,
    value_color: Color32,
    colors: &ThemeColors,
) {
    ui.horizontal(|ui| {
        ui.set_width(width);
        ui.set_height(18.0);
        ui.label(
            RichText::new(term)
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(RichText::new(value).font(value_font).color(value_color))
                    .truncate(),
            );
        });
    });
}

fn render_mode_select_field(
    ui: &mut Ui,
    width: f32,
    mode_name: &str,
    disabled_reason: Option<&str>,
    colors: &ThemeColors,
) -> (bool, Rect) {
    let is_enabled = disabled_reason.is_none();
    let btn_size = vec2(width.max(0.0), 36.0);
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
        let (fill, stroke_c, fg, muted_fg) = if !is_enabled {
            (
                colors.surface2.gamma_multiply(0.55),
                colors.border.gamma_multiply(0.65),
                colors.fg_muted.gamma_multiply(0.45),
                colors.fg_muted.gamma_multiply(0.45),
            )
        } else if pressed || hovered {
            (
                colors.surface_hover,
                colors.border,
                colors.fg,
                colors.fg_muted,
            )
        } else {
            (colors.surface2, colors.border, colors.fg, colors.fg_muted)
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(6),
            fill,
            Stroke::new(1.0_f32, stroke_c),
            egui::StrokeKind::Inside,
        );

        let pad_x = 12.0_f32;
        let icon_g = painter.layout_no_wrap(
            icons::MODE.to_string(),
            FontId::new(14.0, egui::FontFamily::Proportional),
            muted_fg,
        );
        let caret_g = painter.layout_no_wrap(
            icons::CARET_DOWN.to_string(),
            FontId::new(12.0, egui::FontFamily::Proportional),
            muted_fg,
        );
        let label_max_w =
            (rect.width() - pad_x * 2.0 - icon_g.size().x - caret_g.size().x - 16.0).max(0.0);
        let label_g = painter.layout(
            mode_name.to_string(),
            theme::font_body_semibold(),
            fg,
            label_max_w,
        );

        let icon_pos = Pos2::new(rect.min.x + pad_x, rect.center().y - icon_g.size().y * 0.5);
        painter.galley(icon_pos, icon_g, muted_fg);

        let label_pos = Pos2::new(
            icon_pos.x + 14.0 + 8.0,
            rect.center().y - label_g.size().y * 0.5,
        );
        painter
            .with_clip_rect(rect.shrink2(vec2(pad_x, 0.0)))
            .galley(label_pos, label_g, fg);

        let caret_pos = Pos2::new(
            rect.max.x - pad_x - caret_g.size().x,
            rect.center().y - caret_g.size().y * 0.5,
        );
        painter.galley(caret_pos, caret_g, muted_fg);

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
        response.on_hover_text(i18n::t(Key::FlySelectModeTooltip))
    };

    (response.clicked(), rect)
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
    let btn_size = vec2(width.max(0.0), 36.0);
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
        let max_label_w = (rect.width() - icon_w - 12.0).max(0.0);
        let label_galley = painter.layout(label.to_string(), label_font, fg, max_label_w);

        let gap = 4.0_f32;
        let total_w = icon_w + gap + label_galley.size().x;
        let start_x = (rect.center().x - total_w * 0.5).max(rect.min.x + 4.0);

        let icon_pos = Pos2::new(start_x, rect.center().y - icon_galley.size().y * 0.5);
        painter.galley(icon_pos, icon_galley, icon_fg);

        let label_x = start_x + icon_w + gap;
        let label_y = rect.center().y - label_galley.size().y * 0.5;
        painter.with_clip_rect(rect.shrink2(vec2(4.0, 0.0))).galley(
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
