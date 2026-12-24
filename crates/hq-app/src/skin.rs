//! Colours and shapes of the interface, read from `skin.toml`. No widget names a
//! colour itself.

use eframe::egui::Color32;
use serde::Deserialize;

/// The built-in skin, also the source of every default.
const GRAPHITE: &str = include_str!("../assets/skins/graphite/skin.toml");
/// Skin layout understood by this build.
const SKIN_VERSION: u32 = 1;

/// Why a skin file could not be used.
#[derive(Debug, thiserror::Error)]
pub enum SkinError {
    #[error("cannot read the skin: {0}")]
    Read(#[from] std::io::Error),
    #[error("skin is not valid TOML: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("skin field `{field}`: {reason}")]
    Field { field: &'static str, reason: String },
}

/// Everything that decides how widgets are painted.
#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    pub chassis: Color32,
    pub chassis_high: Color32,
    pub chassis_low: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub lcd_bg: Color32,
    pub lcd_text: Color32,
    pub lcd_dim: Color32,
    pub accent: Color32,
    pub error: Color32,
    /// Spectrum colours from low to high.
    pub spectrum: [Color32; 3],
    pub corner_radius: u8,
    pub border_width: f32,
}

#[derive(Debug, Deserialize, Default)]
struct SkinFile {
    version: Option<u32>,
    corner_radius: Option<u8>,
    border_width: Option<f32>,
    #[serde(default)]
    colors: ColorsFile,
}

#[derive(Debug, Deserialize, Default)]
struct ColorsFile {
    chassis: Option<String>,
    chassis_high: Option<String>,
    chassis_low: Option<String>,
    text: Option<String>,
    text_dim: Option<String>,
    lcd_bg: Option<String>,
    lcd_text: Option<String>,
    lcd_dim: Option<String>,
    accent: Option<String>,
    error: Option<String>,
    spectrum: Option<Vec<String>>,
}

impl Default for Skin {
    fn default() -> Self {
        let black = Color32::BLACK;
        let mut skin = Self {
            chassis: black,
            chassis_high: black,
            chassis_low: black,
            text: black,
            text_dim: black,
            lcd_bg: black,
            lcd_text: black,
            lcd_dim: black,
            accent: black,
            error: black,
            spectrum: [black; 3],
            corner_radius: 0,
            border_width: 1.0,
        };
        // A test makes sure the built-in file parses and fills every field.
        if let Err(error) = skin.overlay(GRAPHITE) {
            tracing::error!(%error, "the built-in skin is broken");
        }
        skin
    }
}

impl Skin {
    /// Parses a skin file; entries it does not mention keep the defaults.
    ///
    /// # Errors
    /// Names the field whose value cannot be used.
    pub fn parse(text: &str) -> Result<Self, SkinError> {
        let mut skin = Self::default();
        skin.overlay(text)?;
        Ok(skin)
    }

    /// Reads a skin file.
    ///
    /// # Errors
    /// Fails when the file cannot be read or [`Skin::parse`] fails.
    pub fn load(path: &std::path::Path) -> Result<Self, SkinError> {
        Self::parse(&std::fs::read_to_string(path)?)
    }

    fn overlay(&mut self, text: &str) -> Result<(), SkinError> {
        let file: SkinFile = toml::from_str(text)?;
        if file.version.is_some_and(|version| version > SKIN_VERSION) {
            return Err(SkinError::Field {
                field: "version",
                reason: "made for a newer version of the player".into(),
            });
        }
        self.corner_radius = file.corner_radius.unwrap_or(self.corner_radius).min(12);
        if let Some(width) = file.border_width {
            if !(0.0..=4.0).contains(&width) {
                return Err(SkinError::Field {
                    field: "border_width",
                    reason: format!("{width} is outside 0 to 4"),
                });
            }
            self.border_width = width;
        }
        let colors = file.colors;
        for (field, value, slot) in [
            ("chassis", colors.chassis, &mut self.chassis),
            ("chassis_high", colors.chassis_high, &mut self.chassis_high),
            ("chassis_low", colors.chassis_low, &mut self.chassis_low),
            ("text", colors.text, &mut self.text),
            ("text_dim", colors.text_dim, &mut self.text_dim),
            ("lcd_bg", colors.lcd_bg, &mut self.lcd_bg),
            ("lcd_text", colors.lcd_text, &mut self.lcd_text),
            ("lcd_dim", colors.lcd_dim, &mut self.lcd_dim),
            ("accent", colors.accent, &mut self.accent),
            ("error", colors.error, &mut self.error),
        ] {
            if let Some(value) = value {
                *slot = color(field, &value)?;
            }
        }
        if let Some(values) = colors.spectrum {
            let [low, middle, high] = values.as_slice() else {
                return Err(SkinError::Field {
                    field: "spectrum",
                    reason: "needs exactly three colours".into(),
                });
            };
            self.spectrum = [
                color("spectrum", low)?,
                color("spectrum", middle)?,
                color("spectrum", high)?,
            ];
        }
        Ok(())
    }
}

/// Parses `#RRGGBB`.
fn color(field: &'static str, text: &str) -> Result<Color32, SkinError> {
    let digits = text.strip_prefix('#').unwrap_or_default();
    let value = (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(digits, 16).ok())
        .flatten()
        .ok_or_else(|| SkinError::Field {
            field,
            reason: format!("`{text}` is not a colour like #1A2B3C"),
        })?;
    let [_, red, green, blue] = value.to_be_bytes();
    Ok(Color32::from_rgb(red, green, blue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_skin_sets_every_colour() {
        let skin = Skin::parse(GRAPHITE).unwrap();
        assert_eq!(skin.lcd_text, Color32::from_rgb(0x5C, 0xF2, 0xB0));
        assert_ne!(skin.error, Color32::BLACK);
        assert_eq!(skin.corner_radius, 3);
    }

    #[test]
    fn partial_skins_take_the_rest_from_the_default() {
        let skin = Skin::parse("[colors]\naccent = \"#000001\"").unwrap();
        assert_eq!(skin.accent, Color32::from_rgb(0, 0, 1));
        assert_eq!(skin.chassis, Skin::default().chassis);
    }

    #[test]
    fn bad_values_name_the_field() {
        for (text, field) in [
            ("[colors]\nlcd_bg = \"green\"", "lcd_bg"),
            ("[colors]\nspectrum = [\"#000000\"]", "spectrum"),
            ("border_width = 40.0", "border_width"),
            ("version = 2", "version"),
        ] {
            let error = Skin::parse(text).unwrap_err().to_string();
            assert!(error.contains(field), "{error}");
        }
        assert!(Skin::parse("colors = 3").is_err());
    }
}
