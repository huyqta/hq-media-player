//! What was in the playlist and where playback stood, saved between runs.
//! Reading and writing the file is the caller's job.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::settings::SettingsError;
use crate::track::OnlineTrack;

/// Version of the session layout written by this build.
pub const SESSION_VERSION: u32 = 1;

/// The playlist and the place in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// Layout version, see [`SESSION_VERSION`].
    pub version: u32,
    /// Index into `tracks` of the track that was being heard.
    pub current: Option<usize>,
    /// Position in that track, in milliseconds.
    pub position_ms: u64,
    /// Files of the playlist in display order.
    pub tracks: Vec<PathBuf>,
    /// Names and lengths of the web addresses among `tracks`, which cannot be
    /// read back from a file.
    pub online: Vec<OnlineTrack>,
}

impl Session {
    /// Describes a playlist. Paths that are not valid Unicode cannot be written
    /// as TOML and are left out, without moving `current` to another track.
    #[must_use]
    pub fn new(tracks: Vec<PathBuf>, current: Option<usize>, position: Duration) -> Self {
        let kept_current = current.filter(|&index| {
            let track = tracks.get(index);
            track.is_some_and(|path| path.to_str().is_some())
        });
        let skipped_before = kept_current.map_or(0, |index| {
            let before = tracks[..index].iter();
            before.filter(|path| path.to_str().is_none()).count()
        });
        Self {
            version: SESSION_VERSION,
            current: kept_current.map(|index| index - skipped_before),
            position_ms: kept_current.map_or(0, |_| position.as_millis() as u64),
            tracks: tracks
                .into_iter()
                .filter(|path| path.to_str().is_some())
                .collect(),
            online: Vec::new(),
        }
    }

    /// Position in the current track.
    #[must_use]
    pub fn position(&self) -> Duration {
        Duration::from_millis(self.position_ms)
    }

    /// Parses session text.
    ///
    /// # Errors
    /// Fails on invalid TOML, wrong field types, or a newer version.
    pub fn from_toml(text: &str) -> Result<Self, SettingsError> {
        let session: Self = toml::from_str(text)?;
        if session.version > SESSION_VERSION {
            return Err(SettingsError::TooNew(session.version));
        }
        Ok(session)
    }

    /// Encodes the session as TOML.
    ///
    /// # Errors
    /// Fails only if a value has no TOML representation.
    pub fn to_toml(&self) -> Result<String, SettingsError> {
        Ok(toml::to_string(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_the_place() {
        let tracks = vec![PathBuf::from("/a.flac"), PathBuf::from("/nhạc/b.mp3")];
        let session = Session::new(tracks, Some(1), Duration::from_millis(61_500));
        let text = session.to_toml().unwrap();
        let read = Session::from_toml(&text).unwrap();
        assert_eq!(read, session);
        assert_eq!(read.position(), Duration::from_millis(61_500));
    }

    #[test]
    fn a_missing_current_track_forgets_the_position() {
        let session = Session::new(Vec::new(), Some(3), Duration::from_secs(9));
        assert_eq!((session.current, session.position_ms), (None, 0));
    }

    #[cfg(unix)]
    #[test]
    fn unwritable_paths_are_left_out() {
        use std::os::unix::ffi::OsStringExt;
        let odd = PathBuf::from(std::ffi::OsString::from_vec(vec![b'/', 0xFF]));
        let tracks = vec![odd, PathBuf::from("/a.flac")];
        let session = Session::new(tracks, Some(1), Duration::from_secs(1));
        assert_eq!(session.current, Some(0));
        assert_eq!(session.tracks, [PathBuf::from("/a.flac")]);
    }

    #[test]
    fn corrupt_text_is_an_error_not_a_panic() {
        for text in ["tracks = 3", "[[[", "version = 9"] {
            assert!(Session::from_toml(text).is_err(), "{text:?}");
        }
    }
}
