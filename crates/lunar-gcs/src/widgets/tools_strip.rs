//! Left tools strip with flight command buttons (disabled in stage N1).

use egui::{Button, RichText, Ui};

use crate::theme::ThemeColors;

#[allow(dead_code)]
pub fn render_tools_strip(ui: &mut Ui, colors: &ThemeColors) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 8.0);

        let tools = [
            ("ARM", "Arm / Disarm"),
            ("Kalkış", "Kalkış"),
            ("İniş", "İniş"),
            ("RTL", "RTL (Eve dönüş)"),
            ("Görev", "Görev başlat"),
            ("Duraklat", "Duraklat (Brake)"),
            ("Mod", "Uçuş modu değiştir"),
        ];

        for (label, _hint) in tools {
            let btn = Button::new(RichText::new(label).size(11.0).color(colors.fg_muted))
                .corner_radius(egui::CornerRadius::ZERO)
                .min_size(egui::vec2(54.0, 48.0));

            let response = ui.add_enabled(false, btn);
            response.on_disabled_hover_text("Komutlar bir sonraki aşamada (N2)");
        }
    });
}
