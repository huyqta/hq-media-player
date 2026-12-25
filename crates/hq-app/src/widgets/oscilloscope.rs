//! The last few milliseconds of the signal as a line.

use eframe::egui::{self, Response, Role, Sense, Shape, Stroke, Vec2, WidgetInfo};

use super::bevel;
use crate::skin::Skin;

/// Draws `trace`, values from -1 to 1. The response reports clicks.
pub fn oscilloscope(
    ui: &mut egui::Ui,
    skin: &Skin,
    trace: &[f32],
    name: &str,
    size: Vec2,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    bevel(painter, rect, skin, skin.lcd_bg, true);
    let area = rect.shrink(5.0);
    painter.hline(
        area.x_range(),
        area.center().y,
        Stroke::new(1.0, skin.lcd_dim),
    );
    // One point per pixel column is all that can be seen.
    let points = (area.width() as usize).clamp(2, trace.len().max(2));
    let line = (0..points)
        .filter_map(|point| {
            let value = trace.get(point * trace.len() / points)?;
            let x = egui::lerp(area.x_range(), point as f32 / (points - 1) as f32);
            let y = area.center().y - value.clamp(-1.0, 1.0) * area.height() / 2.0;
            Some(egui::pos2(x, y))
        })
        .collect();
    painter.add(Shape::line(line, Stroke::new(1.0, skin.lcd_text)));
    response
}
