//! One open output stream and the engine's ends of everything connected to it.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use hq_core::{Balance, EqualizerSettings, Volume};
use hq_dsp::{CHANNELS, EqCoefficients};
use rtrb::{Producer, RingBuffer};

use crate::Error;
use crate::output::{AudioOutput, OutputStream};
use crate::renderer::{RenderParams, Renderer};
use crate::shared::{AnalysisTap, StreamState};

/// Length of the ring between decoder and callback.
const RING_MS: u32 = 500;

/// The adjustable part of the sound, kept so that streams can be rebuilt.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Controls {
    pub(super) volume: Volume,
    pub(super) balance: Balance,
    pub(super) equalizer: EqualizerSettings,
    /// The audible track was downmixed and may exceed full scale.
    pub(super) downmixed: bool,
}

impl Controls {
    fn params(&self, sample_rate: u32) -> RenderParams {
        let equalizer = EqCoefficients::design(&self.equalizer, sample_rate);
        RenderParams {
            limiter: !equalizer.is_bypass() || self.downmixed,
            equalizer,
            volume: self.volume.amplitude(),
            balance: self.balance.gains(),
        }
    }
}

pub(super) struct Link {
    // Dropped first, which stops the callback.
    _stream: Box<dyn OutputStream>,
    pub(super) ring: Producer<f32>,
    params: triple_buffer::Input<RenderParams>,
    pub(super) state: Arc<StreamState>,
    pub(super) sample_rate: u32,
}

impl Link {
    pub(super) fn open(
        output: &mut dyn AudioOutput,
        controls: &Controls,
        tap: Arc<AnalysisTap>,
    ) -> Result<Self, Error> {
        let sample_rate = output.sample_rate()?;
        let samples = (sample_rate * RING_MS / 1000) as usize * CHANNELS;
        let (ring, consumer) = RingBuffer::new(samples);
        let (params, params_output) =
            triple_buffer::TripleBuffer::new(&controls.params(sample_rate)).split();
        let state = Arc::new(StreamState::default());
        let renderer = Renderer::new(consumer, params_output, state.clone(), tap, sample_rate);
        let stream = output.start(renderer, state.clone())?;
        Ok(Self {
            _stream: stream,
            ring,
            params,
            state,
            sample_rate,
        })
    }

    pub(super) fn publish(&mut self, controls: &Controls) {
        self.params.write(controls.params(self.sample_rate));
    }

    pub(super) fn set_playing(&self, playing: bool) {
        self.state.playing.store(playing, Ordering::Release);
    }

    pub(super) fn played(&self) -> u64 {
        self.state.played.load(Ordering::Acquire)
    }

    /// Frames waiting in the ring.
    pub(super) fn buffered_frames(&self) -> usize {
        (self.ring.buffer().capacity() - self.ring.slots()) / CHANNELS
    }
}
