//! Linear gain ramps that remove zipper noise and clicks. Safe in the audio
//! callback.

/// A gain that moves to its target over a fixed number of frames.
#[derive(Debug, Clone)]
pub struct GainRamp {
    current: f32,
    target: f32,
    step: f32,
    remaining: u32,
    length: u32,
}

impl GainRamp {
    /// A ramp resting at `value` that takes `length` frames per change.
    #[must_use]
    pub fn new(value: f32, length: u32) -> Self {
        Self {
            current: value,
            target: value,
            step: 0.0,
            remaining: 0,
            length: length.max(1),
        }
    }

    /// Starts moving towards `target` from wherever the gain is now.
    pub fn set_target(&mut self, target: f32) {
        if target != self.target {
            self.target = target;
            self.step = (target - self.current) / self.length as f32;
            self.remaining = self.length;
        }
    }

    /// The gain for the next frame.
    #[inline]
    pub fn next_gain(&mut self) -> f32 {
        if self.remaining > 0 {
            self.remaining -= 1;
            // Landing exactly avoids accumulated rounding.
            self.current = if self.remaining == 0 {
                self.target
            } else {
                self.current + self.step
            };
        }
        self.current
    }

    /// Frames until the target is reached.
    #[must_use]
    pub fn remaining(&self) -> u32 {
        self.remaining
    }

    /// Whether the gain has settled at zero.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.remaining == 0 && self.current == 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_the_target_exactly_without_jumps() {
        let mut ramp = GainRamp::new(0.0, 100);
        ramp.set_target(0.7);
        let mut last = 0.0;
        for _ in 0..100 {
            let gain = ramp.next_gain();
            assert!(gain - last <= 0.0071);
            last = gain;
        }
        assert_eq!(last, 0.7);
        assert_eq!(ramp.remaining(), 0);
        ramp.set_target(0.0);
        for _ in 0..100 {
            ramp.next_gain();
        }
        assert!(ramp.is_silent());
    }
}
