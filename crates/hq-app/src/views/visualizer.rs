//! The spectrum or oscilloscope beside the time display. It reads what is being
//! played from the analysis tap and analyses it on the UI thread.

use eframe::egui::{self, Vec2};
use hq_audio::shared::AnalysisTap;
use hq_core::Visualizer;
use hq_dsp::spectrum::FFT_SIZE;
use hq_dsp::{Bar, SpectrumAnalyzer, scope};

use crate::app::UiState;
use crate::widgets::oscilloscope::oscilloscope;
use crate::widgets::spectrum::spectrum;

/// Width of one bar including its gap, used to choose how many there are.
const BAR_PITCH: f32 = 5.0;
const MIN_BARS: usize = 20;
const MAX_BARS: usize = 64;
/// Samples visible on the oscilloscope, about 20 ms.
const SCOPE_LENGTH: usize = 1024;
/// Longest step of the animation, so it does not jump after a stall.
const MAX_STEP_S: f32 = 0.1;

/// What the display keeps between frames.
pub struct VisualizerView {
    analyzer: SpectrumAnalyzer,
    samples: Vec<f32>,
    levels: Vec<f32>,
    bars: Vec<Bar>,
    trace_start: usize,
    last_time: Option<f64>,
}

impl Default for VisualizerView {
    fn default() -> Self {
        Self {
            analyzer: SpectrumAnalyzer::default(),
            samples: vec![0.0; FFT_SIZE],
            levels: Vec::new(),
            bars: Vec::new(),
            trace_start: 0,
            last_time: None,
        }
    }
}

impl VisualizerView {
    /// Whether anything is still moving although nothing plays.
    pub fn is_moving(&self) -> bool {
        !self.bars.iter().all(Bar::is_resting)
    }

    /// Advances to `time`. `tap` is `None` when nothing is being heard.
    fn update(&mut self, tap: Option<&AnalysisTap>, count: usize, time: f64) {
        let step = self
            .last_time
            .replace(time)
            .map_or(0.0, |last| ((time - last) as f32).clamp(0.0, MAX_STEP_S));
        match tap {
            Some(tap) => {
                tap.latest(&mut self.samples);
                self.analyzer.analyze(&self.samples);
            }
            None => {
                self.samples.fill(0.0);
                self.analyzer.analyze(&[]);
            }
        }
        self.levels.resize(count, 0.0);
        self.bars.resize(count, Bar::default());
        let rate = tap.map_or(0, AnalysisTap::sample_rate);
        self.analyzer.bars(rate, &mut self.levels);
        for (bar, level) in self.bars.iter_mut().zip(&self.levels) {
            bar.update(*level, step);
        }
        self.trace_start = scope::trigger(&self.samples, SCOPE_LENGTH);
    }

    fn trace(&self) -> &[f32] {
        let end = (self.trace_start + SCOPE_LENGTH).min(self.samples.len());
        &self.samples[self.trace_start..end]
    }
}

/// Draws the display and switches its kind on a click. `tap` is `None` when it
/// should come to rest.
pub fn visualizer(ui: &mut egui::Ui, state: &mut UiState, tap: Option<&AnalysisTap>, size: Vec2) {
    let count = ((size.x / BAR_PITCH) as usize).clamp(MIN_BARS, MAX_BARS);
    let time = ui.input(|input| input.time);
    // Reduced motion keeps the display at rest.
    let tap = tap.filter(|_| !state.interface.reduce_motion);
    state.visualizer.update(tap, count, time);
    let (view, skin) = (&state.visualizer, &state.skin);
    let response = match state.interface.visualizer {
        Visualizer::Spectrum => spectrum(ui, skin, &view.bars, state.strings.spectrum, size),
        Visualizer::Oscilloscope => {
            oscilloscope(ui, skin, view.trace(), state.strings.oscilloscope, size)
        }
    };
    if response
        .on_hover_text(state.strings.switch_display)
        .clicked()
    {
        state.interface.visualizer = match state.interface.visualizer {
            Visualizer::Spectrum => Visualizer::Oscilloscope,
            Visualizer::Oscilloscope => Visualizer::Spectrum,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_to_rest_without_a_signal() {
        let mut view = VisualizerView::default();
        view.update(None, 32, 0.0);
        assert!(!view.is_moving());
        view.bars[3].update(0.0, 0.0);
        assert!(view.is_moving());
        for frame in 1..600 {
            view.update(None, 32, f64::from(frame) / 60.0);
        }
        assert!(!view.is_moving());
        assert_eq!(view.trace().len(), SCOPE_LENGTH);
    }
}
