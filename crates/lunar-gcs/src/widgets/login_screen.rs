//! Login and initial admin account creation screen.

use egui::{
    Align2, Area, Color32, CornerRadius, FontId, Frame, Id, Margin, Order, Rect, RichText, Stroke,
    StrokeKind, TextEdit, Ui, pos2, vec2,
};
use lunar_app::auth::{Role, UserStore};
use lunar_app::session::Session;
use lunar_app::settings::AppSettings;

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
            "Şifreyi gizle"
        } else {
            "Şifreyi göster"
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
        Stroke::new(2.0_f32, colors.accent)
    } else {
        Stroke::new(1.0_f32, colors.border)
    };
    ui.painter()
        .rect_stroke(box_rect, CornerRadius::same(6), stroke, StrokeKind::Inside);

    edit_res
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
    let is_narrow = total_width < 800.0_f32;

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

    // Full canvas background
    let full_rect = Rect::from_min_size(start_pos, vec2(total_width, total_height));
    ui.painter()
        .rect_filled(full_rect, CornerRadius::ZERO, colors.bg);
    ui.allocate_rect(full_rect, egui::Sense::hover());

    let form_width = if is_narrow {
        340.0_f32.min((total_width - 80.0_f32).max(240.0_f32))
    } else {
        340.0_f32
    };

    let shadow_alpha = if colors.bg.r() < 128 { 40 } else { 18 };
    let ctx = ui.ctx().clone();

    Area::new(Id::new("login_centered_card"))
        .order(Order::Middle)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(&ctx, |ui| {
            Frame::NONE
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
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                        let mut left_rect_opt = None;
                        let mut div_x = 0.0_f32;

                        if !is_narrow {
                            let left_resp = ui.allocate_ui_with_layout(
                                vec2(280.0, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(280.0);
                                    ui.spacing_mut().item_spacing.y = 0.0;

                                    ui.label(
                                        RichText::new("LunarUAV")
                                            .font(FontId::new(20.0_f32, theme::semibold()))
                                            .color(colors.fg),
                                    );
                                    ui.add_space(4.0_f32);
                                    ui.label(
                                        RichText::new("Yer kontrol istasyonu")
                                            .font(theme::font_body())
                                            .color(colors.fg_muted),
                                    );

                                    ui.add_space(20.0_f32);
                                    ui.label(
                                        RichText::new("Bu istasyonda kullanıcı girişi açık")
                                            .font(theme::font_body_semibold())
                                            .color(colors.fg),
                                    );
                                    ui.add_space(6.0_f32);
                                    ui.label(
                                        RichText::new(
                                            "Rolünüz araca hangi komutları gönderebileceğinizi belirler. \
                                             Yetkiniz olmayan komutlar araca hiç gönderilmez.",
                                        )
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                    );

                                    ui.add_space(12.0_f32);

                                    let roles: [(&str, &str); 3] = [
                                        (
                                            "Yönetici",
                                            "Tüm komutlar, kurulum, parametreler ve kullanıcılar",
                                        ),
                                        ("Moderatör", "Görevi başlatma, duraklatma, RTL ve iniş"),
                                        ("Seyirci", "Yalnızca izleme: harita, telemetri, mesajlar"),
                                    ];

                                    for (idx, (role_name, role_desc)) in roles.iter().enumerate() {
                                        if idx > 0 {
                                            let (sep_rect, _) = ui.allocate_exact_size(
                                                vec2(ui.available_width(), 1.0_f32),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().hline(
                                                sep_rect.x_range(),
                                                sep_rect.center().y,
                                                Stroke::new(1.0_f32, colors.border),
                                            );
                                        }
                                        ui.add_space(6.0_f32);
                                        ui.label(
                                            RichText::new(*role_name)
                                                .font(theme::font_body_semibold())
                                                .color(colors.fg),
                                        );
                                        ui.add_space(2.0_f32);
                                        ui.label(
                                            RichText::new(*role_desc)
                                                .font(theme::font_meta())
                                                .color(colors.fg_muted),
                                        );
                                        ui.add_space(6.0_f32);
                                    }

                                    ui.add_space(14.0_f32);
                                    ui.label(
                                        RichText::new(format!(
                                            "Sürüm {}",
                                            env!("CARGO_PKG_VERSION")
                                        ))
                                        .font(FontId::new(11.5_f32, theme::mono()))
                                        .color(colors.fg_muted),
                                    );
                                    ui.add_space(2.0_f32);
                                    ui.label(
                                        RichText::new("Her giriş ve komut denetim kaydına yazılır.")
                                            .font(theme::font_meta())
                                            .color(colors.fg_muted),
                                    );
                                },
                            );
                            left_rect_opt = Some(left_resp.response.rect);

                            ui.add_space(24.0_f32);
                            div_x = ui.cursor().min.x;
                            ui.add_space(25.0_f32);
                        }

                        let right_resp = ui.allocate_ui_with_layout(
                            vec2(form_width, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(form_width);
                                // All vertical gaps in the form are explicit add_space calls.
                                ui.spacing_mut().item_spacing.y = 0.0;

                                if is_narrow {
                                    ui.label(
                                        RichText::new("LunarUAV · Yer kontrol istasyonu")
                                            .font(theme::font_meta())
                                            .color(colors.fg_muted),
                                    );
                                    ui.add_space(8.0_f32);
                                }

                                let title_text = if !has_admin {
                                    "İlk yönetici hesabı"
                                } else {
                                    "Giriş yap"
                                };
                                ui.label(
                                    RichText::new(title_text)
                                        .font(FontId::new(18.0_f32, theme::semibold()))
                                        .color(colors.fg),
                                );

                                ui.add_space(6.0_f32);
                                let subtitle_text = if !has_admin {
                                    "Kullanıcı girişi açıldı ama henüz hesap yok. Bu hesap diğer kullanıcıları ekler ve tüm komutları gönderebilir."
                                } else {
                                    "Bu istasyonda kayıtlı kullanıcı adınız ve şifreniz."
                                };
                                ui.label(
                                    RichText::new(subtitle_text)
                                        .font(theme::font_body())
                                        .color(colors.fg_muted),
                                );

                                ui.add_space(20.0_f32);

                                // Fields
                                let user_res = render_text_field(
                                    ui,
                                    "Kullanıcı adı",
                                    &mut state.username,
                                    None,
                                    None,
                                    is_first_frame,
                                    form_width,
                                    colors,
                                );

                                ui.add_space(14.0_f32);
                                let pw_res = render_text_field(
                                    ui,
                                    "Şifre",
                                    &mut state.password,
                                    Some(!state.show_password),
                                    Some(&mut state.show_password),
                                    false,
                                    form_width,
                                    colors,
                                );

                                let mut pw2_res = None;
                                if !has_admin {
                                    ui.add_space(14.0_f32);
                                    let res = render_text_field(
                                        ui,
                                        "Şifre (tekrar)",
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
                                        b.is_ascii_alphanumeric()
                                            || b == b'.'
                                            || b == b'_'
                                            || b == b'-'
                                    });
                                let chk_pw = state.password.chars().count() >= 8;
                                let chk_match = !state.password.is_empty()
                                    && state.password == state.password2;

                                if !has_admin {
                                    ui.add_space(12.0_f32);

                                    let items: [(bool, &str); 3] = [
                                        (
                                            chk_user,
                                            "Kullanıcı adı 3–32 karakter: harf, rakam, . _ -",
                                        ),
                                        (chk_pw, "Şifre en az 8 karakter"),
                                        (chk_match, "Şifreler aynı"),
                                    ];

                                    for (satisfied, label) in items {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0_f32;
                                            let (icon, icon_color, text_color) = if satisfied {
                                                (crate::icons::CHECK, colors.ok, colors.fg)
                                            } else {
                                                (
                                                    crate::icons::MINUS,
                                                    colors.fg_muted,
                                                    colors.fg_muted,
                                                )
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
                                        ui.add_space(4.0_f32);
                                    }
                                }

                                // Error strip (only after a submit)
                                if let Some(err) = &state.error {
                                    ui.add_space(12.0_f32);
                                    shared::callout(
                                        ui,
                                        colors,
                                        BadgeTone::Danger,
                                        crate::icons::WARNING,
                                        err,
                                    );
                                }

                                // Primary button (accent)
                                ui.add_space(20.0_f32);

                                let button_enabled = if !has_admin {
                                    chk_user && chk_pw && chk_match
                                } else {
                                    !state.username.trim().is_empty() && !state.password.is_empty()
                                };

                                let btn_text = if !has_admin {
                                    "Hesabı oluştur ve giriş yap"
                                } else {
                                    "Giriş yap"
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

                                if has_admin {
                                    ui.add_space(12.0_f32);
                                    ui.label(
                                        RichText::new(
                                            "Şifrenizi unuttuysanız istasyon yöneticisine başvurun.",
                                        )
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                    );
                                }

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
                            },
                        );

                        if let Some(left_rect) = left_rect_opt {
                            let top = left_rect.min.y.min(right_resp.response.rect.min.y);
                            let bottom = left_rect.max.y.max(right_resp.response.rect.max.y);
                            ui.painter().vline(
                                div_x,
                                top..=bottom,
                                Stroke::new(1.0_f32, colors.border),
                            );
                        }
                    });
                });
        });

    if action_submitted {
        let username = state.username.trim().to_string();
        let pw1 = std::mem::take(&mut state.password);
        let pw2 = std::mem::take(&mut state.password2);

        if !has_admin {
            if pw1 != pw2 {
                state.error = Some("Şifreler aynı değil".to_string());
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
}
