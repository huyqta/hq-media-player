//! Signal processing: equalizer, limiter and the analysis behind the displays.
//! Pure state machines without I/O. What processes the audio stream (equalizer,
//! limiter, ramps) is safe to call from the audio callback: it never allocates,
//! locks or panics. The analysis modules run on the UI thread.
//!
//! Audio is interleaved stereo `f32` throughout.

pub mod ballistics;
pub mod biquad;
pub mod eq;
pub mod limiter;
pub mod ramp;
pub mod scope;
pub mod spectrum;
pub mod waveform;

pub use ballistics::Bar;
pub use biquad::{Biquad, BiquadCoefficients};
pub use eq::{EqCoefficients, Equalizer};
pub use limiter::Limiter;
pub use ramp::GainRamp;
pub use spectrum::SpectrumAnalyzer;

/// Number of interleaved channels processed by this crate.
pub const CHANNELS: usize = 2;
