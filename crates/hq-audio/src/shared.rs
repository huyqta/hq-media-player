//! State shared between the engine thread, the audio callback and the user
//! interface. Everything is atomic: the callback must never wait.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// Flags and counters of one output stream.
#[derive(Debug, Default)]
pub struct StreamState {
    /// Set by the engine: audio should be audible.
    pub(crate) playing: AtomicBool,
    /// Raised by the engine to make the callback drop all buffered audio.
    pub(crate) flush_requested: AtomicU64,
    /// Set by the callback once it has done so.
    pub(crate) flush_done: AtomicU64,
    /// Frames taken from the ring and played.
    pub(crate) played: AtomicU64,
    /// Times the ring ran dry while playing.
    pub(crate) underruns: AtomicU64,
    /// Set by the output when the device went away.
    pub(crate) device_lost: AtomicBool,
}

impl StreamState {
    /// Reports that the output device is gone.
    /// Returns `true` the first time, so a repeating failure is reported once.
    pub fn set_device_lost(&self) -> bool {
        !self.device_lost.swap(true, Ordering::AcqRel)
    }
}

/// Number of mono samples kept for visualisation.
pub const TAP_CAPACITY: usize = 16_384;

/// The most recent audio, mixed to mono, for spectrum and oscilloscope. The
/// audio callback writes and the user interface reads, both without blocking. A
/// reader may see a mix of old and new samples, which is harmless on screen.
#[derive(Debug)]
pub struct AnalysisTap {
    samples: Box<[AtomicU32]>,
    written: AtomicU64,
    sample_rate: AtomicU32,
}

impl Default for AnalysisTap {
    fn default() -> Self {
        Self {
            samples: (0..TAP_CAPACITY).map(|_| AtomicU32::new(0)).collect(),
            written: AtomicU64::new(0),
            sample_rate: AtomicU32::new(0),
        }
    }
}

impl AnalysisTap {
    /// Appends interleaved stereo frames. Called from the audio callback.
    pub(crate) fn write(&self, stereo: &[f32]) {
        let mut index = self.written.load(Ordering::Relaxed);
        for frame in stereo.as_chunks::<2>().0 {
            let mono = (frame[0] + frame[1]) * 0.5;
            let slot = (index % TAP_CAPACITY as u64) as usize;
            self.samples[slot].store(mono.to_bits(), Ordering::Relaxed);
            index += 1;
        }
        self.written.store(index, Ordering::Release);
    }

    pub(crate) fn set_sample_rate(&self, sample_rate: u32) {
        self.sample_rate.store(sample_rate, Ordering::Relaxed);
    }

    /// Sample rate of the tapped audio in hertz; zero before anything played.
    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Ordering::Relaxed)
    }

    /// Fills `out` with the newest samples, oldest first, and returns how many
    /// samples have ever been written. A count that stops growing means silence.
    pub fn latest(&self, out: &mut [f32]) -> u64 {
        let written = self.written.load(Ordering::Acquire);
        let available = written.min(TAP_CAPACITY as u64).min(out.len() as u64);
        let silent = out.len() - available as usize;
        out[..silent].fill(0.0);
        for (value, index) in out[silent..].iter_mut().zip(written - available..) {
            let slot = (index % TAP_CAPACITY as u64) as usize;
            *value = f32::from_bits(self.samples[slot].load(Ordering::Relaxed));
        }
        written
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_returns_the_newest_samples_in_order() {
        let tap = AnalysisTap::default();
        let mut out = [9.0; 4];
        tap.write(&[1.0, 1.0, 2.0, 4.0]);
        assert_eq!(tap.latest(&mut out), 2);
        assert_eq!(out, [0.0, 0.0, 1.0, 3.0]);
        for n in 0..TAP_CAPACITY {
            tap.write(&[n as f32, n as f32]);
        }
        tap.latest(&mut out);
        let last = (TAP_CAPACITY - 1) as f32;
        assert_eq!(out, [last - 3.0, last - 2.0, last - 1.0, last]);
    }
}
