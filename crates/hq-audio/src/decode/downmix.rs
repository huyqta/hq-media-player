//! Mixes any channel layout down to stereo.

use symphonia::core::audio::{Channels, Position};

/// Centre and surround contribution from ITU-R BS.775, -3 dB.
const MINUS_3_DB: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Gain of each source channel into the left and right outputs.
#[derive(Debug, Clone, Default)]
pub(super) struct Downmix {
    gains: Vec<[f32; 2]>,
}

impl Downmix {
    pub(super) fn new(channels: &Channels) -> Self {
        let count = channels.count();
        let gains = match channels {
            // Interleaved samples follow the order of the position bits.
            Channels::Positioned(positions) if count > 2 => {
                positions.iter().map(position_gains).collect()
            }
            // Without positions, the first two channels are left and right.
            _ => (0..count)
                .map(|index| match (count, index) {
                    (1, _) => [1.0, 1.0],
                    (_, 0) => [1.0, 0.0],
                    (_, 1) => [0.0, 1.0],
                    _ => [0.0, 0.0],
                })
                .collect(),
        };
        Self { gains }
    }

    /// Appends the stereo mix of interleaved `samples` with `channels` channels.
    pub(super) fn append(&self, samples: &[f32], channels: usize, out: &mut Vec<f32>) {
        if channels == 2 && self.gains == [[1.0, 0.0], [0.0, 1.0]] {
            out.extend_from_slice(samples);
            return;
        }
        for frame in samples.chunks_exact(channels.max(1)) {
            let mut mixed = [0.0f32; 2];
            for (sample, gains) in frame.iter().zip(&self.gains) {
                mixed[0] += sample * gains[0];
                mixed[1] += sample * gains[1];
            }
            out.extend_from_slice(&mixed);
        }
    }
}

fn position_gains(position: Position) -> [f32; 2] {
    let left = [
        Position::REAR_LEFT,
        Position::SIDE_LEFT,
        Position::TOP_FRONT_LEFT,
    ];
    let right = [
        Position::REAR_RIGHT,
        Position::SIDE_RIGHT,
        Position::TOP_FRONT_RIGHT,
    ];
    if position == Position::FRONT_LEFT || position == Position::FRONT_LEFT_CENTER {
        [1.0, 0.0]
    } else if position == Position::FRONT_RIGHT || position == Position::FRONT_RIGHT_CENTER {
        [0.0, 1.0]
    } else if position == Position::FRONT_CENTER {
        [MINUS_3_DB, MINUS_3_DB]
    } else if left.contains(&position) {
        [MINUS_3_DB, 0.0]
    } else if right.contains(&position) {
        [0.0, MINUS_3_DB]
    } else if position == Position::REAR_CENTER {
        [0.5, 0.5]
    } else {
        // The low frequency channel and anything exotic is dropped.
        [0.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_is_duplicated() {
        let mix = Downmix::new(&Channels::Discrete(1));
        let mut out = Vec::new();
        mix.append(&[0.5, -0.5], 1, &mut out);
        assert_eq!(out, [0.5, 0.5, -0.5, -0.5]);
    }

    #[test]
    fn surround_uses_bs775_weights_and_drops_lfe() {
        let layout = Position::FRONT_LEFT
            | Position::FRONT_RIGHT
            | Position::FRONT_CENTER
            | Position::LFE1
            | Position::REAR_LEFT
            | Position::REAR_RIGHT;
        let mix = Downmix::new(&Channels::Positioned(layout));
        let mut out = Vec::new();
        mix.append(&[0.1, 0.2, 0.3, 0.9, 0.4, 0.5], 6, &mut out);
        assert!((out[0] - (0.1 + MINUS_3_DB * 0.7)).abs() < 1e-6);
        assert!((out[1] - (0.2 + MINUS_3_DB * 0.8)).abs() < 1e-6);
    }
}
