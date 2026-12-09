//! Screen model: recorded draw calls, monitor sizes and the software rasteriser.

pub mod font;
pub mod map;
pub mod raster;

/// RGBA colour as passed to `screen.setColor` (0-255 each, after wrapping).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Rgba {
    pub const WHITE: Rgba = Rgba::new(255.0, 255.0, 255.0, 255.0);

    pub const fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }
}

/// Map colours set with `screen.setMapColor*`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapColors {
    pub ocean: Rgba,
    pub shallows: Rgba,
    pub land: Rgba,
    pub grass: Rgba,
    pub sand: Rgba,
    pub snow: Rgba,
    pub rock: Rgba,
    pub gravel: Rgba,
}

impl Default for MapColors {
    /// Ocean to snow are the defaults used by Pony IDE (lua.flaffipony.rocks).
    /// Rock and gravel are made up: I could not find the game's defaults for them.
    fn default() -> Self {
        Self {
            ocean: Rgba::new(16.0, 40.0, 44.0, 255.0),
            shallows: Rgba::new(33.0, 74.0, 83.0, 255.0),
            land: Rgba::new(83.0, 83.0, 79.0, 255.0),
            grass: Rgba::new(65.0, 74.0, 47.0, 255.0),
            sand: Rgba::new(91.0, 83.0, 56.0, 255.0),
            snow: Rgba::new(102.0, 102.0, 102.0, 255.0),
            rock: Rgba::new(62.0, 60.0, 56.0, 255.0),
            gravel: Rgba::new(74.0, 71.0, 64.0, 255.0),
        }
    }
}

/// One recorded drawing operation. Every call carries the colour that was active when it was made.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Clear,
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        filled: bool,
    },
    Circle {
        x: f64,
        y: f64,
        r: f64,
        filled: bool,
    },
    Triangle {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        x3: f64,
        y3: f64,
        filled: bool,
    },
    Text {
        x: f64,
        y: f64,
        text: String,
    },
    TextBox {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        text: String,
        h_align: f64,
        v_align: f64,
    },
    Map {
        x: f64,
        y: f64,
        zoom: f64,
        colors: MapColors,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct DrawCall {
    pub color: Rgba,
    pub shape: Shape,
}

/// A monitor size in blocks. Every block is 32x32 pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MonitorSize {
    pub blocks_w: u32,
    pub blocks_h: u32,
}

pub const PIXELS_PER_BLOCK: u32 = 32;

/// The vanilla monitor sizes (block footprint).
pub const MONITOR_SIZES: [MonitorSize; 7] = [
    MonitorSize::new(1, 1),
    MonitorSize::new(2, 1),
    MonitorSize::new(2, 2),
    MonitorSize::new(3, 2),
    MonitorSize::new(3, 3),
    MonitorSize::new(5, 3),
    MonitorSize::new(9, 5),
];

impl MonitorSize {
    pub const fn new(blocks_w: u32, blocks_h: u32) -> Self {
        Self { blocks_w, blocks_h }
    }

    pub fn width(&self) -> u32 {
        self.blocks_w * PIXELS_PER_BLOCK
    }

    pub fn height(&self) -> u32 {
        self.blocks_h * PIXELS_PER_BLOCK
    }

    /// Parse "3x2" (blocks) or "96x64" (pixels, must be a multiple of 32).
    pub fn parse(s: &str) -> Option<Self> {
        let (a, b) = s
            .trim()
            .to_ascii_lowercase()
            .split_once('x')
            .map(|(a, b)| (a.to_owned(), b.to_owned()))?;
        let (w, h): (u32, u32) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        if w == 0 || h == 0 {
            return None;
        }
        if w >= PIXELS_PER_BLOCK
            && h >= PIXELS_PER_BLOCK
            && w % PIXELS_PER_BLOCK == 0
            && h % PIXELS_PER_BLOCK == 0
        {
            return Some(Self::new(w / PIXELS_PER_BLOCK, h / PIXELS_PER_BLOCK));
        }
        if w <= 16 && h <= 16 {
            return Some(Self::new(w, h));
        }
        None
    }
}

impl Default for MonitorSize {
    fn default() -> Self {
        MonitorSize::new(2, 2)
    }
}

impl std::fmt::Display for MonitorSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}x{} ({}x{} px)",
            self.blocks_w,
            self.blocks_h,
            self.width(),
            self.height()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_sizes() {
        assert_eq!(MonitorSize::new(1, 1).width(), 32);
        assert_eq!(MonitorSize::new(9, 5).width(), 288);
        assert_eq!(MonitorSize::new(9, 5).height(), 160);
        assert_eq!(MonitorSize::parse("3x2"), Some(MonitorSize::new(3, 2)));
        assert_eq!(MonitorSize::parse("96x64"), Some(MonitorSize::new(3, 2)));
        assert_eq!(MonitorSize::parse("0x2"), None);
        assert_eq!(MonitorSize::parse("100x64"), None);
    }
}
