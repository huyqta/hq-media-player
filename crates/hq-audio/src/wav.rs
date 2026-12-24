//! Writes 32 bit float stereo WAV files.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use crate::Error;

const CHANNELS: u16 = 2;
const BYTES_PER_SAMPLE: u16 = 4;
/// `WAVE_FORMAT_IEEE_FLOAT`.
const FORMAT_FLOAT: u16 = 3;
/// Bytes before the sample data.
const HEADER_LEN: u32 = 44;

/// An open WAV file being written.
pub struct WavWriter {
    file: BufWriter<File>,
    data_len: u32,
}

impl WavWriter {
    /// Creates `path`, replacing an existing file.
    ///
    /// # Errors
    /// Fails when the file cannot be created or written.
    pub fn create(path: &Path, sample_rate: u32) -> Result<Self, Error> {
        let mut file = BufWriter::new(File::create(path)?);
        let block_align = CHANNELS * BYTES_PER_SAMPLE;
        file.write_all(b"RIFF\0\0\0\0WAVEfmt ")?;
        file.write_all(&16u32.to_le_bytes())?;
        file.write_all(&FORMAT_FLOAT.to_le_bytes())?;
        file.write_all(&CHANNELS.to_le_bytes())?;
        file.write_all(&sample_rate.to_le_bytes())?;
        file.write_all(&(sample_rate * u32::from(block_align)).to_le_bytes())?;
        file.write_all(&block_align.to_le_bytes())?;
        file.write_all(&(BYTES_PER_SAMPLE * 8).to_le_bytes())?;
        file.write_all(b"data\0\0\0\0")?;
        Ok(Self { file, data_len: 0 })
    }

    /// Appends interleaved stereo samples.
    ///
    /// # Errors
    /// Fails when writing fails or the file would pass the 4 GiB WAV limit.
    pub fn write(&mut self, samples: &[f32]) -> Result<(), Error> {
        let added = u32::try_from(samples.len() * usize::from(BYTES_PER_SAMPLE))
            .ok()
            .and_then(|bytes| self.data_len.checked_add(bytes))
            .filter(|total| total.checked_add(HEADER_LEN).is_some())
            .ok_or_else(|| Error::Unsupported("output larger than a WAV file holds".into()))?;
        for sample in samples {
            self.file.write_all(&sample.to_le_bytes())?;
        }
        self.data_len = added;
        Ok(())
    }

    /// Fills in the lengths and flushes.
    ///
    /// # Errors
    /// Fails when writing fails.
    pub fn finish(mut self) -> Result<(), Error> {
        self.file.seek(SeekFrom::Start(4))?;
        self.file
            .write_all(&(self.data_len + HEADER_LEN - 8).to_le_bytes())?;
        self.file.seek(SeekFrom::Start(u64::from(HEADER_LEN) - 4))?;
        self.file.write_all(&self.data_len.to_le_bytes())?;
        self.file.flush()?;
        Ok(())
    }
}
