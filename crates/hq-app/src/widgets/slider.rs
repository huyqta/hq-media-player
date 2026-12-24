//! Horizontal slider: drag or click to set, scroll to nudge, double click to
//! return to the default.

use eframe::egui::{self, Rect, Response, Sense, Stroke, StrokeKind, Vec2, WidgetInfo};

use super::{MIN_HIT, bevel};
use crate::skin::Skin;

/// Share of the range moved by one notch of the wheel or one key press.
const NUDGE: f32 = 0.05;

pub struct Slider<'a> {
    pub label: &'a str,
    pub min: f32,
    pub max: f32,
    /// Restored by a double click.
    pub default: f32,
    pub width: f32,
    /// Fill from the middle instead of from the left.
    pub centered: bool,
}

/// Returns the new value when the user changed it.
pub fn slider(ui: &mut egui::Ui, skin: &Skin, value: f32, options: &Slider<'_>) -> Option<f32> {
    let size = Vec2::new(options.width, MIN_HIT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::slider(true, f64::from(value), options.label));
    let span = options.max - options.min;
    let changed = new_value(ui, &response, rect, value, options);
    if ui.is_rect_visible(rect) {
        let shown = changed.unwrap_or(value);
        let fraction = ((shown - options.min) / span).clamp(0.0, 1.0);
        let painter = ui.painter();
        let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 6.0));
        bevel(painter, track, skin, skin.chassis_low, true);
        let knob_x = egui::lerp(track.x_range().shrink(5.0), fraction);
        let origin = if options.centered {
            track.center().x
        } else {
            track.left() + 1.0
        };
        let filled = Rect::from_x_y_ranges(
            origin.min(knob_x)..=origin.max(knob_x),
            track.y_range().shrink(2.0),
        );
        painter.rect_filled(filled, 0, skin.accent);
        let knob =
            Rect::from_center_size(egui::pos2(knob_x, rect.center().y), Vec2::new(10.0, 18.0));
        bevel(painter, knob, skin, skin.chassis_high, false);
        if response.has_focus() {
            let focus = Stroke::new(1.0, skin.accent);
            painter.rect_stroke(knob, skin.corner_radius, focus, StrokeKind::Outside);
        }
    }
    response.on_hover_text(options.label);
    changed
}

fn new_value(
    ui: &egui::Ui,
    response: &Response,
    rect: Rect,
    value: f32,
    options: &Slider<'_>,
) -> Option<f32> {
    let span = options.max - options.min;
    if response.double_clicked() {
        return Some(options.default);
    }
    if (response.clicked() || response.dragged())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let fraction = (pointer.x - rect.left() - 5.0) / (rect.width() - 10.0).max(1.0);
        return Some(options.min + fraction.clamp(0.0, 1.0) * span);
    }
    let mut steps = 0.0;
    if response.hovered() {
        let scroll = ui.input(|input| input.smooth_scroll_delta().y);
        steps += scroll / 50.0;
    }
    if response.has_focus() {
        ui.input(|input| {
            steps += f32::from(input.key_pressed(egui::Key::ArrowRight));
            steps -= f32::from(input.key_pressed(egui::Key::ArrowLeft));
        });
    }
    (steps != 0.0).then(|| (value + steps * NUDGE * span).clamp(options.min, options.max))
}
