//! Newtypes that give bare numbers a meaning.

use serde::{Deserialize, Serialize};

/// Identifies a playlist entry for as long as the application runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackId(pub i64);

/// A gain expressed in decibels.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Decibels(pub f32);

impl Decibels {
    /// The linear amplitude factor, `10^(dB/20)`.
    #[must_use]
    pub fn to_amplitude(self) -> f32 {
        10f32.powf(self.0 / 20.0)
    }
}

/// Output volume, from 0 (silent) to 1 (unchanged level).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub struct Volume(f32);

impl Volume {
    /// Full level.
    pub const MAX: Self = Self(1.0);

    /// Creates a volume, clamping to `0.0..=1.0`. NaN becomes silence.
    #[must_use]
    pub fn new(value: f32) -> Self {
        Self(if value.is_nan() {
            0.0
        } else {
            value.clamp(0.0, 1.0)
        })
    }

    /// The slider position in `0.0..=1.0`.
    #[must_use]
    pub fn get(self) -> f32 {
        self.0
    }

    /// Linear amplitude for this slider position. The cubic curve approximates
    /// perceived loudness, so the middle of the slider sounds half as loud.
    #[must_use]
    pub fn amplitude(self) -> f32 {
        self.0 * self.0 * self.0
    }
}

impl Default for Volume {
    fn default() -> Self {
        Self(0.8)
    }
}

impl From<f32> for Volume {
    fn from(value: f32) -> Self {
        Self::new(value)
    }
}

impl From<Volume> for f32 {
    fn from(volume: Volume) -> Self {
        volume.0
    }
}

/// Stereo balance, from -1 (left only) through 0 (centre) to 1 (right only).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub struct Balance(f32);

impl Balance {
    /// Creates a balance, clamping to `-1.0..=1.0`. NaN becomes centre.
    #[must_use]
    pub fn new(value: f32) -> Self {
        Self(if value.is_nan() {
            0.0
        } else {
            value.clamp(-1.0, 1.0)
        })
    }

    /// The position in `-1.0..=1.0`.
    #[must_use]
    pub fn get(self) -> f32 {
        self.0
    }

    /// Amplitude factors for the left and right channels. Only the channel
    /// opposite to the chosen side is attenuated, so the centre is unity.
    #[must_use]
    pub fn gains(self) -> (f32, f32) {
        ((1.0 - self.0).min(1.0), (1.0 + self.0).min(1.0))
    }
}

impl From<f32> for Balance {
    fn from(value: f32) -> Self {
        Self::new(value)
    }
}

impl From<Balance> for f32 {
    fn from(balance: Balance) -> Self {
        balance.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_of_range_values_are_clamped() {
        assert_eq!(Volume::new(2.0).get(), 1.0);
        assert_eq!(Volume::new(f32::NAN).get(), 0.0);
        assert_eq!(Balance::new(-3.0).get(), -1.0);
    }

    #[test]
    fn balance_only_attenuates_the_far_side() {
        assert_eq!(Balance::new(0.0).gains(), (1.0, 1.0));
        assert_eq!(Balance::new(0.25).gains(), (0.75, 1.0));
        assert_eq!(Balance::new(-1.0).gains(), (1.0, 0.0));
    }

    #[test]
    fn six_decibels_roughly_doubles_amplitude() {
        assert!((Decibels(6.0206).to_amplitude() - 2.0).abs() < 1e-3);
    }
}
