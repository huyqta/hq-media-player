//! Push buttons with painted icons or short captions.

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Vec2,
    WidgetInfo,
};

use super::{MIN_HIT, bevel};
use crate::skin::Skin;

/// What is drawn on a button.
#[derive(Debug, Clone, Copy)]
pub enum Face<'a> {
    Previous,
    Play,
    Pause,
    Stop,
    Next,
    Eject,
    Text(&'a str),
}

/// A button named `label` for tooltips and screen readers. `lit` marks an
/// active toggle or state.
pub fn button(ui: &mut egui::Ui, skin: &Skin, face: Face<'_>, label: &str, lit: bool) -> Response {
    let width = match face {
        Face::Text(text) => (text.chars().count() as f32 * 7.5 + 14.0).max(MIN_HIT),
        _ => 36.0,
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, lit, label));
    if ui.is_rect_visible(rect) {
        let pressed = response.is_pointer_button_down_on();
        let fill = if response.hovered() || response.has_focus() {
            skin.chassis_high
        } else {
            skin.chassis
        };
        bevel(ui.painter(), rect, skin, fill, pressed);
        let color = if lit { skin.accent } else { skin.text };
        let center = rect.center() + Vec2::splat(if pressed { 1.0 } else { 0.0 });
        paint_face(ui.painter(), face, center, color);
    }
    response.on_hover_text(label)
}

fn paint_face(painter: &Painter, face: Face<'_>, c: Pos2, color: Color32) {
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    let triangle = |points: [Pos2; 3]| {
        painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
    };
    let bar = |x: f32, width: f32| {
        let rect = Rect::from_min_size(at(x, -6.0), Vec2::new(width, 12.0));
        painter.rect_filled(rect, 0, color);
    };
    // Points to the right for `direction` 1 and to the left for -1.
    let arrow = |x: f32, direction: f32| {
        triangle([at(x, -6.0), at(x + 8.0 * direction, 0.0), at(x, 6.0)]);
    };
    match face {
        Face::Play => triangle([at(-4.0, -7.0), at(7.0, 0.0), at(-4.0, 7.0)]),
        Face::Pause => {
            bar(-5.0, 3.5);
            bar(1.5, 3.5);
        }
        Face::Stop => {
            let rect = Rect::from_center_size(c, Vec2::splat(11.0));
            painter.rect_filled(rect, 0, color);
        }
        Face::Previous => {
            bar(-9.0, 2.0);
            arrow(1.0, -1.0);
            arrow(8.0, -1.0);
        }
        Face::Next => {
            arrow(-8.0, 1.0);
            arrow(-1.0, 1.0);
            bar(7.0, 2.0);
        }
        Face::Eject => {
            triangle([at(-7.0, 1.0), at(0.0, -7.0), at(7.0, 1.0)]);
            painter.rect_filled(
                Rect::from_min_size(at(-7.0, 4.0), Vec2::new(14.0, 3.0)),
                0,
                color,
            );
        }
        Face::Text(text) => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(13.0),
                color,
            );
        }
    }
}
