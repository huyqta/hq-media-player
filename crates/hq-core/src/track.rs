//! What can be played and what is known about it.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where the audio of a playlist entry comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaSource {
    /// A file on a local or mounted disk.
    File(PathBuf),
    /// A web page with audio on it. An engine cannot open it: the application
    /// downloads the audio first and hands the engine a file.
    Online(String),
}

/// Whether `text` is an address this player is willing to fetch.
#[must_use]
pub fn is_web_url(text: &str) -> bool {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !text.contains(char::is_whitespace))
}

impl MediaSource {
    /// A short name for display until tags are known: the file name without its
    /// extension.
    #[must_use]
    pub fn display_name(&self) -> String {
        match self {
            Self::File(path) => path
                .file_stem()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            Self::Online(url) => url.clone(),
        }
    }

    /// The path of a local source.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::File(path) => Some(path),
            Self::Online(_) => None,
        }
    }

    /// The text a session file stores for this source.
    #[must_use]
    pub fn to_saved(&self) -> PathBuf {
        match self {
            Self::File(path) => path.clone(),
            Self::Online(url) => PathBuf::from(url),
        }
    }

    /// The source a session file entry stands for. Web addresses cannot be
    /// mistaken for files: no absolute path starts like one.
    #[must_use]
    pub fn from_saved(saved: PathBuf) -> Self {
        match saved.to_str() {
            Some(text) if is_web_url(text) => Self::Online(text.to_owned()),
            _ => Self::File(saved),
        }
    }
}

/// An entry of an online playlist, as listed before anything is downloaded.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OnlineTrack {
    /// Address of the page.
    pub url: String,
    /// Name the site gives it.
    pub title: String,
    /// Length in seconds, when the site reports one.
    pub seconds: Option<u64>,
}

impl OnlineTrack {
    /// What the listing already tells about the track.
    #[must_use]
    pub fn info(&self) -> TrackInfo {
        TrackInfo {
            title: (!self.title.is_empty()).then(|| self.title.clone()),
            duration: self.seconds.map(Duration::from_secs),
            ..TrackInfo::default()
        }
    }
}

/// Properties read from a track. Every field may be unknown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackInfo {
    /// Title tag.
    pub title: Option<String>,
    /// Artist tag.
    pub artist: Option<String>,
    /// Album tag.
    pub album: Option<String>,
    /// Length of the audio.
    pub duration: Option<Duration>,
    /// Short codec name such as `FLAC`.
    pub codec: Option<String>,
    /// Sample rate of the source in hertz.
    pub sample_rate: Option<u32>,
    /// Bits per sample of lossless sources.
    pub bits_per_sample: Option<u32>,
    /// Number of channels in the source.
    pub channels: Option<u16>,
}

impl TrackInfo {
    /// `Artist - Title`, or `None` when there is no title tag.
    #[must_use]
    pub fn label(&self) -> Option<String> {
        let title = self.title.as_deref()?;
        Some(match self.artist.as_deref() {
            Some(artist) => format!("{artist} - {title}"),
            None => title.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_drops_directory_and_extension() {
        let source = MediaSource::File(PathBuf::from("music/Bài hát.flac"));
        assert_eq!(source.display_name(), "Bài hát");
    }

    #[test]
    fn saved_web_addresses_come_back_as_online_sources() {
        for source in [
            MediaSource::Online("https://example.com/watch?v=1".into()),
            MediaSource::File(PathBuf::from("/music/a.flac")),
        ] {
            assert_eq!(MediaSource::from_saved(source.to_saved()), source);
        }
        for text in ["file:///etc/passwd", "ftp://x", "https://", "http://a b"] {
            assert!(!is_web_url(text), "{text}");
        }
    }

    #[test]
    fn label_needs_a_title() {
        let mut info = TrackInfo {
            artist: Some("A".into()),
            ..Default::default()
        };
        assert_eq!(info.label(), None);
        info.title = Some("T".into());
        assert_eq!(info.label().as_deref(), Some("A - T"));
    }
}
