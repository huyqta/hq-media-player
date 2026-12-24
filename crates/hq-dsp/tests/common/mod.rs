//! Test signals shared by the integration tests.

// Each test binary uses its own subset of these helpers.
#![allow(dead_code)]

use std::f64::consts::TAU;

/// Interleaved stereo sine with the same signal in both channels.
pub fn sine(frequency: f64, sample_rate: u32, frames: usize, amplitude: f64) -> Vec<f32> {
    (0..frames)
        .flat_map(|n| {
            let phase = TAU * frequency * n as f64 / f64::from(sample_rate);
            [(amplitude * phase.sin()) as f32; 2]
        })
        .collect()
}

/// Root mean square level of a signal.
pub fn rms(samples: &[f32]) -> f64 {
    let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (sum / samples.len() as f64).sqrt()
}

/// Largest difference between consecutive samples of one channel.
pub fn largest_step(samples: &[f32], channel: usize) -> f32 {
    let one: Vec<f32> = samples.iter().skip(channel).step_by(2).copied().collect();
    one.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}
