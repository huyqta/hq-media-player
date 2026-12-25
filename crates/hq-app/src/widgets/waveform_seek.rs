//! The seek bar: the waveform of the whole track with the played part lit.
//! Click or drag to jump, scroll or use the arrow keys to nudge.

use eframe::egui::{self, Rect, Response, Sense, Stroke, Vec2, WidgetInfo};
use hq_dsp::waveform::{Bucket, Peaks};

use super::bevel;
use crate::skin::Skin;

const HEIGHT: f32 = 40.0;
/// Seconds moved by one notch of the wheel or one key press.
const NUDGE_SECONDS: f32 = 5.0;
const FULL_SCALE: f32 = 32_767.0;

pub struct WaveformSeek<'a> {
    pub label: &'a str,
    /// `None` until something is known.
    pub peaks: Option<&'a Peaks>,
    /// Share of the width the peaks span.
    pub covered: f32,
    /// Seconds.
    pub position: f32,
    /// Seconds; zero when the length is unknown.
    pub length: f32,
}

/// Draws the bar and returns the position in seconds the user asked for.
pub fn waveform_seek(ui: &mut egui::Ui, skin: &Skin, seek: &WaveformSeek<'_>) -> Option<f32> {
    let size = Vec2::new(ui.available_width(), HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let position = f64::from(seek.position);
    response.widget_info(|| WidgetInfo::slider(true, position, seek.label));
    let target = (seek.length > 0.0)
        .then(|| new_position(ui, &response, rect, seek))
        .flatten();
    if ui.is_rect_visible(rect) {
        paint(ui, skin, rect, seek, target.unwrap_or(seek.position));
    }
    response.on_hover_text(seek.label);
    target
}

fn new_position(
    ui: &egui::Ui,
    response: &Response,
    rect: Rect,
    seek: &WaveformSeek<'_>,
) -> Option<f32> {
    if (response.clicked() || response.dragged())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let along = (pointer.x - rect.left()) / rect.width().max(1.0);
        return Some(along.clamp(0.0, 1.0) * seek.length);
    }
    let mut steps = 0.0;
    if response.hovered() {
        steps += ui.input(|input| input.smooth_scroll_delta().y) / 50.0;
    }
    if response.has_focus() {
        ui.input(|input| {
            steps += f32::from(input.key_pressed(egui::Key::ArrowRight));
            steps -= f32::from(input.key_pressed(egui::Key::ArrowLeft));
        });
    }
    (steps != 0.0).then(|| (seek.position + steps * NUDGE_SECONDS).clamp(0.0, seek.length))
}

/// The buckets under the pixel column from `from` to `to`, both shares of the
/// width, merged into one.
fn column(peaks: &Peaks, covered: f32, from: f32, to: f32) -> Option<Bucket> {
    let count = peaks.buckets.len();
    if covered <= 0.0 || from >= covered || count == 0 {
        return None;
    }
    let index = |share: f32| (share / covered * count as f32) as usize;
    let first = index(from).min(count - 1);
    let end = index(to).clamp(first + 1, count);
    peaks.buckets[first..end]
        .iter()
        .copied()
        .reduce(Bucket::merge)
}

fn paint(ui: &egui::Ui, skin: &Skin, rect: Rect, seek: &WaveformSeek<'_>, position: f32) {
    let painter = ui.painter();
    bevel(painter, rect, skin, skin.lcd_bg, true);
    let area = rect.shrink(3.0);
    let middle = area.center().y;
    let half = area.height() / 2.0;
    painter.hline(area.x_range(), middle, Stroke::new(1.0, skin.lcd_dim));
    let played = if seek.length > 0.0 {
        area.left() + area.width() * (position / seek.length).clamp(0.0, 1.0)
    } else {
        area.left()
    };
    if let Some(peaks) = seek.peaks {
        let columns = area.width() as usize;
        for x in 0..columns {
            let share = |x: usize| x as f32 / columns as f32;
            let Some(bucket) = column(peaks, seek.covered, share(x), share(x + 1)) else {
                continue;
            };
            let at = area.left() + x as f32 + 0.5;
            let (outer, inner) = if at < played {
                (skin.accent.gamma_multiply(0.6), skin.accent)
            } else {
                (skin.lcd_dim, skin.lcd_text.gamma_multiply(0.6))
            };
            let y = |value: i16| middle - f32::from(value) / FULL_SCALE * half;
            painter.vline(at, y(bucket.max)..=y(bucket.min), Stroke::new(1.0, outer));
            let rms = bucket.rms.saturating_abs();
            painter.vline(at, y(rms)..=y(-rms), Stroke::new(1.0, inner));
        }
    }
    if seek.length > 0.0 {
        painter.vline(played, area.y_range(), Stroke::new(1.5, skin.accent));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_read_only_what_is_known() {
        let bucket = |max| Bucket {
            min: 0,
            max,
            rms: 0,
        };
        let peaks = Peaks {
            frames_per_bucket: 1,
            buckets: (1..=4).map(bucket).collect(),
        };
        // Four buckets spread over the first half of the bar.
        assert_eq!(column(&peaks, 0.5, 0.0, 0.25).map(|b| b.max), Some(2));
        assert_eq!(column(&peaks, 0.5, 0.45, 0.46).map(|b| b.max), Some(4));
        assert_eq!(column(&peaks, 0.5, 0.5, 0.6), None);
        assert_eq!(column(&peaks, 0.0, 0.0, 0.1), None);
    }
}
