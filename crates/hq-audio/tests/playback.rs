//! Play, pause, stop and failures, driven step by step on the fake device.

mod common;

use std::time::Duration;

use common::{BLOCK, RATE, Rig, sine, write_wav};
use hq_core::{Decibels, EQ_BANDS, EngineCommand, EngineEvent, EqualizerSettings, TrackId, Volume};

/// Frames of the fade applied on start, pause and resume.
const FADE: usize = 480;
/// Delay of the limiter, present even when it is inactive.
const LATENCY: usize = 240;

/// Largest difference between two equally long signals.
fn difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
}

#[test]
fn plays_a_file_unchanged_and_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let source = sine(0, RATE as usize);
    let mut rig = Rig::new();
    rig.load(1, &write_wav(dir.path(), "a.wav", &source));
    let out = rig.run(120);

    // After the fade in, the output is the file delayed by the limiter.
    let steady = (FADE + LATENCY) * 2..source.len();
    let shifted = &source[FADE * 2..source.len() - LATENCY * 2];
    assert!(difference(&out[steady], shifted) < 1e-6);

    let events = rig.events();
    assert!(
        matches!(&events[0], EngineEvent::TrackStarted { id: TrackId(1), info }
        if info.sample_rate == Some(RATE) && info.duration == Some(Duration::from_secs(1)))
    );
    assert_eq!(events[1], EngineEvent::Finished);
    assert!(!rig.core.is_busy());
}

#[test]
fn pause_holds_the_position_and_resume_continues_there() {
    let dir = tempfile::tempdir().unwrap();
    let mut rig = Rig::new();
    rig.load(1, &write_wav(dir.path(), "a.wav", &sine(0, RATE as usize)));
    rig.run(20);

    rig.send(EngineCommand::Pause);
    let fading = rig.run(5);
    assert!(fading[FADE * 2..].iter().all(|&s| s == 0.0));
    let paused_at = rig.shared.position();
    assert_eq!(paused_at, Duration::from_millis(210));
    assert!(rig.run(50).iter().all(|&s| s == 0.0));
    assert_eq!(rig.shared.position(), paused_at);

    rig.send(EngineCommand::Play);
    let resumed = rig.run(10);
    // 10_080 frames were consumed; the limiter still holds the last of them.
    let first = 20 * BLOCK + FADE - LATENCY;
    let expected = sine(first + FADE, 10 * BLOCK - FADE);
    assert!(difference(&resumed[FADE * 2..], &expected) < 1e-6);
}

#[test]
fn stop_silences_and_rewinds() {
    let dir = tempfile::tempdir().unwrap();
    let mut rig = Rig::new();
    rig.load(1, &write_wav(dir.path(), "a.wav", &sine(0, RATE as usize)));
    rig.run(20);
    rig.send(EngineCommand::Stop);
    rig.run(3);
    assert!(rig.run(10).iter().all(|&s| s == 0.0));
    assert_eq!(rig.shared.position(), Duration::ZERO);
    assert!(!rig.core.is_busy());
    assert!(!rig.events().contains(&EngineEvent::Finished));
}

#[test]
fn loading_another_track_drops_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let loud = vec![0.75f32; RATE as usize * 2];
    let quiet = vec![0.25f32; RATE as usize * 2];
    let mut rig = Rig::new();
    rig.load(1, &write_wav(dir.path(), "a.wav", &loud));
    rig.run(10);
    rig.load(2, &write_wav(dir.path(), "b.wav", &quiet));
    let out = rig.run(10);
    // Nothing of the first track is left once the second has faded in.
    assert!(
        out[4 * BLOCK * 2..]
            .iter()
            .all(|&s| (s - 0.25).abs() < 1e-6)
    );
    let ids: Vec<_> = rig
        .events()
        .into_iter()
        .filter_map(|event| match event {
            EngineEvent::TrackStarted { id, .. } => Some(id.0),
            _ => None,
        })
        .collect();
    assert_eq!(ids, [1, 2]);
}

#[test]
fn volume_and_equalizer_reach_the_output() {
    let dir = tempfile::tempdir().unwrap();
    let mut rig = Rig::new();
    rig.load(
        1,
        &write_wav(dir.path(), "a.wav", &sine(0, RATE as usize * 2)),
    );
    rig.run(20);
    let peak = |out: &[f32]| out.iter().fold(0.0f32, |m, s| m.max(s.abs()));

    rig.send(EngineCommand::SetVolume(Volume::new(0.5)));
    rig.run(5);
    // The volume curve is cubic.
    assert!((peak(&rig.run(5)) - 0.5 * 0.125).abs() < 1e-3);

    rig.send(EngineCommand::SetVolume(Volume::MAX));
    rig.send(EngineCommand::SetEqualizer(EqualizerSettings {
        auto_preamp: false,
        preamp: Decibels(-6.0),
        bands: [Decibels(0.0); EQ_BANDS],
        enabled: true,
    }));
    rig.run(20);
    assert!((peak(&rig.run(5)) - 0.5 * Decibels(-6.0).to_amplitude()).abs() < 1e-3);
}

#[test]
fn a_broken_file_is_reported_and_leaves_the_engine_usable() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("broken.flac");
    std::fs::write(&broken, b"not a flac file").unwrap();
    let mut rig = Rig::new();
    rig.load(1, &broken);
    rig.run(5);
    assert!(matches!(
        rig.events()[..],
        [EngineEvent::TrackFailed { id: TrackId(1), .. }]
    ));
    assert!(!rig.core.is_busy());

    rig.load(2, &write_wav(dir.path(), "a.wav", &sine(0, RATE as usize)));
    assert!(rig.run(10).iter().any(|&s| s != 0.0));
}

#[test]
fn pause_right_after_load_stays_silent() {
    let dir = tempfile::tempdir().unwrap();
    let mut rig = Rig::new();
    rig.load(1, &write_wav(dir.path(), "a.wav", &sine(0, RATE as usize)));
    rig.send(EngineCommand::Pause);
    assert!(rig.run(20).iter().all(|&s| s == 0.0));
    // The track is still announced so the interface can show it.
    assert!(matches!(
        rig.events()[..],
        [EngineEvent::TrackStarted { .. }]
    ));
}

#[test]
fn the_engine_thread_starts_and_stops() {
    use hq_audio::AudioEngine;
    use hq_audio::output::FakeOutput;
    use hq_core::PlaybackEngine;

    let engine = AudioEngine::spawn(|| FakeOutput::new(RATE).0, Box::new(|| {})).unwrap();
    engine.send(EngineCommand::Stop).unwrap();
    assert_eq!(engine.position(), Duration::ZERO);
    drop(engine);
}
