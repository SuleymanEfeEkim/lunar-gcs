//! Centered floating pill navigation bar for switching top-level pages.

use egui::{CornerRadius, FontId, Id, Pos2, Rect, Shape, Stroke, Ui, vec2};
use lunar_app::auth::Role;

use crate::i18n::{self, Key};
use crate::icons;
use crate::pages::Page;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::pill_nav_item;

#[derive(Clone, Copy)]
struct NavPillSlideState {
    last_page: Page,
    from_rel_x: f32,
    from_w: f32,
    cur_rel_x: f32,
    cur_w: f32,
    target_rel_x: f32,
    target_w: f32,
    started_at: Option<f64>,
    last_icons_only: bool,
    last_pad_x_bits: u32,
}

impl Default for NavPillSlideState {
    fn default() -> Self {
        Self {
            last_page: Page::Fly,
            from_rel_x: 0.0,
            from_w: 0.0,
            cur_rel_x: 0.0,
            cur_w: 0.0,
            target_rel_x: 0.0,
            target_w: 0.0,
            started_at: None,
            last_icons_only: false,
            last_pad_x_bits: 0,
        }
    }
}

/// Stable egui `Id` storing the center X coordinate of a navigation tab for transition sweeps.
pub fn nav_tab_x_id(page: Page) -> Id {
    let key: u8 = match page {
        Page::Fly => 0,
        Page::Plan => 1,
        Page::Weather => 2,
        Page::Setup => 3,
        Page::Parameters => 4,
        Page::Analysis => 5,
        Page::Simulation => 6,
        Page::Plugins => 7,
        Page::Settings => 8,
    };
    Id::new(("lunar_nav_tab_x", key))
}

const PAGES: [(Page, &str, Key, Key); 9] = [
    (Page::Fly, icons::FLY, Key::NavFly, Key::NavFlyHint),
    (Page::Plan, icons::PLAN, Key::NavPlan, Key::NavPlanHint),
    (
        Page::Weather,
        egui_phosphor::regular::CLOUD_SUN,
        Key::NavWeather,
        Key::NavWeatherHint,
    ),
    (Page::Setup, icons::SETUP, Key::NavSetup, Key::NavSetupHint),
    (
        Page::Parameters,
        icons::PARAMS,
        Key::NavParams,
        Key::NavParamsHint,
    ),
    (
        Page::Analysis,
        icons::ANALYSIS,
        Key::NavAnalysis,
        Key::NavAnalysisHint,
    ),
    (
        Page::Simulation,
        icons::SIMULATION,
        Key::NavSimulation,
        Key::NavSimulationHint,
    ),
    (
        Page::Plugins,
        icons::PLUGINS,
        Key::NavPlugins,
        Key::NavPluginsHint,
    ),
    (
        Page::Settings,
        icons::SETTINGS,
        Key::SettingsTitle,
        Key::NavSettingsHint,
    ),
];

const fn page_demo_key(page: Page) -> &'static str {
    match page {
        Page::Fly => "nav.fly",
        Page::Plan => "nav.plan",
        Page::Weather => "nav.weather",
        Page::Setup => "nav.setup",
        Page::Parameters => "nav.params",
        Page::Analysis => "nav.analysis",
        Page::Simulation => "nav.sim",
        Page::Plugins => "nav.plugins",
        Page::Settings => "nav.settings",
    }
}

fn is_hidden(page: Page, role: Option<Role>) -> bool {
    match role {
        Some(Role::Moderator | Role::Viewer) => {
            matches!(
                page,
                Page::Setup | Page::Parameters | Page::Simulation | Page::Plugins
            )
        }
        _ => false,
    }
}

/// Computes the exact pixel width of the pill navigation bar for centering/layout.
pub fn pill_nav_width(
    ui: &Ui,
    role: Option<Role>,
    icons_only: bool,
    pad_x: f32,
    colors: &ThemeColors,
) -> f32 {
    let icon_font = FontId::new(15.0, egui::FontFamily::Proportional);
    let mut items_w = 0.0_f32;
    let mut count = 0_usize;

    for (page, icon, label_key, _) in PAGES {
        if is_hidden(page, role) {
            continue;
        }
        count += 1;
        let display_label = if icons_only { "" } else { i18n::t(label_key) };
        let measure_label = ui
            .painter()
            .layout_no_wrap(
                display_label.to_string(),
                theme::font_body_semibold(),
                colors.fg,
            )
            .size()
            .x;
        // Must match `shared::pill_nav_item`: icon gap only when a label follows.
        let icon_gap = if display_label.is_empty() { 0.0 } else { 6.0 };
        let icon_w = if !icon.is_empty() {
            ui.painter()
                .layout_no_wrap(icon.to_string(), icon_font.clone(), colors.fg)
                .size()
                .x
                + icon_gap
        } else {
            0.0
        };
        items_w += pad_x * 2.0 + icon_w + measure_label;
    }

    let gaps = if count > 1 {
        (count - 1) as f32 * 2.0
    } else {
        0.0
    };
    // 4 px inner margin each side + 1 px stroke each side
    items_w + gaps + 8.0 + 2.0
}

pub fn render_pill_nav(
    ui: &mut Ui,
    current_page: &mut Page,
    role: Option<Role>,
    icons_only: bool,
    pad_x: f32,
    colors: &ThemeColors,
) {
    if is_hidden(*current_page, role) {
        *current_page = Page::Fly;
    }

    egui::Frame::NONE
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                let highlight_idx = ui.painter().add(Shape::Noop);
                let mut first_x: Option<f32> = None;
                let mut active_rect: Option<Rect> = None;

                for (page, icon, label_key, hint_key) in PAGES {
                    if is_hidden(page, role) {
                        continue;
                    }
                    let label = i18n::t(label_key);
                    let hint = i18n::t(hint_key);
                    let is_selected = *current_page == page;
                    let item_label = if icons_only { "" } else { label };
                    let tooltip = if icons_only {
                        format!("{label} — {hint}")
                    } else {
                        hint.to_string()
                    };

                    let resp = pill_nav_item(ui, colors, icon, item_label, is_selected, pad_x)
                        .on_hover_text(tooltip);
                    if first_x.is_none() {
                        first_x = Some(resp.rect.min.x);
                    }
                    let tab_rect = resp.rect;
                    crate::demo::mark(ui.ctx(), page_demo_key(page), tab_rect);
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(nav_tab_x_id(page), tab_rect.center().x);
                    });

                    if resp.clicked() {
                        *current_page = page;
                    }
                    if *current_page == page {
                        active_rect = Some(tab_rect);
                    }
                }

                if let (Some(base_x), Some(target_rect)) = (first_x, active_rect) {
                    let target_rel_x = target_rect.min.x - base_x;
                    let target_w = target_rect.width();
                    let slide_id = Id::new("nav_pill_slide_state");
                    let pad_bits = pad_x.to_bits();
                    let now = ui.ctx().input(|i| i.time);
                    const NAV_SLIDE_SECS: f64 = 0.220;

                    let (draw_rel_x, draw_w) = if theme::reduce_motion() {
                        ui.ctx()
                            .data_mut(|d| d.remove_temp::<NavPillSlideState>(slide_id));
                        (target_rel_x, target_w)
                    } else {
                        let mut st = ui
                            .ctx()
                            .data(|d| d.get_temp::<NavPillSlideState>(slide_id))
                            .filter(|s| {
                                s.last_icons_only == icons_only && s.last_pad_x_bits == pad_bits
                            })
                            .unwrap_or(NavPillSlideState {
                                last_page: *current_page,
                                from_rel_x: target_rel_x,
                                from_w: target_w,
                                cur_rel_x: target_rel_x,
                                cur_w: target_w,
                                target_rel_x,
                                target_w,
                                started_at: None,
                                last_icons_only: icons_only,
                                last_pad_x_bits: pad_bits,
                            });

                        if st.last_page != *current_page {
                            st.last_page = *current_page;
                            st.from_rel_x = st.cur_rel_x;
                            st.from_w = st.cur_w;
                            st.target_rel_x = target_rel_x;
                            st.target_w = target_w;
                            st.started_at = Some(now);
                        } else if st.started_at.is_some() {
                            st.target_rel_x = target_rel_x;
                            st.target_w = target_w;
                        }

                        if let Some(started) = st.started_at {
                            let elapsed = (now - started).max(0.0);
                            if elapsed < NAV_SLIDE_SECS {
                                let raw_t = (elapsed / NAV_SLIDE_SECS) as f32;
                                let eased = theme::ease_out_quint(raw_t);
                                st.cur_rel_x = egui::lerp(st.from_rel_x..=st.target_rel_x, eased);
                                st.cur_w = egui::lerp(st.from_w..=st.target_w, eased);
                                ui.ctx().request_repaint();
                            } else {
                                st.started_at = None;
                                st.cur_rel_x = target_rel_x;
                                st.cur_w = target_w;
                            }
                        } else {
                            st.cur_rel_x = target_rel_x;
                            st.cur_w = target_w;
                        }

                        let out = (st.cur_rel_x, st.cur_w);
                        ui.ctx().data_mut(|d| d.insert_temp(slide_id, st));
                        out
                    };

                    let pill_rect = Rect::from_min_size(
                        Pos2::new(base_x + draw_rel_x, target_rect.min.y),
                        vec2(draw_w, target_rect.height()),
                    );
                    if ui.is_rect_visible(pill_rect) {
                        let mut shapes = Vec::with_capacity(3);
                        shapes.push(Shape::rect_filled(
                            pill_rect,
                            CornerRadius::same(255),
                            colors.moon_soft,
                        ));
                        let ul_inset = (pad_x - 2.0).min(pill_rect.width() * 0.25);
                        let ul_x0 = pill_rect.min.x + ul_inset;
                        let ul_x1 = pill_rect.max.x - ul_inset;
                        if ul_x1 > ul_x0 {
                            let glow_rect = Rect::from_min_max(
                                Pos2::new(ul_x0 - 2.0, pill_rect.max.y - 5.0),
                                Pos2::new(ul_x1 + 2.0, pill_rect.max.y - 1.0),
                            );
                            shapes.push(Shape::rect_filled(
                                glow_rect,
                                CornerRadius::same(2),
                                colors.moon_soft,
                            ));
                            let ul_rect = Rect::from_min_max(
                                Pos2::new(ul_x0, pill_rect.max.y - 4.0),
                                Pos2::new(ul_x1, pill_rect.max.y - 2.2),
                            );
                            shapes.push(Shape::rect_filled(
                                ul_rect,
                                CornerRadius::same(1),
                                colors.moon,
                            ));
                        }
                        ui.painter().set(highlight_idx, Shape::Vec(shapes));
                    }
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn test_nav_tab_x_ids_are_unique() {
        let ids: HashSet<Id> = PAGES.iter().map(|(p, _, _, _)| nav_tab_x_id(*p)).collect();
        assert_eq!(ids.len(), PAGES.len());
    }
}
