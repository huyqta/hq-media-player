//! Installs the font and applies the skin to the parts egui draws itself, such
//! as tooltips and scroll bars.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, Stroke};

use crate::skin::Skin;

/// Covers Vietnamese completely; other scripts fall back to system fonts.
const FONT: &[u8] = include_bytes!("../assets/fonts/IBMPlexSansCondensed_500Medium.ttf");
const FONT_NAME: &str = "plex-condensed";

pub fn install_font(context: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let data = Arc::new(FontData::from_static(FONT));
    fonts.font_data.insert(FONT_NAME.to_owned(), data);
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, FONT_NAME.to_owned());
    }
    context.set_fonts(fonts);
}

pub fn apply(context: &egui::Context, skin: &Skin) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = skin.chassis;
    visuals.window_fill = skin.chassis;
    visuals.extreme_bg_color = skin.chassis_low;
    visuals.override_text_color = Some(skin.text);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(skin.border_width, skin.chassis_low);
    visuals.widgets.inactive.bg_fill = skin.chassis_high;
    visuals.widgets.hovered.bg_fill = skin.accent;
    visuals.widgets.active.bg_fill = skin.accent;
    visuals.selection.bg_fill = skin.lcd_dim;
    context.set_theme(egui::Theme::Dark);
    context.set_visuals(visuals);
}
