//! Hand painted controls. Each takes data and returns what the user did; none
//! keeps playback state.

pub mod eq_band;
pub mod eq_curve;
pub mod lcd_display;
pub mod oscilloscope;
pub mod playlist_table;
pub mod slider;
pub mod spectrum;
pub mod title_bar;
pub mod transport_button;
pub mod waveform_seek;

use eframe::egui::{Color32, Painter, Rect, Stroke, StrokeKind};

use crate::skin::Skin;

/// Smallest side of anything clickable, in points.
pub const MIN_HIT: f32 = 24.0;

/// A raised or sunken block with a lit top edge and a shaded bottom edge.
pub fn bevel(painter: &Painter, rect: Rect, skin: &Skin, fill: Color32, sunken: bool) {
    painter.rect_filled(rect, skin.corner_radius, fill);
    painter.rect_stroke(
        rect,
        skin.corner_radius,
        Stroke::new(skin.border_width, skin.chassis_low),
        StrokeKind::Inside,
    );
    let (top, bottom) = if sunken {
        (skin.chassis_low, skin.chassis_high)
    } else {
        (skin.chassis_high, skin.chassis_low)
    };
    let inner = rect.shrink(skin.border_width + 0.5);
    painter.hline(inner.x_range(), inner.top(), Stroke::new(1.0, top));
    painter.hline(inner.x_range(), inner.bottom(), Stroke::new(1.0, bottom));
}
