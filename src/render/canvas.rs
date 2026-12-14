//! A fixed 400×300 drawing surface. Screens draw into it with a few
//! primitives, then it is packed to 1bpp by [`crate::render::pack`].
//!
//! Convention: 0 = black, 255 = white. The background starts white, matching
//! an e-paper panel. Only those two values are ever written.
//!
//! The canvas remembers where every piece of text landed, so tests can check
//! that nothing overlaps and nothing runs off the panel.

use super::font::Font;
use super::pack::{self, HEIGHT, SCREEN_BYTES, WIDTH};

pub const BLACK: u8 = 0;
pub const WHITE: u8 = 255;

/// A pixel rectangle. `x`, `y` is the top-left; `w`, `h` are in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
    pub fn inside(&self, outer: &Rect) -> bool {
        self.x >= outer.x
            && self.y >= outer.y
            && self.right() <= outer.right()
            && self.bottom() <= outer.bottom()
    }
}

/// The whole panel.
pub const PANEL: Rect = Rect::new(0, 0, WIDTH as i32, HEIGHT as i32);

/// One piece of drawn text and the box its ink covers.
#[derive(Clone, Debug)]
pub struct TextBox {
    pub text: String,
    pub ink: Rect,
}

pub struct Canvas {
    gray: Vec<u8>,
    texts: Vec<TextBox>,
}

impl Canvas {
    /// A fresh white canvas.
    pub fn new() -> Self {
        Self {
            gray: vec![WHITE; WIDTH * HEIGHT],
            texts: Vec::new(),
        }
    }

    pub fn set(&mut self, x: i32, y: i32, color: u8) {
        if x >= 0 && y >= 0 && (x as usize) < WIDTH && (y as usize) < HEIGHT {
            self.gray[y as usize * WIDTH + x as usize] = color;
        }
    }

    pub fn get(&self, x: i32, y: i32) -> u8 {
        if x >= 0 && y >= 0 && (x as usize) < WIDTH && (y as usize) < HEIGHT {
            self.gray[y as usize * WIDTH + x as usize]
        } else {
            WHITE
        }
    }

    pub fn fill(&mut self, r: Rect, color: u8) {
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                self.set(x, y, color);
            }
        }
    }

    /// The border of `r`, `thickness` pixels wide, drawn inside it.
    pub fn outline(&mut self, r: Rect, thickness: i32, color: u8) {
        self.fill(Rect::new(r.x, r.y, r.w, thickness), color);
        self.fill(
            Rect::new(r.x, r.bottom() - thickness, r.w, thickness),
            color,
        );
        self.fill(Rect::new(r.x, r.y, thickness, r.h), color);
        self.fill(Rect::new(r.right() - thickness, r.y, thickness, r.h), color);
    }

    /// A one-pixel line, both ends included.
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u8) {
        self.walk_line(x0, y0, x1, y1, |c, x, y| c.set(x, y, color));
    }

    /// A line `width` pixels thick: a square stamped at every step.
    pub fn thick_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, width: i32, color: u8) {
        let before = width / 2;
        self.walk_line(x0, y0, x1, y1, |c, x, y| {
            c.fill(Rect::new(x - before, y - before, width, width), color);
        });
    }

    /// A line of `on` pixels drawn, `off` skipped, counted along its length.
    /// `phase` shifts where the pattern starts, so joined segments line up.
    #[allow(clippy::too_many_arguments)]
    pub fn dashed_line(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        on: i32,
        off: i32,
        phase: &mut i32,
        color: u8,
    ) {
        let period = on + off;
        let mut step = *phase;
        self.walk_line(x0, y0, x1, y1, |c, x, y| {
            if step % period < on {
                c.set(x, y, color);
            }
            step += 1;
        });
        *phase = step;
    }

    /// Bresenham, visiting every pixel from the start to the end.
    fn walk_line(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        mut visit: impl FnMut(&mut Self, i32, i32),
    ) {
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            visit(self, x, y);
            if x == x1 && y == y1 {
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

    /// Diagonal hatching inside `r`, with a one-pixel black border. The
    /// stripes repeat every `period` pixels, counted from the top-left
    /// corner: bars use 4, the small legend squares 3, as the designs do.
    pub fn hatch(&mut self, r: Rect, period: i32) {
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let edge = x == r.x || x == r.right() - 1 || y == r.y || y == r.bottom() - 1;
                let stripe = (x - r.x + y - r.y).rem_euclid(period) == 0;
                self.set(x, y, if edge || stripe { BLACK } else { WHITE });
            }
        }
    }

    /// A run of dashes along a row: `on` pixels drawn, `off` skipped.
    pub fn dashed_hline(&mut self, x0: i32, x1: i32, y: i32, on: i32, off: i32, color: u8) {
        for x in x0..x1 {
            if (x - x0).rem_euclid(on + off) < on {
                self.set(x, y, color);
            }
        }
    }

    /// A run of dashes down a column.
    pub fn dashed_vline(&mut self, x: i32, y0: i32, y1: i32, on: i32, off: i32, color: u8) {
        for y in y0..y1 {
            if (y - y0).rem_euclid(on + off) < on {
                self.set(x, y, color);
            }
        }
    }

    /// A filled disc.
    pub fn disc(&mut self, cx: i32, cy: i32, radius: i32, color: u8) {
        for y in -radius..=radius {
            for x in -radius..=radius {
                if x * x + y * y <= radius * radius + radius / 2 {
                    self.set(cx + x, cy + y, color);
                }
            }
        }
    }

    /// Draws text with its top-left origin at `(x, y)`, the way Pillow's
    /// `ImageDraw.text` places it. Returns the box the ink covers.
    pub fn text(&mut self, x: i32, y: i32, font: Font, text: &str, color: u8) -> Rect {
        let layout = font.layout(text);
        for g in &layout.glyphs {
            for row in 0..g.h {
                for col in 0..g.w {
                    if g.is_set(col, row) {
                        self.set(x + g.x + col, y + g.y + row, color);
                    }
                }
            }
        }
        let ink = match layout.ink() {
            Some((x0, y0, x1, y1)) => Rect::new(x + x0, y + y0, x1 - x0, y1 - y0),
            None => Rect::new(x, y, 0, 0),
        };
        if ink.w > 0 {
            self.texts.push(TextBox {
                text: text.to_string(),
                ink,
            });
        }
        ink
    }

    /// Text whose advance ends at `right`.
    pub fn text_right(&mut self, right: i32, y: i32, font: Font, text: &str, color: u8) -> Rect {
        self.text(right - font.width(text), y, font, text, color)
    }

    /// Text centred on `cx`.
    pub fn text_center(&mut self, cx: i32, y: i32, font: Font, text: &str, color: u8) -> Rect {
        self.text(cx - font.width(text) / 2, y, font, text, color)
    }

    /// Every piece of text drawn so far.
    pub fn texts(&self) -> &[TextBox] {
        &self.texts
    }

    /// Problems a reader would see: text off the panel, or two texts on top
    /// of each other. Empty when the screen is clean.
    pub fn layout_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for t in &self.texts {
            if !t.ink.inside(&PANEL) {
                out.push(format!("{:?} runs off the panel at {:?}", t.text, t.ink));
            }
        }
        for (i, a) in self.texts.iter().enumerate() {
            for b in &self.texts[i + 1..] {
                if a.ink.intersects(&b.ink) {
                    out.push(format!("{:?} overlaps {:?}", a.text, b.text));
                }
            }
        }
        out
    }

    /// The raw pixels, row by row: 0 = black, 255 = white.
    pub fn pixels(&self) -> &[u8] {
        &self.gray
    }

    /// Pack to the 15,000-byte wire format.
    pub fn into_screen(self) -> [u8; SCREEN_BYTES] {
        pack::pack(&self.gray)
    }

    /// Pack to the wire format without consuming the canvas.
    pub fn to_screen(&self) -> [u8; SCREEN_BYTES] {
        pack::pack(&self.gray)
    }
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_lands_where_the_design_has_it() {
        let mut c = Canvas::new();
        let ink = c.text(14, 10, Font::sans_bold(27), "SALES TODAY", BLACK);
        assert_eq!(ink, Rect::new(15, 16, 192, 19));
        // The S starts a few pixels in; its top stroke is ink.
        assert_eq!(c.get(24, 16), BLACK);
        assert_eq!(c.get(13, 16), WHITE);
        assert!(c.layout_problems().is_empty());
    }

    #[test]
    fn overlapping_text_is_reported() {
        let mut c = Canvas::new();
        c.text(10, 10, Font::mono(12), "ONE", BLACK);
        c.text(12, 10, Font::mono(12), "TWO", BLACK);
        assert_eq!(c.layout_problems().len(), 1);
    }

    #[test]
    fn text_off_the_panel_is_reported() {
        let mut c = Canvas::new();
        c.text(390, 10, Font::mono(12), "TOO LONG", BLACK);
        assert!(c.layout_problems()[0].contains("runs off the panel"));
    }

    #[test]
    fn outline_stays_inside_its_rect() {
        let mut c = Canvas::new();
        c.outline(Rect::new(14, 277, 96, 18), 2, BLACK);
        assert_eq!(c.get(14, 277), BLACK);
        assert_eq!(c.get(109, 294), BLACK);
        assert_eq!(c.get(110, 277), WHITE);
        assert_eq!(c.get(16, 279), WHITE);
    }
}
