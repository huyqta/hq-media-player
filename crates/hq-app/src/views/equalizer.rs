//! Equalizer panel: switches, presets, response curve, preamp and ten bands.

use eframe::egui::{self, Vec2};
use hq_core::{
    Decibels, EQ_BANDS, EQ_FREQUENCIES_HZ, EqPreset, EqualizerSettings, PlaybackEngine,
    PlayerCommand, PresetError, save_preset,
};
use hq_dsp::EqCoefficients;

use crate::app::UiState;
use crate::player::Player;
use crate::strings::Strings;
use crate::widgets::MIN_HIT;
use crate::widgets::eq_band::eq_band;
use crate::widgets::eq_curve::eq_curve;
use crate::widgets::transport_button::{Face, button};

const BAND_HEIGHT: f32 = 90.0;
const COLUMN_WIDTH: f32 = 34.0;
const CURVE_HEIGHT: f32 = 48.0;
const CURVE_POINTS: usize = 96;
const CURVE_LOW_HZ: f32 = 20.0;
const CURVE_HIGH_HZ: f32 = 20_000.0;

/// Panel state that lasts between frames.
#[derive(Default)]
pub struct EqualizerView {
    /// Name being typed for a preset about to be saved.
    naming: Option<String>,
    curve: Option<Curve>,
}

/// The response of one set of settings; designing filters is too slow to
/// repeat every frame.
struct Curve {
    settings: EqualizerSettings,
    sample_rate: u32,
    response_db: Vec<f32>,
    preamp: Decibels,
}

impl Curve {
    fn new(settings: EqualizerSettings, sample_rate: u32) -> Self {
        // Shows what the bands would do even while the equalizer is off.
        let shown = EqualizerSettings {
            enabled: true,
            ..settings
        };
        let filters = EqCoefficients::design(&shown, sample_rate);
        let span = (CURVE_HIGH_HZ / CURVE_LOW_HZ).ln();
        let response_db = (0..CURVE_POINTS)
            .map(|index| {
                let along = index as f32 / (CURVE_POINTS - 1) as f32;
                let frequency = CURVE_LOW_HZ * (span * along).exp();
                // Without the preamp, which would only move the whole line.
                filters.response_db(frequency)
            })
            .collect();
        Self {
            settings,
            sample_rate,
            response_db,
            preamp: filters.preamp(),
        }
    }
}

pub fn equalizer<E: PlaybackEngine>(
    ui: &mut egui::Ui,
    player: &mut Player<E>,
    state: &mut UiState,
    sample_rate: u32,
) {
    let before = *player.equalizer();
    let mut settings = before;
    header(ui, state, &mut settings, sample_rate);
    bands(ui, state, &mut settings);
    if settings != before {
        player.command(PlayerCommand::SetEqualizer(settings));
    }
}

fn header(ui: &mut egui::Ui, state: &mut UiState, settings: &mut EqualizerSettings, rate: u32) {
    ui.horizontal(|ui| {
        let (skin, strings) = (&state.skin, state.strings);
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label("EQ");
        let on = settings.enabled;
        if button(ui, skin, Face::Text("ON"), strings.equalizer_on, on).clicked() {
            settings.enabled = !on;
        }
        let auto = settings.auto_preamp;
        if button(ui, skin, Face::Text("AUTO"), strings.auto_preamp, auto).clicked() {
            settings.auto_preamp = !auto;
        }
        if state.equalizer.naming.is_some() {
            naming(ui, state, settings);
        } else {
            presets(ui, state, settings);
        }
        let curve = match &mut state.equalizer.curve {
            Some(curve) if curve.settings == *settings && curve.sample_rate == rate => curve,
            stale => stale.insert(Curve::new(*settings, rate)),
        };
        let size = Vec2::new(ui.available_width(), CURVE_HEIGHT);
        let name = format!("{} ({:+.1} dB)", state.strings.response, curve.preamp.0);
        eq_curve(
            ui,
            &state.skin,
            &curve.response_db,
            &name,
            size,
            settings.enabled,
        );
    });
}

/// The name of the preset whose gains are the current ones.
fn current_preset<'a>(
    builtin: &'a [EqPreset],
    saved: &'a [EqPreset],
    bands: &[Decibels; EQ_BANDS],
) -> Option<&'a str> {
    let mut all = builtin.iter().chain(saved);
    all.find(|preset| preset.bands == *bands)
        .map(|preset| preset.name.as_str())
}

fn presets(ui: &mut egui::Ui, state: &mut UiState, settings: &mut EqualizerSettings) {
    let strings = state.strings;
    let builtin = EqPreset::builtin();
    let name = current_preset(&builtin, &state.presets, &settings.bands);
    let is_saved = name.is_some_and(|name| state.presets.iter().any(|p| p.name == name));
    let selected = name.unwrap_or(strings.custom_preset).to_owned();
    let mut delete = false;
    egui::ComboBox::from_id_salt("eq-preset")
        .selected_text(&selected)
        .width(110.0)
        .show_ui(ui, |ui| {
            for preset in builtin.iter().chain(&state.presets) {
                if ui
                    .selectable_label(preset.name == selected, &preset.name)
                    .clicked()
                {
                    settings.bands = preset.bands;
                }
            }
            ui.separator();
            if ui.selectable_label(false, strings.save_preset).clicked() {
                state.equalizer.naming = Some(String::new());
            }
            if is_saved {
                delete = ui.selectable_label(false, strings.delete_preset).clicked();
            }
        });
    if delete {
        state.presets.retain(|preset| preset.name != selected);
    }
}

fn naming(ui: &mut egui::Ui, state: &mut UiState, settings: &EqualizerSettings) {
    let strings = state.strings;
    let Some(name) = &mut state.equalizer.naming else {
        return;
    };
    let field = egui::TextEdit::singleline(name)
        .hint_text(strings.preset_name)
        .desired_width(110.0)
        .min_size(Vec2::new(0.0, MIN_HIT));
    let response = ui.add(field);
    let (enter, escape) = ui.input(|input| {
        (
            input.key_pressed(egui::Key::Enter),
            input.key_pressed(egui::Key::Escape),
        )
    });
    if !response.has_focus() && !enter && !escape {
        response.request_focus();
    }
    let save = button(
        ui,
        &state.skin,
        Face::Text("OK"),
        strings.save_preset,
        false,
    )
    .clicked();
    if escape || button(ui, &state.skin, Face::Text("✕"), strings.cancel, false).clicked() {
        state.equalizer.naming = None;
    } else if save || enter {
        let name = name.clone();
        match save_preset(&mut state.presets, &name, settings.bands) {
            Ok(()) => state.equalizer.naming = None,
            Err(error) => state.notice = Some(preset_error(error, strings).to_owned()),
        }
    }
}

fn preset_error(error: PresetError, strings: &Strings) -> &'static str {
    match error {
        PresetError::EmptyName => strings.preset_needs_name,
        PresetError::BuiltinName => strings.preset_name_taken,
    }
}

fn bands(ui: &mut egui::Ui, state: &UiState, settings: &mut EqualizerSettings) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let preamp = state.strings.preamp;
        if let Some(gain) = column(ui, state, "PRE", preamp, settings.preamp) {
            settings.preamp = gain;
        }
        ui.separator();
        for (gain, frequency) in settings.bands.iter_mut().zip(EQ_FREQUENCIES_HZ) {
            let label = frequency_label(frequency);
            let name = format!("{label} Hz");
            if let Some(changed) = column(ui, state, &label, &name, *gain) {
                *gain = changed;
            }
        }
    });
}

/// A slider with its short label underneath.
fn column(
    ui: &mut egui::Ui,
    state: &UiState,
    label: &str,
    name: &str,
    gain: Decibels,
) -> Option<Decibels> {
    let size = Vec2::new(COLUMN_WIDTH, BAND_HEIGHT + 16.0);
    let layout = egui::Layout::top_down(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        let changed = eq_band(ui, &state.skin, gain.0, name, BAND_HEIGHT);
        let text = egui::RichText::new(label)
            .size(11.0)
            .color(state.skin.text_dim);
        ui.label(text);
        changed.map(Decibels)
    })
    .inner
}

fn frequency_label(hertz: f32) -> String {
    if hertz >= 1000.0 {
        format!("{}k", (hertz / 1000.0).round())
    } else {
        format!("{}", hertz.floor())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_match_the_familiar_band_names() {
        let labels: Vec<_> = EQ_FREQUENCIES_HZ.map(frequency_label).into();
        assert_eq!(
            labels,
            [
                "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"
            ]
        );
    }

    #[test]
    fn preset_is_recognised_by_its_gains() {
        let builtin = EqPreset::builtin();
        let mut bands = builtin[1].bands;
        assert_eq!(current_preset(&builtin, &[], &bands), Some("Rock"));
        bands[0] = Decibels(11.0);
        assert_eq!(current_preset(&builtin, &[], &bands), None);
        let saved = [EqPreset {
            name: "Mine".into(),
            bands,
        }];
        assert_eq!(current_preset(&builtin, &saved, &bands), Some("Mine"));
    }

    #[test]
    fn curve_shows_the_bands_without_the_preamp() {
        let mut settings = EqualizerSettings {
            enabled: false,
            ..Default::default()
        };
        settings.bands[5] = Decibels(12.0);
        let curve = Curve::new(settings, 48_000);
        let peak = curve.response_db.iter().copied().fold(0.0, f32::max);
        assert!((peak - 12.0).abs() < 0.3, "{peak}");
        assert!(
            curve.preamp.0 < -11.0,
            "auto preamp makes room for the boost"
        );
    }
}
