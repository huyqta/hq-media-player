//! Every supported format decodes to the right length and content, and broken
//! files are errors rather than panics.

// Helpers outside `#[test]` functions may unwrap too: this file is only tests.
#![allow(clippy::unwrap_used)]

use std::f64::consts::TAU;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use hq_audio::TrackStream;
use hq_audio::render::{RenderOptions, render};

/// Length of every fixture in seconds.
const SECONDS: f64 = 0.5;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn read_all(stream: &mut TrackStream) -> Vec<f32> {
    let mut samples = Vec::new();
    while stream.read(&mut samples).unwrap() {}
    samples
}

/// Strength of `frequency` in one channel: 1.0 for a full scale sine.
fn tone(samples: &[f32], channel: usize, frequency: f64, rate: u32) -> f64 {
    let (mut re, mut im, mut count) = (0.0, 0.0, 0.0);
    for (n, sample) in samples.iter().skip(channel).step_by(2).enumerate() {
        let phase = TAU * frequency * n as f64 / f64::from(rate);
        re += f64::from(*sample) * phase.cos();
        im += f64::from(*sample) * phase.sin();
        count += 1.0;
    }
    2.0 * f64::hypot(re, im) / count
}

/// `(file, sample rate, extra frames allowed)`.
const FORMATS: [(&str, u32, i64); 8] = [
    ("sine.flac", 44_100, 0),
    ("sine.mp3", 44_100, 0),
    // MP4 encoder delay and padding are not trimmed by symphonia.
    ("sine-aac.m4a", 44_100, 2 * 1024 + 1024),
    ("sine-alac.m4a", 44_100, 0),
    ("sine.ogg", 44_100, 0),
    ("sine.opus", 48_000, 0),
    ("sine.wav", 44_100, 0),
    ("sine.aiff", 44_100, 0),
];

#[test]
fn every_format_has_the_right_length_channels_and_tags() {
    for (name, rate, slack) in FORMATS {
        let mut stream = TrackStream::open(&fixture(name), rate).unwrap();
        let samples = read_all(&mut stream);
        let frames = (samples.len() / 2) as i64;
        let expected = (f64::from(rate) * SECONDS) as i64;
        assert!(
            (expected..=expected + slack).contains(&frames),
            "{name}: {frames} frames, expected {expected}"
        );
        assert!(tone(&samples, 0, 440.0, rate) > 0.35, "{name} left");
        assert!(tone(&samples, 1, 880.0, rate) > 0.35, "{name} right");
        assert!(tone(&samples, 0, 880.0, rate) < 0.1, "{name} crosstalk");

        let info = stream.info();
        assert_eq!(info.sample_rate, Some(rate), "{name}");
        assert_eq!(info.channels, Some(2), "{name}");
        assert!(info.codec.is_some(), "{name}");
        // AIFF fixtures carry no such tags, and symphonia 0.6.1 discards the
        // INFO chunk it reads from WAV files.
        if name != "sine.aiff" && name != "sine.wav" {
            assert_eq!(info.title.as_deref(), Some("Bài thử"), "{name}");
            assert_eq!(info.artist.as_deref(), Some("Nghệ sĩ"), "{name}");
        }
    }
}

#[test]
fn resampling_keeps_length_and_pitch() {
    for (name, output) in [
        ("sine.flac", 48_000),
        ("sine.opus", 44_100),
        ("sine.wav", 96_000),
    ] {
        let samples = read_all(&mut TrackStream::open(&fixture(name), output).unwrap());
        assert_eq!(samples.len() / 2, output as usize / 2, "{name} to {output}");
        assert!(
            (tone(&samples, 0, 440.0, output) - 0.5).abs() < 0.02,
            "{name}"
        );
    }
}

#[test]
fn seeking_lands_on_the_exact_frame() {
    for name in ["sine.flac", "sine.wav", "sine-alac.m4a", "sine.aiff"] {
        let mut stream = TrackStream::open(&fixture(name), 44_100).unwrap();
        let whole = read_all(&mut stream);
        for target in [0usize, 1, 4_410, 17_001, 22_049] {
            stream
                .seek(Duration::from_secs_f64(target as f64 / 44_100.0))
                .unwrap();
            let rest = read_all(&mut stream);
            assert_eq!(rest.len(), whole.len() - target * 2, "{name} at {target}");
            assert!(rest == whole[target * 2..], "{name} content at {target}");
        }
    }
}

#[test]
fn seeking_lossy_formats_lands_close_and_past_the_end_is_quiet() {
    for (name, rate, slack) in FORMATS {
        let mut stream = TrackStream::open(&fixture(name), rate).unwrap();
        stream.seek(Duration::from_millis(250)).unwrap();
        let frames = (read_all(&mut stream).len() / 2) as i64;
        let expected = i64::from(rate / 4);
        assert!(
            (expected - 2..=expected + slack + 2).contains(&frames),
            "{name}: {frames} frames after seek, expected {expected}"
        );

        stream.seek(Duration::from_secs(60)).unwrap();
        assert!(read_all(&mut stream).is_empty(), "{name} past the end");
    }
}

#[test]
fn truncated_and_damaged_files_never_panic() {
    let dir = tempfile::tempdir().unwrap();
    for (name, rate, _) in FORMATS {
        let data = fs::read(fixture(name)).unwrap();
        let path = dir.path().join(name);
        for length in [0, 1, 16, 100, 1_000, data.len() / 2, data.len() - 1] {
            fs::write(&path, &data[..length.min(data.len())]).unwrap();
            consume(&path, rate);
        }
        // Scramble a stretch after the header.
        let mut broken = data.clone();
        for (index, byte) in broken.iter_mut().enumerate().skip(200).step_by(7) {
            *byte ^= (index % 251) as u8;
        }
        fs::write(&path, &broken).unwrap();
        consume(&path, rate);
    }

    fn consume(path: &std::path::Path, rate: u32) {
        if let Ok(mut stream) = TrackStream::open(path, rate) {
            let mut samples = Vec::new();
            while let Ok(true) = stream.read(&mut samples) {
                samples.clear();
            }
        }
    }
}

#[test]
fn files_that_are_not_audio_are_errors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.mp3");
    fs::write(&path, "not audio at all ".repeat(100)).unwrap();
    assert!(TrackStream::open(&path, 48_000).is_err());
    assert!(TrackStream::open(&dir.path().join("missing.flac"), 48_000).is_err());
}

#[test]
fn render_writes_a_wav_of_the_same_length() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.wav");
    let boosted = hq_core::EqualizerSettings {
        bands: [hq_core::Decibels(6.0); 10],
        ..Default::default()
    };
    for equalizer in [None, Some(boosted)] {
        let options = RenderOptions {
            sample_rate: Some(48_000),
            equalizer,
        };
        let frames = render(&fixture("sine.flac"), &out, &options).unwrap();
        assert_eq!(frames, 24_000);
        let samples = read_all(&mut TrackStream::open(&out, 48_000).unwrap());
        assert_eq!(samples.len(), 48_000);
        assert!(tone(&samples, 0, 440.0, 48_000) > 0.1);
    }
}
