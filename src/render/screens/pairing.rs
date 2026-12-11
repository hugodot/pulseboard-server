//! Unpaired device: tell the owner how to claim it.

use crate::render::canvas::{BLACK, Canvas};
use crate::render::pack::SCREEN_BYTES;

pub fn render(code: &str) -> [u8; SCREEN_BYTES] {
    let mut c = Canvas::new();
    c.draw_text_centered(24, "PULSEBOARD", 4, BLACK);
    c.hline(40, 70, 320, BLACK);
    c.draw_text_centered(110, "GO TO PULSEBOARD.APP/PAIR", 2, BLACK);
    c.draw_text_centered(140, "AND ENTER", 2, BLACK);
    c.draw_text_centered(190, code, 6, BLACK);
    c.into_screen()
}
