//! Domain types shared by every part of the player: commands, events, playlist
//! and settings. Performs no I/O and is safe to use from any thread.

pub mod engine;
pub mod equalizer;
pub mod playback;
pub mod playlist;
pub mod session;
pub mod settings;
pub mod track;
pub mod units;

pub use engine::{EngineCommand, EngineError, EngineEvent, PlaybackEngine};
pub use equalizer::{
    EQ_BANDS, EQ_FREQUENCIES_HZ, EQ_MAX_GAIN_DB, EqPreset, EqualizerSettings, PresetError,
    save_preset,
};
pub use playback::{PlaybackState, PlayerCommand, PlayerEvent, StateInput};
pub use playlist::{Playlist, PlaylistEntry, RepeatMode};
pub use session::Session;
pub use settings::{InterfaceSettings, Language, Settings, SettingsError, Visualizer};
pub use track::{MediaSource, OnlineTrack, TrackInfo, is_web_url};
pub use units::{Balance, Decibels, TrackId, Volume};
