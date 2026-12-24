//! Turns numbers into the text shown on screen.

use std::time::Duration;

use hq_core::TrackInfo;

use crate::strings::Strings;

/// `m:ss`, or `h:mm:ss` from one hour.
pub fn duration(value: Duration) -> String {
    let total = value.as_secs();
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The technical line of the display, such as `FLAC  24/96  STEREO`.
pub fn technical(info: &TrackInfo, strings: &Strings) -> String {
    let mut parts = Vec::new();
    parts.extend(info.codec.clone());
    if let Some(rate) = info.sample_rate {
        let khz = format!("{}", f64::from(rate) / 1000.0);
        parts.push(match info.bits_per_sample {
            Some(bits) => format!("{bits}/{khz} kHz"),
            None => format!("{khz} kHz"),
        });
    }
    match info.channels {
        Some(1) => parts.push(strings.mono.to_owned()),
        Some(2) => parts.push(strings.stereo.to_owned()),
        Some(more) => parts.push(format!("{more} CH")),
        None => {}
    }
    parts.join("   ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use hq_core::Language;

    #[test]
    fn durations() {
        assert_eq!(duration(Duration::from_secs(5)), "0:05");
        assert_eq!(duration(Duration::from_secs(222)), "3:42");
        assert_eq!(duration(Duration::from_secs(33_262)), "9:14:22");
    }

    #[test]
    fn technical_line() {
        let info = TrackInfo {
            codec: Some("FLAC".into()),
            sample_rate: Some(96_000),
            bits_per_sample: Some(24),
            channels: Some(2),
            ..Default::default()
        };
        let strings = crate::strings::for_language(Language::English);
        assert_eq!(technical(&info, strings), "FLAC   24/96 kHz   STEREO");
        assert_eq!(technical(&TrackInfo::default(), strings), "");
    }
}
