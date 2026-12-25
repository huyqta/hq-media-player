//! Minimum, maximum and RMS over stretches of a whole track, for drawing its
//! waveform. The length of the track need not be known in advance: when there
//! are too many stretches, neighbours are merged and the stretch doubles.

/// Most buckets a track is summarised in.
pub const MAX_BUCKETS: usize = 4000;
/// Frames per bucket before any merging.
const FIRST_BUCKET_FRAMES: u32 = 256;
const FULL_SCALE: f32 = 32_767.0;

/// Summary of one stretch of audio, both channels together, as 16 bit values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bucket {
    /// Lowest sample.
    pub min: i16,
    /// Highest sample.
    pub max: i16,
    /// Root mean square.
    pub rms: i16,
}

impl Bucket {
    /// The bucket covering both `self` and `other`, taken as equally long.
    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        let square = |value: i16| f32::from(value) * f32::from(value);
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
            rms: ((square(self.rms) + square(other.rms)) / 2.0).sqrt() as i16,
        }
    }
}

/// The summary of a track, or of its beginning while it is still being read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peaks {
    /// Frames each bucket covers; the last one may cover fewer.
    pub frames_per_bucket: u32,
    /// Buckets in playing order.
    pub buckets: Vec<Bucket>,
}

/// Collects [`Peaks`] from audio delivered in pieces.
#[derive(Debug)]
pub struct PeakBuilder {
    peaks: Peaks,
    min: f32,
    max: f32,
    sum_of_squares: f64,
    frames: u32,
}

impl Default for PeakBuilder {
    fn default() -> Self {
        Self {
            peaks: Peaks {
                frames_per_bucket: FIRST_BUCKET_FRAMES,
                buckets: Vec::with_capacity(MAX_BUCKETS),
            },
            min: 0.0,
            max: 0.0,
            sum_of_squares: 0.0,
            frames: 0,
        }
    }
}

impl PeakBuilder {
    /// Adds interleaved stereo audio.
    pub fn push(&mut self, stereo: &[f32]) {
        for frame in stereo.as_chunks::<2>().0 {
            for &sample in frame {
                // `min` and `max` ignore a NaN from a damaged file.
                self.min = self.min.min(sample);
                self.max = self.max.max(sample);
                self.sum_of_squares += f64::from(sample) * f64::from(sample);
            }
            self.frames += 1;
            if self.frames == self.peaks.frames_per_bucket {
                self.close_bucket();
            }
        }
    }

    fn current(&self) -> Bucket {
        let samples = f64::from(self.frames.max(1)) * 2.0;
        let quantize = |value: f32| (value.clamp(-1.0, 1.0) * FULL_SCALE) as i16;
        Bucket {
            min: quantize(self.min),
            max: quantize(self.max),
            rms: quantize((self.sum_of_squares / samples).sqrt() as f32),
        }
    }

    fn close_bucket(&mut self) {
        let bucket = self.current();
        self.peaks.buckets.push(bucket);
        (self.min, self.max, self.sum_of_squares, self.frames) = (0.0, 0.0, 0.0, 0);
        if self.peaks.buckets.len() == MAX_BUCKETS {
            let buckets = &mut self.peaks.buckets;
            for index in 0..MAX_BUCKETS / 2 {
                buckets[index] = buckets[2 * index].merge(buckets[2 * index + 1]);
            }
            buckets.truncate(MAX_BUCKETS / 2);
            self.peaks.frames_per_bucket *= 2;
        }
    }

    /// Everything added so far, including the unfinished bucket.
    #[must_use]
    pub fn peaks(&self) -> Peaks {
        let mut peaks = self.peaks.clone();
        if self.frames > 0 {
            peaks.buckets.push(self.current());
        }
        peaks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_each_bucket() {
        let mut builder = PeakBuilder::default();
        builder.push(&[0.5; 2 * 256]);
        builder.push(&[-1.0, 1.0, f32::NAN, 0.0]);
        let peaks = builder.peaks();
        assert_eq!(peaks.frames_per_bucket, 256);
        let half = 16_383;
        assert_eq!(
            peaks.buckets[0],
            Bucket {
                min: 0,
                max: half,
                rms: half
            }
        );
        assert_eq!(peaks.buckets[1].min, -32_767);
        assert_eq!(peaks.buckets[1].max, 32_767);
    }

    #[test]
    fn long_tracks_stay_within_the_limit_and_keep_their_extremes() {
        let mut builder = PeakBuilder::default();
        let block = vec![0.25; 2 * 4096];
        builder.push(&[0.9, -0.9]);
        for _ in 0..1000 {
            builder.push(&block);
        }
        let peaks = builder.peaks();
        assert!(peaks.buckets.len() <= MAX_BUCKETS);
        assert!(peaks.buckets.len() >= MAX_BUCKETS / 2);
        let covered = peaks.buckets.len() as u64 * u64::from(peaks.frames_per_bucket);
        assert!(covered >= 4_096_001);
        assert!(covered - 4_096_001 < u64::from(peaks.frames_per_bucket));
        assert_eq!(peaks.buckets[0].max, (0.9 * FULL_SCALE) as i16);
    }
}
