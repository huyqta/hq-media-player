//! Fixed size sliding window statistics without allocation after creation.

/// Minimum of the last `length` values, using a monotonic queue held in a ring.
#[derive(Debug, Clone)]
pub(super) struct SlidingMinimum {
    /// `(index, value)` with values increasing from head to tail.
    ring: Box<[(u64, f64)]>,
    head: usize,
    count: usize,
    next_index: u64,
}

impl SlidingMinimum {
    pub(super) fn new(length: usize) -> Self {
        Self {
            ring: vec![(0, 0.0); length].into_boxed_slice(),
            head: 0,
            count: 0,
            next_index: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        self.head = 0;
        self.count = 0;
        self.next_index = 0;
    }

    pub(super) fn push(&mut self, value: f64) -> f64 {
        let length = self.ring.len();
        // Drop the front entry once it leaves the window.
        if self.count > 0 && self.ring[self.head].0 + length as u64 <= self.next_index {
            self.head = (self.head + 1) % length;
            self.count -= 1;
        }
        // Entries that are not smaller than the new value can never be minimum.
        while self.count > 0 && self.ring[(self.head + self.count - 1) % length].1 >= value {
            self.count -= 1;
        }
        self.ring[(self.head + self.count) % length] = (self.next_index, value);
        self.count += 1;
        self.next_index += 1;
        self.ring[self.head].1
    }
}

/// Mean of the last `length` values; starts as if filled with ones.
#[derive(Debug, Clone)]
pub(super) struct MovingAverage {
    ring: Box<[f64]>,
    position: usize,
    sum: f64,
}

impl MovingAverage {
    pub(super) fn new(length: usize) -> Self {
        Self {
            ring: vec![1.0; length].into_boxed_slice(),
            position: 0,
            sum: length as f64,
        }
    }

    pub(super) fn reset(&mut self) {
        self.ring.fill(1.0);
        self.position = 0;
        self.sum = self.ring.len() as f64;
    }

    pub(super) fn push(&mut self, value: f64) -> f64 {
        self.sum += value - self.ring[self.position];
        self.ring[self.position] = value;
        self.position += 1;
        if self.position == self.ring.len() {
            self.position = 0;
            // Recompute once per lap so rounding errors cannot accumulate.
            self.sum = self.ring.iter().sum();
        }
        self.sum / self.ring.len() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimum_matches_a_naive_search() {
        let values: Vec<f64> = (0..500u32).map(|i| f64::from((i * 7919) % 101)).collect();
        let mut window = SlidingMinimum::new(16);
        for (index, &value) in values.iter().enumerate() {
            let start = index.saturating_sub(15);
            let expected = values[start..=index]
                .iter()
                .fold(f64::MAX, |m, &v| m.min(v));
            assert_eq!(window.push(value), expected, "at {index}");
        }
    }
}
