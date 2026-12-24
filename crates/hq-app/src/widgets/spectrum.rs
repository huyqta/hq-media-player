//! Spectrum bars with peak marks, coloured from bottom to top.

use eframe::egui::{self, Rect, Response, Role, Sense, Vec2, WidgetInfo};
use hq_dsp::Bar;
use hq_dsp::ballistics::FLOOR_DB;

use super::bevel;
use crate::skin::Skin;

/// Upper end of each colour as a share of the full height.
const COLOR_ZONES: [f32; 3] = [0.6, 0.85, 1.0];
const GAP: f32 = 1.0;

/// Draws one column per bar. The response reports clicks.
pub fn spectrum(ui: &mut egui::Ui, skin: &Skin, bars: &[Bar], name: &str, size: Vec2) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    if !ui.is_rect_visible(rect) || bars.is_empty() {
        return response;
    }
    let painter = ui.painter();
    bevel(painter, rect, skin, skin.lcd_bg, true);
    let area = rect.shrink(5.0);
    let step = area.width() / bars.len() as f32;
    let height = |db: f32| (1.0 - db / FLOOR_DB).clamp(0.0, 1.0) * area.height();
    for (index, bar) in bars.iter().enumerate() {
        let left = area.left() + index as f32 * step;
        let across = left..=left + (step - GAP).max(1.0);
        let top = height(bar.level);
        let mut from = 0.0;
        for (zone, color) in COLOR_ZONES.into_iter().zip(skin.spectrum) {
            let to = (zone * area.height()).min(top);
            if to > from {
                let part = Rect::from_x_y_ranges(
                    across.clone(),
                    area.bottom() - to..=area.bottom() - from,
                );
                painter.rect_filled(part, 0, color);
            }
            from = zone * area.height();
        }
        if bar.peak > FLOOR_DB {
            let y = area.bottom() - height(bar.peak);
            let mark = Rect::from_x_y_ranges(across, y..=y + 1.5);
            painter.rect_filled(mark, 0, skin.lcd_text);
        }
    }
    response
}
