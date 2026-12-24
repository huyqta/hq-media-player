//! What can be played and what is known about it.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where the audio of a playlist entry comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaSource {
    /// A file on a local or mounted disk.
    File(PathBuf),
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
        }
    }

    /// The path of a local source.
    #[must_use]
    pub fn path(&self) -> &Path {
        match self {
            Self::File(path) => path,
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
