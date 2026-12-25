//! Display, seek bar and transport controls.

use std::time::Duration;

use eframe::egui;
use hq_audio::shared::AnalysisTap;
use hq_core::{Balance, PlaybackEngine, PlaybackState, PlayerCommand, Volume};

use crate::app::UiState;
use crate::format;
use crate::player::Player;
use crate::views::visualizer::visualizer;
use crate::widgets::lcd_display::{self, Display, lcd};
use crate::widgets::slider::{Slider, slider};
use crate::widgets::transport_button::{Face, button};
use crate::widgets::waveform_seek::{WaveformSeek, waveform_seek};

/// Share of the top row taken by the time display.
const LCD_SHARE: f32 = 0.62;

pub fn deck<E: PlaybackEngine>(
    ui: &mut egui::Ui,
    player: &mut Player<E>,
    state: &mut UiState,
    tap: &AnalysisTap,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let full = ui.available_width();
        display(ui, player, state, (full * LCD_SHARE).floor());
        let size = egui::vec2(ui.available_width(), lcd_display::HEIGHT);
        let audible = (player.state() == PlaybackState::Playing).then_some(tap);
        visualizer(ui, state, audible, size);
    });
    seek_bar(ui, player, state);
    ui.horizontal(|ui| {
        transport(ui, player, state);
        ui.add_space(8.0);
        levels(ui, player, state);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            panels(ui, state);
        });
    });
}

fn display<E: PlaybackEngine>(ui: &mut egui::Ui, player: &Player<E>, state: &UiState, width: f32) {
    let strings = state.strings;
    let now = player.now_playing();
    let title = match (player.state(), now) {
        (PlaybackState::Loading, _) => strings.loading,
        (_, Some(now)) => &now.title,
        (_, None) => "HQ Media Player",
    };
    let technical = now.map(|now| format::technical(&now.info, strings));
    let detail = state.notice.as_deref().or(technical.as_deref());
    let playing = player.state() == PlaybackState::Playing;
    let clock = (playing && !state.interface.reduce_motion).then(|| ui.input(|i| i.time));
    let view = Display {
        time: &format::duration(player.position()),
        title,
        detail: detail.unwrap_or_default(),
        alert: state.notice.is_some(),
        clock,
    };
    lcd(ui, &state.skin, &view, width);
}

fn seek_bar<E: PlaybackEngine>(ui: &mut egui::Ui, player: &mut Player<E>, state: &mut UiState) {
    let length = player
        .now_playing()
        .and_then(|now| now.info.duration)
        .unwrap_or(Duration::ZERO);
    let waveform = state.waveform.as_ref();
    let view = WaveformSeek {
        label: state.strings.position,
        peaks: waveform.map(|waveform| &waveform.peaks),
        covered: waveform.map_or(0.0, |waveform| waveform.covered),
        // While dragging, only the marker moves; the jump happens on release.
        position: state
            .seek_preview
            .unwrap_or_else(|| player.position().as_secs_f32()),
        length: length.as_secs_f32(),
    };
    let changed = waveform_seek(ui, &state.skin, &view);
    if changed.is_some() {
        state.seek_preview = changed;
    }
    if !ui.input(|input| input.pointer.primary_down())
        && let Some(target) = state.seek_preview.take()
    {
        let target = Duration::from_secs_f32(target.max(0.0));
        player.command(PlayerCommand::Seek(target));
    }
}

fn transport<E: PlaybackEngine>(ui: &mut egui::Ui, player: &mut Player<E>, state: &mut UiState) {
    let (skin, strings) = (&state.skin, state.strings);
    ui.spacing_mut().item_spacing.x = 3.0;
    let status = player.state();
    if button(ui, skin, Face::Previous, strings.previous, false).clicked() {
        player.command(PlayerCommand::Previous);
    }
    let playing = status == PlaybackState::Playing;
    if button(ui, skin, Face::Play, strings.play, playing).clicked() {
        player.command(PlayerCommand::Play);
    }
    let paused = status == PlaybackState::Paused;
    if button(ui, skin, Face::Pause, strings.pause, paused).clicked() {
        player.command(if paused {
            PlayerCommand::Play
        } else {
            PlayerCommand::Pause
        });
    }
    if button(ui, skin, Face::Stop, strings.stop, false).clicked() {
        player.command(PlayerCommand::Stop);
    }
    if button(ui, skin, Face::Next, strings.next, false).clicked() {
        player.command(PlayerCommand::Next);
    }
    if button(ui, skin, Face::Eject, strings.open, false).clicked() {
        state.open_requested = true;
    }
}

fn levels<E: PlaybackEngine>(ui: &mut egui::Ui, player: &mut Player<E>, state: &UiState) {
    let skin = &state.skin;
    ui.label("VOL");
    let volume = Slider {
        label: state.strings.volume,
        min: 0.0,
        max: 1.0,
        default: Volume::default().get(),
        width: 100.0,
        centered: false,
    };
    if let Some(value) = slider(ui, skin, player.volume().get(), &volume) {
        player.command(PlayerCommand::SetVolume(Volume::new(value)));
    }
    ui.label("BAL");
    let balance = Slider {
        label: state.strings.balance,
        min: -1.0,
        max: 1.0,
        default: 0.0,
        width: 70.0,
        centered: true,
    };
    if let Some(value) = slider(ui, skin, player.balance().get(), &balance) {
        // Snaps to the centre, which is hard to hit exactly.
        let value = if value.abs() < 0.08 { 0.0 } else { value };
        player.command(PlayerCommand::SetBalance(Balance::new(value)));
    }
}

/// Toggles of the optional panels, laid out from the right.
fn panels(ui: &mut egui::Ui, state: &mut UiState) {
    let (skin, strings) = (&state.skin, state.strings);
    ui.spacing_mut().item_spacing.x = 3.0;
    // Laid out right to left, so the last panel comes first.
    let shown = state.interface.show_playlist;
    if button(ui, skin, Face::Text("PL"), strings.playlist, shown).clicked() {
        state.interface.show_playlist = !shown;
    }
    let shown = state.interface.show_equalizer;
    if button(ui, skin, Face::Text("EQ"), strings.equalizer, shown).clicked() {
        state.interface.show_equalizer = !shown;
    }
}
