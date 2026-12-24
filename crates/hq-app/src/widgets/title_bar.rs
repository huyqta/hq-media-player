//! The drawn title bar and resize edges of an undecorated window. On macOS the
//! system buttons stay on the left and only the background is ours.

use eframe::egui::{
    self, Align2, CursorIcon, FontId, Pos2, Rect, ResizeDirection, Sense, Vec2, ViewportCommand,
};

use super::bevel;
use super::transport_button::{Face, button};
use crate::skin::Skin;
use crate::strings::Strings;

pub const HEIGHT: f32 = 30.0;
/// Width of the invisible resize grips at the window edges.
const EDGE: f32 = 5.0;

/// `own_buttons` draws minimize, maximize and close; macOS has its own.
pub fn title_bar(
    ui: &mut egui::Ui,
    skin: &Skin,
    strings: &Strings,
    title: &str,
    own_buttons: bool,
) {
    let size = Vec2::new(ui.available_width(), HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    bevel(ui.painter(), rect, skin, skin.chassis_low, false);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(14.0),
        skin.text_dim,
    );
    let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
    if response.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if response.drag_started_by(egui::PointerButton::Primary) {
        // The system moves the window, so snapping keeps working.
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if !own_buttons {
        return;
    }
    let area = Rect::from_min_max(rect.right_top() - Vec2::new(122.0, -1.0), rect.max);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().max_rect(area).layout(layout), |ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        if button(ui, skin, Face::Text("✕"), strings.close, false).clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        if button(ui, skin, Face::Text("▢"), strings.maximize, false).clicked() {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        if button(ui, skin, Face::Text("—"), strings.minimize, false).clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    });
}

/// Lets the edges of the window resize it.
pub fn resize_edges(ui: &egui::Ui) {
    if ui.input(|input| input.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let window = ui.ctx().content_rect();
    let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    let Some(direction) = edge_at(window, pointer) else {
        return;
    };
    ui.ctx().set_cursor_icon(cursor_for(direction));
    if ui.input(|input| input.pointer.primary_pressed()) {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

fn edge_at(window: Rect, pointer: Pos2) -> Option<ResizeDirection> {
    use ResizeDirection as Edge;
    let west = pointer.x < window.left() + EDGE;
    let east = pointer.x > window.right() - EDGE;
    let north = pointer.y < window.top() + EDGE;
    let south = pointer.y > window.bottom() - EDGE;
    Some(match (north, south, west, east) {
        (true, _, true, _) => Edge::NorthWest,
        (true, _, _, true) => Edge::NorthEast,
        (_, true, true, _) => Edge::SouthWest,
        (_, true, _, true) => Edge::SouthEast,
        (true, ..) => Edge::North,
        (_, true, ..) => Edge::South,
        (_, _, true, _) => Edge::West,
        (_, _, _, true) => Edge::East,
        _ => return None,
    })
}

fn cursor_for(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_corners() {
        let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 100.0));
        assert_eq!(edge_at(window, Pos2::new(50.0, 50.0)), None);
        assert_eq!(
            edge_at(window, Pos2::new(1.0, 50.0)),
            Some(ResizeDirection::West)
        );
        assert_eq!(
            edge_at(window, Pos2::new(99.0, 99.0)),
            Some(ResizeDirection::SouthEast)
        );
    }
}
