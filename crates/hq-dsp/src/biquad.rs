//! Second order IIR filter, the building block of the equalizer. Runs inside the
//! audio callback.

use std::f64::consts::TAU;

/// Normalised coefficients (`a0 = 1`) of a biquad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiquadCoefficients {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl BiquadCoefficients {
    /// A filter that leaves the signal unchanged.
    pub const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    /// Peaking equalizer from the RBJ Audio EQ Cookbook.
    ///
    /// `frequency` and `sample_rate` are in hertz, `gain_db` in decibels.
    /// `frequency` must lie strictly between zero and half the sample rate.
    #[must_use]
    pub fn peaking(frequency: f64, sample_rate: f64, q: f64, gain_db: f64) -> Self {
        let a = 10f64.powf(gain_db / 40.0);
        let w = TAU * frequency / sample_rate;
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: -2.0 * w.cos() / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: -2.0 * w.cos() / a0,
            a2: (1.0 - alpha / a) / a0,
        }
    }

    /// Magnitude of the frequency response at `frequency` hertz, in decibels.
    #[must_use]
    pub fn magnitude_db(&self, frequency: f64, sample_rate: f64) -> f64 {
        let w = TAU * frequency / sample_rate;
        let (sin1, cos1) = w.sin_cos();
        let (sin2, cos2) = (2.0 * w).sin_cos();
        // H(z) evaluated on the unit circle, z^-1 = cos(w) - i sin(w).
        let numerator =
            (self.b0 + self.b1 * cos1 + self.b2 * cos2).hypot(self.b1 * sin1 + self.b2 * sin2);
        let denominator =
            (1.0 + self.a1 * cos1 + self.a2 * cos2).hypot(self.a1 * sin1 + self.a2 * sin2);
        20.0 * (numerator / denominator).log10()
    }
}

/// Filter memory, in Direct Form II Transposed.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    s1: f64,
    s2: f64,
}

/// Magnitude below which filter memory is zeroed. Far below audibility, and far
/// above the subnormal range where arithmetic becomes many times slower.
const SILENCE: f64 = 1e-30;

impl Biquad {
    /// Filters one sample.
    #[inline]
    pub fn process(&mut self, coefficients: &BiquadCoefficients, input: f64) -> f64 {
        let c = coefficients;
        let output = c.b0 * input + self.s1;
        self.s1 = c.b1 * input - c.a1 * output + self.s2;
        self.s2 = c.b2 * input - c.a2 * output;
        output
    }

    /// Zeroes memory that has decayed to practically nothing.
    pub fn flush_denormals(&mut self) {
        if self.s1.abs() < SILENCE && self.s2.abs() < SILENCE {
            *self = Self::default();
        }
    }
}
