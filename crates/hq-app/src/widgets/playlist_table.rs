//! The list of tracks. Only visible rows are laid out, so very long lists stay
//! fast.

use eframe::egui::{self, Align2, FontId, Rect, Role, ScrollArea, Sense, Vec2, WidgetInfo};
use hq_core::{PlaylistEntry, TrackId};

use super::MIN_HIT;
use crate::format;
use crate::skin::Skin;

const ROW_HEIGHT: f32 = MIN_HIT;

#[derive(Debug, Default, PartialEq)]
pub struct Response {
    pub clicked: Option<TrackId>,
    pub activated: Option<TrackId>,
    pub remove: Option<TrackId>,
}

pub struct Table<'a> {
    pub entries: &'a [PlaylistEntry],
    pub current: Option<TrackId>,
    pub selected: Option<TrackId>,
    pub remove_label: &'a str,
}

pub fn table(ui: &mut egui::Ui, skin: &Skin, table: &Table<'_>) -> Response {
    let mut out = Response::default();
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        ROW_HEIGHT,
        table.entries.len(),
        |ui, rows| {
            for index in rows {
                if let Some(entry) = table.entries.get(index) {
                    row(ui, skin, table, index, entry, &mut out);
                }
            }
        },
    );
    out
}

fn row(
    ui: &mut egui::Ui,
    skin: &Skin,
    table: &Table<'_>,
    index: usize,
    entry: &PlaylistEntry,
    out: &mut Response,
) {
    let size = Vec2::new(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let selected = table.selected == Some(entry.id);
    let text = format!("{}. {}", index + 1, entry.title);
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, selected, &text));
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 0, skin.lcd_dim);
    } else if response.hovered() {
        painter.rect_filled(rect, 0, skin.chassis_high.gamma_multiply(0.4));
    }
    let color = if entry.failed {
        skin.error
    } else if table.current == Some(entry.id) {
        skin.lcd_text
    } else {
        skin.text
    };
    let font = FontId::proportional(13.5);
    let time = entry.duration.map(format::duration).unwrap_or_default();
    let right = Rect::from_min_max(rect.right_top() - Vec2::new(64.0, 0.0), rect.max);
    painter.text(
        right.right_center() - Vec2::new(12.0, 0.0),
        Align2::RIGHT_CENTER,
        time,
        font.clone(),
        color,
    );
    let left = Rect::from_min_max(rect.min, right.left_bottom());
    painter
        .with_clip_rect(left.intersect(painter.clip_rect()))
        .text(
            left.left_center() + Vec2::new(6.0, 0.0),
            Align2::LEFT_CENTER,
            &text,
            font,
            color,
        );
    if response.clicked() {
        out.clicked = Some(entry.id);
    }
    if response.double_clicked() {
        out.activated = Some(entry.id);
    }
    response.context_menu(|ui| {
        if ui.button(table.remove_label).clicked() {
            out.remove = Some(entry.id);
            ui.close();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use hq_core::{MediaSource, Playlist};

    /// Draws one frame and returns the number of shapes, a proxy for the work.
    fn shapes(count: usize) -> usize {
        let mut playlist = Playlist::default();
        playlist.extend((0..count).map(|n| MediaSource::File(format!("{n}.flac").into())));
        let context = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(600.0, 400.0),
            )),
            ..Default::default()
        };
        let skin = Skin::default();
        let mut draw = |ui: &mut egui::Ui| {
            let view = Table {
                entries: playlist.entries(),
                current: None,
                selected: None,
                remove_label: "x",
            };
            table(ui, &skin, &view);
        };
        // The first frame only settles the layout. Nothing uploads textures
        // here, so their updates are discarded explicitly.
        context
            .run_ui(input.clone(), &mut draw)
            .textures_delta
            .clear();
        let mut output = context.run_ui(input, &mut draw);
        output.textures_delta.clear();
        output.shapes.len()
    }

    #[test]
    fn fifty_thousand_rows_cost_about_as_much_as_a_screenful() {
        let small = shapes(40);
        let large = shapes(50_000);
        assert!(large < small * 2, "{large} shapes against {small}");
    }
}
