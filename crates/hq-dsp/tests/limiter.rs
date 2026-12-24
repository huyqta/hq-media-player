//! Behaviour of the limiter measured on real signals.

mod common;

use common::sine;
use hq_dsp::Limiter;
use proptest::prelude::*;

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn nothing_exceeds_the_ceiling_at_18_db_over() {
    for sample_rate in [44_100, 48_000, 96_000] {
        let mut limiter = Limiter::new(sample_rate);
        let mut signal = sine(100.0, sample_rate, 20_000, 7.95);
        // A lone spike is the hardest case for the attack.
        signal[30_000] = -40.0;
        limiter.process(&mut signal);
        assert!(peak(&signal) <= limiter.ceiling());
        assert!(peak(&signal) > 0.8, "limited, not muted");
    }
}

#[test]
fn quiet_signal_is_only_delayed() {
    let mut limiter = Limiter::new(48_000);
    let input = sine(440.0, 48_000, 4_000, 0.5);
    let mut output = input.clone();
    limiter.process(&mut output);
    let latency = limiter.latency_frames() * 2;
    assert_eq!(latency, 480);
    assert_eq!(&output[latency..], &input[..input.len() - latency]);
}

#[test]
fn disabled_keeps_latency_and_passes_loud_audio_unchanged() {
    let mut limiter = Limiter::new(48_000);
    limiter.set_enabled(false);
    limiter.reset();
    let input = sine(440.0, 48_000, 4_000, 1.5);
    let mut output = input.clone();
    limiter.process(&mut output);
    let latency = limiter.latency_frames() * 2;
    assert_eq!(&output[latency..], &input[..input.len() - latency]);
}

#[test]
fn switching_on_and_off_does_not_jump() {
    let sample_rate = 48_000;
    let mut limiter = Limiter::new(sample_rate);
    let mut signal = sine(100.0, sample_rate, 48_000, 2.0);
    for (index, block) in signal.chunks_mut(2 * 3_000).enumerate() {
        limiter.set_enabled(index % 2 == 0);
        limiter.process(block);
    }
    // A 100 Hz sine of amplitude 2 moves at most 0.027 per sample.
    assert!(common::largest_step(&signal[1_000..], 0) < 0.04);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn arbitrary_input_respects_the_ceiling(
        samples in prop::collection::vec(prop_oneof![-50.0f32..50.0, prop::num::f32::ANY], 2..4_000),
    ) {
        let mut limiter = Limiter::new(8_000);
        let mut signal = samples;
        signal.truncate(signal.len() / 2 * 2);
        limiter.process(&mut signal);
        prop_assert!(signal.iter().all(|s| s.is_finite() && s.abs() <= limiter.ceiling()));
    }
}
