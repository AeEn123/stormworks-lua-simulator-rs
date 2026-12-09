//! `map.*` coordinate transforms and the stand-in terrain used by `screen.drawMap`.
//!
//! Transforms: `zoom` is the width of the visible area in kilometres (Japanese Stormworks wiki,
//! translation of the in-game help), clamped to the documented 0.1 - 50 range. World Y points
//! north (up) while screen Y points down, so Y is flipped. This matches Pony IDE's
//! implementation. LifeBoatAPI does not flip Y; I could not confirm which is right in-game.
//!
//! Terrain: the real game map is not available, so `drawMap` shows procedurally generated
//! islands instead. Only the colour categories and the zoom/centre maths are meant to match.

use super::MapColors;
use super::Rgba;

pub const ZOOM_MIN: f64 = 0.1;
pub const ZOOM_MAX: f64 = 50.0;

fn metres_per_pixel(zoom: f64, screen_w: f64) -> f64 {
    zoom.clamp(ZOOM_MIN, ZOOM_MAX) * 1000.0 / screen_w
}

pub fn screen_to_map(
    map_x: f64,
    map_y: f64,
    zoom: f64,
    screen_w: f64,
    screen_h: f64,
    px: f64,
    py: f64,
) -> (f64, f64) {
    let m = metres_per_pixel(zoom, screen_w);
    (
        map_x + (px - screen_w / 2.0) * m,
        map_y - (py - screen_h / 2.0) * m,
    )
}

pub fn map_to_screen(
    map_x: f64,
    map_y: f64,
    zoom: f64,
    screen_w: f64,
    screen_h: f64,
    wx: f64,
    wy: f64,
) -> (f64, f64) {
    let m = metres_per_pixel(zoom, screen_w);
    (
        screen_w / 2.0 + (wx - map_x) / m,
        screen_h / 2.0 - (wy - map_y) / m,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Ocean,
    Shallows,
    Sand,
    Grass,
    Land,
    Gravel,
    Rock,
    Snow,
}

impl Terrain {
    pub fn color(self, c: &MapColors) -> Rgba {
        match self {
            Terrain::Ocean => c.ocean,
            Terrain::Shallows => c.shallows,
            Terrain::Sand => c.sand,
            Terrain::Grass => c.grass,
            Terrain::Land => c.land,
            Terrain::Gravel => c.gravel,
            Terrain::Rock => c.rock,
            Terrain::Snow => c.snow,
        }
    }
}

fn hash(x: i64, y: i64, seed: u64) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ seed;
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn value_noise(x: f64, y: f64, seed: u64) -> f64 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (ix, iy) = (x0 as i64, y0 as i64);
    let a = hash(ix, iy, seed);
    let b = hash(ix + 1, iy, seed);
    let c = hash(ix, iy + 1, seed);
    let d = hash(ix + 1, iy + 1, seed);
    let top = a + (b - a) * sx;
    let bottom = c + (d - c) * sx;
    top + (bottom - top) * sy
}

fn fbm(x: f64, y: f64, seed: u64, octaves: u32) -> f64 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..octaves {
        sum += value_noise(x * freq, y * freq, seed.wrapping_add(o as u64 * 1013)) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

/// Terrain category at a world position (metres).
pub fn terrain_at(wx: f64, wy: f64) -> Terrain {
    // Islands roughly 2-15 km across.
    let h = fbm(wx / 9000.0 + 3.7, wy / 9000.0 - 1.3, 7, 6) * 2.0 - 1.0 + 0.08;
    if h < -0.12 {
        return Terrain::Ocean;
    }
    if h < 0.0 {
        return Terrain::Shallows;
    }
    if h < 0.03 {
        return Terrain::Sand;
    }
    let detail = fbm(wx / 700.0, wy / 700.0, 99, 3);
    if h > 0.42 {
        return Terrain::Snow;
    }
    if h > 0.3 {
        return if detail > 0.55 {
            Terrain::Gravel
        } else {
            Terrain::Rock
        };
    }
    if detail > 0.62 {
        Terrain::Land
    } else {
        Terrain::Grass
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let (wx, wy) = screen_to_map(1000.0, -500.0, 2.0, 96.0, 64.0, 10.0, 50.0);
        let (px, py) = map_to_screen(1000.0, -500.0, 2.0, 96.0, 64.0, wx, wy);
        assert!((px - 10.0).abs() < 1e-9 && (py - 50.0).abs() < 1e-9);
    }

    #[test]
    fn centre_and_scale() {
        // Centre pixel maps to the map centre.
        assert_eq!(
            screen_to_map(100.0, 200.0, 1.0, 64.0, 32.0, 32.0, 16.0),
            (100.0, 200.0)
        );
        // zoom 1 on a 64 px wide screen: the full width is 1000 m.
        assert_eq!(
            screen_to_map(0.0, 0.0, 1.0, 64.0, 32.0, 64.0, 16.0),
            (500.0, 0.0)
        );
        // North is up.
        let (_, py) = map_to_screen(0.0, 0.0, 1.0, 64.0, 64.0, 0.0, 100.0);
        assert!(py < 32.0);
        // Zoom is clamped.
        assert_eq!(
            screen_to_map(0.0, 0.0, 500.0, 64.0, 32.0, 64.0, 16.0),
            (25000.0, 0.0)
        );
    }

    #[test]
    fn terrain_has_land_and_sea() {
        let mut land = 0;
        let mut sea = 0;
        for i in 0..100 {
            for j in 0..100 {
                match terrain_at(i as f64 * 500.0, j as f64 * 500.0) {
                    Terrain::Ocean | Terrain::Shallows => sea += 1,
                    _ => land += 1,
                }
            }
        }
        assert!(land > 500 && sea > 500, "land {land} sea {sea}");
    }
}
