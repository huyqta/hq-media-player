//! How spectrum bars move: up at once, down at a steady rate, with a peak mark
//! that waits and then drops faster and faster. All motion depends on elapsed
//! time, never on the frame rate.

/// Bottom of the displayed scale in dBFS.
pub const FLOOR_DB: f32 = -70.0;
/// How fast a bar falls, in dB per second.
const FALL_DB_PER_S: f32 = 30.0;
/// How long a peak mark stays put, in seconds.
const PEAK_HOLD_S: f32 = 0.5;
/// Acceleration of a falling peak mark, in dB per second squared.
const PEAK_GRAVITY: f32 = 60.0;

/// One bar and its peak mark, both in dBFS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    /// Height of the bar.
    pub level: f32,
    /// Height of the peak mark.
    pub peak: f32,
    /// Seconds since the mark was last pushed up.
    age: f32,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            level: FLOOR_DB,
            peak: FLOOR_DB,
            age: 0.0,
        }
    }
}

impl Bar {
    /// Moves on by `seconds` while the signal measures `input` dBFS.
    pub fn update(&mut self, input: f32, seconds: f32) {
        let input = input.clamp(FLOOR_DB, 0.0);
        self.level = input.max(self.level - FALL_DB_PER_S * seconds);
        if input >= self.peak {
            self.peak = input;
            self.age = 0.0;
            return;
        }
        let before = (self.age - PEAK_HOLD_S).max(0.0);
        self.age += seconds;
        let after = (self.age - PEAK_HOLD_S).max(0.0);
        // Distance under constant acceleration between the two moments.
        let drop = 0.5 * PEAK_GRAVITY * (after * after - before * before);
        self.peak = (self.peak - drop).max(self.level);
    }

    /// Whether nothing is left to animate.
    #[must_use]
    pub fn is_resting(&self) -> bool {
        self.level <= FLOOR_DB && self.peak <= FLOOR_DB
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(seconds: f32, steps: u32) -> Bar {
        let mut bar = Bar::default();
        bar.update(0.0, 0.0);
        for _ in 0..steps {
            bar.update(FLOOR_DB, seconds / steps as f32);
        }
        bar
    }

    #[test]
    fn motion_does_not_depend_on_the_frame_rate() {
        let (slow, fast) = (after(1.0, 60), after(1.0, 144));
        assert!((slow.level - fast.level).abs() < 0.01);
        assert!((slow.peak - fast.peak).abs() < 0.01);
        assert!((slow.level + 30.0).abs() < 0.01);
    }

    #[test]
    fn peak_waits_then_falls_and_everything_comes_to_rest() {
        assert_eq!(after(0.4, 24).peak, 0.0);
        assert!(after(1.0, 60).peak < 0.0);
        assert!(!after(1.0, 60).is_resting());
        assert!(after(5.0, 300).is_resting());
    }
}
