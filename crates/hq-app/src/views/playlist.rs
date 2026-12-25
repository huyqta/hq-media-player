//! The playlist panel: its toolbar, the table and the empty state.

use std::time::Duration;

use eframe::egui;
use hq_core::{PlaybackEngine, RepeatMode};

use crate::app::UiState;
use crate::format;
use crate::player::Player;
use crate::widgets::playlist_table::{Table, table};
use crate::widgets::transport_button::{Face, button};

pub fn playlist<E: PlaybackEngine>(ui: &mut egui::Ui, player: &mut Player<E>, state: &mut UiState) {
    toolbar(ui, player, state);
    link_row(ui, state);
    if player.playlist().is_empty() {
        empty(ui, state);
        return;
    }
    let view = Table {
        entries: player.playlist().entries(),
        current: player.now_playing().map(|now| now.id),
        selected: state.selected,
        remove_label: state.strings.remove,
    };
    let response = table(ui, &state.skin, &view);
    if response.clicked.is_some() {
        state.selected = response.clicked;
    }
    if let Some(id) = response.activated {
        player.play_track(id);
    }
    if let Some(id) = response.remove {
        player.remove(id);
    }
}

fn toolbar<E: PlaybackEngine>(ui: &mut egui::Ui, player: &mut Player<E>, state: &mut UiState) {
    let (skin, strings) = (&state.skin, state.strings);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        if button(ui, skin, Face::Text("+FILE"), strings.open, false).clicked() {
            state.open_requested = true;
        }
        if button(ui, skin, Face::Text("+DIR"), strings.add_folder, false).clicked() {
            state.folder_requested = true;
        }
        if button(
            ui,
            skin,
            Face::Text("+URL"),
            strings.add_link,
            state.link.open,
        )
        .clicked()
        {
            state.link.open = !state.link.open;
        }
        ui.add_space(8.0);
        let shuffled = player.playlist().is_shuffled();
        if button(ui, skin, Face::Text("SHUF"), strings.shuffle, shuffled).clicked() {
            player.set_shuffle((!shuffled).then(crate::app::random_seed));
        }
        let repeat = player.playlist().repeat();
        let (caption, label, following) = match repeat {
            RepeatMode::Off => ("REP", strings.repeat_off, RepeatMode::All),
            RepeatMode::All => ("REP ALL", strings.repeat_all, RepeatMode::One),
            RepeatMode::One => ("REP 1", strings.repeat_one, RepeatMode::Off),
        };
        if button(
            ui,
            skin,
            Face::Text(caption),
            label,
            repeat != RepeatMode::Off,
        )
        .clicked()
        {
            player.set_repeat(following);
        }
        if button(ui, skin, Face::Text("A-Z"), strings.sort, false).clicked() {
            player.sort_by_title();
        }
        if button(ui, skin, Face::Text("CLR"), strings.clear, false).clicked() {
            player.clear();
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let entries = player.playlist().entries();
            let total: Duration = entries.iter().filter_map(|entry| entry.duration).sum();
            ui.label(format!(
                "{} {} · {}",
                entries.len(),
                strings.tracks,
                format::duration(total)
            ));
        });
    });
}

/// The address field, shown while asked for or while a listing runs.
fn link_row(ui: &mut egui::Ui, state: &mut UiState) {
    let (skin, strings) = (&state.skin, state.strings);
    let link = &mut state.link;
    if link.reading {
        ui.horizontal(|ui| {
            ui.label(strings.link_reading);
            if button(ui, skin, Face::Text(strings.cancel), strings.cancel, false).clicked() {
                link.cancel = true;
            }
        });
        return;
    }
    if !link.open {
        return;
    }
    ui.horizontal(|ui| {
        let field = egui::TextEdit::singleline(&mut link.text)
            .hint_text(strings.link_hint)
            .desired_width(ui.available_width() - 90.0);
        let response = ui.add(field);
        let entered =
            response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let add = Face::Text(strings.link_add);
        let clicked = button(ui, skin, add, strings.link_add, false).clicked();
        let url = link.text.trim();
        if (entered || clicked) && !url.is_empty() {
            link.submitted = Some(url.to_owned());
            link.text.clear();
            link.open = false;
        }
    });
    ui.label(
        egui::RichText::new(strings.link_terms)
            .small()
            .color(skin.text_dim),
    );
}

fn empty(ui: &mut egui::Ui, state: &mut UiState) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.3);
        ui.label(state.strings.drop_hint);
        ui.add_space(6.0);
        let open = Face::Text(state.strings.open_files);
        if button(ui, &state.skin, open, state.strings.open, false).clicked() {
            state.open_requested = true;
        }
        ui.add_space(3.0);
        let folder = Face::Text(state.strings.add_folder);
        if button(ui, &state.skin, folder, state.strings.add_folder, false).clicked() {
            state.folder_requested = true;
        }
    });
}
