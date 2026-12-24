//! The body of the audio callback: takes decoded frames from the ring and runs
//! equalizer, limiter, balance and volume over them.
//!
//! This is the realtime region: no allocation, lock, file access, logging,
//! blocking call or panic. `tests/realtime.rs` enforces the first of these.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use hq_dsp::{CHANNELS, EqCoefficients, Equalizer, GainRamp, Limiter};
use rtrb::Consumer;

use crate::shared::{AnalysisTap, StreamState};

/// Frames processed at a time.
const BLOCK_FRAMES: usize = 512;
/// Fade applied when pausing, resuming and before a flush.
const FADE_MS: u32 = 10;
/// Time for volume and balance changes to arrive.
const GAIN_RAMP_MS: u32 = 15;

/// What the engine can change while audio is running. Sent through a lock free
/// triple buffer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RenderParams {
    pub(crate) equalizer: EqCoefficients,
    pub(crate) limiter: bool,
    /// Linear amplitude of the volume control.
    pub(crate) volume: f32,
    /// Linear amplitude of the left and right channel.
    pub(crate) balance: (f32, f32),
}

/// Everything the audio callback owns. All memory is allocated on creation.
pub struct Renderer {
    ring: Consumer<f32>,
    params: triple_buffer::Output<RenderParams>,
    state: Arc<StreamState>,
    tap: Arc<AnalysisTap>,
    equalizer: Equalizer,
    limiter: Limiter,
    volume: GainRamp,
    left: GainRamp,
    right: GainRamp,
    fade: GainRamp,
}

impl Renderer {
    pub(crate) fn new(
        ring: Consumer<f32>,
        mut params: triple_buffer::Output<RenderParams>,
        state: Arc<StreamState>,
        tap: Arc<AnalysisTap>,
        sample_rate: u32,
    ) -> Self {
        let initial = *params.read();
        let frames = |ms: u32| sample_rate * ms / 1000;
        let mut limiter = Limiter::new(sample_rate);
        limiter.set_enabled(initial.limiter);
        limiter.reset();
        tap.set_sample_rate(sample_rate);
        Self {
            ring,
            params,
            state,
            tap,
            equalizer: Equalizer::new(initial.equalizer, sample_rate),
            limiter,
            volume: GainRamp::new(initial.volume, frames(GAIN_RAMP_MS)),
            left: GainRamp::new(initial.balance.0, frames(GAIN_RAMP_MS)),
            right: GainRamp::new(initial.balance.1, frames(GAIN_RAMP_MS)),
            fade: GainRamp::new(0.0, frames(FADE_MS)),
        }
    }

    /// Fills `out`, interleaved stereo, with the next audio.
    pub fn render(&mut self, out: &mut [f32]) {
        self.apply_params();
        let mut start = 0;
        while start + CHANNELS <= out.len() {
            start += self.render_block(&mut out[start..]);
        }
        out[start..].fill(0.0);
    }

    fn apply_params(&mut self) {
        if !self.params.update() {
            return;
        }
        let params = *self.params.read();
        self.equalizer.set(params.equalizer);
        self.limiter.set_enabled(params.limiter);
        self.volume.set_target(params.volume);
        self.left.set_target(params.balance.0);
        self.right.set_target(params.balance.1);
    }

    /// Renders the next block at the start of `out`; returns its length.
    fn render_block(&mut self, out: &mut [f32]) -> usize {
        let flush = self.state.flush_requested.load(Ordering::Acquire);
        let flushing = flush != self.state.flush_done.load(Ordering::Relaxed);
        let playing = self.state.playing.load(Ordering::Acquire) && !flushing;
        self.fade.set_target(if playing { 1.0 } else { 0.0 });

        let mut frames = (out.len() / CHANNELS).min(BLOCK_FRAMES);
        if !playing {
            if self.fade.is_silent() {
                if flushing {
                    self.discard(flush);
                }
                out[..frames * CHANNELS].fill(0.0);
                return frames * CHANNELS;
            }
            // Consume no more than the fade needs, so that resuming continues
            // where the sound stopped.
            frames = frames.min(self.fade.remaining() as usize);
        }

        let block = &mut out[..frames * CHANNELS];
        let taken = pop_frames(&mut self.ring, block);
        // Silence after the last frame lets the limiter play out its delay.
        block[taken * CHANNELS..].fill(0.0);
        if playing && taken < frames {
            self.state.underruns.fetch_add(1, Ordering::Relaxed);
        }

        self.equalizer.process(block);
        self.limiter.process(block);
        // Tapped before volume, so the display keeps moving when turned down.
        self.tap.write(block);
        for frame in block.as_chunks_mut::<CHANNELS>().0 {
            let gain = self.volume.next_gain() * self.fade.next_gain();
            frame[0] *= gain * self.left.next_gain();
            frame[1] *= gain * self.right.next_gain();
        }
        self.state.played.fetch_add(taken as u64, Ordering::Release);
        frames * CHANNELS
    }

    fn discard(&mut self, generation: u64) {
        let buffered = self.ring.slots();
        if let Ok(chunk) = self.ring.read_chunk(buffered) {
            chunk.commit_all();
        }
        self.equalizer.reset();
        self.limiter.reset();
        self.state.flush_done.store(generation, Ordering::Release);
    }
}

/// Moves whole frames from the ring into `block` and returns how many.
fn pop_frames(ring: &mut Consumer<f32>, block: &mut [f32]) -> usize {
    let samples = block.len().min(ring.slots() / CHANNELS * CHANNELS);
    let (_, rest) = ring.pop_partial_slice(&mut block[..samples]);
    (samples - rest.len()) / CHANNELS
}
