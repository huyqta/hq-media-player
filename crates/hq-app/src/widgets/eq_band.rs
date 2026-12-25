//! Vertical slider of one equalizer band: drag, scroll or use the arrow keys;
//! double click returns to 0 dB.

use eframe::egui::{self, Rect, Response, Sense, Stroke, StrokeKind, Vec2, WidgetInfo};
use hq_core::EQ_MAX_GAIN_DB;

use super::{MIN_HIT, bevel};
use crate::skin::Skin;

/// Gain changed by one notch of the wheel or one key press.
const STEP_DB: f32 = 0.5;
/// Dragging this close to the middle lands exactly on 0 dB.
const SNAP_DB: f32 = 0.4;
const KNOB_HEIGHT: f32 = 10.0;

/// Draws one band and returns the new gain in decibels when the user changed it.
pub fn eq_band(ui: &mut egui::Ui, skin: &Skin, gain: f32, name: &str, height: f32) -> Option<f32> {
    let size = Vec2::new(MIN_HIT, height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::slider(true, f64::from(gain), name));
    let changed = new_gain(ui, &response, rect, gain);
    if ui.is_rect_visible(rect) {
        paint(
            ui,
            skin,
            rect,
            changed.unwrap_or(gain),
            response.has_focus(),
        );
    }
    response.on_hover_text(format!("{name}: {:+.1} dB", changed.unwrap_or(gain)));
    changed
}

fn paint(ui: &egui::Ui, skin: &Skin, rect: Rect, gain: f32, focused: bool) {
    let painter = ui.painter();
    let track = Rect::from_center_size(rect.center(), Vec2::new(6.0, rect.height()));
    bevel(painter, track, skin, skin.chassis_low, true);
    let travel = rect.shrink(KNOB_HEIGHT / 2.0).y_range();
    let fraction = 0.5 + gain / (2.0 * EQ_MAX_GAIN_DB);
    let knob_y = egui::lerp(travel.max..=travel.min, fraction.clamp(0.0, 1.0));
    let middle = rect.center().y;
    let filled = Rect::from_x_y_ranges(
        track.x_range().shrink(2.0),
        knob_y.min(middle)..=knob_y.max(middle),
    );
    painter.rect_filled(filled, 0, skin.accent);
    let knob = Rect::from_center_size(
        egui::pos2(rect.center().x, knob_y),
        Vec2::new(18.0, KNOB_HEIGHT),
    );
    bevel(painter, knob, skin, skin.chassis_high, false);
    if focused {
        let focus = Stroke::new(1.0, skin.accent);
        painter.rect_stroke(knob, skin.corner_radius, focus, StrokeKind::Outside);
    }
}

fn new_gain(ui: &egui::Ui, response: &Response, rect: Rect, gain: f32) -> Option<f32> {
    if response.double_clicked() {
        return Some(0.0);
    }
    if (response.clicked() || response.dragged())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        return Some(gain_at(pointer.y, rect));
    }
    let mut steps = 0.0;
    if response.hovered() {
        steps += ui.input(|input| input.smooth_scroll_delta().y) / 50.0;
    }
    if response.has_focus() {
        ui.input(|input| {
            steps += f32::from(input.key_pressed(egui::Key::ArrowUp));
            steps -= f32::from(input.key_pressed(egui::Key::ArrowDown));
        });
    }
    (steps != 0.0).then(|| (gain + steps * STEP_DB).clamp(-EQ_MAX_GAIN_DB, EQ_MAX_GAIN_DB))
}

/// The gain for a pointer at height `y`; the top is the largest boost.
fn gain_at(y: f32, rect: Rect) -> f32 {
    let travel = rect.shrink(KNOB_HEIGHT / 2.0);
    let fraction = (travel.bottom() - y) / travel.height().max(1.0);
    let gain = (fraction.clamp(0.0, 1.0) - 0.5) * 2.0 * EQ_MAX_GAIN_DB;
    if gain.abs() < SNAP_DB { 0.0 } else { gain }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_height_maps_to_gain() {
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(24.0, 110.0));
        assert_eq!(gain_at(-50.0, rect), EQ_MAX_GAIN_DB);
        assert_eq!(gain_at(500.0, rect), -EQ_MAX_GAIN_DB);
        assert_eq!(gain_at(56.0, rect), 0.0, "snaps near the middle");
        assert_eq!(gain_at(30.0, rect), 6.0);
    }
}
