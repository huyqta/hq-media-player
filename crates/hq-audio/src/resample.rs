//! Converts interleaved stereo between sample rates, keeping the exact length:
//! the filter delay is removed at the start and flushed out at the end, so that
//! consecutive tracks join without a gap.

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler as _};

use crate::Error;

const CHANNELS: usize = 2;
/// Frames given to the FFT resampler at a time.
const CHUNK_FRAMES: usize = 1024;

/// A streaming sample rate converter.
pub struct Resampler {
    inner: Fft<f32>,
    ratio: f64,
    /// Input not yet forming a whole chunk.
    input: Vec<f32>,
    output: Vec<f32>,
    frames_in: u64,
    frames_out: u64,
    /// Output frames still to discard to hide the filter delay.
    delay: usize,
}

impl Resampler {
    /// Creates a converter from `input_rate` to `output_rate` hertz.
    ///
    /// # Errors
    /// Fails for a rate of zero or an unusable combination.
    pub fn new(input_rate: u32, output_rate: u32) -> Result<Self, Error> {
        let inner = Fft::<f32>::new(
            input_rate as usize,
            output_rate as usize,
            CHUNK_FRAMES,
            CHANNELS,
            FixedSync::Input,
        )
        .map_err(|error| Error::Resample(error.to_string()))?;
        Ok(Self {
            ratio: f64::from(output_rate) / f64::from(input_rate),
            input: Vec::new(),
            output: vec![0.0; inner.output_frames_max() * CHANNELS],
            delay: inner.output_delay(),
            frames_in: 0,
            frames_out: 0,
            inner,
        })
    }

    /// Feeds interleaved frames and appends whatever output is ready.
    ///
    /// # Errors
    /// Fails only if the resampler rejects its own buffer sizes.
    pub fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) -> Result<(), Error> {
        self.frames_in += (samples.len() / CHANNELS) as u64;
        self.input.extend_from_slice(samples);
        self.drain(u64::MAX, out)
    }

    /// Appends the remainder once the input has ended, then resets.
    ///
    /// # Errors
    /// Fails only if the resampler rejects its own buffer sizes.
    pub fn finish(&mut self, out: &mut Vec<f32>) -> Result<(), Error> {
        let expected = (self.frames_in as f64 * self.ratio).round() as u64;
        while self.frames_out < expected {
            // Silence pushes the last real samples through the filter.
            let needed = self.inner.input_frames_next() * CHANNELS;
            self.input.resize(needed.max(self.input.len()), 0.0);
            self.drain(expected, out)?;
        }
        self.reset();
        Ok(())
    }

    /// Forgets all buffered audio.
    pub fn reset(&mut self) {
        self.inner.reset();
        self.input.clear();
        self.frames_in = 0;
        self.frames_out = 0;
        self.delay = self.inner.output_delay();
    }

    fn drain(&mut self, limit: u64, out: &mut Vec<f32>) -> Result<(), Error> {
        let mut used = 0;
        loop {
            let frames = self.inner.input_frames_next();
            let end = used + frames * CHANNELS;
            if end > self.input.len() {
                break;
            }
            let input = InterleavedSlice::new(&self.input[used..end], CHANNELS, frames)
                .map_err(|error| Error::Resample(error.to_string()))?;
            let capacity = self.output.len() / CHANNELS;
            let mut output = InterleavedSlice::new_mut(&mut self.output, CHANNELS, capacity)
                .map_err(|error| Error::Resample(error.to_string()))?;
            let (_, produced) = self
                .inner
                .process_into_buffer(&input, &mut output, None)
                .map_err(|error| Error::Resample(error.to_string()))?;
            used = end;

            let skipped = self.delay.min(produced);
            self.delay -= skipped;
            let room = limit.saturating_sub(self.frames_out);
            let kept = usize::try_from(room)
                .map_or(produced - skipped, |room| room.min(produced - skipped));
            out.extend_from_slice(&self.output[skipped * CHANNELS..(skipped + kept) * CHANNELS]);
            self.frames_out += kept as u64;
        }
        self.input.drain(..used);
        Ok(())
    }
}
