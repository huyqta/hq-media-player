//! An output without a sound card: the test decides when audio is consumed.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{AudioOutput, OutputStream};
use crate::Error;
use crate::renderer::Renderer;
use crate::shared::StreamState;

#[derive(Default)]
struct Slot {
    renderer: Option<Renderer>,
    state: Option<Arc<StreamState>>,
    streams_started: usize,
}

/// The engine side of the fake device.
pub struct FakeOutput {
    sample_rate: u32,
    slot: Arc<Mutex<Slot>>,
}

/// The test side of the fake device.
#[derive(Clone)]
pub struct FakeHandle {
    slot: Arc<Mutex<Slot>>,
}

struct FakeStream {
    slot: Arc<Mutex<Slot>>,
}

fn lock(slot: &Mutex<Slot>) -> MutexGuard<'_, Slot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeOutput {
    /// A fake device running at `sample_rate` hertz and the handle to drive it.
    #[must_use]
    pub fn new(sample_rate: u32) -> (Self, FakeHandle) {
        let slot = Arc::new(Mutex::new(Slot::default()));
        let handle = FakeHandle { slot: slot.clone() };
        (Self { sample_rate, slot }, handle)
    }
}

impl AudioOutput for FakeOutput {
    fn sample_rate(&mut self) -> Result<u32, Error> {
        Ok(self.sample_rate)
    }

    fn start(
        &mut self,
        renderer: Renderer,
        state: Arc<StreamState>,
    ) -> Result<Box<dyn OutputStream>, Error> {
        let mut slot = lock(&self.slot);
        slot.renderer = Some(renderer);
        slot.state = Some(state);
        slot.streams_started += 1;
        Ok(Box::new(FakeStream {
            slot: self.slot.clone(),
        }))
    }
}

impl OutputStream for FakeStream {}

impl Drop for FakeStream {
    fn drop(&mut self) {
        let mut slot = lock(&self.slot);
        slot.renderer = None;
        slot.state = None;
    }
}

impl FakeHandle {
    /// Plays `out.len() / 2` frames into `out`; silence when no stream is open.
    pub fn pull_into(&self, out: &mut [f32]) {
        match &mut lock(&self.slot).renderer {
            Some(renderer) => renderer.render(out),
            None => out.fill(0.0),
        }
    }

    /// Plays `frames` frames and returns them.
    #[must_use]
    pub fn pull(&self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        self.pull_into(&mut out);
        out
    }

    /// Whether a stream is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        lock(&self.slot).renderer.is_some()
    }

    /// Number of streams opened so far.
    #[must_use]
    pub fn streams_started(&self) -> usize {
        lock(&self.slot).streams_started
    }

    /// Behaves like an unplugged device.
    pub fn unplug(&self) {
        if let Some(state) = &lock(&self.slot).state {
            state.set_device_lost();
        }
    }
}
