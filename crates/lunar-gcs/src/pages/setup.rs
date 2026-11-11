//! Kurulum (Setup) page placeholder.

use egui::{RichText, Ui};

use crate::theme::ThemeColors;

pub fn render_setup_page(ui: &mut Ui, colors: &ThemeColors) {
    ui.vertical(|ui| {
        ui.add_space(32.0);
        ui.label(
            RichText::new("Kurulum")
                .size(24.0)
                .strong()
                .color(colors.fg),
        );
        ui.add_space(8.0);
        ui.label(
            RichText::new("Bu sayfa native sürüme taşınıyor")
                .size(14.0)
                .color(colors.fg_muted),
        );
    });
}
