//! The part of [`Player`] that deals with web sources. The player does no
//! input or output: it says which addresses it needs through
//! [`Player::wanted`] and is told the outcome.

use std::path::PathBuf;
use std::time::Duration;

use hq_core::{
    EngineCommand, MediaSource, OnlineTrack, PlaybackEngine, PlaybackState, PlayerEvent, TrackId,
    TrackInfo,
};

use super::Player;

/// How far a decoded length may be from the listed one and still be believed.
/// Sites report whole seconds.
const LENGTH_TOLERANCE: Duration = Duration::from_secs(2);

/// An online track waiting for its audio.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pending {
    pub id: TrackId,
    pub start: Duration,
}

impl<E: PlaybackEngine> Player<E> {
    /// What the engine can open for this source, if anything yet.
    pub(super) fn playable(&self, source: &MediaSource) -> Option<MediaSource> {
        match source {
            MediaSource::File(_) => Some(source.clone()),
            MediaSource::Online(url) => self.fetched.get(url).cloned().map(MediaSource::File),
        }
    }

    /// Appends the entries of an online playlist; like files, the first one
    /// starts when the list was empty.
    pub fn add_online(&mut self, tracks: &[OnlineTrack]) {
        let start = self.state == PlaybackState::Stopped && self.playlist.is_empty();
        let before = self.playlist.len();
        self.playlist.extend(
            tracks
                .iter()
                .map(|track| MediaSource::Online(track.url.clone())),
        );
        let ids: Vec<TrackId> = self.playlist.entries()[before..]
            .iter()
            .map(|entry| entry.id)
            .collect();
        for (id, track) in ids.iter().zip(tracks) {
            self.playlist.set_info(*id, &track.info());
        }
        match ids.first() {
            Some(&first) if start => {
                let id = if self.playlist.is_shuffled() {
                    self.playlist.upcoming().unwrap_or(first)
                } else {
                    first
                };
                self.play_track(id);
            }
            _ => self.sync_next(),
        }
    }

    /// Restores names and lengths saved with a session.
    pub fn describe_online(&mut self, tracks: &[OnlineTrack]) {
        let known: Vec<_> = self
            .playlist
            .entries()
            .iter()
            .filter_map(|entry| match &entry.source {
                MediaSource::Online(url) => {
                    let track = tracks.iter().find(|track| &track.url == url)?;
                    Some((entry.id, track.info()))
                }
                MediaSource::File(_) => None,
            })
            .collect();
        for (id, info) in known {
            self.playlist.set_info(id, &info);
        }
    }

    /// The downloads needed now, most urgent first: the track waiting to start,
    /// then the one after it, so that the change between them is short.
    pub fn wanted(&self) -> Vec<(TrackId, String)> {
        if self.state == PlaybackState::Stopped {
            return Vec::new();
        }
        let waiting = self.pending.map(|pending| pending.id);
        let next = self.playlist.upcoming();
        let mut wanted: Vec<(TrackId, String)> = Vec::new();
        for id in waiting.into_iter().chain(next) {
            let Some(MediaSource::Online(url)) = self.playlist.get(id).map(|entry| &entry.source)
            else {
                continue;
            };
            if !self.fetched.contains_key(url) && wanted.iter().all(|(_, other)| other != url) {
                wanted.push((id, url.clone()));
            }
        }
        wanted
    }

    /// The audio of `url` is now in the file at `path`.
    pub fn fetched(&mut self, url: String, path: PathBuf) {
        self.fetched.insert(url.clone(), path.clone());
        let pending = self.pending.filter(|pending| {
            let entry = self.playlist.get(pending.id);
            entry.is_some_and(|entry| entry.source == MediaSource::Online(url))
        });
        let Some(Pending { id, start }) = pending else {
            self.sync_next();
            return;
        };
        self.pending = None;
        // Pausing while the download ran means: get ready, but stay quiet.
        let autoplay = self.state != PlaybackState::Paused;
        self.expected_autoplay = autoplay;
        self.send(EngineCommand::Load {
            id,
            source: MediaSource::File(path),
            start,
            autoplay,
        });
        self.sync_next();
    }

    /// A download failed. With `give_up` the cause would hit every other
    /// address too, so playback stops instead of trying the next one.
    pub fn fetch_failed(&mut self, id: TrackId, reason: String, give_up: bool) {
        if give_up && self.pending.is_some_and(|pending| pending.id == id) {
            self.stop();
            self.events.push(PlayerEvent::TrackFailed { id, reason });
            return;
        }
        // Marking the row keeps a failed upcoming track from being asked for
        // again; playing it by hand still tries anew.
        self.track_failed(id, reason);
    }

    /// Downloaded streams carry no useful tags, and some report only part of
    /// their length, so for web sources what the site listed wins.
    pub(super) fn trust_listing(&self, id: TrackId, info: &mut TrackInfo) {
        let Some(entry) = self.playlist.get(id) else {
            return;
        };
        if !matches!(entry.source, MediaSource::Online(_)) {
            return;
        }
        info.title = Some(entry.title.clone());
        info.artist = None;
        if let Some(listed) = entry.duration {
            let decoded = info.duration;
            info.duration = decoded
                .filter(|length| length.abs_diff(listed) <= LENGTH_TOLERANCE)
                .or(Some(listed));
        }
    }

    /// The file the engine reads for a row.
    pub fn local_path(&self, id: TrackId) -> Option<PathBuf> {
        let source = &self.playlist.get(id)?.source;
        match self.playable(source)? {
            MediaSource::File(path) => Some(path),
            MediaSource::Online(_) => None,
        }
    }

    /// Drops a download that turned out to be unusable, so that playing the
    /// track again fetches it anew.
    pub(super) fn forget_download(&mut self, id: TrackId) {
        if let Some(MediaSource::Online(url)) = self.playlist.get(id).map(|entry| &entry.source) {
            self.fetched.remove(url);
        }
    }
}
