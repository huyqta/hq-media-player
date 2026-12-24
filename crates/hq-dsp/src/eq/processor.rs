//! Applies equalizer coefficients inside the audio callback, crossfading between
//! the old and the new filters so that changes never click.

use hq_core::EQ_BANDS;

use crate::CHANNELS;
use crate::biquad::Biquad;

use super::EqCoefficients;

/// Length of the transition between two settings.
const CROSSFADE_MS: u32 = 20;
/// Input is limited to this magnitude so that a damaged file cannot push the
/// filters to infinity.
const MAX_INPUT: f64 = 1.0e6;

#[derive(Debug, Clone, Copy)]
struct Chain {
    coefficients: EqCoefficients,
    state: [[Biquad; EQ_BANDS]; CHANNELS],
}

impl Chain {
    #[inline]
    fn process(&mut self, channel: usize, sample: f32) -> f32 {
        let c = &self.coefficients;
        if c.bypass {
            return sample;
        }
        let mut value = f64::from(sample);
        value = if value.is_finite() {
            value.clamp(-MAX_INPUT, MAX_INPUT) * c.preamp
        } else {
            0.0
        };
        for (filter, band) in self.state[channel].iter_mut().zip(&c.bands[..c.active]) {
            value = filter.process(band, value);
        }
        value as f32
    }

    fn settle(&mut self) {
        if self.coefficients.bypass {
            self.state = Default::default();
        }
        self.state
            .iter_mut()
            .flatten()
            .for_each(Biquad::flush_denormals);
    }
}

/// The equalizer state. Holds two filter chains, both allocated up front.
#[derive(Debug, Clone)]
pub struct Equalizer {
    current: Chain,
    incoming: Chain,
    /// Frames of the crossfade already done, when one is running.
    progress: Option<u32>,
    /// Settings that arrived during a crossfade; only the latest is kept.
    pending: Option<EqCoefficients>,
    fade_frames: u32,
}

impl Equalizer {
    /// Creates an equalizer that starts with `coefficients`.
    #[must_use]
    pub fn new(coefficients: EqCoefficients, sample_rate: u32) -> Self {
        let chain = Chain {
            coefficients,
            state: Default::default(),
        };
        Self {
            current: chain,
            incoming: chain,
            progress: None,
            pending: None,
            fade_frames: (sample_rate / 1000 * CROSSFADE_MS).max(1),
        }
    }

    /// Switches to new coefficients, smoothly.
    pub fn set(&mut self, coefficients: EqCoefficients) {
        if self.progress.is_some() {
            self.pending = Some(coefficients);
        } else if coefficients != self.current.coefficients {
            // Starting from the old memory avoids a second transient.
            self.incoming = Chain {
                coefficients,
                state: self.current.state,
            };
            self.progress = Some(0);
        }
    }

    /// Forgets the filter memory, for use after a seek.
    pub fn reset(&mut self) {
        let latest = self
            .pending
            .take()
            .or(self.progress.map(|_| self.incoming.coefficients));
        if let Some(coefficients) = latest {
            self.current.coefficients = coefficients;
        }
        self.progress = None;
        self.current.state = Default::default();
    }

    /// Equalizes interleaved stereo frames in place.
    pub fn process(&mut self, samples: &mut [f32]) {
        for frame in samples.as_chunks_mut::<CHANNELS>().0 {
            match self.progress {
                None => {
                    for (channel, sample) in frame.iter_mut().enumerate() {
                        *sample = self.current.process(channel, *sample);
                    }
                }
                Some(done) => self.crossfade_frame(frame, done),
            }
        }
        self.current.settle();
    }

    fn crossfade_frame(&mut self, frame: &mut [f32; CHANNELS], done: u32) {
        // Both chains filter the same input, so their outputs are correlated and
        // a linear blend keeps the level steady.
        let weight = (done + 1) as f32 / self.fade_frames as f32;
        for (channel, sample) in frame.iter_mut().enumerate() {
            let old = self.current.process(channel, *sample);
            let new = self.incoming.process(channel, *sample);
            *sample = old + (new - old) * weight;
        }
        if done + 1 < self.fade_frames {
            self.progress = Some(done + 1);
            return;
        }
        self.current = self.incoming;
        self.current.settle();
        self.progress = None;
        if let Some(next) = self.pending.take() {
            self.set(next);
        }
    }
}
