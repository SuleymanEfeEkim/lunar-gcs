//! Flight mode selector menu for ArduCopter modes.

use egui::{Align2, CornerRadius, FontId, Id, Key, Pos2, Rect, RichText, Sense, Ui, vec2};
use lunar_core::vehicle::COPTER_MODES;

use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, non_neg};

const PRIMARY_MODES: &[&str] = &[
    "GUIDED",
    "LOITER",
    "POSHOLD",
    "ALT_HOLD",
    "AUTO",
    "RTL",
    "SMART_RTL",
    "LAND",
    "BRAKE",
    "STABILIZE",
];

pub fn mode_hint(mode_name: &str) -> Option<&'static str> {
    match mode_name {
        "GUIDED" => Some("GCS komutlarıyla uçar (Buraya git, kalkış)"),
        "LOITER" => Some("Konumu ve irtifayı GPS ile tutar"),
        "POSHOLD" => Some("Kumandayla uçar, bırakınca durur"),
        "ALT_HOLD" => Some("İrtifayı tutar, konumu tutmaz"),
        "AUTO" => Some("Yüklü görevi uçar"),
        "RTL" => Some("Eve döner ve iner"),
        "SMART_RTL" => Some("Geldiği yoldan eve döner"),
        "LAND" => Some("Bulunduğu yere iner"),
        "BRAKE" => Some("Hemen durur ve yerinde kalır"),
        "STABILIZE" => Some("Elle uçuş, sadece denge"),
        "ACRO" => Some("Elle akro uçuş (deneyimli pilot)"),
        "CIRCLE" => Some("Bir nokta etrafında döner"),
        "DRIFT" => Some("Uçak gibi yönlendirmeli elle uçuş"),
        "SPORT" => Some("Hıza dayalı elle uçuş"),
        "FLIP" => Some("Takla atar (tehlikeli)"),
        "AUTOTUNE" => Some("PID otomatik ayar uçuşu"),
        "THROW" => Some("Fırlatarak kalkış"),
        "GUIDED_NOGPS" => Some("GPS olmadan GCS kontrolü"),
        "FLOWHOLD" => Some("Optik akışla konum tutar"),
        "FOLLOW" => Some("Başka bir aracı takip eder"),
        "ZIGZAG" => Some("Zigzag tarama"),
        "SYSTEMID" => Some("Sistem tanılama (test)"),
        "AUTOROTATE" => Some("Helikopter otorotasyon"),
        "AUTO_RTL" => Some("Görev sonunda eve dönüş"),
        "TURTLE" => Some("Ters dönmüş aracı çevirir"),
        _ => None,
    }
}

pub fn render_mode_menu_popup(
    ctx: &egui::Context,
    is_open: &mut bool,
    btn_rect: Rect,
    current_mode: Option<u32>,
    colors: &ThemeColors,
) -> Option<u32> {
    if !*is_open {
        return None;
    }

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        *is_open = false;
        return None;
    }

    let mut selected_mode = None;
    let screen_rect = ctx.content_rect();
    let menu_width = 300.0_f32.min(non_neg(screen_rect.width() - 32.0).max(220.0));
    let max_popup_h = non_neg(screen_rect.height() - 24.0).min(460.0);
    let menu_x = (btn_rect.max.x + 8.0).clamp(
        screen_rect.min.x + 8.0,
        (screen_rect.max.x - menu_width - 24.0).max(screen_rect.min.x + 8.0),
    );
    let menu_y = btn_rect.min.y.clamp(
        screen_rect.min.y + 8.0,
        (screen_rect.max.y - max_popup_h - 8.0).max(screen_rect.min.y + 8.0),
    );
    let menu_pos = Pos2::new(menu_x, menu_y);

    let area_response = egui::Area::new(Id::new("mode_menu_popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu_pos)
        .show(ctx, |ui| {
            shared::popup_frame(colors)
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(menu_width);
                    ui.set_max_height(max_popup_h);

                    ui.horizontal(|ui| {
                        ui.set_width(menu_width);
                        ui.label(
                            RichText::new("Uçuş modu")
                                .font(FontId::new(16.0, theme::semibold()))
                                .color(colors.fg),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if shared::ghost_close_button(ui, colors).clicked() {
                                *is_open = false;
                            }
                        });
                    });

                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);

                    let scroll_max_h = non_neg(max_popup_h - 54.0);
                    egui::ScrollArea::vertical()
                        .id_salt("mode_menu_scroll")
                        .max_height(scroll_max_h)
                        .show(ui, |ui| {
                            ui.set_width(menu_width);
                            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);

                            // 1. Primary modes
                            ui.label(
                                RichText::new("Sık kullanılan modlar")
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                            ui.add_space(2.0);

                            for &name in PRIMARY_MODES {
                                if let Some(&(id, _)) =
                                    COPTER_MODES.iter().find(|&&(_, n)| n == name)
                                    && render_mode_item(
                                        ui,
                                        id,
                                        name,
                                        current_mode == Some(id),
                                        colors,
                                    )
                                {
                                    selected_mode = Some(id);
                                    *is_open = false;
                                }
                            }

                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(4.0);

                            // 2. Other modes
                            ui.label(
                                RichText::new("Diğer modlar")
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                            ui.add_space(2.0);

                            for &(id, name) in COPTER_MODES {
                                if !PRIMARY_MODES.contains(&name)
                                    && render_mode_item(
                                        ui,
                                        id,
                                        name,
                                        current_mode == Some(id),
                                        colors,
                                    )
                                {
                                    selected_mode = Some(id);
                                    *is_open = false;
                                }
                            }
                        });
                });
        });

    // Close when clicking outside
    if ctx.input(|i| i.pointer.any_pressed())
        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
        && !area_response.response.rect.contains(pos)
        && !btn_rect.contains(pos)
    {
        *is_open = false;
    }

    selected_mode
}

fn render_mode_item(
    ui: &mut Ui,
    _id: u32,
    name: &str,
    is_active: bool,
    colors: &ThemeColors,
) -> bool {
    let hint = mode_hint(name);
    let avail_w = non_neg(ui.available_width()).max(1.0);
    let pad_x = 8.0_f32;
    let icon_slot = 20.0_f32;
    let text_max_w = non_neg(avail_w - pad_x * 2.0 - icon_slot);

    let name_color = if is_active { colors.accent } else { colors.fg };
    let name_galley = ui.painter().layout(
        name.to_string(),
        theme::font_body_semibold(),
        name_color,
        text_max_w,
    );
    let hint_galley = hint.map(|h| {
        ui.painter().layout(
            h.to_string(),
            theme::font_meta(),
            colors.fg_muted,
            text_max_w,
        )
    });

    let content_h = name_galley.size().y + hint_galley.as_ref().map_or(0.0, |g| 2.0 + g.size().y);
    let row_h = (content_h + 10.0).max(32.0);

    let (rect, response) = ui.allocate_exact_size(vec2(avail_w, row_h), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), colors.surface2);
        }

        let text_x = rect.min.x + pad_x + icon_slot;
        let top_y = rect.center().y - content_h * 0.5;

        if is_active {
            ui.painter().text(
                Pos2::new(rect.min.x + pad_x, top_y + name_galley.size().y * 0.5),
                Align2::LEFT_CENTER,
                icons::CHECK,
                FontId::new(13.0, egui::FontFamily::Proportional),
                colors.accent,
            );
        }

        let name_h = name_galley.size().y;
        ui.painter()
            .galley(Pos2::new(text_x, top_y), name_galley, name_color);

        if let Some(hg) = hint_galley {
            ui.painter()
                .galley(Pos2::new(text_x, top_y + name_h + 2.0), hg, colors.fg_muted);
        }
    }

    response.clicked()
}
