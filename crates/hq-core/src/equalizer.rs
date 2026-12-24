//! Equalizer settings and the built-in presets. The filtering itself lives in
//! `hq-dsp`.

use serde::{Deserialize, Serialize};

use crate::units::Decibels;

/// Number of equalizer bands.
pub const EQ_BANDS: usize = 10;

/// Centre frequency of each band in hertz.
pub const EQ_FREQUENCIES_HZ: [f32; EQ_BANDS] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

/// Largest boost or cut of a band and of the preamp, in decibels.
pub const EQ_MAX_GAIN_DB: f32 = 12.0;

/// Everything the user can adjust on the equalizer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EqualizerSettings {
    /// Whether the signal is filtered at all.
    pub enabled: bool,
    /// Lower the preamp by the peak of the combined response to avoid clipping.
    pub auto_preamp: bool,
    /// Gain applied before the bands.
    pub preamp: Decibels,
    /// Gain of each band, lowest frequency first.
    pub bands: [Decibels; EQ_BANDS],
}

impl Default for EqualizerSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_preamp: true,
            preamp: Decibels(0.0),
            bands: [Decibels(0.0); EQ_BANDS],
        }
    }
}

impl EqualizerSettings {
    /// A copy with every gain limited to ±[`EQ_MAX_GAIN_DB`] and NaN reset.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.preamp = limit(self.preamp);
        self.bands = self.bands.map(limit);
        self
    }
}

fn limit(gain: Decibels) -> Decibels {
    Decibels(if gain.0.is_nan() {
        0.0
    } else {
        gain.0.clamp(-EQ_MAX_GAIN_DB, EQ_MAX_GAIN_DB)
    })
}

/// A named set of band gains.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqPreset {
    /// Name shown in the preset list.
    pub name: String,
    /// Gain of each band, lowest frequency first.
    pub bands: [Decibels; EQ_BANDS],
}

impl EqPreset {
    /// The presets that ship with the player.
    #[must_use]
    pub fn builtin() -> Vec<Self> {
        const TABLE: [(&str, [f32; EQ_BANDS]); 6] = [
            ("Flat", [0., 0., 0., 0., 0., 0., 0., 0., 0., 0.]),
            ("Rock", [4., 3., 2., 0., -1., -1., 1., 2., 3., 4.]),
            ("Bass", [6., 5., 4., 2., 0., 0., 0., 0., 0., 0.]),
            ("Vocal", [-2., -2., -1., 1., 3., 4., 3., 2., 0., -1.]),
            ("Treble", [0., 0., 0., 0., 0., 1., 2., 4., 5., 6.]),
            ("Night", [-4., -3., -1., 0., 1., 2., 2., 1., -1., -3.]),
        ];
        TABLE
            .iter()
            .map(|(name, gains)| Self {
                name: (*name).to_owned(),
                bands: gains.map(Decibels),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizing_limits_gains() {
        let mut settings = EqualizerSettings {
            preamp: Decibels(40.0),
            ..Default::default()
        };
        settings.bands[0] = Decibels(f32::NAN);
        settings.bands[1] = Decibels(-40.0);
        let clean = settings.sanitized();
        assert_eq!(clean.preamp, Decibels(EQ_MAX_GAIN_DB));
        assert_eq!(clean.bands[0], Decibels(0.0));
        assert_eq!(clean.bands[1], Decibels(-EQ_MAX_GAIN_DB));
    }

    #[test]
    fn flat_preset_comes_first() {
        let presets = EqPreset::builtin();
        assert_eq!(presets[0].bands, [Decibels(0.0); EQ_BANDS]);
        assert_eq!(presets.len(), 6);
    }
}
