//! Renders the Fly screen dashboard from a validated `DashboardView`.
//!
//! Each widget in `view.widgets` (ordered back-to-front) is mapped from its
//! normalized `[0, 1]` rect to pixel coordinates inside `content_rect` and drawn
//! clipped to that rect.

use std::time::Instant;

use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Id, Margin, Pos2, Rect, RichText, Sense, Stroke,
    Ui, UiBuilder, vec2,
};
use lunar_app::layout::{DashboardView, NormRect, WidgetKind};
use lunar_app::session::SessionSnapshot;
use lunar_app::settings::{AppSettings, FlyLayoutProfile};

use crate::i18n::{self, Key};
use crate::pages::fly::{EventLogFilter, FlyPageState};
use crate::theme::{self, ThemeColors};
use crate::video::{VideoStatus, VideoView};
use crate::widgets::camera_widget::{CameraWidgetAction, render_camera_card};
use crate::widgets::fly_tools::{FlyToolAction, render_vehicle_card};
use crate::widgets::instrument_panel::{
    render_attitude_card, render_compass_card, render_flight_values_card,
    render_messages_card_widget, render_system_health_card,
};
use crate::widgets::map_view::{MapState, render_map};
use crate::widgets::shared::{self, non_neg, non_neg_vec2};

/// Borrowed per-frame inputs required to render all dashboard widgets.
pub struct DashboardContext<'a> {
    pub state: &'a mut FlyPageState,
    pub snapshot: &'a SessionSnapshot,
    pub map_state: &'a mut MapState,
    pub armed_since: Option<Instant>,
    pub settings: &'a AppSettings,
    pub video_view: &'a mut VideoView,
    pub video_enabled: bool,
    pub can_command: bool,
    pub edit_mode: bool,
    pub colors: &'a ThemeColors,
}

/// Result returned by [`render_dashboard`].
pub struct DashboardOutcome {
    pub tool_action: Option<FlyToolAction>,
    pub camera_action: Option<CameraWidgetAction>,
    pub map_rect: Rect,
}

/// Converts a normalized `[0, 1]` rectangle into pixel coordinates inside `content_rect`.
pub fn norm_to_pixel_rect(norm: &NormRect, content_rect: Rect) -> Rect {
    let w = non_neg(content_rect.width());
    let h = non_neg(content_rect.height());
    let x0 = (content_rect.min.x + norm.x * w).round();
    let y0 = (content_rect.min.y + norm.y * h).round();
    let x1 = (content_rect.min.x + (norm.x + norm.w) * w).round();
    let y1 = (content_rect.min.y + (norm.y + norm.h) * h).round();
    Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1.max(x0), y1.max(y0)))
}

/// Renders every visible widget of `view` in z-order inside `content_rect`.
pub fn render_dashboard(
    ui: &mut Ui,
    content_rect: Rect,
    view: &DashboardView,
    ctx: DashboardContext<'_>,
) -> DashboardOutcome {
    let has_active_video = ctx.video_enabled
        && view
            .widgets
            .iter()
            .any(|w| w.kind == WidgetKind::Video && !w.collapsed);
    if !has_active_video {
        ctx.state.video_swapped = false;
    }

    ctx.map_state.pip_reserved_height = if has_active_video {
        view.widgets
            .iter()
            .find(|w| w.kind == WidgetKind::Video && !w.collapsed)
            .map(|w| norm_to_pixel_rect(&w.rect, content_rect).height() + 8.0)
            .unwrap_or(0.0)
    } else {
        0.0
    };

    let is_busy = ctx.state.active_command.is_some();
    let mut tool_action = None;
    let mut camera_action: Option<CameraWidgetAction> = None;
    let mut map_rect = content_rect;

    for widget in &view.widgets {
        if widget.collapsed && widget.kind != WidgetKind::Map {
            continue;
        }
        let rect = norm_to_pixel_rect(&widget.rect, content_rect);
        match widget.kind {
            WidgetKind::Map => {
                map_rect = rect;
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    ui.set_clip_rect(rect);
                    if has_active_video && ctx.state.video_swapped {
                        render_fullscreen_video_in_rect(ui, rect, ctx.video_view, ctx.colors);
                    } else {
                        render_map_in_rect(ui, rect, ctx.map_state, ctx.snapshot, ctx.colors);
                    }
                });
            }
            WidgetKind::Vehicle => {
                let draw_rect = if ctx.edit_mode {
                    rect
                } else {
                    let min_w = 258.0_f32.min(non_neg(content_rect.max.x - rect.min.x));
                    let eff_w = rect.width().max(min_w);
                    let max_h = non_neg(content_rect.max.y - rect.min.y);
                    let eff_h = rect.height().max(336.0_f32.min(max_h));
                    Rect::from_min_size(rect.min, vec2(eff_w, eff_h))
                };

                let rect_key = Id::new(("vehicle_actual_rect", widget.id));
                let shield_rect = ui
                    .data(|d| d.get_temp::<Rect>(rect_key))
                    .unwrap_or_else(|| {
                        Rect::from_min_size(draw_rect.min, vec2(draw_rect.width(), 48.0))
                    });
                ui.interact(
                    shield_rect,
                    Id::new(("widget_shield", widget.id)),
                    Sense::click_and_drag(),
                );

                let (act, actual_rect) = render_vehicle_widget(
                    ui,
                    draw_rect,
                    content_rect,
                    ctx.snapshot,
                    ctx.settings,
                    is_busy,
                    &mut ctx.state.vehicle_card_collapsed,
                    ctx.colors,
                );
                ui.data_mut(|d| d.insert_temp(rect_key, actual_rect));
                if !ctx.edit_mode && act.is_some() {
                    tool_action = act;
                }
            }
            WidgetKind::FlightValues => {
                shield_widget(ui, widget.id, rect);
                render_flight_values_card(
                    ui,
                    rect,
                    ctx.snapshot,
                    ctx.armed_since,
                    ctx.settings,
                    ctx.colors,
                );
            }
            WidgetKind::SystemHealth => {
                shield_widget(ui, widget.id, rect);
                render_system_health_card(ui, rect, ctx.snapshot, ctx.colors);
            }
            WidgetKind::Messages => {
                shield_widget(ui, widget.id, rect);
                render_messages_card_widget(
                    ui,
                    rect,
                    ctx.snapshot,
                    &mut ctx.state.show_messages_window,
                    ctx.colors,
                );
            }
            WidgetKind::Attitude => {
                shield_widget(ui, widget.id, rect);
                render_attitude_card(ui, rect, ctx.snapshot, ctx.colors);
            }
            WidgetKind::Compass => {
                shield_widget(ui, widget.id, rect);
                render_compass_card(ui, rect, ctx.snapshot, ctx.colors);
            }
            WidgetKind::Video => {
                if !ctx.video_enabled {
                    if ctx.edit_mode {
                        render_inactive_placeholder(
                            ui,
                            rect,
                            i18n::widget_kind_label(widget.kind),
                            i18n::t(Key::DashVideoDisabledHint),
                            ctx.colors,
                        );
                    }
                    continue;
                }
                shield_widget(ui, widget.id, rect);
                render_video_widget(
                    ui,
                    rect,
                    ctx.state,
                    ctx.map_state,
                    ctx.snapshot,
                    ctx.video_view,
                    ctx.colors,
                );
            }
            WidgetKind::TeknofestMission => {
                if ctx.settings.fly_layout != FlyLayoutProfile::Teknofest {
                    if ctx.edit_mode {
                        render_inactive_placeholder(
                            ui,
                            rect,
                            i18n::widget_kind_label(widget.kind),
                            i18n::t(Key::DashTeknofestHint),
                            ctx.colors,
                        );
                    }
                    continue;
                }
                shield_widget(ui, widget.id, rect);
                render_teknofest_widget(ui, rect, ctx.snapshot, ctx.settings, ctx.colors);
            }
            WidgetKind::Camera => {
                if ctx.settings.fly_layout != FlyLayoutProfile::Teknofest {
                    if ctx.edit_mode {
                        render_inactive_placeholder(
                            ui,
                            rect,
                            i18n::widget_kind_label(widget.kind),
                            i18n::t(Key::DashTeknofestHint),
                            ctx.colors,
                        );
                    }
                    continue;
                }
                shield_widget(ui, widget.id, rect);
                if let Some(a) = render_camera_card(
                    ui,
                    rect,
                    ctx.snapshot,
                    ctx.can_command,
                    &mut ctx.state.camera_widget,
                    ctx.colors,
                ) {
                    camera_action = Some(a);
                }
            }
            WidgetKind::TestFlightTelemetry => {
                if ctx.settings.fly_layout != FlyLayoutProfile::TestFlight {
                    if ctx.edit_mode {
                        render_inactive_placeholder(
                            ui,
                            rect,
                            i18n::widget_kind_label(widget.kind),
                            i18n::t(Key::DashTestFlightHint),
                            ctx.colors,
                        );
                    }
                    continue;
                }
                shield_widget(ui, widget.id, rect);
                render_test_flight_telemetry_widget(ui, rect, ctx.snapshot, ctx.colors);
            }
            WidgetKind::TestFlightLog => {
                if ctx.settings.fly_layout != FlyLayoutProfile::TestFlight {
                    if ctx.edit_mode {
                        render_inactive_placeholder(
                            ui,
                            rect,
                            i18n::widget_kind_label(widget.kind),
                            i18n::t(Key::DashTestFlightHint),
                            ctx.colors,
                        );
                    }
                    continue;
                }
                shield_widget(ui, widget.id, rect);
                render_test_flight_log_widget(ui, rect, ctx.state, ctx.snapshot, ctx.colors);
            }
        }
    }

    DashboardOutcome {
        tool_action,
        camera_action,
        map_rect,
    }
}

fn shield_widget(ui: &mut Ui, widget_id: u32, rect: Rect) {
    ui.interact(
        rect,
        Id::new(("widget_shield", widget_id)),
        Sense::click_and_drag(),
    );
}

fn render_inactive_placeholder(
    ui: &mut Ui,
    rect: Rect,
    title: &str,
    hint: &str,
    colors: &ThemeColors,
) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        let inner_w = non_neg(rect.width() - 26.0);
        let inner_h = non_neg(rect.height() - 26.0);
        let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));
            ui.vertical(|ui| {
                ui.add_space(16.0);
                ui.label(
                    RichText::new(title)
                        .font(theme::font_card_title())
                        .color(colors.fg_muted),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(hint)
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    )
                    .wrap(),
                );
            });
        });
        shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
    });
}

fn render_map_in_rect(
    ui: &mut Ui,
    rect: Rect,
    map_state: &mut MapState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    ui.set_width(non_neg(rect.width()));
    ui.set_height(non_neg(rect.height()));
    render_map(ui, map_state, snapshot, colors);
}

#[allow(clippy::too_many_arguments)]
fn render_vehicle_widget(
    ui: &mut Ui,
    rect: Rect,
    content_rect: Rect,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    is_busy: bool,
    collapsed: &mut bool,
    colors: &ThemeColors,
) -> (Option<FlyToolAction>, Rect) {
    let avail_below = non_neg(content_rect.max.y - rect.min.y);
    let mut action = None;
    let resp = ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        action = render_vehicle_card(
            ui,
            snapshot,
            settings,
            is_busy,
            collapsed,
            avail_below,
            colors,
        );
    });
    (action, resp.response.rect)
}

fn render_fullscreen_video_in_rect(
    ui: &mut Ui,
    rect: Rect,
    video_view: &mut VideoView,
    colors: &ThemeColors,
) {
    let (alloc_rect, _) = ui.allocate_exact_size(non_neg_vec2(rect.size()), egui::Sense::hover());
    ui.painter()
        .rect_filled(alloc_rect, CornerRadius::ZERO, colors.bg);

    let status = video_view.status();
    let texture_opt = video_view.latest(ui.ctx());

    if let (VideoStatus::Live { fps, width, height }, Some(texture)) = (&status, texture_opt) {
        let video_aspect = if *height > 0 {
            *width as f32 / *height as f32
        } else {
            16.0 / 9.0
        };
        let avail_w = alloc_rect.width();
        let avail_h = alloc_rect.height();
        let avail_aspect = if avail_h > 0.0 {
            avail_w / avail_h
        } else {
            1.0
        };
        let (draw_w, draw_h) = if video_aspect > avail_aspect {
            (
                avail_w,
                if video_aspect > 0.0 {
                    avail_w / video_aspect
                } else {
                    avail_h
                },
            )
        } else {
            (avail_h * video_aspect, avail_h)
        };
        let offset_x = (avail_w - draw_w) / 2.0;
        let offset_y = (avail_h - draw_h) / 2.0;
        let draw_rect = Rect::from_min_size(
            alloc_rect.min + vec2(offset_x, offset_y),
            vec2(draw_w, draw_h),
        );
        ui.painter().image(
            texture.id(),
            draw_rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );

        let label_text = format!("{fps:.0} fps · {width}x{height}");
        let label_pos = Pos2::new(alloc_rect.min.x + 80.0, alloc_rect.max.y - 32.0);
        ui.painter().rect_filled(
            Rect::from_min_size(label_pos - vec2(4.0, 2.0), vec2(120.0, 20.0)),
            CornerRadius::same(2),
            Color32::from_black_alpha(160),
        );
        ui.painter().text(
            label_pos,
            Align2::LEFT_TOP,
            label_text,
            FontId::proportional(12.0),
            Color32::WHITE,
        );
    } else {
        let msg = match &status {
            VideoStatus::Waiting => i18n::t(Key::SettingsVideoWaiting).to_string(),
            VideoStatus::Stalled => i18n::t(Key::SettingsVideoStalled).to_string(),
            VideoStatus::Error(e) => i18n::dash_video_error(e),
            _ => i18n::t(Key::DashVideoOff).to_string(),
        };
        ui.painter().text(
            alloc_rect.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(14.0),
            colors.fg_muted,
        );
    }
}

fn render_video_widget(
    ui: &mut Ui,
    rect: Rect,
    state: &mut FlyPageState,
    map_state: &mut MapState,
    snapshot: &SessionSnapshot,
    video_view: &mut VideoView,
    colors: &ThemeColors,
) {
    let shadow_alpha = if colors.bg.r() < 128 { 40 } else { 18 };
    let inner_size = non_neg_vec2(rect.size() - vec2(10.0, 10.0));

    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        if state.video_swapped {
            Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(4))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(shadow_alpha),
                })
                .show(ui, |ui| {
                    ui.set_min_size(inner_size);
                    ui.set_max_size(inner_size);
                    let initial_min = ui.max_rect().min;
                    render_map(ui, map_state, snapshot, colors);

                    let btn_rect = Rect::from_min_size(
                        Pos2::new(initial_min.x + inner_size.x - 66.0, initial_min.y + 6.0),
                        vec2(60.0, 22.0),
                    );
                    let btn = egui::Button::new(
                        RichText::new(i18n::t(Key::DashVideoShrink))
                            .size(11.0)
                            .strong()
                            .color(colors.fg_on_solid),
                    )
                    .fill(Color32::from_black_alpha(180))
                    .corner_radius(CornerRadius::same(6));
                    if ui.put(btn_rect, btn).clicked() {
                        state.video_swapped = false;
                    }
                });
        } else {
            Frame::NONE
                .fill(colors.bg)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(4))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(shadow_alpha),
                })
                .show(ui, |ui| {
                    let (v_rect, response) =
                        ui.allocate_exact_size(inner_size, egui::Sense::click());
                    if response.clicked() {
                        state.video_swapped = true;
                    }

                    let status = video_view.status();
                    let texture_opt = video_view.latest(ui.ctx());

                    if let (VideoStatus::Live { fps, width, height }, Some(texture)) =
                        (&status, texture_opt)
                    {
                        let video_aspect = if *height > 0 {
                            *width as f32 / *height as f32
                        } else {
                            16.0 / 9.0
                        };
                        let box_aspect = inner_size.x / inner_size.y.max(1.0);
                        let (draw_w, draw_h) = if video_aspect > box_aspect {
                            (inner_size.x, inner_size.x / video_aspect)
                        } else {
                            (inner_size.y * video_aspect, inner_size.y)
                        };
                        let offset_x = (inner_size.x - draw_w) / 2.0;
                        let offset_y = (inner_size.y - draw_h) / 2.0;
                        let draw_rect = Rect::from_min_size(
                            v_rect.min + vec2(offset_x, offset_y),
                            vec2(draw_w, draw_h),
                        );
                        ui.painter().image(
                            texture.id(),
                            draw_rect,
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );

                        let label_text = format!("{fps:.0} fps · {width}x{height}");
                        let label_pos = Pos2::new(v_rect.min.x + 8.0, v_rect.max.y - 20.0);
                        ui.painter().rect_filled(
                            Rect::from_min_size(label_pos - vec2(3.0, 2.0), vec2(120.0, 16.0)),
                            CornerRadius::same(6),
                            Color32::from_black_alpha(180),
                        );
                        ui.painter().text(
                            label_pos,
                            Align2::LEFT_TOP,
                            label_text,
                            FontId::new(11.0, theme::mono()),
                            Color32::WHITE,
                        );
                    } else {
                        let msg = match &status {
                            VideoStatus::Waiting => i18n::t(Key::SettingsVideoWaiting).to_string(),
                            VideoStatus::Stalled => i18n::t(Key::SettingsVideoStalled).to_string(),
                            VideoStatus::Error(e) => i18n::dash_video_error(e),
                            _ => i18n::t(Key::DashVideoOff).to_string(),
                        };
                        ui.painter().text(
                            v_rect.center(),
                            Align2::CENTER_CENTER,
                            msg,
                            FontId::proportional(12.0),
                            colors.fg_muted,
                        );
                    }

                    let btn_rect = Rect::from_min_size(
                        Pos2::new(v_rect.max.x - 66.0, v_rect.min.y + 6.0),
                        vec2(60.0, 22.0),
                    );
                    let btn = egui::Button::new(
                        RichText::new(i18n::t(Key::DashVideoExpand))
                            .size(11.0)
                            .strong()
                            .color(colors.fg_on_solid),
                    )
                    .fill(Color32::from_black_alpha(180))
                    .corner_radius(CornerRadius::same(6));
                    if ui.put(btn_rect, btn).clicked() {
                        state.video_swapped = true;
                    }
                });
        }
    });
}

fn render_teknofest_widget(
    ui: &mut Ui,
    rect: Rect,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    colors: &ThemeColors,
) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        let inner_w = non_neg(rect.width() - 26.0);
        let inner_h = non_neg(rect.height() - 26.0);
        let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));
            egui::ScrollArea::vertical()
                .id_salt("widget_teknofest_scroll")
                .max_height(inner_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::DashTeknofestTitle))
                                .font(theme::font_card_title())
                                .color(colors.fg_muted),
                        );
                        ui.add_space(8.0);

                        let total_wp = snapshot
                            .mission_on_vehicle
                            .as_ref()
                            .map(|m| m.len())
                            .unwrap_or(0);
                        let current_wp = snapshot.mission_current_seq.unwrap_or(0);
                        let dist_m: Option<f32> = match (
                            snapshot.telemetry.lat,
                            snapshot.telemetry.lon,
                            snapshot.mission_on_vehicle.as_ref(),
                            snapshot.mission_current_seq,
                        ) {
                            (Some(v_lat), Some(v_lon), Some(items), Some(seq)) => {
                                items.get(seq as usize).and_then(|item| {
                                    let i_lat = item.lat();
                                    let i_lon = item.lon();
                                    if i_lat != 0.0 || i_lon != 0.0 {
                                        let dlat = (i_lat - v_lat).to_radians();
                                        let dlon = (i_lon - v_lon).to_radians();
                                        let lat1 = v_lat.to_radians();
                                        let lat2 = i_lat.to_radians();
                                        let a = (dlat / 2.0).sin().powi(2)
                                            + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
                                        let c = 2.0_f64 * a.sqrt().atan2((1.0_f64 - a).sqrt());
                                        Some((6_371_000.0_f64 * c) as f32)
                                    } else {
                                        None
                                    }
                                })
                            }
                            _ => None,
                        };

                        if total_wp > 0 {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::DashTargetWaypoint))
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(format!("WP {current_wp} / {total_wp}"))
                                        .size(13.0)
                                        .strong()
                                        .color(colors.info),
                                );
                            });

                            let dist_str = dist_m
                                .map(|d| {
                                    let (val, unit) = settings.alt_unit.format(d);
                                    format!("{val} {unit}")
                                })
                                .unwrap_or_else(|| "—".to_string());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::t(Key::DashRemainingDist))
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                );
                                ui.label(
                                    RichText::new(dist_str).size(13.0).strong().color(colors.fg),
                                );
                            });

                            let pct = (current_wp as f32 / total_wp as f32).clamp(0.0, 1.0);
                            ui.add(egui::ProgressBar::new(pct).show_percentage());
                        } else {
                            ui.label(
                                RichText::new(i18n::t(Key::DashNoMissionUploaded))
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            );
                        }
                    });
                });
        });
        shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
    });
}

fn render_test_flight_telemetry_widget(
    ui: &mut Ui,
    rect: Rect,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        let inner_w = non_neg(rect.width() - 26.0);
        let inner_h = non_neg(rect.height() - 26.0);
        let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));
            egui::ScrollArea::vertical()
                .id_salt("widget_test_flight_telemetry_scroll")
                .max_height(inner_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::DashTestTelemetryTitle))
                                .font(theme::font_card_title())
                                .color(colors.fg_muted),
                        );
                        ui.separator();

                        // EKF
                        ui.label(
                            RichText::new(i18n::t(Key::DashEkfVibration))
                                .size(12.0)
                                .strong()
                                .color(colors.fg_muted),
                        );
                        let ekf_flags = snapshot.telemetry.ekf_flags.unwrap_or(0);
                        let ekf_ok = (ekf_flags & 0x01) != 0;
                        let ekf_color = if ekf_ok { colors.ok } else { colors.warn };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if ekf_ok {
                                    i18n::t(Key::DashEkfNormal)
                                } else {
                                    i18n::t(Key::DashEkfWarning)
                                })
                                .size(12.0)
                                .color(ekf_color),
                            );
                            if let Some(var) = snapshot.telemetry.ekf_variance_max {
                                ui.label(
                                    RichText::new(i18n::dash_ekf_variance(var))
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                );
                            }
                        });

                        ui.separator();
                        // GPS
                        ui.label(
                            RichText::new(i18n::t(Key::DashGpsStatus))
                                .size(12.0)
                                .strong()
                                .color(colors.fg_muted),
                        );
                        let fix = snapshot.telemetry.gps_fix.as_deref().unwrap_or("—");
                        let sats = snapshot
                            .telemetry
                            .satellites
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| "—".to_string());
                        let hdop_str = snapshot
                            .telemetry
                            .hdop
                            .map(|h| format!(" · HDOP: {h:.2}"))
                            .unwrap_or_default();
                        ui.label(
                            RichText::new(i18n::dash_gps_status_line(fix, &sats, &hdop_str))
                                .size(12.0)
                                .color(colors.fg),
                        );

                        ui.separator();
                        // Link
                        ui.label(
                            RichText::new(i18n::t(Key::DashLinkStats))
                                .size(12.0)
                                .strong()
                                .color(colors.fg_muted),
                        );
                        if let Some(stats) = &snapshot.link_stats {
                            let loss_pct = stats.loss_percent;
                            let loss_color = if loss_pct > 10.0 {
                                colors.danger
                            } else if loss_pct > 2.0 {
                                colors.warn
                            } else {
                                colors.ok
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(i18n::dash_loss_pct(loss_pct))
                                        .size(12.0)
                                        .color(loss_color),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "TX: {} · RX: {}",
                                        stats.tx_packets, stats.rx_packets
                                    ))
                                    .size(12.0)
                                    .color(colors.fg_muted),
                                );
                            });
                        } else {
                            ui.label(
                                RichText::new(i18n::t(Key::NoData))
                                    .size(12.0)
                                    .color(colors.fg_muted),
                            );
                        }

                        ui.separator();
                        // Batarya
                        ui.label(
                            RichText::new(i18n::t(Key::DashPower))
                                .size(12.0)
                                .strong()
                                .color(colors.fg_muted),
                        );
                        let volt = snapshot
                            .telemetry
                            .battery_voltage_v
                            .map(|v| format!("{v:.2} V"))
                            .unwrap_or_else(|| "—".to_string());
                        let curr = snapshot
                            .telemetry
                            .battery_current_a
                            .map(|a| format!("{a:.1} A"))
                            .unwrap_or_else(|| "—".to_string());
                        let rem = snapshot
                            .telemetry
                            .battery_remaining_pct
                            .map(|r| format!("{r}%"))
                            .unwrap_or_else(|| "—".to_string());
                        ui.label(
                            RichText::new(format!("{volt} · {curr} · {rem}"))
                                .size(12.0)
                                .color(colors.fg),
                        );
                    });
                });
        });
        shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
    });
}

fn render_test_flight_log_widget(
    ui: &mut Ui,
    rect: Rect,
    state: &mut FlyPageState,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        let inner_w = non_neg(rect.width() - 26.0);
        let inner_h = non_neg(rect.height() - 26.0);
        let card_resp = shared::float_card_frame(colors).show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::t(Key::DashEventLogTitle))
                            .font(theme::font_card_title())
                            .color(colors.fg_muted),
                    );
                    ui.add_space(8.0);

                    let chips = [
                        (EventLogFilter::All, i18n::t(Key::DashLogFilterAll)),
                        (EventLogFilter::Critical, i18n::t(Key::MessagesFilterCrit)),
                        (EventLogFilter::Warning, i18n::t(Key::MessagesFilterWarn)),
                        (EventLogFilter::Info, i18n::t(Key::MessagesFilterInfo)),
                    ];
                    for (flt, label) in chips {
                        let is_active = state.event_log_filter == flt;
                        if ui.selectable_label(is_active, label).clicked() {
                            state.event_log_filter = flt;
                        }
                    }
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .id_salt("widget_test_flight_log_scroll")
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let filtered_events =
                            snapshot
                                .events
                                .iter()
                                .filter(|e| match state.event_log_filter {
                                    EventLogFilter::All => true,
                                    EventLogFilter::Critical => matches!(
                                        e.severity,
                                        lunar_app::session::EventSeverity::Emergency
                                            | lunar_app::session::EventSeverity::Alert
                                            | lunar_app::session::EventSeverity::Critical
                                    ),
                                    EventLogFilter::Warning => matches!(
                                        e.severity,
                                        lunar_app::session::EventSeverity::Error
                                            | lunar_app::session::EventSeverity::Warning
                                    ),
                                    EventLogFilter::Info => matches!(
                                        e.severity,
                                        lunar_app::session::EventSeverity::Notice
                                            | lunar_app::session::EventSeverity::Info
                                            | lunar_app::session::EventSeverity::Debug
                                    ),
                                });

                        let mut count = 0;
                        for ev in filtered_events {
                            count += 1;
                            let col = match ev.severity {
                                lunar_app::session::EventSeverity::Emergency
                                | lunar_app::session::EventSeverity::Alert
                                | lunar_app::session::EventSeverity::Critical => colors.danger,
                                lunar_app::session::EventSeverity::Error
                                | lunar_app::session::EventSeverity::Warning => colors.warn,
                                _ => colors.fg,
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{:?}", ev.severity))
                                        .size(10.0)
                                        .color(col),
                                );
                                ui.label(RichText::new(&ev.text).size(11.0).color(colors.fg));
                            });
                        }
                        if count == 0 {
                            ui.label(
                                RichText::new(i18n::t(Key::DashNoEvents))
                                    .size(11.0)
                                    .color(colors.fg_muted),
                            );
                        }
                    });
            });
        });
        shared::paint_overlay_top_highlight(ui.painter(), card_resp.response.rect, 10.0, colors);
    });
}
