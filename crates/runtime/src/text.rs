//! Text layout with the glyphs of a font, as GameMaker 1.4 measures it.
//!
//! In GameMaker 1.4, `#` starts a new line in drawn text, and `\#` gives a
//! `#`. A line feed also starts a new line.

use pocketale_gmdata::graphics::{Font, Glyph};

/// Splits text into lines.
pub fn lines(s: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'#') => {
                chars.next();
                if let Some(l) = out.last_mut() {
                    l.push('#');
                }
            }
            '#' | '\n' => out.push(String::new()),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(String::new());
            }
            c => {
                if let Some(l) = out.last_mut() {
                    l.push(c);
                }
            }
        }
    }
    out
}

pub fn glyph(font: &Font, c: char) -> Option<&Glyph> {
    let code = u16::try_from(c as u32).ok()?;
    font.glyphs.iter().find(|g| g.ch == code)
}

/// The width of one line: the sum of the shifts of its glyphs.
pub fn line_width(font: &Font, line: &str) -> f64 {
    line.chars()
        .map(|c| glyph(font, c).map_or(0, |g| g.shift) as f64)
        .sum()
}

/// The height of a line: the height of the tallest glyph.
pub fn line_height(font: &Font) -> f64 {
    font.glyphs.iter().map(|g| g.h).max().unwrap_or(1).max(1) as f64
}

pub fn string_width(font: &Font, s: &str) -> f64 {
    lines(s)
        .iter()
        .map(|l| line_width(font, l))
        .fold(0.0, f64::max)
}

pub fn string_height(font: &Font, s: &str) -> f64 {
    lines(s).len() as f64 * line_height(font)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn font() -> Font {
        let g = |ch: u8, w: u16, h: u16| Glyph {
            ch: ch as u16,
            x: 0,
            y: 0,
            w,
            h,
            shift: w as i16 + 1,
            offset: 0,
        };
        Font {
            name: "f".into(),
            page_item: None,
            scale: [1.0, 1.0],
            glyphs: vec![g(b'a', 5, 9), g(b'b', 7, 12), g(b'#', 6, 9)],
        }
    }

    #[test]
    fn hash_starts_a_line_and_backslash_hash_is_a_hash() {
        assert_eq!(lines("ab#b"), ["ab", "b"]);
        assert_eq!(lines("a\\#b"), ["a#b"]);
        assert_eq!(lines("a\r\nb\nc"), ["a", "b", "c"]);
    }

    #[test]
    fn width_is_the_widest_line_and_height_counts_lines() {
        let f = font();
        assert_eq!(line_width(&f, "ab"), 6.0 + 8.0);
        assert_eq!(string_width(&f, "a#ab"), 14.0);
        assert_eq!(string_height(&f, "a#ab"), 24.0);
        assert_eq!(line_width(&f, "z"), 0.0, "a missing glyph has no width");
    }
}
