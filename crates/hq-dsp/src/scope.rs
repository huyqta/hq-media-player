//! Picks the stretch of signal an oscilloscope shows.

/// The first sample of a `length` long stretch of `samples` that begins where
/// the signal crosses zero upwards, so a steady tone stands still. Takes the
/// latest such stretch, and the newest samples when there is no crossing.
#[must_use]
pub fn trigger(samples: &[f32], length: usize) -> usize {
    let latest = samples.len().saturating_sub(length);
    (1..=latest)
        .rev()
        .find(|&index| samples[index - 1] < 0.0 && samples[index] >= 0.0)
        .unwrap_or(latest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_the_latest_rising_crossing_that_fits() {
        let samples = [-1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0];
        assert_eq!(trigger(&samples, 4), 4);
        assert_eq!(trigger(&samples, 1), 7);
        assert_eq!(trigger(&[0.5; 8], 4), 4);
        assert_eq!(trigger(&[0.5; 2], 4), 0);
    }
}
