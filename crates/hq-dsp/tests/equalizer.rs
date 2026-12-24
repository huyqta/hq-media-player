//! Behaviour of the equalizer measured on real signals.

mod common;

use common::{largest_step, rms, sine};
use hq_core::{Decibels, EQ_BANDS, EQ_FREQUENCIES_HZ, EqualizerSettings};
use hq_dsp::{EqCoefficients, Equalizer};
use proptest::prelude::*;

fn manual(bands: [f32; EQ_BANDS], preamp: f32) -> EqualizerSettings {
    EqualizerSettings {
        enabled: true,
        auto_preamp: false,
        preamp: Decibels(preamp),
        bands: bands.map(Decibels),
    }
}

#[test]
fn gain_at_each_centre_frequency_is_exact() {
    for sample_rate in [44_100, 48_000, 96_000] {
        for (band, frequency) in EQ_FREQUENCIES_HZ.into_iter().enumerate() {
            for gain in [-12.0f32, 6.0, 12.0] {
                let mut bands = [0.0; EQ_BANDS];
                bands[band] = gain;
                let design = EqCoefficients::design(&manual(bands, 0.0), sample_rate);
                let mut equalizer = Equalizer::new(design, sample_rate);

                // Two seconds, measuring the second one once settled.
                let frames = sample_rate as usize * 2;
                let input = sine(f64::from(frequency), sample_rate, frames, 0.1);
                let mut output = input.clone();
                equalizer.process(&mut output);
                let half = input.len() / 2;
                let measured = 20.0 * (rms(&output[half..]) / rms(&input[half..])).log10();
                assert!(
                    (measured - f64::from(gain)).abs() < 0.1,
                    "{frequency} Hz at {sample_rate}: {measured:.3} dB, wanted {gain}"
                );
            }
        }
    }
}

#[test]
fn flat_equalizer_is_bit_exact() {
    let design = EqCoefficients::design(&EqualizerSettings::default(), 48_000);
    let mut equalizer = Equalizer::new(design, 48_000);
    let input = sine(997.0, 48_000, 10_000, 1.3);
    let mut output = input.clone();
    equalizer.process(&mut output);
    let bits = |s: &[f32]| s.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&input), bits(&output));
}

#[test]
fn changing_settings_does_not_click() {
    let sample_rate = 48_000;
    let flat = EqCoefficients::design(&EqualizerSettings::default(), sample_rate);
    let boosted = EqCoefficients::design(&manual([12.0; EQ_BANDS], -12.0), sample_rate);
    let mut equalizer = Equalizer::new(flat, sample_rate);
    let mut signal = sine(1000.0, sample_rate, 48_000, 0.25);

    // Flip back and forth, including changes in the middle of a crossfade.
    for (index, block) in signal.chunks_mut(2 * 700).enumerate() {
        equalizer.set(if index % 3 == 0 { flat } else { boosted });
        equalizer.process(block);
    }

    // The steepest legitimate step is that of the loudest steady sine.
    let mut steady = sine(1000.0, sample_rate, 48_000, 0.25);
    Equalizer::new(boosted, sample_rate).process(&mut steady);
    let limit = largest_step(&steady[steady.len() / 2..], 0)
        .max(largest_step(&sine(1000.0, sample_rate, 100, 0.25), 0));
    assert!(largest_step(&signal, 0) <= limit * 1.2);
}

#[test]
fn reset_applies_the_latest_settings_at_once() {
    let boosted = EqCoefficients::design(&manual([6.0; EQ_BANDS], 0.0), 48_000);
    let mut equalizer = Equalizer::new(EqCoefficients::flat(48_000), 48_000);
    equalizer.set(boosted);
    equalizer.reset();
    let mut expected = sine(440.0, 48_000, 256, 0.1);
    let mut actual = expected.clone();
    Equalizer::new(boosted, 48_000).process(&mut expected);
    equalizer.process(&mut actual);
    assert_eq!(actual, expected);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn any_settings_stay_finite_and_keep_silence(
        bands in prop::array::uniform10(-30.0f32..30.0),
        preamp in -30.0f32..30.0,
        auto_preamp: bool,
        rate in prop::sample::select(vec![8_000u32, 22_050, 44_100, 48_000, 192_000]),
        noise in prop::collection::vec(prop::num::f32::ANY, 2..512),
    ) {
        let mut settings = manual(bands, preamp);
        settings.auto_preamp = auto_preamp;
        let design = EqCoefficients::design(&settings, rate);

        let mut silence = vec![0.0f32; 2048];
        Equalizer::new(design, rate).process(&mut silence);
        prop_assert!(silence.iter().all(|&s| s == 0.0));

        // A bypass hands the input through untouched; anything else must
        // never produce NaN or infinity, whatever comes in.
        let mut signal = noise;
        Equalizer::new(design, rate).process(&mut signal);
        if !design.is_bypass() {
            // An odd trailing sample is not part of a frame and stays as it was.
            let frames = signal.len() / 2 * 2;
            prop_assert!(signal[..frames].iter().all(|s| s.is_finite()));
        }
    }
}
