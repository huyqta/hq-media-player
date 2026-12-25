//! The glowing display: seven segment time, scrolling title and format line.
//! The digits are painted, so no display font is needed.

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Role, Sense, Vec2, WidgetInfo,
};

use super::bevel;
use crate::skin::Skin;

pub const HEIGHT: f32 = 88.0;
const DIGIT: Vec2 = Vec2::new(19.0, 34.0);
/// Speed of a title too long to fit, in points per second.
const SCROLL_SPEED: f32 = 30.0;
/// Blank space before a scrolling title repeats.
const SCROLL_GAP: f32 = 60.0;

/// Segments lit for 0 to 9, bits from `a` (top) to `g` (middle).
const SEGMENTS: [u8; 10] = [
    0b011_1111, 0b000_0110, 0b101_1011, 0b100_1111, 0b110_0110, 0b110_1101, 0b111_1101, 0b000_0111,
    0b111_1111, 0b110_1111,
];

pub struct Display<'a> {
    /// Elapsed time as `m:ss` or `h:mm:ss`.
    pub time: &'a str,
    pub title: &'a str,
    pub detail: &'a str,
    /// Draws the detail line in the error colour.
    pub alert: bool,
    /// Seconds for scrolling; `None` keeps the title still.
    pub clock: Option<f64>,
}

pub fn lcd(ui: &mut egui::Ui, skin: &Skin, display: &Display<'_>, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    response.widget_info(|| {
        let text = format!("{} {} {}", display.time, display.title, display.detail);
        WidgetInfo::labeled(Role::Label, true, text)
    });
    bevel(ui.painter(), rect, skin, skin.lcd_bg, true);
    let inner = rect.shrink(8.0);
    let painter = ui.painter_at(inner);
    digits(&painter, inner.min, display.time, skin);
    let title_area = Rect::from_min_size(
        inner.min + Vec2::new(0.0, DIGIT.y + 6.0),
        Vec2::new(inner.width(), 20.0),
    );
    title(&painter, title_area, display, skin);
    let color = if display.alert {
        skin.error
    } else {
        skin.lcd_text.gamma_multiply(0.7)
    };
    painter.text(
        inner.left_bottom(),
        Align2::LEFT_BOTTOM,
        display.detail,
        FontId::proportional(12.0),
        color,
    );
    response
}

fn title(painter: &Painter, area: Rect, display: &Display<'_>, skin: &Skin) {
    let font = FontId::proportional(17.0);
    let galley = painter.layout_no_wrap(display.title.to_owned(), font, skin.lcd_text);
    let width = galley.size().x;
    let painter = painter.with_clip_rect(area);
    match display.clock {
        Some(seconds) if width > area.width() => {
            let period = f64::from(width + SCROLL_GAP);
            let offset = (seconds * f64::from(SCROLL_SPEED)).rem_euclid(period) as f32;
            for start in [-offset, -offset + width + SCROLL_GAP] {
                let pos = area.min + Vec2::new(start, 0.0);
                painter.galley(pos, galley.clone(), skin.lcd_text);
            }
        }
        _ => painter.galley(area.min, galley, skin.lcd_text),
    }
}

fn digits(painter: &Painter, origin: Pos2, time: &str, skin: &Skin) {
    let mut x = origin.x;
    for character in time.chars() {
        if let Some(digit) = character.to_digit(10) {
            digit_at(painter, Pos2::new(x, origin.y), digit as usize, skin);
            x += DIGIT.x + 5.0;
        } else {
            for fraction in [0.3, 0.7] {
                let dot = Pos2::new(x + 2.0, origin.y + DIGIT.y * fraction);
                painter.rect_filled(
                    Rect::from_center_size(dot, Vec2::splat(4.0)),
                    0,
                    skin.lcd_text,
                );
            }
            x += 10.0;
        }
    }
}

/// One digit, with the unlit segments faintly visible as on a real display.
fn digit_at(painter: &Painter, origin: Pos2, digit: usize, skin: &Skin) {
    const T: f32 = 4.0;
    let (w, h) = (DIGIT.x, DIGIT.y);
    let half = h / 2.0;
    let segments = [
        (T * 0.5, 0.0, w - T, T),
        (w - T, T * 0.5, T, half - T * 0.75),
        (w - T, half + T * 0.25, T, half - T * 0.75),
        (T * 0.5, h - T, w - T, T),
        (0.0, half + T * 0.25, T, half - T * 0.75),
        (0.0, T * 0.5, T, half - T * 0.75),
        (T * 0.5, half - T * 0.5, w - T, T),
    ];
    let lit = SEGMENTS.get(digit).copied().unwrap_or(0);
    for (index, (x, y, width, height)) in segments.into_iter().enumerate() {
        let color: Color32 = if lit & (1 << index) != 0 {
            skin.lcd_text
        } else {
            skin.lcd_dim.gamma_multiply(0.45)
        };
        let rect = Rect::from_min_size(origin + Vec2::new(x, y), Vec2::new(width, height));
        painter.rect_filled(rect.shrink(0.5), 1, color);
    }
}
