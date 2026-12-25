//! The logic of the engine thread. [`EngineCore::tick`] never waits, so the
//! thread stays responsive and tests can step it one round at a time.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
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
/// Remaining audio at which the following track is opened in advance.
const PRELOAD_REMAINING: Duration = Duration::from_secs(5);
/// How long a paused or stopped engine keeps the device, so that the computer
/// can sleep afterwards.
const IDLE_RELEASE: Duration = Duration::from_secs(10);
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
    Seek(Duration),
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
    path: PathBuf,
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
    /// The audible track first, followed by tracks already in the ring.
    marks: VecDeque<Mark>,
    /// The track to continue with, and its stream once opened in advance.
    next: Option<(TrackId, PathBuf)>,
    prepared: Option<Decoding>,
    /// Frames ever put into the ring of the current link, minus flushed ones.
    written: u64,
    /// Generation and start time of a flush the callback has not confirmed.
    flush: Option<(u64, Instant)>,
    pending: Option<Pending>,
    underruns: u64,
    /// Since when nothing has been playing.
    idle_since: Option<Instant>,
    idle_release: Duration,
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
            marks: VecDeque::new(),
            next: None,
            prepared: None,
            written: 0,
            flush: None,
            pending: None,
            underruns: 0,
            idle_since: None,
            idle_release: IDLE_RELEASE,
        }
    }

    /// Changes how long the device is kept while nothing plays.
    pub fn set_idle_release(&mut self, delay: Duration) {
        self.idle_release = delay;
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
                source,
                start,
                autoplay,
            } => match source {
                MediaSource::File(path) => {
                    self.forget_next();
                    self.after_flush(Pending::Load {
                        id,
                        path,
                        start,
                        autoplay,
                    });
                }
                MediaSource::Online(_) => self.emit(EngineEvent::TrackFailed {
                    id,
                    reason: "a web source has to be downloaded first".into(),
                }),
            },
            EngineCommand::Play => self.play(),
            EngineCommand::Pause => self.pause(),
            EngineCommand::Stop => {
                self.forget_next();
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
            EngineCommand::Seek(position) => self.seek(position),
            EngineCommand::SetNext(next) => {
                let next = next.and_then(|(id, source)| Some((id, source.path()?.to_owned())));
                self.set_next(next);
            }
        }
    }

    /// Does one round of work: completes flushes, refills the ring and reports
    /// what became audible.
    pub fn tick(&mut self) {
        self.complete_flush();
        self.check_device();
        if self.flush.is_none() {
            self.feed();
            self.start_when_buffered();
            self.report();
            self.finish_when_drained();
        }
        self.release_when_idle();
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
            Transport::Paused if self.link.is_some() => self.set_transport(Transport::Playing),
            // The device was released: open it again where playback stopped.
            Transport::Paused => {
                if let Some(mark) = self.marks.pop_front() {
                    let position = mark.base;
                    self.start_track(mark, None, position, true);
                }
            }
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

    fn seek(&mut self, position: Duration) {
        if let Some(Pending::Load { start, .. }) = &mut self.pending {
            *start = position;
        } else if !self.marks.is_empty() {
            // Shown at once, so the interface does not jump back meanwhile.
            self.shared.set_position(position);
            self.after_flush(Pending::Seek(position));
        }
    }

    fn set_next(&mut self, next: Option<(TrackId, PathBuf)>) {
        // The same track may already follow in the ring; queueing it once more
        // would play it twice.
        let queued = self.marks.len() > 1
            && self.marks.back().map(|mark| mark.id) == next.as_ref().map(|(id, _)| *id);
        if queued {
            return;
        }
        if self.prepared.as_ref().map(|track| track.id) != next.as_ref().map(|(id, _)| *id) {
            self.prepared = None;
        }
        self.next = next;
    }

    fn forget_next(&mut self) {
        self.next = None;
        self.prepared = None;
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
            self.written = 0;
        }
        self.flush = None;
        self.apply_pending();
    }

    fn apply_pending(&mut self) {
        self.buffer.clear();
        self.consumed = 0;
        match self.pending.take() {
            Some(Pending::Load {
                id,
                path,
                start,
                autoplay,
            }) => {
                self.decoding = None;
                self.marks.clear();
                self.set_transport(Transport::Idle);
                let mark = Mark {
                    at: 0,
                    id,
                    path,
                    info: TrackInfo::default(),
                    base: start,
                    announced: false,
                };
                self.start_track(mark, None, start, autoplay);
            }
            Some(Pending::Seek(position)) => self.apply_seek(position),
            Some(Pending::Stop) => {
                self.decoding = None;
                self.marks.clear();
                self.shared.set_position(Duration::ZERO);
            }
            None => {}
        }
    }

    fn apply_seek(&mut self, position: Duration) {
        let Some(mut audible) = self.marks.pop_front() else {
            return;
        };
        // A track that had already been appended goes back to being the next.
        if let Some(appended) = self.marks.pop_front() {
            self.next = Some((appended.id, appended.path));
            self.prepared = None;
            self.decoding = None;
        }
        self.marks.clear();
        let reusable = self.decoding.take().filter(|track| track.id == audible.id);
        if self.link.is_none() {
            // Released while paused; remember where to resume.
            audible.base = position;
            self.marks.push_back(audible);
            return;
        }
        let autoplay = matches!(
            self.transport,
            Transport::Playing | Transport::Starting { autoplay: true }
        );
        self.start_track(audible, reusable, position, autoplay);
    }

    /// Makes `mark` the audible track from `position` on, opening the device and
    /// the file as needed.
    fn start_track(
        &mut self,
        mut mark: Mark,
        reusable: Option<Decoding>,
        position: Duration,
        autoplay: bool,
    ) {
        mark.base = position;
        self.shared.set_position(position);
        let Some(rate) = self.open_link() else {
            // Keep the track so that pressing play tries again.
            self.marks.push_front(mark);
            self.set_transport(Transport::Paused);
            self.emit(EngineEvent::DeviceLost);
            return;
        };
        let reusable = reusable.filter(|track| track.stream.output_rate() == rate);
        let opened = match reusable {
            Some(mut track) => track.stream.seek(position).map(|()| track.stream),
            None => open_at(&mark.path, rate, position),
        };
        match opened {
            Ok(stream) => {
                mark.info = stream.info().clone();
                mark.at = self.written;
                self.controls.downmixed = mark.info.channels.is_some_and(|count| count > 2);
                self.publish();
                self.decoding = Some(Decoding {
                    id: mark.id,
                    stream,
                });
                self.marks.push_front(mark);
                self.set_transport(Transport::Starting { autoplay });
                // Nothing will be heard yet, so there is nothing to wait for.
                if !autoplay {
                    self.announce_front();
                }
            }
            Err(error) => {
                self.set_transport(Transport::Idle);
                self.emit(EngineEvent::TrackFailed {
                    id: mark.id,
                    reason: error.to_string(),
                });
            }
        }
    }

    /// The sample rate of the output, opening it first if necessary.
    fn open_link(&mut self) -> Option<u32> {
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
                Err(error) => tracing::warn!(%error, "cannot open the audio output"),
            }
        }
        self.link.as_ref().map(|link| link.sample_rate)
    }

    /// Gives up the device but remembers the audible track and position.
    fn release(&mut self) {
        self.report();
        let position = self.shared.position();
        self.link = None;
        self.written = 0;
        self.flush = None;
        self.decoding = None;
        self.prepared = None;
        self.buffer.clear();
        self.consumed = 0;
        if let Some(appended) = self.marks.drain(1.min(self.marks.len())..).next() {
            self.next = Some((appended.id, appended.path));
        }
        if let Some(mark) = self.marks.front_mut() {
            mark.base = position;
            mark.at = 0;
        }
    }

    fn check_device(&mut self) {
        let lost = self
            .link
            .as_ref()
            .is_some_and(|link| link.state.device_lost.load(Acquire));
        if !lost {
            return;
        }
        let was_playing = matches!(
            self.transport,
            Transport::Playing | Transport::Starting { autoplay: true }
        );
        self.release();
        if matches!(
            self.transport,
            Transport::Starting { .. } | Transport::Playing
        ) {
            self.transport = Transport::Paused;
        }
        // Anything waiting for the old device happens without it.
        if self.pending.is_some() {
            self.apply_pending();
        }
        if was_playing {
            self.emit(EngineEvent::DeviceLost);
        }
    }

    fn release_when_idle(&mut self) {
        let quiet = matches!(self.transport, Transport::Idle | Transport::Paused);
        if !quiet || self.link.is_none() || self.flush.is_some() {
            self.idle_since = None;
            return;
        }
        let since = *self.idle_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= self.idle_release {
            self.release();
            self.idle_since = None;
        }
    }

    /// Fills the ring as far as it goes.
    fn feed(&mut self) {
        // At most one ring length per round: a device that drains as fast as
        // the file is decoded must not keep the thread from its commands.
        let mut budget = self
            .link
            .as_ref()
            .map_or(0, |link| link.ring.buffer().capacity());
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
            budget = budget.saturating_sub(pushed);
            if budget == 0 {
                return;
            }
        }
    }

    /// Replaces the buffer with the next decoded block, moving on to the next
    /// track when this one is used up. Returns `false` when there is nothing
    /// left to decode.
    fn decode_more(&mut self) -> bool {
        self.buffer.clear();
        self.consumed = 0;
        self.preload_next();
        let Some(track) = &mut self.decoding else {
            return self.append_next();
        };
        match track.stream.read(&mut self.buffer) {
            Ok(true) => true,
            Ok(false) => {
                self.decoding = None;
                self.append_next()
            }
            Err(error) => {
                let id = track.id;
                self.decoding = None;
                self.emit(EngineEvent::TrackFailed {
                    id,
                    reason: error.to_string(),
                });
                self.append_next()
            }
        }
    }

    /// Continues the ring with the next track, with no gap in between.
    fn append_next(&mut self) -> bool {
        if self.transport == Transport::Idle {
            return false;
        }
        let Some(rate) = self.link.as_ref().map(|link| link.sample_rate) else {
            return false;
        };
        let Some((id, path)) = self.next.take() else {
            return false;
        };
        let prepared = self
            .prepared
            .take()
            .filter(|track| track.id == id && track.stream.output_rate() == rate);
        let opened = match prepared {
            Some(track) => Ok(track.stream),
            None => TrackStream::open(&path, rate),
        };
        match opened {
            Ok(stream) => {
                self.marks.push_back(Mark {
                    at: self.written,
                    id,
                    path,
                    info: stream.info().clone(),
                    base: Duration::ZERO,
                    announced: false,
                });
                self.decoding = Some(Decoding { id, stream });
                true
            }
            Err(error) => {
                self.emit(EngineEvent::TrackFailed {
                    id,
                    reason: error.to_string(),
                });
                false
            }
        }
    }

    /// Opens the next track shortly before it is needed, so that a slow disk
    /// does not leave a gap.
    fn preload_next(&mut self) {
        if self.prepared.is_some() || self.decoding.is_none() {
            return;
        }
        let (Some((id, path)), Some(link), Some(mark)) =
            (&self.next, &self.link, self.marks.back())
        else {
            return;
        };
        let Some(duration) = mark.info.duration else {
            return;
        };
        let written = self.written.saturating_sub(mark.at);
        let decoded =
            mark.base + Duration::from_secs_f64(written as f64 / f64::from(link.sample_rate));
        if duration.saturating_sub(decoded) < PRELOAD_REMAINING {
            // A failure is reported when the track is actually needed.
            self.prepared = TrackStream::open(path, link.sample_rate)
                .ok()
                .map(|stream| Decoding { id: *id, stream });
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

    /// Announces tracks as they become audible and updates the position.
    fn report(&mut self) {
        let Some(link) = &self.link else {
            return;
        };
        let played = link.played();
        let sample_rate = link.sample_rate;
        // Forget tracks that have been heard completely. A short one can come
        // and go between two rounds and still has to be announced.
        while self.marks.get(1).is_some_and(|mark| played > mark.at) {
            self.announce_front();
            self.marks.pop_front();
        }
        let paused = self.transport == Transport::Paused;
        let Some(mark) = self.marks.front() else {
            return;
        };
        let into = played.saturating_sub(mark.at);
        let seconds = into as f64 / f64::from(sample_rate);
        self.shared
            .set_position(mark.base + Duration::from_secs_f64(seconds));
        if into > 0 || paused {
            self.announce_front();
        }
    }

    /// Reports the oldest track in the ring as started, once.
    fn announce_front(&mut self) {
        let Some(mark) = self.marks.front_mut() else {
            return;
        };
        if mark.announced {
            return;
        }
        mark.announced = true;
        let event = EngineEvent::TrackStarted {
            id: mark.id,
            info: mark.info.clone(),
        };
        self.emit(event);
    }

    fn finish_when_drained(&mut self) {
        let drained = self.decoding.is_none()
            && self.next.is_none()
            && self.consumed == self.buffer.len()
            && self
                .link
                .as_ref()
                .is_some_and(|link| link.played() >= self.written);
        if drained && self.transport == Transport::Playing {
            // The device may have played more since the last report.
            self.report();
            while !self.marks.is_empty() {
                self.announce_front();
                self.marks.pop_front();
            }
            self.set_transport(Transport::Idle);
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

fn open_at(path: &Path, rate: u32, position: Duration) -> Result<TrackStream, crate::Error> {
    let mut stream = TrackStream::open(path, rate)?;
    if !position.is_zero() {
        stream.seek(position)?;
    }
    Ok(stream)
}
