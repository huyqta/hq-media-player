//! Reads a whole file to summarise its waveform. Slow by nature; run it on a
//! worker thread.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use hq_dsp::waveform::{PeakBuilder, Peaks};

use crate::Error;
use crate::decode::Decoder;

/// Summarises the file at `path`. `progress` sees the builder after every
/// decoded block, with the expected number of frames when the file states it.
/// Returns `None` when `cancel` was set before the end.
///
/// # Errors
/// Fails when the file cannot be opened or decoded.
pub fn analyze(
    path: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(&PeakBuilder, Option<u64>),
) -> Result<Option<Peaks>, Error> {
    let mut decoder = Decoder::open(path)?;
    let rate = f64::from(decoder.sample_rate());
    let expected = decoder
        .info()
        .duration
        .map(|duration| (duration.as_secs_f64() * rate).round() as u64);
    let mut builder = PeakBuilder::default();
    let mut block = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        block.clear();
        if !decoder.next_block(&mut block)? {
            return Ok(Some(builder.peaks()));
        }
        builder.push(&block);
        progress(&builder, expected);
    }
}
