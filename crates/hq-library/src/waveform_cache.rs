//! One small file per track, named after a hash of the track's path. The file
//! repeats the path, size and modification time, so a changed or colliding
//! track is analysed again.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use hq_dsp::waveform::{Bucket, MAX_BUCKETS, Peaks};

/// First bytes of a cache file; the digit is the format version.
const MAGIC: &[u8; 4] = b"HQW1";
const BUCKET_BYTES: usize = 6;

/// Why the cache could not be written.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file system operation failed.
    #[error("waveform cache: {0}")]
    Io(#[from] io::Error),
}

/// A folder of cached waveforms.
#[derive(Debug, Clone)]
pub struct WaveformCache {
    folder: PathBuf,
}

impl WaveformCache {
    /// Uses `folder`, which is created when first written to.
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// The stored waveform of `track`, if it is still the same file.
    #[must_use]
    pub fn load(&self, track: &Path) -> Option<Peaks> {
        let identity = identity(track).ok()?;
        let data = fs::read(self.file_for(track)).ok()?;
        decode(data.strip_prefix(identity.as_slice())?)
    }

    /// Stores the waveform of `track` as it is now.
    ///
    /// # Errors
    /// Fails when the track cannot be inspected or the file not written.
    pub fn store(&self, track: &Path, peaks: &Peaks) -> Result<(), Error> {
        let mut data = identity(track)?;
        encode(peaks, &mut data);
        fs::create_dir_all(&self.folder)?;
        let file = self.file_for(track);
        let temporary = file.with_extension("tmp");
        fs::write(&temporary, data)?;
        fs::rename(&temporary, &file)?;
        Ok(())
    }

    fn file_for(&self, track: &Path) -> PathBuf {
        // FNV-1a: stable between builds, unlike the standard library's hasher.
        let hash = track
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
        self.folder.join(format!("{hash:016x}.wave"))
    }
}

/// The header that ties a cache file to one version of one track.
fn identity(track: &Path) -> io::Result<Vec<u8>> {
    let metadata = fs::metadata(track)?;
    let modified = metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let path = track.as_os_str().as_encoded_bytes();
    let mut header = MAGIC.to_vec();
    header.extend((path.len() as u64).to_le_bytes());
    header.extend(path);
    header.extend(metadata.len().to_le_bytes());
    header.extend(modified.as_nanos().to_le_bytes());
    Ok(header)
}

fn encode(peaks: &Peaks, out: &mut Vec<u8>) {
    out.extend(peaks.frames_per_bucket.to_le_bytes());
    for bucket in &peaks.buckets {
        for value in [bucket.min, bucket.max, bucket.rms] {
            out.extend(value.to_le_bytes());
        }
    }
}

/// `None` for anything [`encode`] could not have written.
fn decode(data: &[u8]) -> Option<Peaks> {
    let (frames, data) = data.split_first_chunk::<4>()?;
    let frames_per_bucket = u32::from_le_bytes(*frames);
    let (buckets, rest) = data.as_chunks::<BUCKET_BYTES>();
    if frames_per_bucket == 0 || !rest.is_empty() || buckets.len() > MAX_BUCKETS {
        return None;
    }
    let buckets = buckets
        .iter()
        .map(|b| Bucket {
            min: i16::from_le_bytes([b[0], b[1]]),
            max: i16::from_le_bytes([b[2], b[3]]),
            rms: i16::from_le_bytes([b[4], b[5]]),
        })
        .collect();
    Some(Peaks {
        frames_per_bucket,
        buckets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peaks() -> Peaks {
        Peaks {
            frames_per_bucket: 512,
            buckets: vec![
                Bucket {
                    min: -5,
                    max: 7,
                    rms: 3,
                };
                9
            ],
        }
    }

    #[test]
    fn returns_what_was_stored_until_the_track_changes() {
        let dir = tempfile::tempdir().unwrap();
        let track = dir.path().join("a.flac");
        fs::write(&track, b"one").unwrap();
        let cache = WaveformCache::new(dir.path().join("cache"));
        assert_eq!(cache.load(&track), None);
        cache.store(&track, &peaks()).unwrap();
        assert_eq!(cache.load(&track), Some(peaks()));
        fs::write(&track, b"longer now").unwrap();
        assert_eq!(cache.load(&track), None);
    }

    #[test]
    fn damaged_files_and_missing_tracks_are_not_errors_to_read() {
        let dir = tempfile::tempdir().unwrap();
        let track = dir.path().join("a.flac");
        fs::write(&track, b"one").unwrap();
        let cache = WaveformCache::new(dir.path().to_owned());
        cache.store(&track, &peaks()).unwrap();
        let file = cache.file_for(&track);
        let mut data = fs::read(&file).unwrap();
        data.pop();
        fs::write(&file, data).unwrap();
        assert_eq!(cache.load(&track), None);
        fs::write(&file, b"rubbish").unwrap();
        assert_eq!(cache.load(&track), None);
        let missing = dir.path().join("gone.flac");
        assert_eq!(cache.load(&missing), None);
        assert!(cache.store(&missing, &peaks()).is_err());
    }
}
