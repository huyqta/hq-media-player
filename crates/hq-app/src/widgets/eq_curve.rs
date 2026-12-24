//! The combined frequency response of the equalizer.

use eframe::egui::{self, Sense, Shape, Stroke, Vec2, WidgetInfo};
use hq_core::EQ_MAX_GAIN_DB;

use super::bevel;
use crate::skin::Skin;

/// Draws `response_db`, one value per step of a logarithmic frequency axis,
/// with 0 dB in the middle. A switched off equalizer is drawn dim.
pub fn eq_curve(
    ui: &mut egui::Ui,
    skin: &Skin,
    response_db: &[f32],
    name: &str,
    size: Vec2,
    enabled: bool,
) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Image, true, name));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    bevel(painter, rect, skin, skin.lcd_bg, true);
    let area = rect.shrink(4.0);
    painter.hline(
        area.x_range(),
        area.center().y,
        Stroke::new(1.0, skin.lcd_dim),
    );
    let last = response_db.len().saturating_sub(1).max(1) as f32;
    let points = response_db
        .iter()
        .enumerate()
        .map(|(index, db)| {
            let x = egui::lerp(area.x_range(), index as f32 / last);
            let height = (db / EQ_MAX_GAIN_DB).clamp(-1.0, 1.0) * area.height() / 2.0;
            egui::pos2(x, area.center().y - height)
        })
        .collect();
    let color = if enabled { skin.lcd_text } else { skin.lcd_dim };
    painter.add(Shape::line(points, Stroke::new(1.5, color)));
}
