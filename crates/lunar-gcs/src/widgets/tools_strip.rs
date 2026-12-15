//! Left tools strip with flight command buttons (disabled in stage N1).

use egui::{Button, RichText, Ui};

use crate::i18n::{self, Key};
use crate::theme::ThemeColors;

#[allow(dead_code)]
pub fn render_tools_strip(ui: &mut Ui, colors: &ThemeColors) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 8.0);

        let tools = [
            (Key::FlyToolsArmBtn, Key::FlyToolsArmHint),
            (Key::FlyTakeoff, Key::FlyToolsTakeoffHint),
            (Key::ActionLand, Key::FlyToolsLandHint),
            (Key::FlyToolsRtlHint, Key::FlyToolsRtlHint),
            (Key::FlyMission, Key::FlyToolsMissionHint),
            (Key::ActionPause, Key::FlyToolsPauseHint),
            (Key::FlyModeFallback, Key::FlyToolsModeHint),
        ];

        for (idx, (label_key, _hint)) in tools.into_iter().enumerate() {
            let label = if idx == 3 { "RTL" } else { i18n::t(label_key) };
            let btn = Button::new(RichText::new(label).size(11.0).color(colors.fg_muted))
                .corner_radius(egui::CornerRadius::ZERO)
                .min_size(egui::vec2(54.0, 48.0));

            let response = ui.add_enabled(false, btn);
            response.on_disabled_hover_text(i18n::t(Key::FlyToolsN2Tooltip));
        }
    });
}
