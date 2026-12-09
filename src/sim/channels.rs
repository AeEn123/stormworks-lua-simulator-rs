//! Composite channels (32 numbers + 32 on/off values).
//!
//! Stormworks numbers composite channels 1 to 32 (in-game Lua help: "Index ranges from 1 - 32").
//! Anything outside that range is ignored on write and reads back as 0 / false so a bad
//! index can never crash the simulator.

pub const CHANNEL_COUNT: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Composite {
    pub numbers: [f64; CHANNEL_COUNT],
    pub bools: [bool; CHANNEL_COUNT],
}

impl Default for Composite {
    fn default() -> Self {
        Self {
            numbers: [0.0; CHANNEL_COUNT],
            bools: [false; CHANNEL_COUNT],
        }
    }
}

/// Convert a 1-based channel number from Lua into a 0-based array slot.
/// Fractions are truncated towards zero (so 1.9 is channel 1). Returns `None` when out of range.
pub fn slot(index: f64) -> Option<usize> {
    if !index.is_finite() {
        return None;
    }
    let i = index.trunc();
    if (1.0..=CHANNEL_COUNT as f64).contains(&i) {
        Some(i as usize - 1)
    } else {
        None
    }
}

impl Composite {
    pub fn get_number(&self, index: f64) -> f64 {
        slot(index).map(|s| self.numbers[s]).unwrap_or(0.0)
    }

    pub fn get_bool(&self, index: f64) -> bool {
        slot(index).map(|s| self.bools[s]).unwrap_or(false)
    }

    /// Returns false (and does nothing) if the channel is out of range.
    pub fn set_number(&mut self, index: f64, value: f64) -> bool {
        match slot(index) {
            Some(s) => {
                self.numbers[s] = value;
                true
            }
            None => false,
        }
    }

    pub fn set_bool(&mut self, index: f64, value: bool) -> bool {
        match slot(index) {
            Some(s) => {
                self.bools[s] = value;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_are_one_based() {
        let mut c = Composite::default();
        assert!(c.set_number(1.0, 5.0));
        assert_eq!(c.numbers[0], 5.0);
        assert!(c.set_number(32.0, 7.0));
        assert_eq!(c.numbers[31], 7.0);
        assert_eq!(c.get_number(32.0), 7.0);
    }

    #[test]
    fn out_of_range_is_ignored() {
        let mut c = Composite::default();
        for bad in [
            0.0,
            -1.0,
            33.0,
            1e9,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.5,
        ] {
            assert!(!c.set_number(bad, 1.0), "{bad}");
            assert!(!c.set_bool(bad, true), "{bad}");
            assert_eq!(c.get_number(bad), 0.0);
            assert!(!c.get_bool(bad));
        }
        assert_eq!(c, Composite::default());
    }

    #[test]
    fn fractional_index_truncates() {
        let mut c = Composite::default();
        c.set_bool(2.9, true);
        assert!(c.bools[1]);
        assert!(c.get_bool(2.0));
    }
}
