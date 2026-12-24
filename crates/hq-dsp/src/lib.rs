//! Signal processing: equalizer and limiter. Pure state machines without I/O.
//! Everything that processes samples is safe to call from the audio callback:
//! it never allocates, locks or panics.
//!
//! Audio is interleaved stereo `f32` throughout.

pub mod biquad;
pub mod eq;
pub mod limiter;
pub mod ramp;

pub use biquad::{Biquad, BiquadCoefficients};
pub use eq::{EqCoefficients, Equalizer};
pub use limiter::Limiter;
pub use ramp::GainRamp;

/// Number of interleaved channels processed by this crate.
pub const CHANNELS: usize = 2;
