//! Turns equalizer settings into filter coefficients. Runs on any thread except
//! the audio callback: it is pure but does a few thousand transcendental
//! operations.

use hq_core::{Decibels, EQ_BANDS, EQ_FREQUENCIES_HZ, EqualizerSettings};

use crate::biquad::BiquadCoefficients;

/// Quality factor of every band.
const BAND_Q: f64 = 1.41;
/// Bands centred at or above this fraction of the sample rate are skipped.
const MAX_FREQUENCY_RATIO: f64 = 0.45;
/// Points of the logarithmic grid searched for the response peak.
const PEAK_GRID_POINTS: u32 = 480;
/// Lowest frequency of that grid in hertz.
const PEAK_GRID_LOW_HZ: f64 = 10.0;

/// Everything the audio callback needs to equalize. `Copy`, so it can be handed
/// over through a lock free buffer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqCoefficients {
    pub(super) bands: [BiquadCoefficients; EQ_BANDS],
    /// Number of bands below the frequency limit; they come first.
    pub(super) active: usize,
    pub(super) preamp: f64,
    pub(super) bypass: bool,
    sample_rate: f64,
    preamp_db: Decibels,
}

impl EqCoefficients {
    /// Coefficients that leave the signal untouched.
    #[must_use]
    pub fn flat(sample_rate: u32) -> Self {
        Self {
            bands: [BiquadCoefficients::IDENTITY; EQ_BANDS],
            active: 0,
            preamp: 1.0,
            bypass: true,
            sample_rate: f64::from(sample_rate),
            preamp_db: Decibels(0.0),
        }
    }

    /// Designs the filters for `settings` at `sample_rate` hertz.
    #[must_use]
    pub fn design(settings: &EqualizerSettings, sample_rate: u32) -> Self {
        let settings = settings.sanitized();
        let mut design = Self::flat(sample_rate);
        if !settings.enabled {
            return design;
        }
        let limit = MAX_FREQUENCY_RATIO * design.sample_rate;
        for ((slot, frequency), gain) in design
            .bands
            .iter_mut()
            .zip(EQ_FREQUENCIES_HZ)
            .zip(settings.bands)
        {
            let frequency = f64::from(frequency);
            if frequency >= limit {
                break;
            }
            *slot = BiquadCoefficients::peaking(
                frequency,
                design.sample_rate,
                BAND_Q,
                f64::from(gain.0),
            );
            design.active += 1;
        }

        let flat_bands = settings.bands[..design.active].iter().all(|g| g.0 == 0.0);
        let mut preamp_db = f64::from(settings.preamp.0);
        if settings.auto_preamp {
            // Lower the preamp just enough that the loudest frequency of the
            // whole chain ends up at unity gain.
            let peak = if flat_bands { 0.0 } else { design.peak_db() };
            preamp_db -= (preamp_db + peak).max(0.0);
        }
        design.preamp_db = Decibels(preamp_db as f32);
        design.preamp = 10f64.powf(preamp_db / 20.0);
        design.bypass = flat_bands && preamp_db == 0.0;
        design
    }

    /// Whether samples pass through bit for bit.
    #[must_use]
    pub fn is_bypass(&self) -> bool {
        self.bypass
    }

    /// The preamp actually applied, after automatic reduction.
    #[must_use]
    pub fn preamp(&self) -> Decibels {
        self.preamp_db
    }

    /// Combined response of the bands at `frequency` hertz, without the preamp,
    /// in decibels. This is the curve to draw.
    #[must_use]
    pub fn response_db(&self, frequency: f32) -> f32 {
        self.bands_db(f64::from(frequency)) as f32
    }

    fn bands_db(&self, frequency: f64) -> f64 {
        self.bands[..self.active]
            .iter()
            .map(|band| band.magnitude_db(frequency, self.sample_rate))
            .sum()
    }

    fn peak_db(&self) -> f64 {
        let ratio = (self.sample_rate / 2.0 / PEAK_GRID_LOW_HZ).ln();
        (0..PEAK_GRID_POINTS)
            .map(|point| {
                let position = f64::from(point) / f64::from(PEAK_GRID_POINTS);
                self.bands_db(PEAK_GRID_LOW_HZ * (ratio * position).exp())
            })
            .fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boost(bands: &[(usize, f32)]) -> EqualizerSettings {
        let mut settings = EqualizerSettings {
            auto_preamp: false,
            ..Default::default()
        };
        for &(band, gain) in bands {
            settings.bands[band] = Decibels(gain);
        }
        settings
    }

    #[test]
    fn neighbouring_bands_overlap_as_documented() {
        let single = EqCoefficients::design(&boost(&[(5, 12.0)]), 48_000);
        assert!((single.response_db(1000.0) - 12.0).abs() < 0.1);
        assert!((single.response_db(500.0) - 2.5).abs() < 0.4);

        let all: Vec<_> = (0..EQ_BANDS).map(|band| (band, 12.0)).collect();
        let design = EqCoefficients::design(&boost(&all), 48_000);
        assert!(
            (design.peak_db() - 18.4).abs() < 0.3,
            "{}",
            design.peak_db()
        );
    }

    #[test]
    fn auto_preamp_cancels_the_response_peak() {
        let mut settings = boost(&[(0, 12.0), (1, 12.0)]);
        settings.auto_preamp = true;
        let design = EqCoefficients::design(&settings, 44_100);
        let peak = design.peak_db() as f32;
        assert!(peak > 12.0);
        assert!((design.preamp().0 + peak).abs() < 0.01);

        // A preamp that already leaves room is kept as it is.
        settings.preamp = Decibels(-12.0);
        settings.bands = [Decibels(0.0); EQ_BANDS];
        settings.bands[5] = Decibels(3.0);
        let design = EqCoefficients::design(&settings, 44_100);
        assert_eq!(design.preamp(), Decibels(-12.0));
    }

    #[test]
    fn bands_near_nyquist_are_skipped() {
        let settings = boost(&[(9, 12.0)]);
        assert_eq!(EqCoefficients::design(&settings, 32_000).active, 9);
        assert!(EqCoefficients::design(&settings, 32_000).bypass);
        assert_eq!(EqCoefficients::design(&settings, 44_100).active, 10);
    }

    #[test]
    fn flat_or_disabled_is_a_bypass() {
        assert!(EqCoefficients::design(&EqualizerSettings::default(), 48_000).bypass);
        let mut settings = boost(&[(3, 6.0)]);
        settings.enabled = false;
        assert!(EqCoefficients::design(&settings, 48_000).bypass);
    }
}
