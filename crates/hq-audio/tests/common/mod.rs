//! A deterministic engine setup: the fake device plays only when told to.

// Each test binary uses its own subset of these helpers.
#![allow(dead_code, clippy::unwrap_used)]

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crossbeam_channel::{Receiver, unbounded};
use hq_audio::output::{FakeHandle, FakeOutput};
use hq_audio::wav::WavWriter;
use hq_audio::{EngineCore, EngineShared};
use hq_core::{EngineCommand, EngineEvent, MediaSource, TrackId};

/// Rate of the fake device and of the generated files.
pub const RATE: u32 = 48_000;
/// Frames pulled per round, 10 ms.
pub const BLOCK: usize = 480;

pub struct Rig {
    pub core: EngineCore,
    pub device: FakeHandle,
    pub events: Receiver<EngineEvent>,
    pub shared: EngineShared,
}

impl Rig {
    pub fn new() -> Self {
        let (output, device) = FakeOutput::new(RATE);
        let (sender, events) = unbounded();
        let shared = EngineShared::default();
        let core = EngineCore::new(Box::new(output), sender, shared.clone(), Box::new(|| {}));
        Self {
            core,
            device,
            events,
            shared,
        }
    }

    /// Sends a command with volume and timing left to the caller.
    pub fn send(&mut self, command: EngineCommand) {
        self.core.handle(command);
    }

    pub fn load(&mut self, id: i64, path: &Path) {
        // Unity volume makes output comparable with the file sample by sample.
        self.send(EngineCommand::SetVolume(hq_core::Volume::MAX));
        self.send(EngineCommand::Load {
            id: TrackId(id),
            source: MediaSource::File(path.to_owned()),
            start: Duration::ZERO,
            autoplay: true,
        });
    }

    /// Lets engine and device run for `rounds` blocks and returns the output.
    pub fn run(&mut self, rounds: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..rounds {
            self.core.tick();
            out.extend(self.device.pull(BLOCK));
        }
        self.core.tick();
        out
    }

    pub fn events(&self) -> Vec<EngineEvent> {
        self.events.try_iter().collect()
    }
}

/// A sine loud enough to recognise, continuing from frame `first`.
pub fn sine(first: usize, frames: usize) -> Vec<f32> {
    (first..first + frames)
        .flat_map(|n| {
            let value = 0.5 * (TAU * 440.0 * n as f32 / RATE as f32).sin();
            [value, -value]
        })
        .collect()
}

pub fn write_wav(dir: &Path, name: &str, samples: &[f32]) -> PathBuf {
    let path = dir.join(name);
    let mut writer = WavWriter::create(&path, RATE).unwrap();
    writer.write(samples).unwrap();
    writer.finish().unwrap();
    path
}

/// Index of the first frame that is not silent.
pub fn onset(samples: &[f32]) -> usize {
    samples.iter().position(|&s| s != 0.0).unwrap() / 2
}
