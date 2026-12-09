//! 4x5 pixel monitor font.
//!
//! The in-game Lua help says "Each character is 4 pixels wide and 5 pixels tall". Simulators
//! such as LifeBoatAPI and Pony IDE advance 5 pixels per character, use 6 pixel line spacing
//! and draw everything in upper case, and this font follows the same metrics.
//!
//! The glyph shapes were drawn from scratch for this project. They are NOT extracted from the
//! game, so individual glyphs may differ from what Stormworks draws. (LifeBoatAPI's
//! pixelfont.ttf could not be reused: it is under the FontStruct Non-Commercial licence.)

pub const GLYPH_W: i32 = 4;
pub const GLYPH_H: i32 = 5;
pub const ADVANCE: i32 = 5;
pub const LINE_HEIGHT: i32 = 6;

/// Glyphs for printable ASCII (0x20..=0x7E). Lower case letters reuse the upper case shapes.
const GLYPHS: [[&str; 5]; 95] = [
    ["....", "....", "....", "....", "...."], // ' '
    [".#..", ".#..", ".#..", "....", ".#.."], // !
    ["#.#.", "#.#.", "....", "....", "...."], // "
    [".#.#", "####", ".#.#", "####", ".#.#"], // #
    [".###", "#.#.", ".##.", "..##", "###."], // $
    ["#..#", "...#", "..#.", ".#..", "#..#"], // %
    [".#..", "#.#.", ".#..", "#.#.", ".#.#"], // &
    [".#..", ".#..", "....", "....", "...."], // '
    ["..#.", ".#..", ".#..", ".#..", "..#."], // (
    [".#..", "..#.", "..#.", "..#.", ".#.."], // )
    ["....", "#.#.", ".#..", "#.#.", "...."], // *
    ["....", ".#..", "###.", ".#..", "...."], // +
    ["....", "....", "....", ".#..", "#..."], // ,
    ["....", "....", "###.", "....", "...."], // -
    ["....", "....", "....", "....", ".#.."], // .
    ["...#", "..#.", ".##.", ".#..", "#..."], // /
    [".##.", "#.##", "##.#", "#..#", ".##."], // 0
    [".#..", "##..", ".#..", ".#..", "###."], // 1
    ["###.", "...#", ".##.", "#...", "####"], // 2
    ["###.", "...#", ".##.", "...#", "###."], // 3
    ["#..#", "#..#", "####", "...#", "...#"], // 4
    ["####", "#...", "###.", "...#", "###."], // 5
    [".##.", "#...", "###.", "#..#", ".##."], // 6
    ["####", "...#", "..#.", ".#..", ".#.."], // 7
    [".##.", "#..#", ".##.", "#..#", ".##."], // 8
    [".##.", "#..#", ".###", "...#", ".##."], // 9
    ["....", ".#..", "....", ".#..", "...."], // :
    ["....", ".#..", "....", ".#..", "#..."], // ;
    ["..#.", ".#..", "#...", ".#..", "..#."], // <
    ["....", "###.", "....", "###.", "...."], // =
    ["#...", ".#..", "..#.", ".#..", "#..."], // >
    ["###.", "...#", ".##.", "....", ".#.."], // ?
    [".##.", "#..#", "#.##", "#...", ".###"], // @
    [".##.", "#..#", "####", "#..#", "#..#"], // A
    ["###.", "#..#", "###.", "#..#", "###."], // B
    [".###", "#...", "#...", "#...", ".###"], // C
    ["###.", "#..#", "#..#", "#..#", "###."], // D
    ["####", "#...", "###.", "#...", "####"], // E
    ["####", "#...", "###.", "#...", "#..."], // F
    [".###", "#...", "#.##", "#..#", ".###"], // G
    ["#..#", "#..#", "####", "#..#", "#..#"], // H
    ["###.", ".#..", ".#..", ".#..", "###."], // I
    ["..##", "...#", "...#", "#..#", ".##."], // J
    ["#..#", "#.#.", "##..", "#.#.", "#..#"], // K
    ["#...", "#...", "#...", "#...", "####"], // L
    ["#..#", "####", "#..#", "#..#", "#..#"], // M
    ["#..#", "##.#", "#.##", "#..#", "#..#"], // N
    [".##.", "#..#", "#..#", "#..#", ".##."], // O
    ["###.", "#..#", "###.", "#...", "#..."], // P
    [".##.", "#..#", "#..#", "#.#.", ".#.#"], // Q
    ["###.", "#..#", "###.", "#.#.", "#..#"], // R
    [".###", "#...", ".##.", "...#", "###."], // S
    ["###.", ".#..", ".#..", ".#..", ".#.."], // T
    ["#..#", "#..#", "#..#", "#..#", ".##."], // U
    ["#.#.", "#.#.", "#.#.", "#.#.", ".#.."], // V
    ["#..#", "#..#", "#..#", "####", "#..#"], // W
    ["#..#", "#..#", ".##.", "#..#", "#..#"], // X
    ["#.#.", "#.#.", ".#..", ".#..", ".#.."], // Y
    ["####", "...#", ".##.", "#...", "####"], // Z
    [".##.", ".#..", ".#..", ".#..", ".##."], // [
    ["#...", ".#..", ".##.", "..#.", "...#"], // \
    [".##.", "..#.", "..#.", "..#.", ".##."], // ]
    [".#..", "#.#.", "....", "....", "...."], // ^
    ["....", "....", "....", "....", "####"], // _
    ["#...", ".#..", "....", "....", "...."], // `
    // a-z are mapped to A-Z before lookup, these slots are never used
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["....", "....", "....", "....", "...."],
    ["..##", ".#..", "##..", ".#..", "..##"], // {
    [".#..", ".#..", ".#..", ".#..", ".#.."], // |
    ["##..", "..#.", "..##", "..#.", "##.."], // }
    ["....", ".#.#", "#.#.", "....", "...."], // ~
];

/// Returns the 5 rows of a glyph as 4-bit masks (bit 3 = leftmost pixel), or `None` for
/// characters the font has no glyph for (they still take up one character cell).
pub fn glyph(c: char) -> Option<[u8; 5]> {
    let c = c.to_ascii_uppercase();
    if !(' '..='~').contains(&c) {
        return None;
    }
    let rows = &GLYPHS[c as usize - 0x20];
    let mut out = [0u8; 5];
    for (y, row) in rows.iter().enumerate() {
        for (x, b) in row.bytes().enumerate() {
            if b == b'#' {
                out[y] |= 8 >> x;
            }
        }
    }
    Some(out)
}

/// Visit every lit pixel of `text` drawn with its top-left at (x, y). `\n` starts a new line.
pub fn for_each_pixel(text: &str, x: i32, y: i32, mut f: impl FnMut(i32, i32)) {
    let (mut cx, mut cy) = (x, y);
    for c in text.chars() {
        if c == '\n' {
            cx = x;
            cy += LINE_HEIGHT;
            continue;
        }
        if let Some(rows) = glyph(c) {
            for (gy, row) in rows.iter().enumerate() {
                for gx in 0..GLYPH_W {
                    if row & (8 >> gx) != 0 {
                        f(cx + gx, cy + gy as i32);
                    }
                }
            }
        }
        cx += ADVANCE;
    }
}

/// Split text for `screen.drawTextBox`: explicit newlines always break, otherwise lines are
/// wrapped at spaces when possible and hard-broken when a word is too long.
/// `max_chars` is `floor(width / 5)` (same rule LifeBoatAPI and Pony IDE use).
pub fn wrap(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    if max_chars == 0 {
        return lines;
    }
    for para in text.split('\n') {
        let chars: Vec<char> = para.chars().collect();
        let mut start = 0;
        if chars.is_empty() {
            lines.push(String::new());
            continue;
        }
        while start < chars.len() {
            let remaining = chars.len() - start;
            if remaining <= max_chars {
                lines.push(chars[start..].iter().collect());
                break;
            }
            let window = &chars[start..start + max_chars + 1];
            // Break after the last space that keeps the line within max_chars.
            let brk = window.iter().rposition(|&c| c == ' ');
            match brk {
                Some(p) if p > 0 => {
                    lines.push(chars[start..start + p].iter().collect());
                    start += p + 1;
                }
                Some(_) => {
                    // Leading space: drop it.
                    start += 1;
                }
                None => {
                    lines.push(chars[start..start + max_chars].iter().collect());
                    start += max_chars;
                }
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_printable_has_a_glyph() {
        for c in ' '..='~' {
            let g = glyph(c).unwrap();
            if c.is_ascii_graphic() {
                assert!(g.iter().any(|r| *r != 0), "glyph for {c:?} is blank");
            }
        }
        assert_eq!(glyph('a'), glyph('A'));
        assert_eq!(glyph('é'), None);
    }

    #[test]
    fn wrapping() {
        assert_eq!(wrap("HELLO WORLD", 5), vec!["HELLO", "WORLD"]);
        assert_eq!(wrap("HELLO WORLD", 11), vec!["HELLO WORLD"]);
        assert_eq!(wrap("ABCDEFGHIJ", 4), vec!["ABCD", "EFGH", "IJ"]);
        assert_eq!(wrap("A\nB", 10), vec!["A", "B"]);
        assert_eq!(wrap("AB CD EF", 5), vec!["AB CD", "EF"]);
        assert!(wrap("X", 0).is_empty());
    }
}
