//! The logic of the engine thread. [`EngineCore::tick`] never waits, so the
//! thread stays responsive and tests can step it one round at a time.

use std::path::PathBuf;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use hq_core::{EngineCommand, EngineEvent, MediaSource, TrackId, TrackInfo};
use hq_dsp::CHANNELS;

use super::link::{Controls, Link};
use super::{EngineShared, Wake};
use crate::TrackStream;
use crate::output::AudioOutput;

/// Audio that must be buffered before playback starts.
const PREBUFFER_MS: u32 = 100;
/// How long the callback may take to confirm a flush before the device counts
/// as stuck.
const FLUSH_TIMEOUT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transport {
    Idle,
    /// Filling the ring before the first sound.
    Starting {
        autoplay: bool,
    },
    Playing,
    Paused,
}

/// Work that has to wait until the ring is empty.
enum Pending {
    Load {
        id: TrackId,
        path: PathBuf,
        start: Duration,
        autoplay: bool,
    },
    Stop,
}

/// The track that the ring is being filled from.
struct Decoding {
    id: TrackId,
    stream: TrackStream,
}

/// Where a track begins in the stream of frames sent to the device.
struct Mark {
    at: u64,
    id: TrackId,
    info: TrackInfo,
    /// Position within the track at `at`.
    base: Duration,
    announced: bool,
}

/// Engine state and behaviour. Owned by the engine thread.
pub struct EngineCore {
    output: Box<dyn AudioOutput>,
    events: Sender<EngineEvent>,
    shared: EngineShared,
    wake: Wake,
    controls: Controls,
    link: Option<Link>,
    transport: Transport,
    decoding: Option<Decoding>,
    /// Decoded samples not yet in the ring, and how many of them already are.
    buffer: Vec<f32>,
    consumed: usize,
    mark: Option<Mark>,
    /// Frames ever put into the ring of the current link, minus flushed ones.
    written: u64,
    /// Generation and start time of a flush the callback has not confirmed.
    flush: Option<(u64, Instant)>,
    pending: Option<Pending>,
    underruns: u64,
}

impl EngineCore {
    /// Creates an idle engine that reports to `events` and calls `wake`
    /// afterwards. The device is opened on first use.
    #[must_use]
    pub fn new(
        output: Box<dyn AudioOutput>,
        events: Sender<EngineEvent>,
        shared: EngineShared,
        wake: Wake,
    ) -> Self {
        Self {
            output,
            events,
            shared,
            wake,
            controls: Controls::default(),
            link: None,
            transport: Transport::Idle,
            decoding: None,
            buffer: Vec::new(),
            consumed: 0,
            mark: None,
            written: 0,
            flush: None,
            pending: None,
            underruns: 0,
        }
    }

    /// Whether [`EngineCore::tick`] has to run again soon.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.transport != Transport::Idle || self.flush.is_some()
    }

    /// Carries out a command.
    pub fn handle(&mut self, command: EngineCommand) {
        match command {
            EngineCommand::Load {
                id,
                source: MediaSource::File(path),
                start,
                autoplay,
            } => self.after_flush(Pending::Load {
                id,
                path,
                start,
                autoplay,
            }),
            EngineCommand::Play => self.play(),
            EngineCommand::Pause => self.pause(),
            EngineCommand::Stop => {
                self.set_transport(Transport::Idle);
                self.after_flush(Pending::Stop);
            }
            EngineCommand::SetVolume(volume) => {
                self.controls.volume = volume;
                self.publish();
            }
            EngineCommand::SetBalance(balance) => {
                self.controls.balance = balance;
                self.publish();
            }
            EngineCommand::SetEqualizer(equalizer) => {
                self.controls.equalizer = equalizer;
                self.publish();
            }
            EngineCommand::Seek(_) | EngineCommand::SetNext(_) => {}
        }
    }

    /// Does one round of work: completes flushes, refills the ring and reports
    /// what became audible.
    pub fn tick(&mut self) {
        self.complete_flush();
        if self.flush.is_none() {
            self.feed();
            self.start_when_buffered();
            self.report();
            self.finish_when_drained();
        }
        self.log_underruns();
    }

    fn emit(&self, event: EngineEvent) {
        // The receiver only disappears while the application is closing.
        if self.events.send(event).is_ok() {
            (self.wake)();
        }
    }

    fn publish(&mut self) {
        if let Some(link) = &mut self.link {
            link.publish(&self.controls);
        }
    }

    fn set_transport(&mut self, transport: Transport) {
        self.transport = transport;
        if let Some(link) = &self.link {
            link.set_playing(transport == Transport::Playing);
        }
    }

    fn play(&mut self) {
        match self.transport {
            Transport::Paused => self.set_transport(Transport::Playing),
            Transport::Starting { .. } => self.transport = Transport::Starting { autoplay: true },
            Transport::Idle | Transport::Playing => {
                if let Some(Pending::Load { autoplay, .. }) = &mut self.pending {
                    *autoplay = true;
                }
            }
        }
    }

    fn pause(&mut self) {
        match self.transport {
            Transport::Playing => self.set_transport(Transport::Paused),
            Transport::Starting { .. } => self.transport = Transport::Starting { autoplay: false },
            Transport::Idle | Transport::Paused => {}
        }
        if let Some(Pending::Load { autoplay, .. }) = &mut self.pending {
            *autoplay = false;
        }
    }

    /// Empties the ring, then does `work`. Only the latest request is kept.
    fn after_flush(&mut self, work: Pending) {
        self.pending = Some(work);
        match &self.link {
            Some(link) if self.flush.is_none() => {
                let generation = link.state.flush_requested.load(Relaxed) + 1;
                link.state.flush_requested.store(generation, Release);
                self.flush = Some((generation, Instant::now()));
            }
            Some(_) => {}
            None => self.apply_pending(),
        }
    }

    fn complete_flush(&mut self) {
        let Some((generation, since)) = self.flush else {
            return;
        };
        let Some(link) = &self.link else {
            self.flush = None;
            self.apply_pending();
            return;
        };
        if link.state.flush_done.load(Acquire) == generation {
            // Flushed frames were never played.
            self.written = link.played();
        } else if since.elapsed() < FLUSH_TIMEOUT {
            return;
        } else {
            tracing::warn!("the audio device stopped responding; reopening it");
            self.link = None;
        }
        self.flush = None;
        self.apply_pending();
    }

    fn apply_pending(&mut self) {
        self.buffer.clear();
        self.consumed = 0;
        self.decoding = None;
        self.mark = None;
        match self.pending.take() {
            Some(Pending::Load {
                id,
                path,
                start,
                autoplay,
            }) => self.load(id, path, start, autoplay),
            Some(Pending::Stop) => self.shared.set_position(Duration::ZERO),
            None => {}
        }
    }

    fn load(&mut self, id: TrackId, path: PathBuf, start: Duration, autoplay: bool) {
        self.set_transport(Transport::Idle);
        self.shared.set_position(start);
        if self.link.is_none() {
            match Link::open(
                self.output.as_mut(),
                &self.controls,
                self.shared.tap.clone(),
            ) {
                Ok(link) => {
                    self.written = 0;
                    self.underruns = 0;
                    self.link = Some(link);
                }
                Err(error) => {
                    tracing::warn!(%error, "cannot open the audio output");
                    self.emit(EngineEvent::DeviceLost);
                    return;
                }
            }
        }
        let Some(rate) = self.link.as_ref().map(|link| link.sample_rate) else {
            return;
        };
        let opened = TrackStream::open(&path, rate).and_then(|mut stream| {
            if !start.is_zero() {
                stream.seek(start)?;
            }
            Ok(stream)
        });
        match opened {
            Ok(stream) => {
                let info = stream.info().clone();
                self.controls.downmixed = info.channels.is_some_and(|count| count > 2);
                self.publish();
                self.mark = Some(Mark {
                    at: self.written,
                    id,
                    info,
                    base: start,
                    announced: false,
                });
                self.decoding = Some(Decoding { id, stream });
                self.transport = Transport::Starting { autoplay };
            }
            Err(error) => self.emit(EngineEvent::TrackFailed {
                id,
                reason: error.to_string(),
            }),
        }
    }

    /// Fills the ring as far as it goes.
    fn feed(&mut self) {
        loop {
            if self.consumed == self.buffer.len() && !self.decode_more() {
                return;
            }
            let Some(link) = &mut self.link else {
                return;
            };
            // Only whole frames go in, so the channels never swap.
            let free = link.ring.slots() / CHANNELS * CHANNELS;
            let count = free.min(self.buffer.len() - self.consumed);
            if count == 0 && self.consumed < self.buffer.len() {
                return;
            }
            let part = &self.buffer[self.consumed..self.consumed + count];
            let (pushed, _) = link.ring.push_partial_slice(part);
            let pushed = pushed.len();
            self.consumed += pushed;
            self.written += (pushed / CHANNELS) as u64;
        }
    }

    /// Replaces the buffer with the next decoded block. Returns `false` when
    /// there is nothing left to decode.
    fn decode_more(&mut self) -> bool {
        self.buffer.clear();
        self.consumed = 0;
        let Some(track) = &mut self.decoding else {
            return false;
        };
        match track.stream.read(&mut self.buffer) {
            Ok(true) => true,
            Ok(false) => {
                self.decoding = None;
                false
            }
            Err(error) => {
                let id = track.id;
                self.decoding = None;
                self.emit(EngineEvent::TrackFailed {
                    id,
                    reason: error.to_string(),
                });
                false
            }
        }
    }

    fn start_when_buffered(&mut self) {
        let Transport::Starting { autoplay } = self.transport else {
            return;
        };
        let Some(link) = &self.link else {
            return;
        };
        let wanted = (link.sample_rate * PREBUFFER_MS / 1000) as usize;
        if link.buffered_frames() >= wanted || self.decoding.is_none() {
            self.set_transport(if autoplay {
                Transport::Playing
            } else {
                Transport::Paused
            });
        }
    }

    /// Announces the track once it is heard and updates the position.
    fn report(&mut self) {
        let (Some(link), Some(mark)) = (&self.link, &mut self.mark) else {
            return;
        };
        let played = link.played().saturating_sub(mark.at);
        let seconds = played as f64 / f64::from(link.sample_rate);
        self.shared
            .set_position(mark.base + Duration::from_secs_f64(seconds));
        if !mark.announced && (played > 0 || self.transport == Transport::Paused) {
            mark.announced = true;
            let event = EngineEvent::TrackStarted {
                id: mark.id,
                info: mark.info.clone(),
            };
            self.emit(event);
        }
    }

    fn finish_when_drained(&mut self) {
        let drained = self.decoding.is_none()
            && self.consumed == self.buffer.len()
            && self
                .link
                .as_ref()
                .is_some_and(|link| link.played() >= self.written);
        if drained && self.transport == Transport::Playing {
            self.set_transport(Transport::Idle);
            self.mark = None;
            self.emit(EngineEvent::Finished);
        }
    }

    fn log_underruns(&mut self) {
        let Some(link) = &self.link else {
            return;
        };
        let total = link.state.underruns.load(Relaxed);
        // Running dry at the end of a track is expected.
        if total > self.underruns && self.decoding.is_some() {
            tracing::warn!(total, "audio underrun");
        }
        self.underruns = total;
    }
}
