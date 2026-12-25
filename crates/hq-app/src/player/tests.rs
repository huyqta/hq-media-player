use std::cell::RefCell;
use std::collections::VecDeque;

use hq_core::{EngineError, OnlineTrack};

use super::*;

/// Records commands and hands out scripted events.
#[derive(Default)]
struct FakeEngine {
    sent: RefCell<Vec<EngineCommand>>,
    events: RefCell<VecDeque<EngineEvent>>,
}

impl PlaybackEngine for FakeEngine {
    fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
        self.sent.borrow_mut().push(command);
        Ok(())
    }

    fn try_recv(&self) -> Option<EngineEvent> {
        self.events.borrow_mut().pop_front()
    }

    fn position(&self) -> Duration {
        Duration::from_secs(7)
    }
}

fn player(files: usize) -> Player<FakeEngine> {
    let mut player = Player::new(FakeEngine::default());
    let paths = (1..=files).map(|n| PathBuf::from(format!("{n}.flac")));
    player.add_files(paths.collect());
    player
}

fn report(player: &mut Player<FakeEngine>, event: EngineEvent) -> Vec<PlayerEvent> {
    player.engine.events.borrow_mut().push_back(event);
    player.poll()
}

fn started(id: i64) -> EngineEvent {
    EngineEvent::TrackStarted {
        id: TrackId(id),
        info: TrackInfo::default(),
    }
}

fn failed(id: i64) -> EngineEvent {
    EngineEvent::TrackFailed {
        id: TrackId(id),
        reason: "broken".into(),
    }
}

fn loads(player: &Player<FakeEngine>) -> Vec<i64> {
    let sent = player.engine.sent.borrow();
    sent.iter()
        .filter_map(|command| match command {
            EngineCommand::Load { id, .. } => Some(id.0),
            _ => None,
        })
        .collect()
}

fn last_next(player: &Player<FakeEngine>) -> Option<i64> {
    let sent = player.engine.sent.borrow();
    sent.iter()
        .rev()
        .find_map(|command| match command {
            EngineCommand::SetNext(next) => Some(next.as_ref().map(|(id, _)| id.0)),
            _ => None,
        })
        .flatten()
}

#[test]
fn adding_to_an_empty_list_starts_playing() {
    let mut player = player(3);
    assert_eq!(player.state(), PlaybackState::Loading);
    assert_eq!((loads(&player), last_next(&player)), (vec![1], Some(2)));
    report(&mut player, started(1));
    assert_eq!(player.state(), PlaybackState::Playing);
    assert_eq!(
        player.now_playing().map(|now| now.title.as_str()),
        Some("1")
    );

    player.add_files(vec![PathBuf::from("4.flac")]);
    assert_eq!(loads(&player), [1], "adding more does not restart");
}

#[test]
fn follows_gapless_changes_and_stops_at_the_end() {
    let mut player = player(2);
    report(&mut player, started(1));
    report(&mut player, started(2));
    assert_eq!(player.playlist().current(), Some(TrackId(2)));
    assert_eq!(last_next(&player), None);
    report(&mut player, EngineEvent::Finished);
    assert_eq!(player.state(), PlaybackState::Stopped);
    assert_eq!(player.position(), Duration::ZERO);
}

#[test]
fn events_about_a_replaced_track_are_ignored() {
    let mut player = player(3);
    player.play_track(TrackId(3));
    report(&mut player, started(1));
    report(&mut player, EngineEvent::Finished);
    assert_eq!(player.state(), PlaybackState::Loading);
    report(&mut player, started(3));
    assert_eq!(player.playlist().current(), Some(TrackId(3)));
}

#[test]
fn a_failed_load_moves_to_the_next_track() {
    let mut player = player(3);
    report(&mut player, failed(1));
    assert_eq!(loads(&player), [1, 2]);
    assert!(player.playlist().entries()[0].failed);
}

#[test]
fn too_many_failures_in_a_row_stop_playback() {
    let mut player = player(20);
    for id in 1..=10 {
        report(&mut player, failed(id));
    }
    assert_eq!(loads(&player), [1, 2, 3, 4, 5, 6]);
    assert_eq!(player.state(), PlaybackState::Stopped);
}

#[test]
fn a_broken_upcoming_track_is_replaced() {
    let mut player = player(3);
    report(&mut player, started(1));
    report(&mut player, failed(2));
    assert_eq!(last_next(&player), Some(3));
    assert_eq!(player.state(), PlaybackState::Playing);
}

#[test]
fn removing_the_playing_track_keeps_it_playing() {
    let mut player = player(3);
    report(&mut player, started(1));
    player.remove(TrackId(1));
    assert_eq!(player.state(), PlaybackState::Playing);
    assert_eq!(player.now_playing().map(|now| now.id), Some(TrackId(1)));
    report(&mut player, EngineEvent::Finished);
    assert_eq!(loads(&player), [1, 2]);
}

#[test]
fn pause_and_resume_and_device_loss() {
    let mut player = player(1);
    report(&mut player, started(1));
    player.command(PlayerCommand::Pause);
    assert_eq!(player.state(), PlaybackState::Paused);
    player.command(PlayerCommand::Play);
    assert_eq!(player.state(), PlaybackState::Playing);
    let events = report(&mut player, EngineEvent::DeviceLost);
    assert!(events.contains(&PlayerEvent::OutputDeviceLost));
    assert_eq!(player.state(), PlaybackState::Paused);
}

#[test]
fn play_after_stop_restarts_the_current_track() {
    let mut player = player(2);
    report(&mut player, started(1));
    player.command(PlayerCommand::Next);
    player.command(PlayerCommand::Stop);
    player.command(PlayerCommand::Play);
    assert_eq!(loads(&player), [1, 2, 2]);
}

#[test]
fn restoring_readies_the_saved_track_without_playing_it() {
    let mut player = Player::new(FakeEngine::default());
    let paths = (1..=3)
        .map(|n| PathBuf::from(format!("{n}.flac")))
        .collect();
    let rows = player.restore(paths, Some(1), Duration::from_secs(42));
    assert_eq!(rows.len(), 3);
    assert_eq!(player.state(), PlaybackState::Paused);
    let sent = player.engine.sent.borrow().clone();
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::Load { id: TrackId(2), start, autoplay: false, .. }
            if *start == Duration::from_secs(42)
    )));
    report(&mut player, started(2));
    assert_eq!(player.state(), PlaybackState::Paused);
    assert_eq!(player.now_playing().map(|now| now.id), Some(TrackId(2)));
}

#[test]
fn a_restored_track_that_is_gone_does_not_start_another() {
    let mut player = Player::new(FakeEngine::default());
    let paths = vec![PathBuf::from("gone.flac"), PathBuf::from("2.flac")];
    player.restore(paths, Some(0), Duration::ZERO);
    report(&mut player, failed(1));
    assert_eq!(player.state(), PlaybackState::Stopped);
    assert_eq!(loads(&player), [1]);
}

#[test]
fn restoring_without_a_current_track_only_fills_the_list() {
    let mut player = Player::new(FakeEngine::default());
    player.restore(vec![PathBuf::from("1.flac")], Some(5), Duration::ZERO);
    assert_eq!(player.playlist().len(), 1);
    assert_eq!(player.state(), PlaybackState::Stopped);
    assert!(loads(&player).is_empty());
}

fn online(count: usize) -> Player<FakeEngine> {
    let mut player = Player::new(FakeEngine::default());
    let tracks: Vec<_> = (1..=count)
        .map(|n| OnlineTrack {
            url: format!("https://example.com/{n}"),
            title: format!("Song {n}"),
            seconds: Some(60),
        })
        .collect();
    player.add_online(&tracks);
    player
}

fn wanted(player: &Player<FakeEngine>) -> Vec<i64> {
    player.wanted().iter().map(|(id, _)| id.0).collect()
}

#[test]
fn an_online_track_is_downloaded_before_it_is_loaded() {
    let mut player = online(3);
    assert_eq!(player.state(), PlaybackState::Loading);
    assert_eq!(loads(&player), Vec::<i64>::new());
    // The one waiting and the one after it.
    assert_eq!(wanted(&player), [1, 2]);
    assert_eq!(player.playlist().entries()[0].title, "Song 1");

    player.fetched("https://example.com/1".into(), "one.m4a".into());
    assert_eq!(loads(&player), [1]);
    assert_eq!(wanted(&player), [2]);
    player.fetched("https://example.com/2".into(), "two.m4a".into());
    assert_eq!(last_next(&player), Some(2));
    assert_eq!(wanted(&player), Vec::<i64>::new());
}

#[test]
fn pausing_or_stopping_during_a_download_is_kept() {
    let mut player = online(1);
    player.command(PlayerCommand::Pause);
    player.fetched("https://example.com/1".into(), "one.m4a".into());
    assert_eq!(player.state(), PlaybackState::Paused);
    let sent = player.engine.sent.borrow();
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::Load {
            autoplay: false,
            ..
        }
    )));
    drop(sent);

    let mut player = online(1);
    player.command(PlayerCommand::Stop);
    assert_eq!(wanted(&player), Vec::<i64>::new());
    player.fetched("https://example.com/1".into(), "one.m4a".into());
    assert_eq!(loads(&player), Vec::<i64>::new());
}

#[test]
fn a_failed_download_skips_the_track_unless_nothing_can_be_downloaded() {
    let mut player = online(3);
    player.fetch_failed(TrackId(1), "private".into(), false);
    assert_eq!(wanted(&player)[0], 2);
    assert!(player.playlist().entries()[0].failed);

    let mut player = online(3);
    player.fetch_failed(TrackId(1), "no tool".into(), true);
    assert_eq!(player.state(), PlaybackState::Stopped);
    assert!(!player.playlist().entries()[0].failed);
}

#[test]
fn restoring_an_online_track_stays_off_the_network() {
    let mut player = Player::new(FakeEngine::default());
    let saved = vec![PathBuf::from("https://example.com/1")];
    player.restore(saved, Some(0), Duration::from_secs(5));
    assert_eq!(player.state(), PlaybackState::Stopped);
    assert_eq!(wanted(&player), Vec::<i64>::new());
    player.command(PlayerCommand::Play);
    assert_eq!(wanted(&player), [1]);
}

#[test]
fn the_listed_name_and_length_win_over_a_partial_stream() {
    let mut player = online(1);
    player.fetched("https://example.com/1".into(), "one.m4a".into());
    let info = TrackInfo {
        title: Some("tag".into()),
        duration: Some(Duration::from_secs(5)),
        ..TrackInfo::default()
    };
    report(
        &mut player,
        EngineEvent::TrackStarted {
            id: TrackId(1),
            info,
        },
    );
    let now = player.now_playing().unwrap();
    assert_eq!(now.title, "Song 1");
    assert_eq!(now.info.duration, Some(Duration::from_secs(60)));
}
