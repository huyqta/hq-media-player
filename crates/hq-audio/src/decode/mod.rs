//! Decodes one file into interleaved stereo `f32` at the sample rate of the
//! file. Used by the engine thread and offline tools; blocks on file I/O.

mod downmix;
mod tags;

use std::fs::File;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hq_core::TrackInfo;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::packet::Packet;
use symphonia::core::units::{Time, TimeBase, Timestamp};

use crate::Error;
use downmix::Downmix;

/// Damaged packets tolerated in a row before giving up on the file.
const MAX_BAD_PACKETS: u32 = 64;
/// How far before a seek target decoding restarts, so that codecs which overlap
/// packets have settled when the target is reached. Opus asks for 80 ms.
const SEEK_PREROLL: Duration = Duration::from_millis(100);

/// An open audio file.
pub struct Decoder {
    path: PathBuf,
    format: Box<dyn FormatReader>,
    codec: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    sample_rate: u32,
    downmix: Downmix,
    info: TrackInfo,
    /// Samples as decoded, before downmixing.
    scratch: Vec<f32>,
    /// Block decoded while opening, not yet handed out.
    pending: Vec<f32>,
    /// Frame position that output must start from after a seek.
    skip_until: Option<u64>,
    /// Frames by which packet timestamps run ahead of the audio. Opus in Ogg
    /// counts its pre-skip as part of the timeline.
    timestamp_offset: u64,
    /// The end of the file was reached.
    exhausted: bool,
}

impl Decoder {
    /// Opens a file and decodes its first packet.
    ///
    /// # Errors
    /// Fails when the file cannot be read, is not a supported format, or is too
    /// damaged to produce any audio.
    pub fn open(path: &Path) -> Result<Self, Error> {
        guard(|| Self::open_unguarded(path))
    }

    fn open_unguarded(path: &Path) -> Result<Self, Error> {
        let file = File::open(path)?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(extension);
        }
        let mut format = symphonia::default::get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(open_error)?;

        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| Error::Unsupported("no audio track".into()))?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(CodecParameters::audio)
            .cloned()
            .ok_or_else(|| Error::Unsupported("unknown codec".into()))?;
        let (track_id, time_base, num_frames) = (track.id, track.time_base, track.num_frames);
        let timestamp_offset = match (params.codec, track.delay) {
            (CODEC_ID_OPUS, Some(delay)) => u64::from(delay),
            _ => 0,
        };
        let codec = registry()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(open_error)?;

        let mut info = tags::read(format.as_mut());
        info.codec = Some(codec.codec_info().short_name.to_uppercase());
        info.bits_per_sample = params.bits_per_sample;

        let mut decoder = Self {
            path: path.to_owned(),
            format,
            codec,
            track_id,
            time_base,
            sample_rate: params.sample_rate.unwrap_or(0),
            downmix: Downmix::default(),
            info,
            scratch: Vec::new(),
            pending: Vec::new(),
            skip_until: None,
            timestamp_offset,
            exhausted: false,
        };
        // The first block tells the real rate and channel layout, and proves
        // that the codec can actually read this file.
        let mut first = Vec::new();
        decoder.decode_block(&mut first)?;
        decoder.pending = first;
        if decoder.sample_rate == 0 {
            return Err(Error::Corrupt("no audio could be decoded".into()));
        }
        decoder.info.sample_rate = Some(decoder.sample_rate);
        decoder.info.duration = num_frames.and_then(|frames| {
            // Container frame counts are in time base units.
            let time_base = decoder
                .time_base
                .or_else(|| TimeBase::try_from_recip(decoder.sample_rate))?;
            let time = time_base.calc_duration(frames.into())?;
            Some(Duration::from_nanos(u64::try_from(time.as_nanos()).ok()?))
        });
        Ok(decoder)
    }

    /// Properties of the track.
    #[must_use]
    pub fn info(&self) -> &TrackInfo {
        &self.info
    }

    /// Sample rate of the decoded audio in hertz.
    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Appends the next block of stereo frames to `out`. Returns `false` at the
    /// end of the file; a truncated file simply ends early.
    ///
    /// # Errors
    /// Fails when the file cannot be read or is damaged beyond recovery.
    pub fn next_block(&mut self, out: &mut Vec<f32>) -> Result<bool, Error> {
        if !self.pending.is_empty() {
            out.append(&mut self.pending);
            return Ok(true);
        }
        guard(|| self.decode_block(out))
    }

    /// Continues decoding from `position`. Positions past the end lead to the
    /// end of the file.
    ///
    /// # Errors
    /// Fails when the file cannot be searched.
    pub fn seek(&mut self, position: Duration) -> Result<(), Error> {
        guard(|| self.seek_unguarded(position))
    }

    fn seek_unguarded(&mut self, position: Duration) -> Result<(), Error> {
        // Some readers (MP4) deliver nothing after their end was reached, even
        // after seeking back, so start over with a fresh one.
        if self.exhausted {
            *self = Self::open_unguarded(&self.path)?;
        }
        self.pending.clear();
        self.skip_until = Some(duration_to_frames(position, self.sample_rate));
        let start = position.saturating_sub(SEEK_PREROLL);
        let time = Time::try_from_secs_f64(start.as_secs_f64())
            .ok_or_else(|| Error::Corrupt("seek position out of range".into()))?;
        let to = SeekTo::Time {
            time,
            track_id: Some(self.track_id),
        };
        match self.format.seek(SeekMode::Accurate, to) {
            Ok(_) => {}
            Err(SymphoniaError::SeekError(_)) if self.is_past_end(position) => {
                // Read through to the end.
                self.skip_until = Some(u64::MAX);
            }
            Err(error) => return Err(open_error(error)),
        }
        self.codec.reset();
        Ok(())
    }

    fn is_past_end(&self, position: Duration) -> bool {
        self.info.duration.is_some_and(|length| position >= length)
    }

    fn decode_block(&mut self, out: &mut Vec<f32>) -> Result<bool, Error> {
        let found = self.decode_next(out)?;
        self.exhausted = !found;
        Ok(found)
    }

    fn decode_next(&mut self, out: &mut Vec<f32>) -> Result<bool, Error> {
        let mut bad_packets = 0;
        loop {
            if bad_packets > MAX_BAD_PACKETS {
                return Err(Error::Corrupt("too many damaged packets".into()));
            }
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) | Err(SymphoniaError::ResetRequired) => return Ok(false),
                // A file cut short ends where the data ends.
                Err(SymphoniaError::IoError(error))
                    if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(SymphoniaError::DecodeError(_)) => {
                    bad_packets += 1;
                    continue;
                }
                Err(error) => return Err(open_error(error)),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.append_packet(&packet, out) {
                Ok(0) => {}
                Ok(_) => return Ok(true),
                Err(SymphoniaError::DecodeError(_) | SymphoniaError::IoError(_)) => {
                    bad_packets += 1;
                }
                Err(error) => return Err(open_error(error)),
            }
        }
    }

    /// Decodes one packet and returns the number of frames appended.
    fn append_packet(
        &mut self,
        packet: &Packet,
        out: &mut Vec<f32>,
    ) -> Result<usize, SymphoniaError> {
        let decoded = self.codec.decode(packet)?;
        if decoded.frames() == 0 {
            return Ok(0);
        }
        let rate = decoded.spec().rate();
        if self.sample_rate == 0 || self.info.channels.is_none() {
            self.sample_rate = rate;
            self.downmix = Downmix::new(decoded.spec().channels());
            self.info.channels = u16::try_from(decoded.spec().channels().count()).ok();
        } else if rate != self.sample_rate {
            return Err(SymphoniaError::DecodeError(
                "sample rate changed mid stream",
            ));
        }

        let frames = decoded.frames();
        let skip = match self.skip_until {
            None => 0,
            Some(target) => {
                let start = packet.pts.saturating_add(packet.trim_start);
                let start = frame_of(start, self.time_base, rate) - self.timestamp_offset as i64;
                // Negative positions are encoder priming and are dropped too.
                let early = i128::from(target) - i128::from(start);
                let skip = usize::try_from(early.max(0)).map_or(frames, |e| e.min(frames));
                if skip < frames {
                    self.skip_until = None;
                }
                skip
            }
        };
        decoded.copy_to_vec_interleaved(&mut self.scratch);
        let channels = decoded.num_planes();
        self.downmix
            .append(&self.scratch[skip * channels..], channels, out);
        Ok(frames - skip)
    }
}

/// Position of a packet timestamp in frames. Negative before the audio starts.
fn frame_of(timestamp: Timestamp, time_base: Option<TimeBase>, rate: u32) -> i64 {
    match time_base.and_then(|base| base.calc_time(timestamp)) {
        Some(time) => (time.as_secs_f64() * f64::from(rate)).round() as i64,
        None => timestamp.get(),
    }
}

/// Number of whole frames in `position` at `rate` hertz.
pub(crate) fn duration_to_frames(position: Duration, rate: u32) -> u64 {
    (position.as_secs_f64() * f64::from(rate)).round() as u64
}

fn registry() -> CodecRegistry {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
    registry
}

fn open_error(error: SymphoniaError) -> Error {
    match error {
        SymphoniaError::IoError(error) => Error::Io(error),
        SymphoniaError::Unsupported(what) => Error::Unsupported(what.to_owned()),
        other => Error::Corrupt(other.to_string()),
    }
}

/// Turns a panic inside a third party decoder into an error: one bad file must
/// not take the engine thread down.
fn guard<T>(work: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(Error::Corrupt("the decoder failed".into())))
}
