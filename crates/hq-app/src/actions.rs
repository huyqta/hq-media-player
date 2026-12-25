//! What the user can ask for without the mouse: keyboard shortcuts and the
//! media keys both end up as an [`Action`].

use std::time::Duration;

use eframe::egui::{Key, Modifiers};
use hq_core::{PlaybackEngine, PlaybackState, PlayerCommand, Volume};
use souvlaki::{MediaControlEvent, SeekDirection};

use crate::app::UiState;
use crate::player::Player;

/// Seconds moved by the arrow keys and the seek buttons.
const SEEK_STEP_S: f32 = 5.0;
/// Share of the volume range moved by one key press.
const VOLUME_STEP: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    TogglePlay,
    Play,
    Pause,
    Stop,
    Previous,
    Next,
    /// Seconds, negative to go back.
    SeekBy(f32),
    SeekTo(Duration),
    /// Change of the volume position, negative to lower it.
    VolumeBy(f32),
    Open,
    OpenFolder,
    ToggleEqualizer,
    TogglePlaylist,
    RemoveSelected,
}

/// The action of a key press. `focused` means a control has the keyboard, so
/// keys that operate controls are left to it.
pub fn shortcut(key: Key, modifiers: Modifiers, focused: bool) -> Option<Action> {
    if modifiers.command {
        if modifiers.shift && key == Key::O {
            return Some(Action::OpenFolder);
        }
        return match key {
            Key::ArrowLeft => Some(Action::Previous),
            Key::ArrowRight => Some(Action::Next),
            Key::O => Some(Action::Open),
            Key::E => Some(Action::ToggleEqualizer),
            Key::L => Some(Action::TogglePlaylist),
            _ => None,
        };
    }
    if focused || modifiers.any() {
        return None;
    }
    match key {
        Key::Space => Some(Action::TogglePlay),
        Key::ArrowLeft => Some(Action::SeekBy(-SEEK_STEP_S)),
        Key::ArrowRight => Some(Action::SeekBy(SEEK_STEP_S)),
        Key::ArrowUp => Some(Action::VolumeBy(VOLUME_STEP)),
        Key::ArrowDown => Some(Action::VolumeBy(-VOLUME_STEP)),
        Key::Delete => Some(Action::RemoveSelected),
        _ => None,
    }
}

/// The action of a media key or of the system's media panel.
pub fn media_action(event: &MediaControlEvent) -> Option<Action> {
    let step = |direction: SeekDirection, seconds: f32| match direction {
        SeekDirection::Forward => Action::SeekBy(seconds),
        SeekDirection::Backward => Action::SeekBy(-seconds),
    };
    match event {
        MediaControlEvent::Toggle => Some(Action::TogglePlay),
        MediaControlEvent::Play => Some(Action::Play),
        MediaControlEvent::Pause => Some(Action::Pause),
        MediaControlEvent::Stop => Some(Action::Stop),
        MediaControlEvent::Next => Some(Action::Next),
        MediaControlEvent::Previous => Some(Action::Previous),
        MediaControlEvent::Seek(direction) => Some(step(*direction, SEEK_STEP_S)),
        MediaControlEvent::SeekBy(direction, by) => Some(step(*direction, by.as_secs_f32())),
        MediaControlEvent::SetPosition(position) => Some(Action::SeekTo(position.0)),
        _ => None,
    }
}

/// Carries out an action.
pub fn apply<E: PlaybackEngine>(action: Action, player: &mut Player<E>, state: &mut UiState) {
    let interface = &mut state.interface;
    match action {
        Action::TogglePlay => player.command(if player.state() == PlaybackState::Playing {
            PlayerCommand::Pause
        } else {
            PlayerCommand::Play
        }),
        Action::Play => player.command(PlayerCommand::Play),
        Action::Pause => player.command(PlayerCommand::Pause),
        Action::Stop => player.command(PlayerCommand::Stop),
        Action::Previous => player.command(PlayerCommand::Previous),
        Action::Next => player.command(PlayerCommand::Next),
        Action::SeekBy(seconds) => {
            let target = (player.position().as_secs_f32() + seconds).max(0.0);
            player.command(PlayerCommand::Seek(Duration::from_secs_f32(target)));
        }
        Action::SeekTo(position) => player.command(PlayerCommand::Seek(position)),
        Action::VolumeBy(change) => {
            let volume = Volume::new(player.volume().get() + change);
            player.command(PlayerCommand::SetVolume(volume));
        }
        Action::Open => state.open_requested = true,
        Action::OpenFolder => state.folder_requested = true,
        Action::ToggleEqualizer => interface.show_equalizer = !interface.show_equalizer,
        Action::TogglePlaylist => interface.show_playlist = !interface.show_playlist,
        Action::RemoveSelected => {
            if let Some(id) = state.selected.take() {
                player.remove(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_follow_the_table_and_yield_to_focused_controls() {
        let none = Modifiers::NONE;
        let command = Modifiers::COMMAND;
        assert_eq!(shortcut(Key::Space, none, false), Some(Action::TogglePlay));
        assert_eq!(shortcut(Key::Space, none, true), None);
        assert_eq!(
            shortcut(Key::ArrowLeft, none, false),
            Some(Action::SeekBy(-5.0))
        );
        assert_eq!(
            shortcut(Key::ArrowLeft, command, false),
            Some(Action::Previous)
        );
        assert_eq!(shortcut(Key::O, command, true), Some(Action::Open));
        assert_eq!(shortcut(Key::O, none, false), None);
        assert_eq!(
            shortcut(Key::O, command | Modifiers::SHIFT, false),
            Some(Action::OpenFolder)
        );
        assert_eq!(shortcut(Key::Space, Modifiers::SHIFT, false), None);
    }

    #[test]
    fn media_events_map_to_actions() {
        let back = MediaControlEvent::SeekBy(SeekDirection::Backward, Duration::from_secs(10));
        assert_eq!(media_action(&back), Some(Action::SeekBy(-10.0)));
        assert_eq!(media_action(&MediaControlEvent::Quit), None);
    }
}
