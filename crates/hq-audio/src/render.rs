//! Runs a file through the same processing as playback and writes the result,
//! so the whole chain can be checked without speakers.

use std::path::Path;

use hq_core::EqualizerSettings;
use hq_dsp::{CHANNELS, EqCoefficients, Equalizer, Limiter};

use crate::wav::WavWriter;
use crate::{Error, TrackStream};

/// How to render.
#[derive(Debug, Clone, Default)]
pub struct RenderOptions {
    /// Output rate in hertz; `None` keeps the rate of the file.
    pub sample_rate: Option<u32>,
    /// Equalizer to apply; `None` leaves the samples untouched.
    pub equalizer: Option<EqualizerSettings>,
}

/// Renders `input` into the WAV file `output` and returns the number of frames.
///
/// # Errors
/// Fails when the input cannot be decoded or the output cannot be written.
pub fn render(input: &Path, output: &Path, options: &RenderOptions) -> Result<u64, Error> {
    let rate = match options.sample_rate {
        Some(rate) => rate,
        None => crate::decode::Decoder::open(input)?.sample_rate(),
    };
    let mut stream = TrackStream::open(input, rate)?;
    let mut chain = options.equalizer.map(|settings| {
        let coefficients = EqCoefficients::design(&settings, rate);
        let limiter = Limiter::new(rate);
        // The limiter delays the signal; that much is cut from the start and
        // flushed out at the end.
        let latency = limiter.latency_frames();
        (Equalizer::new(coefficients, rate), limiter, latency)
    });

    let mut writer = WavWriter::create(output, rate)?;
    let mut frames = 0u64;
    let mut block = Vec::new();
    let mut to_skip = chain.as_ref().map_or(0, |(_, _, latency)| *latency);
    loop {
        block.clear();
        let more = stream.read(&mut block)?;
        if let Some((equalizer, limiter, latency)) = &mut chain {
            equalizer.process(&mut block);
            if !more {
                block.resize(*latency * CHANNELS, 0.0);
            }
            limiter.process(&mut block);
        }
        let skip = to_skip.min(block.len() / CHANNELS);
        to_skip -= skip;
        let kept = &block[skip * CHANNELS..];
        writer.write(kept)?;
        frames += (kept.len() / CHANNELS) as u64;
        if !more {
            break;
        }
    }
    writer.finish()?;
    Ok(frames)
}
