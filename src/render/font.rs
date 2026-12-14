//! Text for the screens, drawn from a baked glyph table.
//!
//! The designs use Liberation Sans and DejaVu Sans Mono at fixed pixel sizes
//! with no anti-aliasing. `tools/bake_fonts.py` rasterises those fonts once
//! and writes `fonts.bin`; this module reads it. There is no font library at
//! run time, and the pixels are the same ones Pillow draws, so a screen can be
//! compared with its design PNG.

use std::collections::HashMap;
use std::sync::OnceLock;

static FONT_DATA: &[u8] = include_bytes!("fonts.bin");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Sans = 0,
    SansBold = 1,
    Mono = 2,
    MonoBold = 3,
}

/// A family at one pixel size. Only the sizes baked into `fonts.bin` exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font(pub Family, pub u8);

impl Font {
    pub const fn sans(size: u8) -> Self {
        Font(Family::Sans, size)
    }
    pub const fn sans_bold(size: u8) -> Self {
        Font(Family::SansBold, size)
    }
    pub const fn mono(size: u8) -> Self {
        Font(Family::Mono, size)
    }
    pub const fn mono_bold(size: u8) -> Self {
        Font(Family::MonoBold, size)
    }

    fn face(self) -> &'static Face {
        faces()
            .get(&self)
            .unwrap_or_else(|| panic!("{self:?} is not baked into fonts.bin"))
    }

    /// Width the text advances by, in pixels. This is what right-aligned and
    /// centred text is measured with.
    pub fn width(self, text: &str) -> i32 {
        let face = self.face();
        text.chars().map(|c| face.glyph(c).advance).sum()
    }

    /// Where every inked pixel of `text` lands when drawn at the origin.
    pub fn layout(self, text: &str) -> Layout {
        self.face().layout(text)
    }

    /// True if the family and size exist in `fonts.bin`.
    pub fn exists(self) -> bool {
        faces().contains_key(&self)
    }
}

struct Glyph {
    left: i32,
    top: i32,
    box_left: i32,
    box_top: i32,
    bmp_left: i32,
    bmp_top: i32,
    w: i32,
    h: i32,
    advance: i32,
    /// `w * h` bits, row by row, most significant bit first.
    bits: &'static [u8],
}

struct Face {
    ascent: i32,
    glyphs: HashMap<char, Glyph>,
    /// In 1/64 pixel, as Pillow applies it.
    kerning: HashMap<(char, char), i32>,
}

/// One glyph of a laid-out string: its bitmap and where its top-left goes.
pub struct Placed {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    bits: &'static [u8],
}

impl Placed {
    pub fn is_set(&self, col: i32, row: i32) -> bool {
        let i = (row * self.w + col) as usize;
        self.bits[i / 8] & (0x80 >> (i % 8)) != 0
    }
}

/// A string positioned relative to its drawing origin.
pub struct Layout {
    pub glyphs: Vec<Placed>,
    /// Advance width in pixels.
    pub width: i32,
}

impl Layout {
    /// Bounding box of the ink as `(x0, y0, x1, y1)`, end-exclusive, relative
    /// to the origin. `None` for text with no ink.
    pub fn ink(&self) -> Option<(i32, i32, i32, i32)> {
        let mut out: Option<(i32, i32, i32, i32)> = None;
        for g in self.glyphs.iter().filter(|g| g.w > 0 && g.h > 0) {
            let b = (g.x, g.y, g.x + g.w, g.y + g.h);
            out = Some(match out {
                None => b,
                Some(o) => (o.0.min(b.0), o.1.min(b.1), o.2.max(b.2), o.3.max(b.3)),
            });
        }
        out
    }
}

impl Face {
    fn glyph(&self, c: char) -> &Glyph {
        self.glyphs
            .get(&c)
            .or_else(|| self.glyphs.get(&'?'))
            .expect("every face has '?'")
    }

    /// Pillow's basic text layout, step for step.
    ///
    /// The pen moves in 1/64 pixel. Each glyph is drawn at the rounded pen
    /// plus its bitmap offset. The whole string is then shifted by the
    /// difference between its outline box and its bitmap box, which is why a
    /// glyph can sit one pixel differently inside a string than alone.
    fn layout(&self, text: &str) -> Layout {
        let mut pens: Vec<(i32, &Glyph)> = Vec::new();
        let mut pen64 = 0i32;
        let mut prev: Option<char> = None;
        for c in text.chars() {
            let c = if self.glyphs.contains_key(&c) { c } else { '?' };
            if let Some(p) = prev {
                pen64 += self.kerning.get(&(p, c)).copied().unwrap_or(0);
            }
            let g = self.glyph(c);
            pens.push(((pen64 + 32) >> 6, g));
            pen64 += g.advance * 64;
            prev = Some(c);
        }
        let box_top = pens.iter().map(|(_, g)| g.box_top).fold(0, i32::max);
        let box_left = pens.iter().map(|(p, g)| p + g.box_left).fold(0, i32::min);
        let bmp_top = pens.iter().map(|(_, g)| g.bmp_top).fold(0, i32::max);
        let bmp_left = pens.iter().map(|(p, g)| p + g.bmp_left).fold(0, i32::min);

        let glyphs = pens
            .iter()
            .map(|(pen, g)| Placed {
                x: box_left - bmp_left + pen + g.left,
                y: self.ascent - box_top + bmp_top - g.top,
                w: g.w,
                h: g.h,
                bits: g.bits,
            })
            .collect();
        Layout {
            glyphs,
            width: pens.iter().map(|(_, g)| g.advance).sum(),
        }
    }
}

fn faces() -> &'static HashMap<Font, Face> {
    static FACES: OnceLock<HashMap<Font, Face>> = OnceLock::new();
    FACES.get_or_init(|| parse(FONT_DATA))
}

/// Reads the `PBF2` format written by `tools/bake_fonts.py`.
fn parse(data: &'static [u8]) -> HashMap<Font, Face> {
    struct Reader {
        data: &'static [u8],
        at: usize,
    }
    impl Reader {
        fn take(&mut self, n: usize) -> &'static [u8] {
            let s = &self.data[self.at..self.at + n];
            self.at += n;
            s
        }
        fn u8(&mut self) -> u8 {
            self.take(1)[0]
        }
        fn i8(&mut self) -> i32 {
            self.take(1)[0] as i8 as i32
        }
        fn u16(&mut self) -> usize {
            let b = self.take(2);
            u16::from_le_bytes([b[0], b[1]]) as usize
        }
        fn ch(&mut self) -> char {
            let b = self.take(4);
            char::from_u32(u32::from_le_bytes([b[0], b[1], b[2], b[3]])).expect("valid char")
        }
    }

    let mut r = Reader { data, at: 0 };
    assert_eq!(r.take(4), b"PBF2", "fonts.bin has the wrong format");
    let mut out = HashMap::new();
    for _ in 0..r.u16() {
        let family = match r.u8() {
            0 => Family::Sans,
            1 => Family::SansBold,
            2 => Family::Mono,
            3 => Family::MonoBold,
            other => panic!("unknown font family {other} in fonts.bin"),
        };
        let size = r.u8();
        let ascent = r.i8();
        let glyph_count = r.u16();
        let kerning_count = r.u16();
        let mut glyphs = HashMap::with_capacity(glyph_count);
        for _ in 0..glyph_count {
            let c = r.ch();
            let left = r.i8();
            let top = r.i8();
            let box_left = r.i8();
            let box_top = r.i8();
            let bmp_left = r.i8();
            let bmp_top = r.i8();
            let w = r.u8() as i32;
            let h = r.u8() as i32;
            let advance = r.i8();
            let bits = r.take(((w * h + 7) / 8) as usize);
            glyphs.insert(
                c,
                Glyph {
                    left,
                    top,
                    box_left,
                    box_top,
                    bmp_left,
                    bmp_top,
                    w,
                    h,
                    advance,
                    bits,
                },
            );
        }
        let mut kerning = HashMap::with_capacity(kerning_count);
        for _ in 0..kerning_count {
            let a = r.ch();
            let b = r.ch();
            kerning.insert((a, b), r.i8());
        }
        out.insert(
            Font(family, size),
            Face {
                ascent,
                glyphs,
                kerning,
            },
        );
    }
    assert_eq!(r.at, data.len(), "trailing bytes in fonts.bin");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_design_face_is_baked() {
        for font in [
            Font::sans(13),
            Font::sans_bold(15),
            Font::sans_bold(16),
            Font::sans_bold(21),
            Font::sans_bold(24),
            Font::sans_bold(26),
            Font::sans_bold(27),
            Font::sans_bold(30),
            Font::sans_bold(33),
            Font::sans_bold(50),
            Font::mono(10),
            Font::mono(11),
            Font::mono(12),
            Font::mono(13),
            Font::mono_bold(10),
            Font::mono_bold(11),
        ] {
            assert!(font.exists(), "{font:?}");
        }
    }

    #[test]
    fn widths_match_the_designs() {
        // Right-aligned to x = 386 in the designs: origin = 386 - width.
        assert_eq!(Font::sans_bold(33).width("$3,880"), 386 - 287);
        assert_eq!(Font::sans_bold(33).width("12"), 386 - 350);
        assert_eq!(Font::sans_bold(33).width("1h 04m"), 386 - 274);
        assert_eq!(Font::mono(13).width("5 vs yesterday"), 14 * 8);
    }

    #[test]
    fn ink_box_matches_the_design_title() {
        // "SALES TODAY" drawn at (14, 10) inks (15, 16)..(207, 35) in the PNG.
        let ink = Font::sans_bold(27).layout("SALES TODAY").ink().unwrap();
        assert_eq!(
            (ink.0 + 14, ink.1 + 10, ink.2 + 14, ink.3 + 10),
            (15, 16, 207, 35)
        );
    }

    #[test]
    fn unknown_characters_fall_back_to_a_question_mark() {
        let font = Font::mono(12);
        assert_eq!(font.width("\u{4e2d}"), font.width("?"));
    }
}
