//! A file decoded and converted to the output sample rate.

use std::path::Path;
use std::time::Duration;

use hq_core::TrackInfo;

use crate::Error;
use crate::decode::Decoder;
use crate::resample::Resampler;

/// Interleaved stereo audio of one file at a chosen sample rate.
pub struct TrackStream {
    decoder: Decoder,
    resampler: Option<Resampler>,
    block: Vec<f32>,
    output_rate: u32,
    ended: bool,
}

impl TrackStream {
    /// Opens `path` for output at `output_rate` hertz.
    ///
    /// # Errors
    /// See [`Decoder::open`] and [`Resampler::new`].
    pub fn open(path: &Path, output_rate: u32) -> Result<Self, Error> {
        let decoder = Decoder::open(path)?;
        let resampler = (decoder.sample_rate() != output_rate)
            .then(|| Resampler::new(decoder.sample_rate(), output_rate))
            .transpose()?;
        Ok(Self {
            decoder,
            resampler,
            block: Vec::new(),
            output_rate,
            ended: false,
        })
    }

    /// Properties of the track.
    #[must_use]
    pub fn info(&self) -> &TrackInfo {
        self.decoder.info()
    }

    /// The sample rate of the audio this stream produces.
    #[must_use]
    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    /// Appends more frames to `out`. Returns `false` once everything has been
    /// delivered. A call may append nothing while the resampler fills up.
    ///
    /// # Errors
    /// Fails when the file cannot be read or decoded.
    pub fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, Error> {
        if self.ended {
            return Ok(false);
        }
        self.block.clear();
        if self.decoder.next_block(&mut self.block)? {
            match &mut self.resampler {
                Some(resampler) => resampler.push(&self.block, out)?,
                None => out.extend_from_slice(&self.block),
            }
            return Ok(true);
        }
        self.ended = true;
        if let Some(resampler) = &mut self.resampler {
            resampler.finish(out)?;
        }
        Ok(true)
    }

    /// Continues from `position` in the file.
    ///
    /// # Errors
    /// See [`Decoder::seek`].
    pub fn seek(&mut self, position: Duration) -> Result<(), Error> {
        self.decoder.seek(position)?;
        if let Some(resampler) = &mut self.resampler {
            resampler.reset();
        }
        self.ended = false;
        Ok(())
    }
}
