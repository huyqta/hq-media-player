//! Cost of the callback processing chain on one 10 ms block at 48 kHz.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use hq_core::{Decibels, EQ_BANDS, EqualizerSettings};
use hq_dsp::{EqCoefficients, Equalizer, Limiter};

fn chain(criterion: &mut Criterion) {
    let settings = EqualizerSettings {
        bands: [Decibels(6.0); EQ_BANDS],
        ..Default::default()
    };
    let block: Vec<f32> = (0..960).map(|n| (n as f32 * 0.07).sin()).collect();
    let design = EqCoefficients::design(&settings, 48_000);
    let mut equalizer = Equalizer::new(design, 48_000);
    let mut limiter = Limiter::new(48_000);
    let mut buffer = block.clone();

    criterion.bench_function("equalizer 10 bands, 480 frames", |bencher| {
        bencher.iter(|| {
            buffer.copy_from_slice(&block);
            equalizer.process(black_box(&mut buffer));
        });
    });
    criterion.bench_function("limiter, 480 frames", |bencher| {
        bencher.iter(|| {
            buffer.copy_from_slice(&block);
            limiter.process(black_box(&mut buffer));
        });
    });
    criterion.bench_function("equalizer design", |bencher| {
        bencher.iter(|| EqCoefficients::design(black_box(&settings), 48_000));
    });
}

criterion_group!(benches, chain);
criterion_main!(benches);
