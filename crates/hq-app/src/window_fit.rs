//! Resizes the window when panels are shown or hidden.

/// Height given to the playlist when it is shown again and nothing better is
/// known.
const DEFAULT_PLAYLIST_HEIGHT: f32 = 300.0;
/// Differences below this many points are not worth a resize.
const TOLERANCE: f32 = 1.0;

/// Remembers the layout of the previous frame.
#[derive(Debug, Default)]
pub struct WindowFit {
    /// Height of everything above the playlist.
    fixed: Option<f32>,
    playlist_shown: bool,
    playlist_height: Option<f32>,
}

impl WindowFit {
    /// Takes this frame's layout and returns the window height to ask for, if it
    /// has to change.
    pub fn update(&mut self, fixed: f32, playlist_shown: bool, window: f32) -> Option<f32> {
        let previous = self.fixed.replace(fixed);
        let was_shown = std::mem::replace(&mut self.playlist_shown, playlist_shown);
        let Some(previous) = previous else {
            // The first frame only records; a hidden playlist is fitted below.
            return (!playlist_shown && (window - fixed).abs() > TOLERANCE).then_some(fixed);
        };
        let wanted = match (was_shown, playlist_shown) {
            (true, true) => window + (fixed - previous),
            (true, false) => {
                self.playlist_height = Some(window - previous);
                fixed
            }
            (false, true) => fixed + self.playlist_height.unwrap_or(DEFAULT_PLAYLIST_HEIGHT),
            (false, false) => fixed,
        };
        let changed = (wanted - window).abs() > TOLERANCE;
        // A maximized or tiled window may refuse; only ask again after a change.
        let layout_changed = was_shown != playlist_shown || (fixed - previous).abs() > TOLERANCE;
        (changed && layout_changed).then_some(wanted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_panels_and_restores_the_playlist_height() {
        let mut fit = WindowFit::default();
        assert_eq!(fit.update(200.0, true, 520.0), None);
        assert_eq!(fit.update(200.0, true, 700.0), None, "user resize is kept");
        assert_eq!(fit.update(370.0, true, 700.0), Some(870.0));
        assert_eq!(fit.update(370.0, false, 870.0), Some(370.0));
        assert_eq!(fit.update(370.0, false, 370.0), None);
        assert_eq!(fit.update(370.0, true, 370.0), Some(870.0));
    }

    #[test]
    fn starts_collapsed_when_the_playlist_is_hidden() {
        let mut fit = WindowFit::default();
        assert_eq!(fit.update(200.0, false, 520.0), Some(200.0));
        assert_eq!(fit.update(200.0, true, 200.0), Some(500.0));
    }
}
