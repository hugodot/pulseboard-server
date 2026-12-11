//! A fixed 400×300 grayscale drawing surface. Screens draw into it with a few
//! primitives, then it is packed to 1bpp by [`crate::render::pack`].
//!
//! Convention: 0 = black, 255 = white. The background starts white, matching
//! an e-paper panel.

use super::font::{self, GLYPH_H, GLYPH_W};
use super::pack::{self, HEIGHT, SCREEN_BYTES, WIDTH};

pub const BLACK: u8 = 0;
pub const WHITE: u8 = 255;

pub struct Canvas {
    gray: Vec<u8>,
}

impl Canvas {
    /// A fresh white canvas.
    pub fn new() -> Self {
        Self {
            gray: vec![WHITE; WIDTH * HEIGHT],
        }
    }

    pub fn set_pixel(&mut self, x: i32, y: i32, color: u8) {
        if x >= 0 && y >= 0 && (x as usize) < WIDTH && (y as usize) < HEIGHT {
            self.gray[y as usize * WIDTH + x as usize] = color;
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u8) {
        for dy in 0..h {
            for dx in 0..w {
                self.set_pixel(x + dx, y + dy, color);
            }
        }
    }

    /// Horizontal rule.
    pub fn hline(&mut self, x: i32, y: i32, w: i32, color: u8) {
        self.fill_rect(x, y, w, 1, color);
    }

    /// Width in pixels a string occupies at the given integer scale.
    pub fn text_width(text: &str, scale: i32) -> i32 {
        let n = text.chars().count() as i32;
        if n == 0 {
            0
        } else {
            // each glyph is GLYPH_W wide + 1 column of spacing, no trailing gap
            (n * (GLYPH_W as i32 + 1) - 1) * scale
        }
    }

    /// Draw one glyph with its top-left at (x, y), each pixel a `scale×scale` block.
    pub fn draw_char(&mut self, x: i32, y: i32, ch: char, scale: i32, color: u8) {
        let bitmap = font::glyph(ch);
        for (row, bits) in bitmap.iter().enumerate() {
            for col in 0..GLYPH_W {
                let on = (bits >> (GLYPH_W - 1 - col)) & 1 == 1;
                if on {
                    self.fill_rect(
                        x + col as i32 * scale,
                        y + row as i32 * scale,
                        scale,
                        scale,
                        color,
                    );
                }
            }
        }
        let _ = GLYPH_H; // documents the cell height used by callers for layout
    }

    /// Draw a left-aligned string. Returns the x just past the last glyph.
    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, scale: i32, color: u8) -> i32 {
        let advance = (GLYPH_W as i32 + 1) * scale;
        let mut cx = x;
        for ch in text.chars() {
            self.draw_char(cx, y, ch, scale, color);
            cx += advance;
        }
        cx
    }

    /// Draw a string centered horizontally within the panel at vertical `y`.
    pub fn draw_text_centered(&mut self, y: i32, text: &str, scale: i32, color: u8) {
        let w = Self::text_width(text, scale);
        self.draw_text((WIDTH as i32 - w) / 2, y, text, scale, color);
    }

    /// Pack to the 15,000-byte wire format.
    pub fn into_screen(self) -> [u8; SCREEN_BYTES] {
        pack::pack(&self.gray)
    }
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}
