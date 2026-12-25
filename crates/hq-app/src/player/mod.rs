//! Coordinates the playlist and the playback engine. Runs on the UI thread and
//! never blocks: it sends commands and reads events.

mod online;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use hq_core::{
    Balance, EngineCommand, EngineEvent, EqualizerSettings, MediaSource, PlaybackEngine,
    PlaybackState, PlayerCommand, PlayerEvent, Playlist, RepeatMode, StateInput, TrackId,
    TrackInfo, Volume,
};

/// Unplayable tracks in a row after which playback stops.
const MAX_FAILURES: u32 = 5;

/// The track that is being heard, or was last.
#[derive(Debug, Clone, PartialEq)]
pub struct NowPlaying {
    pub id: TrackId,
    pub title: String,
    pub info: TrackInfo,
}

/// Playlist, transport state and the engine that makes the sound.
pub struct Player<E> {
    engine: E,
    playlist: Playlist,
    state: PlaybackState,
    now: Option<NowPlaying>,
    /// A track that was asked for and has not started yet. Events about other
    /// tracks are leftovers until it does.
    expected: Option<TrackId>,
    /// Whether the expected track is to be heard, or only made ready.
    expected_autoplay: bool,
    /// Downloaded audio of online sources, by address.
    fetched: HashMap<String, PathBuf>,
    /// The online track that starts once its audio has arrived.
    pending: Option<online::Pending>,
    failures: u32,
    volume: Volume,
    balance: Balance,
    equalizer: EqualizerSettings,
    /// Events for the interface, collected until the next poll.
    events: Vec<PlayerEvent>,
}

impl<E: PlaybackEngine> Player<E> {
    /// A stopped player with an empty playlist.
    pub fn new(engine: E) -> Self {
        Self {
            engine,
            playlist: Playlist::default(),
            state: PlaybackState::Stopped,
            now: None,
            expected: None,
            expected_autoplay: true,
            fetched: HashMap::new(),
            pending: None,
            failures: 0,
            volume: Volume::default(),
            balance: Balance::default(),
            equalizer: EqualizerSettings::default(),
            events: Vec::new(),
        }
    }

    pub fn playlist(&self) -> &Playlist {
        &self.playlist
    }

    pub fn state(&self) -> PlaybackState {
        self.state
    }

    pub fn now_playing(&self) -> Option<&NowPlaying> {
        self.now.as_ref()
    }

    pub fn volume(&self) -> Volume {
        self.volume
    }

    pub fn balance(&self) -> Balance {
        self.balance
    }

    pub fn equalizer(&self) -> &EqualizerSettings {
        &self.equalizer
    }

    /// Position in the track; zero when stopped.
    pub fn position(&self) -> Duration {
        match (self.state, self.pending) {
            (PlaybackState::Stopped, _) => Duration::ZERO,
            (_, Some(pending)) => pending.start,
            _ => self.engine.position(),
        }
    }

    /// Carries out a command from the interface.
    pub fn command(&mut self, command: PlayerCommand) {
        match command {
            PlayerCommand::Load(source) => {
                if let Some(id) = self.playlist.extend([source]) {
                    self.play_track(id);
                }
            }
            PlayerCommand::Play => self.play(),
            PlayerCommand::Pause => {
                self.send(EngineCommand::Pause);
                self.apply(StateInput::Pause);
            }
            PlayerCommand::Stop => self.stop(),
            PlayerCommand::Next => {
                if let Some(id) = self.playlist.skip_next() {
                    self.play_track(id);
                }
            }
            PlayerCommand::Previous => {
                if let Some(id) = self.playlist.skip_previous() {
                    self.play_track(id);
                }
            }
            PlayerCommand::Seek(position) => {
                if let Some(pending) = &mut self.pending {
                    pending.start = position;
                } else if self.state != PlaybackState::Stopped {
                    self.send(EngineCommand::Seek(position));
                    self.events.push(PlayerEvent::PositionChanged(position));
                }
            }
            PlayerCommand::SetVolume(volume) => {
                self.volume = volume;
                self.send(EngineCommand::SetVolume(volume));
            }
            PlayerCommand::SetBalance(balance) => {
                self.balance = balance;
                self.send(EngineCommand::SetBalance(balance));
            }
            PlayerCommand::SetEqualizer(equalizer) => {
                self.equalizer = equalizer.sanitized();
                self.send(EngineCommand::SetEqualizer(self.equalizer));
            }
        }
    }

    /// Plays a row of the playlist from its start.
    pub fn play_track(&mut self, id: TrackId) {
        self.load(id, Duration::ZERO, true);
    }

    fn load(&mut self, id: TrackId, start: Duration, autoplay: bool) {
        if !self.playlist.select(id) {
            return;
        }
        let Some(source) = self.playlist.get(id).map(|entry| entry.source.clone()) else {
            return;
        };
        self.expected = Some(id);
        self.expected_autoplay = autoplay;
        self.pending = None;
        match self.playable(&source) {
            Some(source) => self.send(EngineCommand::Load {
                id,
                source,
                start,
                autoplay,
            }),
            // Silence the old track while the new one is downloaded.
            None => {
                self.pending = Some(online::Pending { id, start });
                self.send(EngineCommand::Stop);
            }
        }
        self.sync_next();
        self.apply(StateInput::Load);
        if !autoplay {
            self.apply(StateInput::Pause);
        }
    }

    /// Refills the playlist of an earlier run and, if `current` names a row,
    /// makes that track ready at `position` without playing it.
    pub fn restore(
        &mut self,
        paths: Vec<PathBuf>,
        current: Option<usize>,
        position: Duration,
    ) -> Vec<(TrackId, PathBuf)> {
        let added = self.append(paths);
        match current.and_then(|index| added.get(index)) {
            // Starting the program must not reach for the network: an online
            // track is only selected, and downloaded when asked to play.
            Some((id, path)) if is_online(path) => {
                self.playlist.select(*id);
                self.sync_next();
            }
            Some(&(id, _)) => self.load(id, position, false),
            None => self.sync_next(),
        }
        added
    }

    fn append(&mut self, paths: Vec<PathBuf>) -> Vec<(TrackId, PathBuf)> {
        let before = self.playlist.len();
        self.playlist
            .extend(paths.iter().cloned().map(MediaSource::from_saved));
        let ids = self.playlist.entries()[before..].iter();
        ids.map(|entry| entry.id).zip(paths).collect()
    }

    /// Appends files; starts the first one when the list was empty and nothing
    /// is playing. Returns the new rows.
    pub fn add_files(&mut self, paths: Vec<PathBuf>) -> Vec<(TrackId, PathBuf)> {
        let start = self.state == PlaybackState::Stopped && self.playlist.is_empty();
        let added = self.append(paths);
        match added.first().map(|&(id, _)| id) {
            Some(first) if start => {
                // Under shuffle any of the new tracks may open the list.
                let id = if self.playlist.is_shuffled() {
                    self.playlist.upcoming().unwrap_or(first)
                } else {
                    first
                };
                self.play_track(id);
            }
            _ => self.sync_next(),
        }
        added
    }

    /// Removes a row; a track that is playing continues to its end.
    pub fn remove(&mut self, id: TrackId) {
        self.playlist.remove(id);
        self.sync_next();
    }

    pub fn clear(&mut self) {
        self.stop();
        self.now = None;
        self.playlist.clear();
        self.sync_next();
    }

    pub fn sort_by_title(&mut self) {
        self.playlist.sort_by_title();
        self.sync_next();
    }

    pub fn set_shuffle(&mut self, seed: Option<u64>) {
        self.playlist.set_shuffle(seed);
        self.sync_next();
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.playlist.set_repeat(repeat);
        self.sync_next();
    }

    /// Records tags read in the background.
    pub fn set_info(&mut self, id: TrackId, info: &TrackInfo) {
        self.playlist.set_info(id, info);
    }

    /// Handles everything the engine reported and returns what the interface
    /// should know about.
    pub fn poll(&mut self) -> Vec<PlayerEvent> {
        while let Some(event) = self.engine.try_recv() {
            self.handle(event);
        }
        std::mem::take(&mut self.events)
    }

    fn handle(&mut self, event: EngineEvent) {
        match event {
            EngineEvent::TrackStarted { id, info } => self.track_started(id, info),
            EngineEvent::TrackFailed { id, reason } => self.track_failed(id, reason),
            EngineEvent::Finished if self.expected.is_none() => match self.playlist.advance() {
                Some(id) => self.play_track(id),
                None => self.apply(StateInput::Stop),
            },
            EngineEvent::Finished => {}
            EngineEvent::DeviceLost => {
                self.events.push(PlayerEvent::OutputDeviceLost);
                self.apply(StateInput::DeviceLost);
            }
        }
    }

    fn track_started(&mut self, id: TrackId, mut info: TrackInfo) {
        let stale = self.expected.is_some_and(|expected| expected != id);
        if stale || self.state == PlaybackState::Stopped {
            return;
        }
        self.expected = None;
        self.failures = 0;
        self.playlist.select(id);
        self.trust_listing(id, &mut info);
        self.playlist.set_info(id, &info);
        let title = self
            .playlist
            .get(id)
            .map_or_else(String::new, |entry| entry.title.clone());
        self.now = Some(NowPlaying {
            id,
            title,
            info: info.clone(),
        });
        self.apply(StateInput::Started);
        self.sync_next();
        self.events.push(PlayerEvent::TrackChanged { id, info });
    }

    fn track_failed(&mut self, id: TrackId, reason: String) {
        self.forget_download(id);
        self.pending = self.pending.filter(|pending| pending.id != id);
        self.playlist.mark_failed(id);
        self.events.push(PlayerEvent::TrackFailed { id, reason });
        let loading = self.expected == Some(id);
        if !loading && self.playlist.current() != Some(id) {
            // A track that was only being prepared.
            self.sync_next();
            return;
        }
        if !loading {
            // The audible track broke off; the engine carries on by itself.
            return;
        }
        self.expected = None;
        self.failures += 1;
        if !self.expected_autoplay {
            // A restored track that is gone must not start another one.
            self.stop();
            return;
        }
        match self.playlist.upcoming() {
            Some(next) if self.failures <= MAX_FAILURES => self.play_track(next),
            _ => {
                self.failures = 0;
                self.stop();
            }
        }
    }

    fn play(&mut self) {
        match self.state {
            PlaybackState::Paused => {
                self.send(EngineCommand::Play);
                self.apply(StateInput::Play);
            }
            PlaybackState::Stopped => {
                let start = self.playlist.current().or_else(|| self.playlist.upcoming());
                if let Some(id) = start {
                    self.play_track(id);
                }
            }
            PlaybackState::Loading | PlaybackState::Playing => {}
        }
    }

    fn stop(&mut self) {
        self.expected = None;
        self.pending = None;
        self.send(EngineCommand::Stop);
        self.apply(StateInput::Stop);
    }

    /// Tells the engine what to continue with.
    fn sync_next(&mut self) {
        let next = self
            .playlist
            .current()
            .and_then(|_| self.playlist.upcoming())
            .and_then(|id| Some((id, self.playable(&self.playlist.get(id)?.source)?)));
        self.send(EngineCommand::SetNext(next));
    }

    fn apply(&mut self, input: StateInput) {
        let state = self.state.next(input);
        if state != self.state {
            self.state = state;
            self.events.push(PlayerEvent::StateChanged(state));
        }
    }

    fn send(&self, command: EngineCommand) {
        if let Err(error) = self.engine.send(command) {
            tracing::error!(%error, "cannot reach the playback engine");
        }
    }
}

fn is_online(saved: &std::path::Path) -> bool {
    saved.to_str().is_some_and(hq_core::is_web_url)
}
