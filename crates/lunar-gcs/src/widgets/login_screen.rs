//! Login and initial admin account creation screen.

use egui::{
    Align2, Area, Color32, CornerRadius, FontId, Frame, Id, Margin, Order, Rect, RichText, Stroke,
    StrokeKind, TextEdit, Ui, pos2, vec2,
};
use lunar_app::auth::{Role, UserStore};
use lunar_app::session::Session;
use lunar_app::settings::AppSettings;

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, BadgeTone};

/// Form state for login and admin creation screen.
/// No `Debug`: the struct holds typed passwords and must never be logged.
#[derive(Clone, Default)]
pub struct LoginScreenState {
    pub username: String,
    pub password: String,
    pub password2: String,
    pub error: Option<String>,
    pub show_password: bool,
}

/// Helper to render an input field inside a 40 px box with border, focus ring, and optional eye toggle.
#[allow(clippy::too_many_arguments)]
fn render_text_field(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    password_mask: Option<bool>,
    show_password: Option<&mut bool>,
    request_focus: bool,
    form_width: f32,
    colors: &ThemeColors,
) -> egui::Response {
    ui.label(
        RichText::new(label)
            .font(FontId::new(12.0_f32, theme::semibold()))
            .color(colors.fg_muted),
    );
    ui.add_space(4.0_f32);

    let (box_rect, box_res) =
        ui.allocate_exact_size(vec2(form_width, 40.0_f32), egui::Sense::click());
    ui.painter()
        .rect_filled(box_rect, CornerRadius::same(6), colors.surface2);

    let has_eye = show_password.is_some();
    let edit_rect = if has_eye {
        Rect::from_min_max(
            pos2(box_rect.min.x + 12.0_f32, box_rect.min.y + 8.0_f32),
            pos2(box_rect.max.x - 38.0_f32, box_rect.max.y - 8.0_f32),
        )
    } else {
        Rect::from_min_max(
            pos2(box_rect.min.x + 12.0_f32, box_rect.min.y + 8.0_f32),
            pos2(box_rect.max.x - 12.0_f32, box_rect.max.y - 8.0_f32),
        )
    };

    let mut edit = TextEdit::singleline(value).frame(false);
    if let Some(mask) = password_mask {
        edit = edit.password(mask);
    }
    let edit_res = ui.put(edit_rect, edit);

    if request_focus {
        edit_res.request_focus();
    }

    let mut eye_clicked = false;
    let mut eye_hovered = false;
    if let Some(show_pw) = show_password {
        let eye_rect = Rect::from_min_max(
            pos2(box_rect.max.x - 36.0_f32, box_rect.min.y + 4.0_f32),
            pos2(box_rect.max.x - 4.0_f32, box_rect.max.y - 4.0_f32),
        );
        let eye_icon = if *show_pw {
            crate::icons::EYE_SLASH
        } else {
            crate::icons::EYE
        };
        let eye_tooltip = if *show_pw {
            i18n::t(Key::LoginHidePassword)
        } else {
            i18n::t(Key::LoginShowPassword)
        };
        let btn = egui::Button::new(
            RichText::new(eye_icon)
                .size(16.0_f32)
                .color(colors.fg_muted),
        )
        .frame(false);
        let eye_res = ui.put(eye_rect, btn).on_hover_text(eye_tooltip);
        if eye_res.clicked() {
            *show_pw = !*show_pw;
            eye_clicked = true;
        }
        eye_hovered = eye_res.hovered();
    }

    if box_res.clicked() && !eye_clicked && !eye_hovered {
        edit_res.request_focus();
    }

    let is_focused = edit_res.has_focus() || request_focus;
    let stroke = if is_focused {
        Stroke::new(2.0_f32, colors.moon)
    } else {
        Stroke::new(1.0_f32, colors.border)
    };
    ui.painter()
        .rect_stroke(box_rect, CornerRadius::same(6), stroke, StrokeKind::Inside);

    edit_res
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct StarSpec {
    nx: f32,
    ny: f32,
    radius: f32,
    alpha: f32,
}

fn star_hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

fn login_star_specs() -> Vec<StarSpec> {
    const STAR_COUNT: u32 = 60;
    (0..STAR_COUNT)
        .map(|i| {
            let h1 = star_hash(i.wrapping_mul(3).wrapping_add(11));
            let h2 = star_hash(i.wrapping_mul(3).wrapping_add(29));
            let h3 = star_hash(i.wrapping_mul(3).wrapping_add(47));
            let nx = (h1 & 0xFFFF) as f32 / 65535.0;
            let ny = (h2 & 0xFFFF) as f32 / 65535.0;
            let alpha = 0.10 + ((h3 & 0xFF) as f32 / 255.0) * 0.25;
            let radius = if ((h3 >> 8) & 0xF) == 0 {
                1.35
            } else if ((h3 >> 8) & 0x3) == 0 {
                1.0
            } else {
                0.75
            };
            StarSpec {
                nx,
                ny,
                radius,
                alpha,
            }
        })
        .collect()
}

fn paint_login_starfield(painter: &egui::Painter, rect: Rect, colors: &ThemeColors) {
    let dark_factor = ((128.0 - colors.bg.r() as f32) / 128.0).clamp(0.0, 1.0);
    if dark_factor <= 0.01 || !rect.is_positive() {
        return;
    }
    let clipped = painter.with_clip_rect(rect);
    for star in login_star_specs() {
        let pos = pos2(
            rect.min.x + star.nx * rect.width(),
            rect.min.y + star.ny * rect.height(),
        );
        let col = colors.moon.gamma_multiply(star.alpha * dark_factor);
        clipped.circle_filled(pos, star.radius, col);
    }
}

/// Renders the centered login / create-admin card on `bg`. Returns `true` when a user is logged in now.
pub fn render_login_screen(
    ui: &mut Ui,
    state: &mut LoginScreenState,
    session: &Session,
    store: &mut UserStore,
    _settings: &AppSettings,
    colors: &ThemeColors,
) -> bool {
    if session.current_user().is_some() {
        return true;
    }

    let has_admin = store.has_admin();
    let total_width = ui.available_width();
    let total_height = ui.available_height();
    let start_pos = ui.cursor().min;

    let mut action_submitted = false;

    // Check first frame focus initialization
    let focus_id = ui.make_persistent_id("login_first_frame_focus");
    let is_first_frame = ui.data_mut(|d| {
        if d.get_temp::<bool>(focus_id).is_none() {
            d.insert_temp(focus_id, true);
            true
        } else {
            false
        }
    });

    // Full canvas star field over the moonlit window background
    let full_rect = Rect::from_min_size(start_pos, vec2(total_width, total_height));
    paint_login_starfield(ui.painter(), full_rect, colors);
    ui.allocate_rect(full_rect, egui::Sense::hover());

    let card_width = 380.0_f32.min((total_width - 32.0_f32).max(260.0_f32));
    let form_width = (card_width - 48.0_f32).max(200.0_f32);
    let max_inner_h = (total_height - 72.0_f32).max(240.0_f32);

    let shadow_alpha = if colors.bg.r() < 128 { 40 } else { 18 };
    let ctx = ui.ctx().clone();

    Area::new(Id::new("login_centered_card"))
        .order(Order::Middle)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(&ctx, |ui| {
            let card_resp = Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(24))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(shadow_alpha),
                })
                .show(ui, |ui| {
                    ui.set_width(form_width);
                    ui.set_max_width(form_width);

                    egui::ScrollArea::vertical()
                        .id_salt("login_card_scroll")
                        .max_height(max_inner_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(form_width);
                            ui.spacing_mut().item_spacing.y = 0.0;

                            // 64 px Lunar GCS brand mark + app name
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(12.0_f32, 0.0);
                                let (tile_rect, _) = ui.allocate_exact_size(
                                    vec2(64.0_f32, 64.0_f32),
                                    egui::Sense::hover(),
                                );
                                if ui.is_rect_visible(tile_rect) {
                                    ui.painter().rect(
                                        tile_rect,
                                        CornerRadius::same(12),
                                        colors.bg,
                                        Stroke::new(1.0_f32, colors.border),
                                        StrokeKind::Inside,
                                    );
                                    crate::widgets::illustrations::draw_lunar_mark(
                                        ui.painter(),
                                        tile_rect.shrink(6.0_f32),
                                        colors,
                                    );
                                }
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0_f32);
                                    ui.label(
                                        RichText::new("Lunar GCS")
                                            .font(FontId::new(18.0_f32, theme::semibold()))
                                            .color(colors.fg),
                                    );
                                    ui.label(
                                        RichText::new(i18n::t(Key::LoginBrandSubtitle))
                                            .font(theme::font_meta())
                                            .color(colors.fg_muted),
                                    );
                                });
                            });

                            ui.add_space(12.0_f32);

                            let title_text = if !has_admin {
                                i18n::t(Key::LoginCreateAdminTitle)
                            } else {
                                i18n::t(Key::LoginSignInTitle)
                            };
                            ui.label(
                                RichText::new(title_text)
                                    .font(FontId::new(18.0_f32, theme::semibold()))
                                    .color(colors.fg),
                            );

                            ui.add_space(6.0_f32);
                            let subtitle_text = if !has_admin {
                                i18n::t(Key::LoginCreateAdminSubtitle)
                            } else {
                                i18n::t(Key::LoginSignInSubtitle)
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(subtitle_text)
                                        .font(theme::font_body())
                                        .color(colors.fg_muted),
                                )
                                .wrap(),
                            );

                            ui.add_space(16.0_f32);

                            // Full-width inputs
                            let user_res = render_text_field(
                                ui,
                                i18n::t(Key::LoginUsername),
                                &mut state.username,
                                None,
                                None,
                                is_first_frame,
                                form_width,
                                colors,
                            );

                            ui.add_space(12.0_f32);
                            let pw_res = render_text_field(
                                ui,
                                i18n::t(Key::LoginPassword),
                                &mut state.password,
                                Some(!state.show_password),
                                Some(&mut state.show_password),
                                false,
                                form_width,
                                colors,
                            );

                            let mut pw2_res = None;
                            if !has_admin {
                                ui.add_space(12.0_f32);
                                let res = render_text_field(
                                    ui,
                                    i18n::t(Key::LoginPasswordConfirm),
                                    &mut state.password2,
                                    Some(!state.show_password),
                                    Some(&mut state.show_password),
                                    false,
                                    form_width,
                                    colors,
                                );
                                pw2_res = Some(res);
                            }

                            // Checklist (Create mode only)
                            let trimmed_u = state.username.trim();
                            let chk_user = trimmed_u.len() >= 3
                                && trimmed_u.len() <= 32
                                && trimmed_u.bytes().all(|b| {
                                    b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-'
                                });
                            let chk_pw = state.password.chars().count() >= 8;
                            let chk_match =
                                !state.password.is_empty() && state.password == state.password2;

                            if !has_admin {
                                ui.add_space(10.0_f32);

                                let items: [(bool, &str); 3] = [
                                    (chk_user, i18n::t(Key::LoginCheckUsername)),
                                    (chk_pw, i18n::t(Key::LoginCheckPassword)),
                                    (chk_match, i18n::t(Key::LoginCheckMatch)),
                                ];

                                for (satisfied, label) in items {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0_f32;
                                        let (icon, icon_color, text_color) = if satisfied {
                                            (icons::CHECK, colors.ok, colors.fg)
                                        } else {
                                            (icons::MINUS, colors.fg_muted, colors.fg_muted)
                                        };
                                        ui.label(
                                            RichText::new(icon).size(12.0_f32).color(icon_color),
                                        );
                                        ui.label(
                                            RichText::new(label)
                                                .font(theme::font_meta())
                                                .color(text_color),
                                        );
                                    });
                                    ui.add_space(3.0_f32);
                                }
                            }

                            // Error strip (only after a submit)
                            if let Some(err) = &state.error {
                                ui.add_space(12.0_f32);
                                shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
                            }

                            // Full-width accent primary button
                            ui.add_space(16.0_f32);

                            let button_enabled = if !has_admin {
                                chk_user && chk_pw && chk_match
                            } else {
                                !state.username.trim().is_empty() && !state.password.is_empty()
                            };

                            let btn_text = if !has_admin {
                                i18n::t(Key::LoginCreateAndSignIn)
                            } else {
                                i18n::t(Key::LoginSignInButton)
                            };

                            let (btn_fill, btn_text_color) = if button_enabled {
                                (colors.accent, colors.accent_fg)
                            } else {
                                (
                                    colors.accent.gamma_multiply(0.35),
                                    colors.accent_fg.gamma_multiply(0.55),
                                )
                            };

                            let btn = egui::Button::new(
                                RichText::new(btn_text)
                                    .font(theme::font_body_semibold())
                                    .color(btn_text_color),
                            )
                            .fill(btn_fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(form_width, 40.0_f32));

                            let btn_res = ui.add_enabled(button_enabled, btn);

                            // Quiet footer text
                            ui.add_space(12.0_f32);
                            if has_admin {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(i18n::t(Key::LoginForgotPassword))
                                            .font(theme::font_meta())
                                            .color(colors.fg_muted),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(4.0_f32);
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(i18n::login_footer(env!("CARGO_PKG_VERSION")))
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                )
                                .wrap(),
                            );

                            let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (btn_res.clicked() || enter_pressed) && button_enabled {
                                action_submitted = true;
                            }

                            let tab_pressed = ui.input(|i| i.key_pressed(egui::Key::Tab));
                            let shift_down = ui.input(|i| i.modifiers.shift);
                            if tab_pressed {
                                if !shift_down {
                                    if user_res.has_focus() {
                                        pw_res.request_focus();
                                    } else if pw_res.has_focus() {
                                        if let Some(r) = &pw2_res {
                                            r.request_focus();
                                        } else if button_enabled {
                                            btn_res.request_focus();
                                        }
                                    } else if pw2_res
                                        .as_ref()
                                        .is_some_and(|r| r.has_focus() && button_enabled)
                                    {
                                        btn_res.request_focus();
                                    }
                                } else if let Some(r) = &pw2_res {
                                    if btn_res.has_focus() {
                                        r.request_focus();
                                    } else if r.has_focus() {
                                        pw_res.request_focus();
                                    } else if pw_res.has_focus() {
                                        user_res.request_focus();
                                    }
                                } else if btn_res.has_focus() {
                                    pw_res.request_focus();
                                } else if pw_res.has_focus() {
                                    user_res.request_focus();
                                }
                            }
                        });
                });
            shared::paint_overlay_top_highlight(
                ui.painter(),
                card_resp.response.rect,
                14.0,
                colors,
            );
        });

    if action_submitted {
        let username = state.username.trim().to_string();
        let pw1 = std::mem::take(&mut state.password);
        let pw2 = std::mem::take(&mut state.password2);

        if !has_admin {
            if pw1 != pw2 {
                state.error = Some(i18n::t(Key::LoginPasswordsMismatch).to_string());
                return false;
            }
            match store.create_user(&username, Role::Admin, &pw1) {
                Ok(()) => {
                    if let Err(e) = session.set_auth_required(true, store) {
                        state.error = Some(e.to_string());
                        return false;
                    }
                    match session.login(store, &username, &pw1) {
                        Ok(_) => {
                            state.error = None;
                            true
                        }
                        Err(e) => {
                            state.error = Some(e.to_string());
                            false
                        }
                    }
                }
                Err(e) => {
                    state.error = Some(e.to_string());
                    false
                }
            }
        } else {
            match session.login(store, &username, &pw1) {
                Ok(_) => {
                    state.error = None;
                    true
                }
                Err(e) => {
                    state.error = Some(e.to_string());
                    false
                }
            }
        }
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_login_screen_state_default() {
        let state = LoginScreenState::default();
        assert!(state.username.is_empty());
        assert!(state.password.is_empty());
        assert!(state.password2.is_empty());
        assert_eq!(state.error, None);
        assert!(!state.show_password);
    }

    #[test]
    fn test_login_star_specs_deterministic_and_bounded() {
        let a = login_star_specs();
        let b = login_star_specs();
        assert_eq!(a.len(), 60);
        assert_eq!(a, b);
        for s in &a {
            assert!((0.0..=1.0).contains(&s.nx));
            assert!((0.0..=1.0).contains(&s.ny));
            assert!((0.10..=0.35).contains(&s.alpha));
            assert!(s.radius > 0.0);
        }
    }
}
