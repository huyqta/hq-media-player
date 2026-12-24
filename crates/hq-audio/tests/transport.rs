//! Seeking, gapless track changes and losing the device.

mod common;

use std::time::Duration;

use common::{RATE, Rig, sine, write_wav};
use hq_core::{EngineCommand, EngineEvent, MediaSource, TrackId};

const FADE: usize = 480;
const LATENCY: usize = 240;

fn started(events: &[EngineEvent]) -> Vec<i64> {
    events
        .iter()
        .filter_map(|event| match event {
            EngineEvent::TrackStarted { id, .. } => Some(id.0),
            _ => None,
        })
        .collect()
}

fn set_next(rig: &mut Rig, id: i64, path: &std::path::Path) {
    let source = MediaSource::File(path.to_owned());
    rig.send(EngineCommand::SetNext(Some((TrackId(id), source))));
}

fn close(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

#[test]
fn two_halves_of_a_sine_join_without_a_seam() {
    let dir = tempfile::tempdir().unwrap();
    // An odd length, so the join falls in the middle of a block and a cycle.
    let half = 24_007;
    let first = write_wav(dir.path(), "a.wav", &sine(0, half));
    let second = write_wav(dir.path(), "b.wav", &sine(half, half));
    let mut rig = Rig::new();
    rig.load(1, &first);
    set_next(&mut rig, 2, &second);
    let out = rig.run(130);

    let whole = sine(0, half * 2);
    let from = (FADE + LATENCY) * 2;
    assert!(close(
        &out[from..whole.len()],
        &whole[FADE * 2..whole.len() - LATENCY * 2]
    ));
    let events = rig.events();
    assert_eq!(started(&events), [1, 2]);
    assert_eq!(events.last(), Some(&EngineEvent::Finished));
}

#[test]
fn the_title_changes_when_the_next_track_is_heard() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_wav(dir.path(), "a.wav", &sine(0, RATE as usize));
    let mut rig = Rig::new();
    rig.load(1, &path);
    set_next(&mut rig, 2, &path);
    // 0.9 s in, the second track is in the ring but not audible yet.
    rig.run(90);
    assert_eq!(started(&rig.events()), [1]);
    assert_eq!(rig.shared.position(), Duration::from_millis(900));
    // Asking again while it waits in the ring must not queue it twice.
    set_next(&mut rig, 2, &path);
    rig.run(20);
    assert_eq!(started(&rig.events()), [2]);
    assert_eq!(rig.shared.position(), Duration::from_millis(100));
    rig.run(100);
    assert_eq!(rig.events(), [EngineEvent::Finished]);
}

#[test]
fn tracks_heard_between_two_rounds_are_all_announced_in_order() {
    let dir = tempfile::tempdir().unwrap();
    // Both fit in the ring, so the device can swallow them in one gulp.
    let path = write_wav(dir.path(), "a.wav", &sine(0, RATE as usize / 20));
    let mut rig = Rig::new();
    rig.load(1, &path);
    set_next(&mut rig, 2, &path);
    rig.core.tick();
    let _ = rig.device.pull(RATE as usize);
    rig.core.tick();
    let events = rig.events();
    assert_eq!(started(&events), [1, 2], "{events:?}");
    assert!(matches!(events.last(), Some(EngineEvent::Finished)));
}

#[test]
fn a_track_loaded_paused_is_announced_even_if_the_device_fails_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_wav(dir.path(), "a.wav", &sine(0, RATE as usize));
    let mut rig = Rig::new();
    rig.send(EngineCommand::Load {
        id: TrackId(1),
        source: MediaSource::File(path),
        start: Duration::from_millis(500),
        autoplay: false,
    });
    rig.device.unplug();
    rig.core.tick();
    let events = rig.events();
    assert_eq!(started(&events), [1], "{events:?}");
    assert!(!events.contains(&EngineEvent::DeviceLost));
    assert_eq!(rig.shared.position(), Duration::from_millis(500));
}

#[test]
fn a_broken_next_track_is_reported_and_the_current_one_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let mut rig = Rig::new();
    rig.load(1, &write_wav(dir.path(), "a.wav", &sine(0, 4_800)));
    set_next(&mut rig, 2, &dir.path().join("missing.flac"));
    rig.run(20);
    let events = rig.events();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, EngineEvent::TrackFailed { id: TrackId(2), .. }))
    );
    assert_eq!(events.last(), Some(&EngineEvent::Finished));
}

#[test]
fn seeking_reaches_the_requested_frame_and_only_the_latest_request_counts() {
    let dir = tempfile::tempdir().unwrap();
    let source = sine(0, RATE as usize * 3);
    let mut rig = Rig::new();
    rig.load(1, &write_wav(dir.path(), "a.wav", &source));
    rig.run(20);
    for millis in [2_500, 100, 1_500] {
        rig.send(EngineCommand::Seek(Duration::from_millis(millis)));
    }
    let out = rig.run(20);
    assert_eq!(started(&rig.events()), [1], "no second announcement");

    // The old audio fades out, the callback flushes, then the new position fades
    // in behind the limiter delay. The first frame there is a zero crossing of
    // the sine, so the first audible frame is the one after it.
    let target = 72_000;
    let first_audible = out
        .as_chunks::<2>()
        .0
        .iter()
        .skip(FADE)
        .position(|frame| frame[0].abs() > 1e-4)
        .unwrap()
        + FADE;
    let resume = first_audible - LATENCY - 1;
    // Compare once the fade in is complete.
    let (frames, settled) = (5_000, FADE - LATENCY);
    assert!(close(
        &out[(resume + FADE) * 2..(resume + FADE + frames) * 2],
        &source[(target + settled) * 2..(target + settled + frames) * 2]
    ));
    assert!(rig.shared.position() > Duration::from_millis(1_600));
}

#[test]
fn seeking_back_after_the_next_track_was_queued_keeps_the_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_wav(dir.path(), "a.wav", &sine(0, RATE as usize));
    let mut rig = Rig::new();
    rig.load(1, &path);
    set_next(&mut rig, 2, &path);
    rig.run(80);
    rig.send(EngineCommand::Seek(Duration::from_millis(100)));
    rig.run(60);
    assert_eq!(started(&rig.events()), [1]);
    rig.run(200);
    let events = rig.events();
    assert_eq!(started(&events), [2]);
    assert_eq!(events.last(), Some(&EngineEvent::Finished));
}

#[test]
fn seeking_while_paused_stays_paused() {
    let dir = tempfile::tempdir().unwrap();
    let mut rig = Rig::new();
    rig.load(
        1,
        &write_wav(dir.path(), "a.wav", &sine(0, RATE as usize * 2)),
    );
    rig.run(10);
    rig.send(EngineCommand::Pause);
    rig.run(5);
    rig.send(EngineCommand::Seek(Duration::from_secs(1)));
    assert!(rig.run(10).iter().all(|&s| s == 0.0));
    assert_eq!(rig.shared.position(), Duration::from_secs(1));
}

#[test]
fn unplugging_pauses_and_play_continues_on_a_new_stream() {
    let dir = tempfile::tempdir().unwrap();
    let mut rig = Rig::new();
    rig.load(
        1,
        &write_wav(dir.path(), "a.wav", &sine(0, RATE as usize * 2)),
    );
    rig.run(50);
    rig.events();
    rig.device.unplug();
    let silent = rig.run(10);
    assert!(silent.iter().all(|&s| s == 0.0));
    assert_eq!(rig.events(), [EngineEvent::DeviceLost]);
    assert!(!rig.device.is_open());
    let position = rig.shared.position();
    assert_eq!(position, Duration::from_millis(500));

    rig.send(EngineCommand::Play);
    assert!(rig.run(10).iter().any(|&s| s != 0.0));
    assert_eq!(rig.device.streams_started(), 2);
    assert!(rig.shared.position() > position);
    assert!(rig.events().is_empty(), "same track, not announced again");
}

#[test]
fn a_long_pause_releases_the_device_and_resumes_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut rig = Rig::new();
    rig.load(
        1,
        &write_wav(dir.path(), "a.wav", &sine(0, RATE as usize * 2)),
    );
    rig.run(30);
    rig.core.set_idle_release(Duration::ZERO);
    rig.send(EngineCommand::Pause);
    rig.run(3);
    assert!(!rig.device.is_open());
    let position = rig.shared.position();
    rig.send(EngineCommand::Seek(position + Duration::from_millis(100)));
    rig.core.set_idle_release(Duration::from_secs(10));
    rig.send(EngineCommand::Play);
    rig.run(10);
    assert!(rig.device.is_open());
    let advanced = rig.shared.position() - position;
    assert!(advanced > Duration::from_millis(150), "{advanced:?}");
    assert!(!rig.events().contains(&EngineEvent::DeviceLost));
}
