//! Flight mode selector menu for ArduCopter modes.

use egui::{CornerRadius, Frame, Id, Margin, Order, Pos2, Rect, RichText, Stroke, Ui};
use lunar_core::vehicle::COPTER_MODES;

use crate::icons;
use crate::theme::ThemeColors;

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

    let mut selected_mode = None;
    let menu_width = 300.0;
    let menu_pos = Pos2::new(btn_rect.max.x + 8.0, btn_rect.min.y);

    let area_response = egui::Area::new(Id::new("mode_menu_popup"))
        .order(Order::Foreground)
        .fixed_pos(menu_pos)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(menu_width);
                    ui.set_max_height(480.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Uçuş modu")
                                .font(crate::theme::font_value())
                                .color(colors.fg),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(
                                    RichText::new(icons::CLOSE)
                                        .size(12.0)
                                        .color(colors.fg_muted),
                                )
                                .clicked()
                            {
                                *is_open = false;
                            }
                        });
                    });

                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);

                    egui::ScrollArea::vertical()
                        .id_salt("mode_menu_scroll")
                        .max_height(420.0)
                        .show(ui, |ui| {
                            // 1. Primary modes
                            ui.label(
                                RichText::new("Sık kullanılan modlar")
                                    .size(12.0)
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
                                    .size(12.0)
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
    id: u32,
    name: &str,
    is_active: bool,
    colors: &ThemeColors,
) -> bool {
    let mut clicked = false;
    let hint = mode_hint(name);

    let bg_color = if is_active {
        colors.info_bg
    } else {
        egui::Color32::TRANSPARENT
    };

    let frame = Frame::NONE
        .fill(bg_color)
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 6));

    let response = frame.show(ui, |ui| {
        ui.set_width(ui.available_width().max(0.0));
        ui.horizontal(|ui| {
            let check_icon = if is_active { icons::CHECK } else { " " };
            ui.label(
                RichText::new(check_icon)
                    .size(14.0)
                    .strong()
                    .color(if is_active {
                        colors.info
                    } else {
                        colors.fg_muted
                    }),
            );

            ui.vertical(|ui| {
                let name_color = if is_active { colors.info } else { colors.fg };
                ui.label(RichText::new(name).size(14.0).strong().color(name_color));
                if let Some(h) = hint {
                    ui.label(RichText::new(h).size(12.0).color(colors.fg_muted));
                }
            });
        });
    });

    let interact = ui.interact(
        response.response.rect,
        Id::new(format!("mode_item_{id}")),
        egui::Sense::click(),
    );
    if interact.clicked() {
        clicked = true;
    }

    clicked
}
