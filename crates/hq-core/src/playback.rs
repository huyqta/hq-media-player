//! Commands from the user interface, events back to it, and the playback state
//! machine.

use std::time::Duration;

use crate::equalizer::EqualizerSettings;
use crate::track::{MediaSource, TrackInfo};
use crate::units::{Balance, TrackId, Volume};

/// What the user interface asks the player to do.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerCommand {
    /// Append a source to the playlist and play it.
    Load(MediaSource),
    /// Start or resume.
    Play,
    /// Pause, keeping the position.
    Pause,
    /// Stop and rewind.
    Stop,
    /// Skip to the following track.
    Next,
    /// Go back to the preceding track.
    Previous,
    /// Jump to a position within the current track.
    Seek(Duration),
    /// Change the output volume.
    SetVolume(Volume),
    /// Change the stereo balance.
    SetBalance(Balance),
    /// Replace the equalizer settings.
    SetEqualizer(EqualizerSettings),
}

/// What the player reports to the user interface.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    /// The playback state changed.
    StateChanged(PlaybackState),
    /// A different track became audible.
    TrackChanged {
        /// The entry now playing.
        id: TrackId,
        /// Its properties.
        info: TrackInfo,
    },
    /// The position jumped, for example after a seek.
    PositionChanged(Duration),
    /// A track could not be played.
    TrackFailed {
        /// The entry that failed.
        id: TrackId,
        /// A message for the user.
        reason: String,
    },
    /// The output device disappeared and playback was paused.
    OutputDeviceLost,
}

/// Coarse state of the transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    /// Nothing is playing and the position is at the start.
    #[default]
    Stopped,
    /// A track is being opened.
    Loading,
    /// Audio is coming out.
    Playing,
    /// Paused at a position.
    Paused,
}

/// Something that may change the [`PlaybackState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateInput {
    /// A track is about to be opened.
    Load,
    /// Audio started to flow.
    Started,
    /// The user asked to resume.
    Play,
    /// The user asked to pause.
    Pause,
    /// The user asked to stop, or the playlist ended.
    Stop,
    /// The output device went away.
    DeviceLost,
}

impl PlaybackState {
    /// The single place where state transitions are decided. Inputs that make
    /// no sense in the current state leave it unchanged.
    #[must_use]
    pub fn next(self, input: StateInput) -> Self {
        use PlaybackState::{Loading, Paused, Playing, Stopped};
        match (self, input) {
            (_, StateInput::Load) => Loading,
            (_, StateInput::Stop) => Stopped,
            (Loading, StateInput::Started) | (Paused, StateInput::Play) => Playing,
            (Loading | Playing, StateInput::Pause | StateInput::DeviceLost) => Paused,
            (state, _) => state,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_cycle() {
        let mut state = PlaybackState::Stopped;
        for (input, expected) in [
            (StateInput::Load, PlaybackState::Loading),
            (StateInput::Started, PlaybackState::Playing),
            (StateInput::Pause, PlaybackState::Paused),
            (StateInput::Play, PlaybackState::Playing),
            (StateInput::DeviceLost, PlaybackState::Paused),
            (StateInput::Stop, PlaybackState::Stopped),
        ] {
            state = state.next(input);
            assert_eq!(state, expected, "after {input:?}");
        }
    }

    #[test]
    fn meaningless_inputs_are_ignored() {
        let stopped = PlaybackState::Stopped;
        assert_eq!(stopped.next(StateInput::Pause), stopped);
        assert_eq!(stopped.next(StateInput::Started), stopped);
        assert_eq!(stopped.next(StateInput::Play), stopped);
    }
}
