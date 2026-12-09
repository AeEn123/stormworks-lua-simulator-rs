//! Monitor touchscreen composite, as documented in the in-game Lua help ("TOUCHSCREEN DATA"):
//!
//! | number channel | value             | on/off channel | value           |
//! |----------------|-------------------|----------------|-----------------|
//! | 1              | monitorResolutionX| 1              | isInput1Pressed |
//! | 2              | monitorResolutionY| 2              | isInput2Pressed |
//! | 3, 4           | input1X, input1Y  |                |                 |
//! | 5, 6           | input2X, input2Y  |                |                 |
//!
//! In the game the monitor's composite output has to be wired into the microcontroller's
//! composite input; the simulator does that wiring for you when touch is enabled.

use super::Composite;

/// Number channels (1-based) that the monitor writes.
pub const TOUCH_NUMBER_CHANNELS: [usize; 6] = [1, 2, 3, 4, 5, 6];
/// On/off channels (1-based) that the monitor writes.
pub const TOUCH_BOOL_CHANNELS: [usize; 2] = [1, 2];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchPoint {
    pub pressed: bool,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Touch {
    pub inputs: [TouchPoint; 2],
}

impl Touch {
    /// Overwrite the monitor's channels in `c` with this touch state.
    pub fn apply(&self, c: &mut Composite, width: u32, height: u32) {
        c.numbers[0] = width as f64;
        c.numbers[1] = height as f64;
        c.numbers[2] = self.inputs[0].x;
        c.numbers[3] = self.inputs[0].y;
        c.numbers[4] = self.inputs[1].x;
        c.numbers[5] = self.inputs[1].y;
        c.bools[0] = self.inputs[0].pressed;
        c.bools[1] = self.inputs[1].pressed;
    }

    /// Update one touch input. The position only changes when a press starts: the Japanese wiki
    /// notes that a touch stays where it began and cannot slide while held.
    pub fn update(&mut self, which: usize, down: bool, pos: Option<(f64, f64)>) {
        let t = &mut self.inputs[which];
        if down && !t.pressed {
            match pos {
                Some((x, y)) => {
                    t.x = x;
                    t.y = y;
                    t.pressed = true;
                }
                None => return,
            }
        } else if !down {
            t.pressed = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_matches_in_game_help() {
        let mut c = Composite::default();
        let mut t = Touch::default();
        t.update(0, true, Some((10.0, 20.0)));
        t.update(1, true, Some((3.0, 4.0)));
        t.apply(&mut c, 96, 64);
        assert_eq!(&c.numbers[..6], &[96.0, 64.0, 10.0, 20.0, 3.0, 4.0]);
        assert!(c.bools[0] && c.bools[1] && !c.bools[2]);
    }

    #[test]
    fn position_latches_while_held() {
        let mut t = Touch::default();
        t.update(0, true, Some((5.0, 5.0)));
        t.update(0, true, Some((9.0, 9.0)));
        assert_eq!((t.inputs[0].x, t.inputs[0].y), (5.0, 5.0));
        t.update(0, false, None);
        assert!(!t.inputs[0].pressed);
        // Position is kept after release.
        assert_eq!(t.inputs[0].x, 5.0);
        // A press outside the monitor does nothing.
        t.update(0, true, None);
        assert!(!t.inputs[0].pressed);
    }
}
