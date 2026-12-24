use std::path::PathBuf;

use super::*;

fn list(count: usize) -> Playlist {
    let mut playlist = Playlist::default();
    playlist.extend((0..count).map(source));
    playlist
}

fn source(number: usize) -> MediaSource {
    MediaSource::File(PathBuf::from(format!("{number:03}.flac")))
}

fn play_through(playlist: &mut Playlist, limit: usize) -> Vec<i64> {
    std::iter::from_fn(|| playlist.advance())
        .take(limit)
        .map(|id| id.0)
        .collect()
}

#[test]
fn plays_in_order_and_stops() {
    assert_eq!(play_through(&mut list(3), 10), [1, 2, 3]);
}

#[test]
fn repeat_all_wraps_both_ways() {
    let mut playlist = list(3);
    playlist.set_repeat(RepeatMode::All);
    assert_eq!(play_through(&mut playlist, 5), [1, 2, 3, 1, 2]);
    playlist.select(TrackId(1));
    assert_eq!(playlist.skip_previous(), Some(TrackId(3)));
}

#[test]
fn repeat_one_holds_automatically_but_not_on_skip() {
    let mut playlist = list(3);
    playlist.set_repeat(RepeatMode::One);
    playlist.select(TrackId(2));
    assert_eq!(playlist.advance(), Some(TrackId(2)));
    assert_eq!(playlist.skip_next(), Some(TrackId(3)));
}

#[test]
fn shuffle_visits_every_track_once() {
    let mut playlist = list(50);
    playlist.set_shuffle(Some(7));
    let mut visited = play_through(&mut playlist, 100);
    assert_ne!(visited, (1..=50).collect::<Vec<_>>());
    visited.sort_unstable();
    assert_eq!(visited, (1..=50).collect::<Vec<_>>());
}

#[test]
fn shuffle_is_reproducible_and_keeps_current_first() {
    let run = |seed| {
        let mut playlist = list(20);
        playlist.select(TrackId(9));
        playlist.set_shuffle(Some(seed));
        play_through(&mut playlist, 100)
    };
    assert_eq!(run(1), run(1));
    assert_ne!(run(1), run(2));
    assert_eq!(run(1).len(), 19, "everything follows the current track");
}

#[test]
fn previous_under_shuffle_returns_to_what_was_heard() {
    let mut playlist = list(20);
    playlist.set_shuffle(Some(3));
    let first = playlist.advance();
    let second = playlist.advance();
    assert_ne!(first, second);
    assert_eq!(playlist.skip_previous(), first);
    assert_eq!(playlist.skip_next(), second);
}

#[test]
fn tracks_added_under_shuffle_are_still_to_come() {
    let mut playlist = list(10);
    playlist.set_shuffle(Some(5));
    let heard: Vec<_> = play_through(&mut playlist, 4);
    playlist.extend((10..20).map(source));
    let rest = play_through(&mut playlist, 100);
    assert_eq!(rest.len(), 16);
    assert!(rest.iter().all(|id| !heard.contains(id)));
}

#[test]
fn removing_the_current_track_continues_after_it() {
    let mut playlist = list(4);
    playlist.select(TrackId(2));
    playlist.remove(TrackId(2));
    assert_eq!(playlist.current(), None);
    assert_eq!(playlist.upcoming(), Some(TrackId(3)));
    playlist.remove(TrackId(1));
    assert_eq!(playlist.advance(), Some(TrackId(3)));
}

#[test]
fn removing_the_current_track_allows_going_back() {
    let mut playlist = list(3);
    playlist.select(TrackId(2));
    playlist.remove(TrackId(2));
    assert_eq!(playlist.skip_previous(), Some(TrackId(1)));
}

#[test]
fn removing_the_last_current_track_ends_playback() {
    let mut playlist = list(2);
    playlist.select(TrackId(2));
    playlist.remove(TrackId(2));
    assert_eq!(playlist.advance(), None);
}

#[test]
fn empty_list_has_nothing_to_play() {
    let mut playlist = Playlist::default();
    playlist.set_repeat(RepeatMode::All);
    assert_eq!(playlist.advance(), None);
    assert_eq!(playlist.skip_previous(), None);
    playlist.remove(TrackId(1));
    playlist.move_entry(3, 0);
}

#[test]
fn moving_and_sorting_change_the_play_order() {
    let mut playlist = list(3);
    playlist.move_entry(2, 0);
    assert_eq!(play_through(&mut playlist, 10), [3, 1, 2]);
    playlist.select(TrackId(1));
    playlist.sort_by_title();
    assert_eq!(playlist.advance(), Some(TrackId(2)));
    assert_eq!(playlist.index_of(TrackId(3)), Some(2));
}

#[test]
fn tags_replace_the_file_name() {
    let mut playlist = list(1);
    let info = TrackInfo {
        title: Some("Tên".into()),
        duration: Some(Duration::from_secs(5)),
        ..Default::default()
    };
    playlist.mark_failed(TrackId(1));
    playlist.set_info(TrackId(1), &info);
    let entry = &playlist.entries()[0];
    assert_eq!((entry.title.as_str(), entry.failed), ("Tên", false));
    assert_eq!(entry.duration, info.duration);
}

#[test]
fn failed_rows_are_skipped_until_none_is_left() {
    let mut playlist = list(3);
    playlist.set_repeat(RepeatMode::All);
    playlist.mark_failed(TrackId(2));
    assert_eq!(play_through(&mut playlist, 4), [1, 3, 1, 3]);
    playlist.mark_failed(TrackId(1));
    playlist.mark_failed(TrackId(3));
    assert_eq!(playlist.advance(), None);
    playlist.set_repeat(RepeatMode::One);
    assert_eq!(playlist.advance(), None);
}
