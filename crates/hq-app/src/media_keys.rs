//! The system's media keys and "now playing" panel, through `souvlaki`. Runs on
//! the UI thread; key presses arrive on a channel from the system's threads.

use std::ffi::c_void;
use std::time::Duration;

use crossbeam_channel::{Receiver, unbounded};
use eframe::egui;
use hq_core::{PlaybackState, TrackId};
use souvlaki::PlatformConfig;
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition};

use crate::player::NowPlaying;

/// Name shown by the system.
const DISPLAY_NAME: &str = "HQ Media Player";
/// Name on the Linux session bus.
const BUS_NAME: &str = "hq_media_player";

pub struct MediaKeys {
    controls: Option<MediaControls>,
    events: Receiver<MediaControlEvent>,
    /// What the system was last told.
    published: Option<(PlaybackState, Option<TrackId>)>,
}

impl MediaKeys {
    /// Registers with the system. `window` is the native window handle, which
    /// Windows requires; without media keys the player still works.
    pub fn new(context: &egui::Context, window: Option<*mut c_void>) -> Self {
        let (sender, events) = unbounded();
        let mut keys = Self {
            controls: None,
            events,
            published: None,
        };
        // souvlaki panics on Windows without a window handle.
        if cfg!(windows) && window.is_none() {
            tracing::warn!("no window handle; media keys are unavailable");
            return keys;
        }
        let config = PlatformConfig {
            display_name: DISPLAY_NAME,
            dbus_name: BUS_NAME,
            hwnd: window,
        };
        let context = context.clone();
        let attached = MediaControls::new(config).and_then(|mut controls| {
            controls.attach(move |event| {
                if sender.send(event).is_ok() {
                    context.request_repaint();
                }
            })?;
            Ok(controls)
        });
        match attached {
            Ok(controls) => keys.controls = Some(controls),
            Err(error) => tracing::warn!(?error, "media keys are unavailable"),
        }
        keys
    }

    pub fn try_recv(&self) -> Option<MediaControlEvent> {
        self.events.try_recv().ok()
    }

    /// Tells the system what is playing, when that changed.
    pub fn publish(&mut self, state: PlaybackState, now: Option<&NowPlaying>, position: Duration) {
        let Some(controls) = &mut self.controls else {
            return;
        };
        let current = (state, now.map(|now| now.id));
        if self.published == Some(current) {
            return;
        }
        let track_changed = self.published.map(|(_, id)| id) != Some(current.1);
        self.published = Some(current);
        if track_changed {
            let metadata = now.map_or_else(MediaMetadata::default, |now| MediaMetadata {
                title: now.info.title.as_deref().or(Some(&now.title)),
                artist: now.info.artist.as_deref(),
                album: now.info.album.as_deref(),
                cover_url: None,
                duration: now.info.duration,
            });
            if let Err(error) = controls.set_metadata(metadata) {
                tracing::debug!(?error, "cannot publish the track");
            }
        }
        let progress = Some(MediaPosition(position));
        let playback = match state {
            PlaybackState::Stopped => MediaPlayback::Stopped,
            PlaybackState::Paused => MediaPlayback::Paused { progress },
            PlaybackState::Loading | PlaybackState::Playing => MediaPlayback::Playing { progress },
        };
        if let Err(error) = controls.set_playback(playback) {
            tracing::debug!(?error, "cannot publish the state");
        }
    }
}
