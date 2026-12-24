//! Reads the few tags the player shows while playing.

use hq_core::TrackInfo;
use symphonia::core::formats::FormatReader;
use symphonia::core::meta::StandardTag;

pub(super) fn read(format: &mut dyn FormatReader) -> TrackInfo {
    let mut info = TrackInfo::default();
    let mut metadata = format.metadata();
    let Some(revision) = metadata.skip_to_latest() else {
        return info;
    };
    for tag in &revision.media.tags {
        let (slot, value) = match &tag.std {
            Some(StandardTag::TrackTitle(value)) => (&mut info.title, value),
            Some(StandardTag::Artist(value)) => (&mut info.artist, value),
            Some(StandardTag::Album(value)) => (&mut info.album, value),
            _ => continue,
        };
        let value = value.trim();
        if slot.is_none() && !value.is_empty() {
            *slot = Some(value.to_owned());
        }
    }
    info
}
