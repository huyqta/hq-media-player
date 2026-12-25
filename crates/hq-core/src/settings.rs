//! User preferences and their TOML form. Reading and writing the file is the
//! caller's job.

use serde::{Deserialize, Serialize};

use crate::equalizer::{EqPreset, EqualizerSettings};
use crate::playlist::RepeatMode;
use crate::units::{Balance, Volume};

/// Version of the settings layout written by this build.
pub const SETTINGS_VERSION: u32 = 1;

/// Why settings text could not be read or produced.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The text is not valid TOML or a field has the wrong type.
    #[error("cannot parse settings: {0}")]
    Parse(#[from] toml::de::Error),
    /// The text was written by a newer, incompatible version.
    #[error("settings version {0} is newer than this program understands")]
    TooNew(u32),
    /// The settings could not be turned into TOML.
    #[error("cannot encode settings: {0}")]
    Encode(#[from] toml::ser::Error),
}

/// What is remembered between runs. Missing fields take their defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Layout version, see [`SETTINGS_VERSION`].
    pub version: u32,
    /// Output volume.
    pub volume: Volume,
    /// Stereo balance.
    pub balance: Balance,
    /// Repeat mode of the playlist.
    pub repeat: RepeatMode,
    /// Whether the playlist is shuffled.
    pub shuffle: bool,
    /// Where `yt-dlp` is, when it is not on the search path.
    pub yt_dlp: Option<String>,
    /// Equalizer state.
    pub equalizer: EqualizerSettings,
    /// Presets saved by the user.
    pub presets: Vec<EqPreset>,
    /// How the window looks.
    pub interface: InterfaceSettings,
}

/// Language of the user interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    /// Vietnamese.
    #[default]
    #[serde(rename = "vi")]
    Vietnamese,
    /// English.
    #[serde(rename = "en")]
    English,
}

/// What the small display next to the time shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visualizer {
    /// Bars per frequency range.
    #[default]
    Spectrum,
    /// The waveform of the last few milliseconds.
    Oscilloscope,
}

/// Preferences about the window itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InterfaceSettings {
    /// Language of all labels.
    pub language: Language,
    /// Folder name of a skin in the configuration directory; `None` is the
    /// built-in one.
    pub skin: Option<String>,
    /// Whether the equalizer panel is shown.
    pub show_equalizer: bool,
    /// Whether the playlist panel is shown.
    pub show_playlist: bool,
    /// Kind of the small display.
    pub visualizer: Visualizer,
    /// No scrolling text or glow.
    pub reduce_motion: bool,
    /// Use the title bar of the operating system instead of the drawn one.
    pub system_title_bar: bool,
}

impl Default for InterfaceSettings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            skin: None,
            show_equalizer: true,
            show_playlist: true,
            visualizer: Visualizer::default(),
            reduce_motion: false,
            system_title_bar: false,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            volume: Volume::default(),
            balance: Balance::default(),
            repeat: RepeatMode::default(),
            shuffle: false,
            yt_dlp: None,
            equalizer: EqualizerSettings::default(),
            presets: Vec::new(),
            interface: InterfaceSettings::default(),
        }
    }
}

impl Settings {
    /// Parses settings text and brings every value into range.
    ///
    /// # Errors
    /// Fails on invalid TOML, wrong field types, or a newer version.
    pub fn from_toml(text: &str) -> Result<Self, SettingsError> {
        let mut settings: Self = toml::from_str(text)?;
        if settings.version > SETTINGS_VERSION {
            return Err(SettingsError::TooNew(settings.version));
        }
        settings.equalizer = settings.equalizer.sanitized();
        settings.version = SETTINGS_VERSION;
        Ok(settings)
    }

    /// Encodes the settings as TOML.
    ///
    /// # Errors
    /// Fails only if a value has no TOML representation.
    pub fn to_toml(&self) -> Result<String, SettingsError> {
        Ok(toml::to_string_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Decibels;

    #[test]
    fn round_trip() {
        let mut settings = Settings {
            volume: Volume::new(0.3),
            repeat: RepeatMode::All,
            presets: EqPreset::builtin(),
            ..Default::default()
        };
        settings.equalizer.bands[4] = Decibels(-3.5);
        let text = settings.to_toml().unwrap();
        assert_eq!(Settings::from_toml(&text).unwrap(), settings);
    }

    #[test]
    fn missing_fields_take_defaults_and_values_are_clamped() {
        let text = "volume = 9.0\n[equalizer]\npreamp = 99.0\n";
        let settings = Settings::from_toml(text).unwrap();
        assert_eq!(settings.volume, Volume::MAX);
        assert_eq!(settings.equalizer.preamp, Decibels(12.0));
        assert!(settings.equalizer.auto_preamp);
    }

    #[test]
    fn corrupt_text_is_an_error_not_a_panic() {
        for text in ["volume = \"loud\"", "[[[", "version = 999", "\0\0\0"] {
            assert!(Settings::from_toml(text).is_err(), "{text:?}");
        }
    }
}
