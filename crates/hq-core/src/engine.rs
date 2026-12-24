//! The contract between the player and a playback engine.

use std::time::Duration;

use crate::equalizer::EqualizerSettings;
use crate::track::{MediaSource, TrackInfo};
use crate::units::{Balance, TrackId, Volume};

/// What the player asks an engine to do.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineCommand {
    /// Drop whatever is playing and open a new track.
    Load {
        /// Entry being loaded.
        id: TrackId,
        /// Where to read it from.
        source: MediaSource,
        /// Position to start at.
        start: Duration,
        /// Start playing at once; otherwise stay paused.
        autoplay: bool,
    },
    /// The track to continue with without a gap, or `None` to stop at the end.
    SetNext(Option<(TrackId, MediaSource)>),
    /// Resume.
    Play,
    /// Pause, keeping the position.
    Pause,
    /// Stop and release the track.
    Stop,
    /// Jump within the current track.
    Seek(Duration),
    /// Change the output volume.
    SetVolume(Volume),
    /// Change the stereo balance.
    SetBalance(Balance),
    /// Replace the equalizer settings.
    SetEqualizer(EqualizerSettings),
}

/// What an engine reports.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    /// A track became audible, either after a load or through a gapless change.
    TrackStarted {
        /// The entry now audible.
        id: TrackId,
        /// Its properties.
        info: TrackInfo,
    },
    /// A track could not be opened or decoded.
    TrackFailed {
        /// The entry that failed.
        id: TrackId,
        /// A message for the user.
        reason: String,
    },
    /// The last queued track played to its end.
    Finished,
    /// The output device disappeared; the engine paused.
    DeviceLost,
}

/// Why a command could not be delivered to an engine.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// The engine thread is no longer running.
    #[error("the playback engine has stopped")]
    Stopped,
}

/// Implemented by the audio engine, the video engine, and a test fake. No method
/// may block, because the user interface thread calls all of them.
pub trait PlaybackEngine {
    /// Queues a command.
    ///
    /// # Errors
    /// Returns [`EngineError::Stopped`] when the engine no longer runs.
    fn send(&self, command: EngineCommand) -> Result<(), EngineError>;

    /// The next pending event, if any.
    fn try_recv(&self) -> Option<EngineEvent>;

    /// Position within the audible track.
    fn position(&self) -> Duration;
}
