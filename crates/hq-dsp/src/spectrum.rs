//! Magnitude spectrum of a mono signal, grouped into bars for display. Used on
//! the UI thread; all buffers are reused between calls.

use std::f32::consts::TAU;
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

/// Samples per analysis.
pub const FFT_SIZE: usize = 4096;
/// Lowest frequency shown by a bar, in hertz.
pub const BAR_LOW_HZ: f32 = 40.0;
/// Highest frequency shown by a bar, in hertz.
pub const BAR_HIGH_HZ: f32 = 16_000.0;
/// Level reported for silence, in dB relative to full scale.
pub const SILENCE_DB: f32 = -140.0;

/// Windowed FFT with its working memory.
pub struct SpectrumAnalyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    /// Turns a bin magnitude into an amplitude: 2 over the window sum.
    scale: f32,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// Level of each bin, with peaks corrected for falling between bins.
    levels: Vec<f32>,
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        // Periodic Hann window.
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|n| 0.5 - 0.5 * (TAU * n as f32 / FFT_SIZE as f32).cos())
            .collect();
        Self {
            scale: 2.0 / window.iter().sum::<f32>(),
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            levels: vec![SILENCE_DB; FFT_SIZE / 2 + 1],
            window,
            fft,
        }
    }
}

impl SpectrumAnalyzer {
    /// Analyses the first [`FFT_SIZE`] samples; missing ones count as silence.
    pub fn analyze(&mut self, samples: &[f32]) {
        self.input.fill(0.0);
        for ((slot, sample), weight) in self.input.iter_mut().zip(samples).zip(&self.window) {
            *slot = sample * weight;
        }
        let done =
            self.fft
                .process_with_scratch(&mut self.input, &mut self.output, &mut self.scratch);
        // Only wrong buffer lengths fail, and they all come from the plan.
        if done.is_err() {
            self.levels.fill(SILENCE_DB);
            return;
        }
        for (level, bin) in self.levels.iter_mut().zip(&self.output) {
            let amplitude = bin.norm() * self.scale;
            *level = (20.0 * amplitude.log10()).max(SILENCE_DB);
        }
        self.correct_peaks();
    }

    /// Raises each local maximum to the top of the parabola through it and its
    /// neighbours. A Hann window otherwise reads up to 1.4 dB low for a tone
    /// halfway between two bins.
    /// J. O. Smith, "Spectral Audio Signal Processing", quadratic interpolation.
    fn correct_peaks(&mut self) {
        let mut left = self.levels[0];
        for index in 1..self.levels.len() - 1 {
            let (middle, right) = (self.levels[index], self.levels[index + 1]);
            if middle > left && middle >= right {
                let curvature = left - 2.0 * middle + right;
                let offset = 0.5 * (left - right) / curvature;
                self.levels[index] = middle - 0.25 * (left - right) * offset;
            }
            left = middle;
        }
    }

    /// Fills `bars` with levels in dBFS, spaced logarithmically from
    /// [`BAR_LOW_HZ`] to [`BAR_HIGH_HZ`].
    pub fn bars(&self, sample_rate: u32, bars: &mut [f32]) {
        let bin_width = sample_rate.max(1) as f32 / FFT_SIZE as f32;
        let count = bars.len() as f32;
        let ratio = BAR_HIGH_HZ / BAR_LOW_HZ;
        let edge = |index: usize| BAR_LOW_HZ * ratio.powf(index as f32 / count) / bin_width;
        let top = self.levels.len() - 1;
        for (index, bar) in bars.iter_mut().enumerate() {
            let (low, high) = (edge(index), edge(index + 1));
            let first = (low.ceil() as usize).min(top);
            let end = (high.ceil() as usize).min(top);
            *bar = if first < end {
                self.levels[first..end]
                    .iter()
                    .copied()
                    .fold(SILENCE_DB, f32::max)
            } else {
                // Narrower than a bin: read between the two around it.
                let centre = (low * high).sqrt().min(top as f32);
                let below = (centre.floor() as usize).min(top - 1);
                let along = centre - below as f32;
                self.levels[below] * (1.0 - along) + self.levels[below + 1] * along
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frequency: f32, rate: u32) -> Vec<f32> {
        (0..FFT_SIZE)
            .map(|n| (TAU * frequency * n as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn full_scale_sine_peaks_in_its_bar_at_zero_dbfs() {
        let mut analyzer = SpectrumAnalyzer::default();
        for rate in [44_100, 48_000, 96_000] {
            for count in [20, 48, 64] {
                analyzer.analyze(&sine(1_000.0, rate));
                let mut bars = vec![0.0; count];
                analyzer.bars(rate, &mut bars);
                let ratio = BAR_HIGH_HZ / BAR_LOW_HZ;
                let expected = (count as f32 * (1_000.0 / BAR_LOW_HZ).ln() / ratio.ln()) as usize;
                let (loudest, level) = bars
                    .iter()
                    .copied()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .unwrap();
                assert_eq!(loudest, expected, "{rate} Hz, {count} bars");
                assert!(level.abs() <= 0.5, "{level} dB at {rate} Hz, {count} bars");
            }
        }
    }

    #[test]
    fn silence_and_short_input_stay_finite() {
        let mut analyzer = SpectrumAnalyzer::default();
        let mut bars = [1.0; 64];
        for samples in [&[][..], &[0.0; 10][..]] {
            analyzer.analyze(samples);
            analyzer.bars(0, &mut bars);
            assert!(bars.iter().all(|&level| level == SILENCE_DB), "{bars:?}");
        }
    }
}
