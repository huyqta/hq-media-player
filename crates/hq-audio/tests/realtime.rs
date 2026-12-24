//! The audio callback must not allocate or free memory, whatever the engine is
//! doing. A violation aborts the test process.

mod common;

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use common::{BLOCK, RATE, Rig, sine, write_wav};
use hq_core::{Balance, Decibels, EQ_BANDS, EngineCommand, EqualizerSettings, Volume};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

/// Runs the engine freely but plays every block under the allocation guard.
fn run_guarded(rig: &mut Rig, rounds: usize) {
    // Larger than one internal block, like some device buffers.
    let mut out = vec![0.0f32; BLOCK * 3 * 2];
    for _ in 0..rounds {
        rig.core.tick();
        assert_no_alloc(|| rig.device.pull_into(&mut out));
    }
}

#[test]
fn callback_never_allocates() {
    let dir = tempfile::tempdir().unwrap();
    let first = write_wav(dir.path(), "a.wav", &sine(0, RATE as usize));
    let second = write_wav(dir.path(), "b.wav", &sine(0, 4_000));
    let boosted = EqualizerSettings {
        bands: [Decibels(9.0); EQ_BANDS],
        ..Default::default()
    };
    let mut rig = Rig::new();
    rig.load(1, &first);
    run_guarded(&mut rig, 10);
    for command in [
        EngineCommand::SetEqualizer(boosted),
        EngineCommand::SetVolume(Volume::new(0.3)),
        EngineCommand::SetBalance(Balance::new(-0.5)),
        EngineCommand::Pause,
        EngineCommand::Play,
        EngineCommand::SetEqualizer(EqualizerSettings::default()),
        EngineCommand::Stop,
    ] {
        rig.send(command);
        run_guarded(&mut rig, 4);
    }
    // A short track that runs dry.
    rig.load(2, &second);
    run_guarded(&mut rig, 20);
}
