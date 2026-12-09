//! Software rasteriser: turns recorded draw calls into monitor pixels.
//!
//! Pixel rules used here (documented guesses, see README "Accuracy"):
//! - coordinates are rounded to the nearest pixel first (like Pony IDE),
//! - filled shapes cover a pixel when its centre is inside the shape, so `drawRectF(x, y, w, h)`
//!   covers exactly w x h pixels,
//! - `drawRect(x, y, w, h)` outlines columns x and x+w and rows y and y+h, so it is one pixel
//!   wider and taller than `drawRectF` (same as LifeBoatAPI's Skia renderer),
//! - lines are Bresenham lines that leave out their final pixel,
//! - circles are polygons with 8 / 12 / 16 sides depending on radius (Pony IDE and
//!   filp/stormworks-screen-api both do this),
//! - colours blend "source over" using the alpha channel; `drawClear` replaces every pixel.

use super::font;
use super::map::{self, Terrain};
use super::{DrawCall, Rgba, Shape};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    /// RGBA8, row-major. Alpha is always 255 (the monitor itself is opaque).
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for p in pixels.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn get(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    fn blend(&mut self, x: i32, y: i32, c: [f64; 4]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let i = ((y as u32 * self.width + x as u32) * 4) as usize;
        let a = c[3];
        for k in 0..3 {
            let d = self.pixels[i + k] as f64;
            self.pixels[i + k] = (c[k] * a + d * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
        }
    }

    /// Write the canvas as a PNG, optionally scaled up with nearest-neighbour.
    pub fn write_png(&self, path: &std::path::Path, scale: u32) -> std::io::Result<()> {
        let scale = scale.max(1);
        let (w, h) = (self.width * scale, self.height * scale);
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let i = (((y / scale) * self.width + x / scale) * 4) as usize;
                data.extend_from_slice(&self.pixels[i..i + 4]);
            }
        }
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut enc = png::Encoder::new(file, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(std::io::Error::other)?;
        writer
            .write_image_data(&data)
            .map_err(std::io::Error::other)?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderOptions {
    /// Apply LifeBoatAPI's approximation of the game's monitor colour curve.
    pub color_correction: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            color_correction: true,
        }
    }
}

/// Colour curve used by LifeBoatAPI to mimic how monitors show `setColor` values:
/// `255 * ((c / 255) / 0.85) ^ (1 / 2.4)`, clamped. An approximation, not the game's shader.
pub fn correct_channel(c: f64) -> f64 {
    (255.0 * ((c / 255.0) / 0.85).powf(1.0 / 2.4)).clamp(0.0, 255.0)
}

fn round(v: f64) -> i32 {
    (v + 0.5).floor().clamp(-1e6, 1e6) as i32
}

#[derive(Default)]
pub struct Renderer {
    map_cache: Option<(MapKey, Vec<Terrain>)>,
}

#[derive(Clone, Copy, PartialEq)]
struct MapKey {
    x: f64,
    y: f64,
    zoom: f64,
    w: u32,
    h: u32,
}

impl Renderer {
    pub fn render(
        &mut self,
        calls: &[DrawCall],
        width: u32,
        height: u32,
        opts: RenderOptions,
    ) -> Canvas {
        let mut canvas = Canvas::new(width, height);
        for call in calls {
            self.draw(&mut canvas, call, opts);
        }
        canvas
    }

    fn draw(&mut self, cv: &mut Canvas, call: &DrawCall, opts: RenderOptions) {
        let c = to_float(call.color, opts);
        match &call.shape {
            Shape::Clear => {
                for y in 0..cv.height as i32 {
                    for x in 0..cv.width as i32 {
                        let i = ((y as u32 * cv.width + x as u32) * 4) as usize;
                        cv.pixels[i..i + 3].fill(0);
                        cv.blend(x, y, c);
                    }
                }
            }
            Shape::Line { x1, y1, x2, y2 } => {
                line(cv, round(*x1), round(*y1), round(*x2), round(*y2), c)
            }
            Shape::Rect { x, y, w, h, filled } => {
                let (mut x, mut y, mut w, mut h) = (round(*x), round(*y), round(*w), round(*h));
                if w < 0 {
                    x += w;
                    w = -w;
                }
                if h < 0 {
                    y += h;
                    h = -h;
                }
                if *filled {
                    for py in y.max(0)..(y + h).min(cv.height as i32) {
                        for px in x.max(0)..(x + w).min(cv.width as i32) {
                            cv.blend(px, py, c);
                        }
                    }
                } else {
                    let mut set = PixelSet::default();
                    let (cw, ch) = (cv.width as i32, cv.height as i32);
                    for px in x.max(-1)..=(x + w).min(cw) {
                        set.add(px, y);
                        set.add(px, y + h);
                    }
                    for py in y.max(-1)..=(y + h).min(ch) {
                        set.add(x, py);
                        set.add(x + w, py);
                    }
                    set.blend_into(cv, c);
                }
            }
            Shape::Circle { x, y, r, filled } => {
                let pts = circle_polygon(*x, *y, *r);
                if *filled {
                    fill_polygon(cv, &pts, c);
                } else {
                    outline_polygon(cv, &pts, c);
                }
            }
            Shape::Triangle {
                x1,
                y1,
                x2,
                y2,
                x3,
                y3,
                filled,
            } => {
                let pts = [
                    (round(*x1), round(*y1)),
                    (round(*x2), round(*y2)),
                    (round(*x3), round(*y3)),
                ];
                if *filled {
                    fill_polygon(cv, &pts, c);
                } else {
                    outline_polygon(cv, &pts, c);
                }
            }
            Shape::Text { x, y, text } => {
                font::for_each_pixel(text, round(*x), round(*y), |px, py| cv.blend(px, py, c));
            }
            Shape::TextBox {
                x,
                y,
                w,
                h,
                text,
                h_align,
                v_align,
            } => {
                let max_chars = if *w > 0.0 {
                    (*w / font::ADVANCE as f64).floor() as usize
                } else {
                    0
                };
                let lines = font::wrap(text, max_chars);
                if lines.is_empty() {
                    return;
                }
                let ha = h_align.clamp(-1.0, 1.0);
                let va = v_align.clamp(-1.0, 1.0);
                let block_h = (lines.len() as i32 * font::LINE_HEIGHT - 1) as f64;
                let top = *y + (*h - block_h) * (va + 1.0) / 2.0;
                for (i, l) in lines.iter().enumerate() {
                    let n = l.chars().count() as i32;
                    let line_w = (n * font::ADVANCE - 1).max(0) as f64;
                    let left = *x + (*w - line_w) * (ha + 1.0) / 2.0;
                    let ly = top + (i as i32 * font::LINE_HEIGHT) as f64;
                    font::for_each_pixel(l, round(left), round(ly), |px, py| cv.blend(px, py, c));
                }
            }
            Shape::Map { x, y, zoom, colors } => {
                let (w, h) = (cv.width, cv.height);
                let key = MapKey {
                    x: *x,
                    y: *y,
                    zoom: *zoom,
                    w,
                    h,
                };
                let terrain = match &self.map_cache {
                    Some((k, t)) if *k == key => t,
                    _ => {
                        let mut t = Vec::with_capacity((w * h) as usize);
                        for py in 0..h {
                            for px in 0..w {
                                let (wx, wy) = map::screen_to_map(
                                    *x,
                                    *y,
                                    *zoom,
                                    w as f64,
                                    h as f64,
                                    px as f64 + 0.5,
                                    py as f64 + 0.5,
                                );
                                t.push(map::terrain_at(wx, wy));
                            }
                        }
                        self.map_cache = Some((key, t));
                        &self.map_cache.as_ref().unwrap().1
                    }
                };
                let palette: Vec<(Terrain, [f64; 4])> = [
                    Terrain::Ocean,
                    Terrain::Shallows,
                    Terrain::Sand,
                    Terrain::Grass,
                    Terrain::Land,
                    Terrain::Gravel,
                    Terrain::Rock,
                    Terrain::Snow,
                ]
                .iter()
                .map(|t| (*t, to_float(t.color(colors), opts)))
                .collect();
                let terrain = terrain.clone();
                for (i, t) in terrain.iter().enumerate() {
                    let col = palette.iter().find(|(k, _)| k == t).unwrap().1;
                    cv.blend((i as u32 % w) as i32, (i as u32 / w) as i32, col);
                }
            }
        }
    }
}

/// Render a frame with a throwaway renderer (handy for tests and headless runs).
pub fn render(calls: &[DrawCall], width: u32, height: u32, opts: RenderOptions) -> Canvas {
    Renderer::default().render(calls, width, height, opts)
}

fn to_float(c: Rgba, opts: RenderOptions) -> [f64; 4] {
    let f = |v: f64| {
        if opts.color_correction {
            correct_channel(v)
        } else {
            v.clamp(0.0, 255.0)
        }
    };
    [f(c.r), f(c.g), f(c.b), (c.a / 255.0).clamp(0.0, 1.0)]
}

/// Collects pixels so overlapping parts of one outline are only blended once.
#[derive(Default)]
struct PixelSet(std::collections::BTreeSet<(i32, i32)>);

impl PixelSet {
    fn add(&mut self, x: i32, y: i32) {
        self.0.insert((x, y));
    }
    fn blend_into(&self, cv: &mut Canvas, c: [f64; 4]) {
        for &(x, y) in &self.0 {
            cv.blend(x, y, c);
        }
    }
}

fn bresenham(x1: i32, y1: i32, x2: i32, y2: i32, include_end: bool, mut f: impl FnMut(i32, i32)) {
    let (dx, dy) = ((x2 - x1).abs(), -(y2 - y1).abs());
    let (sx, sy) = (if x1 < x2 { 1 } else { -1 }, if y1 < y2 { 1 } else { -1 });
    let (mut x, mut y, mut err) = (x1, y1, dx + dy);
    // Callers clip first; this is only a backstop against runaway loops.
    let mut budget = 100_000;
    loop {
        if x == x2 && y == y2 {
            if include_end {
                f(x, y);
            }
            break;
        }
        f(x, y);
        budget -= 1;
        if budget == 0 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Liang-Barsky clip of a segment to a box slightly larger than the canvas, so very long
/// lines still rasterise quickly. Returns `None` if the segment misses the box.
fn clip(cv: &Canvas, a: (i32, i32), b: (i32, i32)) -> Option<((i32, i32), (i32, i32), bool)> {
    let (x0, y0, x1, y1) = (a.0 as f64, a.1 as f64, b.0 as f64, b.1 as f64);
    let (xmin, ymin, xmax, ymax) = (-2.0, -2.0, cv.width as f64 + 2.0, cv.height as f64 + 2.0);
    let (dx, dy) = (x1 - x0, y1 - y0);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, x0 - xmin),
        (dx, xmax - x0),
        (-dy, y0 - ymin),
        (dy, ymax - y0),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    if t0 > t1 {
        return None;
    }
    let pa = ((x0 + t0 * dx).round() as i32, (y0 + t0 * dy).round() as i32);
    let pb = ((x0 + t1 * dx).round() as i32, (y0 + t1 * dy).round() as i32);
    // If the real end point was clipped away, the "skip last pixel" rule no longer applies.
    Some((pa, pb, t1 < 1.0))
}

fn segment(cv: &Canvas, a: (i32, i32), b: (i32, i32), include_end: bool, set: &mut PixelSet) {
    if let Some((pa, pb, clipped_end)) = clip(cv, a, b) {
        if a == b && !include_end {
            return;
        }
        bresenham(
            pa.0,
            pa.1,
            pb.0,
            pb.1,
            include_end || clipped_end,
            |x, y| set.add(x, y),
        );
    }
}

fn line(cv: &mut Canvas, x1: i32, y1: i32, x2: i32, y2: i32, c: [f64; 4]) {
    let mut set = PixelSet::default();
    segment(cv, (x1, y1), (x2, y2), false, &mut set);
    set.blend_into(cv, c);
}

fn circle_polygon(x: f64, y: f64, r: f64) -> Vec<(i32, i32)> {
    let r = r.abs();
    let segments = if r >= 28.0 {
        16
    } else if r >= 20.0 {
        12
    } else {
        8
    };
    (0..segments)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / segments as f64;
            (round(x + r * a.cos()), round(y + r * a.sin()))
        })
        .collect()
}

fn outline_polygon(cv: &mut Canvas, pts: &[(i32, i32)], c: [f64; 4]) {
    let mut set = PixelSet::default();
    for i in 0..pts.len() {
        segment(cv, pts[i], pts[(i + 1) % pts.len()], true, &mut set);
    }
    set.blend_into(cv, c);
}

/// Even-odd scanline fill sampling pixel centres.
fn fill_polygon(cv: &mut Canvas, pts: &[(i32, i32)], c: [f64; 4]) {
    if pts.len() < 3 {
        return;
    }
    let min_y = pts.iter().map(|p| p.1).min().unwrap().max(0);
    let max_y = pts.iter().map(|p| p.1).max().unwrap().min(cv.height as i32);
    let mut xs = Vec::new();
    for py in min_y..max_y {
        let sy = py as f64 + 0.5;
        xs.clear();
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (ay, by) = (a.1 as f64, b.1 as f64);
            if (ay <= sy && by > sy) || (by <= sy && ay > sy) {
                let t = (sy - ay) / (by - ay);
                xs.push(a.0 as f64 + t * (b.0 - a.0) as f64);
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for pair in xs.as_chunks::<2>().0 {
            // pixel px is covered if px + 0.5 is in [left, right)
            let start = (pair[0] - 0.5).ceil() as i32;
            let end = (pair[1] - 0.5).ceil() as i32;
            for px in start.max(0)..end.min(cv.width as i32) {
                cv.blend(px, py, c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::MapColors;

    const RAW: RenderOptions = RenderOptions {
        color_correction: false,
    };

    fn call(shape: Shape) -> DrawCall {
        DrawCall {
            color: Rgba::WHITE,
            shape,
        }
    }

    fn lit(cv: &Canvas) -> Vec<(u32, u32)> {
        let mut v = Vec::new();
        for y in 0..cv.height {
            for x in 0..cv.width {
                if cv.get(x, y) != [0, 0, 0] {
                    v.push((x, y));
                }
            }
        }
        v
    }

    /// ASCII art of the canvas, handy for eyeballing failures.
    fn art(cv: &Canvas) -> String {
        let mut s = String::new();
        for y in 0..cv.height {
            for x in 0..cv.width {
                s.push(if cv.get(x, y) != [0, 0, 0] { '#' } else { '.' });
            }
            s.push('\n');
        }
        s
    }

    #[test]
    fn rect_filled_covers_exact_area() {
        let cv = render(
            &[call(Shape::Rect {
                x: 2.0,
                y: 3.0,
                w: 4.0,
                h: 2.0,
                filled: true,
            })],
            10,
            10,
            RAW,
        );
        let px = lit(&cv);
        assert_eq!(px.len(), 8);
        assert!(px.contains(&(2, 3)) && px.contains(&(5, 4)) && !px.contains(&(6, 4)));
    }

    #[test]
    fn rect_outline_is_one_larger() {
        let cv = render(
            &[call(Shape::Rect {
                x: 1.0,
                y: 1.0,
                w: 3.0,
                h: 2.0,
                filled: false,
            })],
            6,
            5,
            RAW,
        );
        assert_eq!(
            art(&cv),
            "......\n\
             .####.\n\
             .#..#.\n\
             .####.\n\
             ......\n"
        );
    }

    #[test]
    fn line_skips_last_pixel() {
        let cv = render(
            &[call(Shape::Line {
                x1: 0.0,
                y1: 0.0,
                x2: 3.0,
                y2: 0.0,
            })],
            5,
            1,
            RAW,
        );
        assert_eq!(art(&cv), "###..\n");
        let cv = render(
            &[call(Shape::Line {
                x1: 2.0,
                y1: 0.0,
                x2: 2.0,
                y2: 0.0,
            })],
            5,
            1,
            RAW,
        );
        assert_eq!(art(&cv), ".....\n");
    }

    #[test]
    fn triangle_filled() {
        let cv = render(
            &[call(Shape::Triangle {
                x1: 0.0,
                y1: 0.0,
                x2: 4.0,
                y2: 0.0,
                x3: 0.0,
                y3: 4.0,
                filled: true,
            })],
            5,
            5,
            RAW,
        );
        assert_eq!(
            art(&cv),
            "###..\n\
             ##...\n\
             #....\n\
             .....\n\
             .....\n"
        );
    }

    #[test]
    fn circle_is_symmetric_and_closed() {
        let cv = render(
            &[call(Shape::Circle {
                x: 10.0,
                y: 10.0,
                r: 6.0,
                filled: true,
            })],
            21,
            21,
            RAW,
        );
        let px = lit(&cv);
        assert!(px.contains(&(10, 10)));
        assert!(!px.contains(&(10, 17)) && !px.contains(&(0, 0)));
        let cv2 = render(
            &[call(Shape::Circle {
                x: 10.0,
                y: 10.0,
                r: 6.0,
                filled: false,
            })],
            21,
            21,
            RAW,
        );
        assert!(!lit(&cv2).contains(&(10, 10)));
        assert!(lit(&cv2).contains(&(16, 10)));
    }

    #[test]
    fn text_draws_glyphs() {
        let cv = render(
            &[call(Shape::Text {
                x: 0.0,
                y: 0.0,
                text: "I".into(),
            })],
            5,
            5,
            RAW,
        );
        assert_eq!(art(&cv), "###..\n.#...\n.#...\n.#...\n###..\n");
        // lower case renders as upper case
        let a = render(
            &[call(Shape::Text {
                x: 0.0,
                y: 0.0,
                text: "abc".into(),
            })],
            20,
            6,
            RAW,
        );
        let b = render(
            &[call(Shape::Text {
                x: 0.0,
                y: 0.0,
                text: "ABC".into(),
            })],
            20,
            6,
            RAW,
        );
        assert_eq!(a, b);
    }

    #[test]
    fn textbox_alignment() {
        // "I" is 3 lit columns wide inside a 4 px cell; line width is 4 px (1 char * 5 - 1).
        let right = render(
            &[call(Shape::TextBox {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 11.0,
                text: "I".into(),
                h_align: 1.0,
                v_align: 1.0,
            })],
            10,
            11,
            RAW,
        );
        let px = lit(&right);
        assert_eq!(px.iter().map(|p| p.0).min(), Some(6));
        assert_eq!(px.iter().map(|p| p.1).max(), Some(10));
        let centre = render(
            &[call(Shape::TextBox {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 11.0,
                text: "I".into(),
                h_align: 0.0,
                v_align: 0.0,
            })],
            10,
            11,
            RAW,
        );
        assert_eq!(lit(&centre).iter().map(|p| p.1).min(), Some(3));
    }

    #[test]
    fn alpha_blends_and_clear_replaces() {
        let half = Rgba::new(255.0, 0.0, 0.0, 127.5);
        let cv = render(
            &[DrawCall {
                color: half,
                shape: Shape::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                    filled: true,
                },
            }],
            1,
            1,
            RAW,
        );
        assert_eq!(cv.get(0, 0), [128, 0, 0]);
        let cv = render(
            &[
                call(Shape::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 2.0,
                    h: 2.0,
                    filled: true,
                }),
                DrawCall {
                    color: Rgba::new(0.0, 0.0, 255.0, 255.0),
                    shape: Shape::Clear,
                },
            ],
            2,
            2,
            RAW,
        );
        assert_eq!(cv.get(1, 1), [0, 0, 255]);
    }

    #[test]
    fn colour_correction_brightens() {
        assert_eq!(correct_channel(0.0), 0.0);
        assert_eq!(correct_channel(255.0), 255.0);
        assert!(correct_channel(100.0) > 150.0);
    }

    #[test]
    fn map_fills_screen_and_caches() {
        let mut r = Renderer::default();
        let calls = [call(Shape::Map {
            x: 0.0,
            y: 0.0,
            zoom: 20.0,
            colors: MapColors::default(),
        })];
        let a = r.render(&calls, 64, 32, RAW);
        let b = r.render(&calls, 64, 32, RAW);
        assert_eq!(a, b);
        assert_eq!(lit(&a).len(), 64 * 32);
    }

    #[test]
    fn long_lines_are_clipped_not_truncated() {
        let cv = render(
            &[call(Shape::Line {
                x1: -1e9,
                y1: 2.0,
                x2: 1e9,
                y2: 2.0,
            })],
            8,
            4,
            RAW,
        );
        assert_eq!(lit(&cv).len(), 8);
    }

    #[test]
    fn offscreen_and_huge_coordinates_are_safe() {
        render(
            &[
                call(Shape::Line {
                    x1: -1e12,
                    y1: 0.0,
                    x2: 1e12,
                    y2: 5.0,
                }),
                call(Shape::Rect {
                    x: -1e9,
                    y: -1e9,
                    w: 2e9,
                    h: 2e9,
                    filled: true,
                }),
                call(Shape::Circle {
                    x: 5.0,
                    y: 5.0,
                    r: 1e9,
                    filled: true,
                }),
                call(Shape::Text {
                    x: 1e10,
                    y: -1e10,
                    text: "HI".into(),
                }),
            ],
            32,
            32,
            RAW,
        );
    }
}
