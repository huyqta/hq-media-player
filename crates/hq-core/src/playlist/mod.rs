//! An ordered list of tracks with a cursor, shuffle and repeat. Pure data: the
//! shuffle order comes from a seed passed in, so behaviour is reproducible.

mod order;
#[cfg(test)]
mod tests;

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::track::{MediaSource, TrackInfo};
use crate::units::TrackId;

use order::SplitMix64;

/// What happens when a track or the list ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RepeatMode {
    /// Stop after the last track.
    #[default]
    Off,
    /// Repeat the current track.
    One,
    /// Start over after the last track.
    All,
}

/// One row of the playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistEntry {
    /// Stable identifier of this row.
    pub id: TrackId,
    /// Where the audio comes from.
    pub source: MediaSource,
    /// Name to show: the tag label once known, otherwise the file name.
    pub title: String,
    /// Length, once known.
    pub duration: Option<Duration>,
    /// Set when the track could not be played.
    pub failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Cursor {
    #[default]
    Unset,
    At(TrackId),
    /// The current entry was removed: `next` plays the entry now at this index
    /// of the play order, `previous` the one before it.
    Gap(usize),
}

/// The playlist. Rows keep their display order; a separate play order holds the
/// shuffled sequence.
#[derive(Debug, Clone, Default)]
pub struct Playlist {
    entries: Vec<PlaylistEntry>,
    order: Vec<TrackId>,
    cursor: Cursor,
    shuffle: Option<SplitMix64>,
    repeat: RepeatMode,
    last_id: i64,
}

impl Playlist {
    /// The rows in display order.
    #[must_use]
    pub fn entries(&self) -> &[PlaylistEntry] {
        &self.entries
    }

    /// Number of rows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The row with this identifier.
    #[must_use]
    pub fn get(&self, id: TrackId) -> Option<&PlaylistEntry> {
        self.index_of(id).map(|index| &self.entries[index])
    }

    /// Display position of a row.
    #[must_use]
    pub fn index_of(&self, id: TrackId) -> Option<usize> {
        // Ids grow with insertion, so an unsorted list is found by binary
        // search; a reordered one falls back to a scan.
        match self.entries.binary_search_by_key(&id, |entry| entry.id) {
            Ok(index) => Some(index),
            Err(_) => self.entries.iter().position(|entry| entry.id == id),
        }
    }

    /// Identifier of the current track.
    #[must_use]
    pub fn current(&self) -> Option<TrackId> {
        match self.cursor {
            Cursor::At(id) => Some(id),
            Cursor::Unset | Cursor::Gap(_) => None,
        }
    }

    /// The current repeat mode.
    #[must_use]
    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    /// Changes the repeat mode.
    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
    }

    /// Whether the play order is shuffled.
    #[must_use]
    pub fn is_shuffled(&self) -> bool {
        self.shuffle.is_some()
    }

    /// Turns shuffle on with `Some(seed)` or off with `None`. When turning it
    /// on, the current track moves to the front so the whole list follows it.
    pub fn set_shuffle(&mut self, seed: Option<u64>) {
        self.order = self.entries.iter().map(|entry| entry.id).collect();
        self.shuffle = seed.map(SplitMix64::new);
        let current = self.current();
        if let Some(rng) = &mut self.shuffle {
            rng.shuffle(&mut self.order);
            if let Some(index) = current.and_then(|id| position(&self.order, id)) {
                self.order.swap(0, index);
            }
        }
        if let Cursor::Gap(index) = self.cursor {
            self.cursor = Cursor::Gap(index.min(self.order.len()));
        }
    }

    /// Appends sources and returns the id of the first one added.
    pub fn extend(&mut self, sources: impl IntoIterator<Item = MediaSource>) -> Option<TrackId> {
        let start = self.entries.len();
        for source in sources {
            self.last_id += 1;
            self.entries.push(PlaylistEntry {
                id: TrackId(self.last_id),
                title: source.display_name(),
                source,
                duration: None,
                failed: false,
            });
        }
        let first = self.entries.get(start).map(|entry| entry.id);
        self.order
            .extend(self.entries[start..].iter().map(|entry| entry.id));
        // New tracks are mixed into the part of the order not yet played.
        let played = match self.cursor {
            Cursor::Unset => 0,
            Cursor::At(id) => position(&self.order, id).map_or(0, |index| index + 1),
            Cursor::Gap(index) => index,
        };
        if let (Some(rng), true) = (&mut self.shuffle, first.is_some()) {
            rng.shuffle(&mut self.order[played..]);
        }
        first
    }

    /// Records what was learnt about a track after opening it.
    pub fn set_info(&mut self, id: TrackId, info: &TrackInfo) {
        if let Some(index) = self.index_of(id) {
            let entry = &mut self.entries[index];
            if let Some(label) = info.label() {
                entry.title = label;
            }
            entry.duration = info.duration.or(entry.duration);
            entry.failed = false;
        }
    }

    /// Marks a row as unplayable.
    pub fn mark_failed(&mut self, id: TrackId) {
        if let Some(index) = self.index_of(id) {
            self.entries[index].failed = true;
        }
    }

    /// Removes a row. The file on disk is not touched. Removing the current
    /// track leaves no current track; `advance` then continues after it.
    pub fn remove(&mut self, id: TrackId) {
        let Some(index) = self.index_of(id) else {
            return;
        };
        self.entries.remove(index);
        let Some(slot) = position(&self.order, id) else {
            return;
        };
        self.order.remove(slot);
        match self.cursor {
            Cursor::At(current) if current == id => self.cursor = Cursor::Gap(slot),
            Cursor::Gap(gap) if slot < gap => self.cursor = Cursor::Gap(gap - 1),
            _ => {}
        }
    }

    /// Removes every row.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.cursor = Cursor::Unset;
    }

    /// Moves the row at `from` so that it ends up at `to`.
    pub fn move_entry(&mut self, from: usize, to: usize) {
        if from >= self.entries.len() {
            return;
        }
        let entry = self.entries.remove(from);
        self.entries.insert(to.min(self.entries.len()), entry);
        self.follow_display_order();
    }

    /// Sorts the rows by their titles, ignoring case.
    pub fn sort_by_title(&mut self) {
        self.entries
            .sort_by_cached_key(|entry| entry.title.to_lowercase());
        self.follow_display_order();
    }

    /// Makes a row the current track.
    pub fn select(&mut self, id: TrackId) -> bool {
        let found = self.index_of(id).is_some();
        if found {
            self.cursor = Cursor::At(id);
        }
        found
    }

    /// The track that follows when the current one plays to its end, without
    /// moving there. Used to prepare gapless playback. Rows marked as failed
    /// are passed over.
    #[must_use]
    pub fn upcoming(&self) -> Option<TrackId> {
        match (self.repeat, self.cursor) {
            (RepeatMode::One, Cursor::At(id)) if !self.has_failed(id) => Some(id),
            _ => self.following(),
        }
    }

    /// Moves on after a track played to its end.
    pub fn advance(&mut self) -> Option<TrackId> {
        let next = self.upcoming()?;
        self.cursor = Cursor::At(next);
        Some(next)
    }

    /// Moves to the following track on request; repeat-one does not apply.
    pub fn skip_next(&mut self) -> Option<TrackId> {
        let next = self.following()?;
        self.cursor = Cursor::At(next);
        Some(next)
    }

    /// Moves to the preceding track in play order, which under shuffle is the
    /// one heard before.
    pub fn skip_previous(&mut self) -> Option<TrackId> {
        let slot = match self.cursor {
            Cursor::Unset => 0,
            Cursor::At(id) => position(&self.order, id)?,
            Cursor::Gap(index) => index,
        };
        let previous = if slot > 0 {
            self.order.get(slot - 1)
        } else if self.repeat == RepeatMode::All {
            self.order.last()
        } else {
            None
        };
        let previous = *previous?;
        self.cursor = Cursor::At(previous);
        Some(previous)
    }

    fn following(&self) -> Option<TrackId> {
        let slot = match self.cursor {
            Cursor::Unset => 0,
            Cursor::At(id) => position(&self.order, id)? + 1,
            Cursor::Gap(index) => index,
        };
        let ahead = self.order.iter().skip(slot);
        let wrapped = self
            .order
            .iter()
            .take(slot)
            .filter(|_| self.repeat == RepeatMode::All);
        ahead
            .chain(wrapped)
            .copied()
            .find(|&id| !self.has_failed(id))
    }

    fn has_failed(&self, id: TrackId) -> bool {
        self.get(id).is_some_and(|entry| entry.failed)
    }

    /// Without shuffle the play order mirrors what the user sees.
    fn follow_display_order(&mut self) {
        if self.shuffle.is_none() {
            self.order = self.entries.iter().map(|entry| entry.id).collect();
        }
    }
}

fn position(order: &[TrackId], id: TrackId) -> Option<usize> {
    order.iter().position(|candidate| *candidate == id)
}
