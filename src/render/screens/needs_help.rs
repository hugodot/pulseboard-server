//! Attention screen. Shown for revoked/unknown devices (factory units) so the
//! owner can read the device id to support.

use crate::render::canvas::{BLACK, Canvas};
use crate::render::pack::SCREEN_BYTES;

pub fn render(device_id: &str) -> [u8; SCREEN_BYTES] {
    let mut c = Canvas::new();
    c.draw_text_centered(60, "NEEDS OUR HELP", 3, BLACK);
    c.draw_text_centered(140, "DEVICE ID", 2, BLACK);
    c.draw_text_centered(170, &device_id.to_ascii_uppercase(), 2, BLACK);
    c.into_screen()
}
