//! Look-ahead peak limiter for interleaved stereo. Runs inside the audio
//! callback; all buffers are allocated by [`Limiter::new`].
//!
//! Each input frame asks for a gain of `min(1, ceiling / peak)`. A sliding
//! minimum over the look-ahead window followed by a moving average of the same
//! length turns those requests into a smooth curve that has fully arrived when
//! the delayed peak is played, so the ceiling is never exceeded.

use crate::CHANNELS;
use window::{MovingAverage, SlidingMinimum};

mod window;

/// How far the limiter looks ahead, which is also its latency.
const LOOKAHEAD_MS: f64 = 5.0;
/// Highest output level in decibels relative to full scale.
const CEILING_DBFS: f64 = -1.0;
/// Time constant of the gain recovery.
const RELEASE_MS: f64 = 100.0;

/// The limiter state.
#[derive(Debug, Clone)]
pub struct Limiter {
    ceiling: f32,
    release: f64,
    /// Delayed audio, a ring of `lookahead` frames.
    delay: Box<[[f32; CHANNELS]]>,
    position: usize,
    envelope: f64,
    minimum: SlidingMinimum,
    average: MovingAverage,
    enabled: bool,
    /// How much of the gain is applied, ramping so that switching is silent.
    amount: f64,
}

impl Limiter {
    /// Creates an enabled limiter for `sample_rate` hertz.
    #[must_use]
    pub fn new(sample_rate: u32) -> Self {
        let rate = f64::from(sample_rate);
        let lookahead = ((rate * LOOKAHEAD_MS / 1000.0) as usize).max(1);
        Self {
            ceiling: 10f64.powf(CEILING_DBFS / 20.0) as f32,
            release: 1.0 - (-1.0 / (rate * RELEASE_MS / 1000.0)).exp(),
            delay: vec![[0.0; CHANNELS]; lookahead].into_boxed_slice(),
            position: 0,
            envelope: 1.0,
            minimum: SlidingMinimum::new(lookahead + 1),
            average: MovingAverage::new(lookahead + 1),
            enabled: true,
            amount: 1.0,
        }
    }

    /// Delay added to the signal, in frames. The same whether enabled or not.
    #[must_use]
    pub fn latency_frames(&self) -> usize {
        self.delay.len()
    }

    /// The highest amplitude the enabled limiter lets through.
    #[must_use]
    pub fn ceiling(&self) -> f32 {
        self.ceiling
    }

    /// Turns gain reduction on or off without changing the latency.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Drops the delayed audio, for use after a seek.
    pub fn reset(&mut self) {
        self.delay.fill([0.0; CHANNELS]);
        self.position = 0;
        self.envelope = 1.0;
        self.minimum.reset();
        self.average.reset();
        self.amount = if self.enabled { 1.0 } else { 0.0 };
    }

    /// Limits interleaved stereo frames in place.
    pub fn process(&mut self, samples: &mut [f32]) {
        for frame in samples.as_chunks_mut::<CHANNELS>().0 {
            self.process_frame(frame);
        }
    }

    fn process_frame(&mut self, frame: &mut [f32; CHANNELS]) {
        let mut input = [0.0; CHANNELS];
        for (slot, sample) in input.iter_mut().zip(frame.iter()) {
            *slot = if sample.is_finite() { *sample } else { 0.0 };
        }
        // Both channels share one gain, which keeps the stereo image in place.
        let peak = input.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
        let wanted = if peak > self.ceiling {
            f64::from(self.ceiling) / f64::from(peak)
        } else {
            1.0
        };
        let recovered = self.envelope + (1.0 - self.envelope) * self.release;
        self.envelope = self.minimum.push(wanted).min(recovered);
        let gain = self.average.push(self.envelope);

        let step = 1.0 / self.delay.len() as f64;
        let target = if self.enabled { 1.0 } else { 0.0 };
        self.amount += (target - self.amount).clamp(-step, step);
        let applied = (1.0 + (gain - 1.0) * self.amount) as f32;

        let delayed = std::mem::replace(&mut self.delay[self.position], input);
        self.position = (self.position + 1) % self.delay.len();
        for (out, value) in frame.iter_mut().zip(delayed) {
            *out = value * applied;
            if self.amount >= 1.0 {
                // Only absorbs rounding; the gain curve already obeys this.
                *out = out.clamp(-self.ceiling, self.ceiling);
            }
        }
    }
}
