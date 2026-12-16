//! Screens the server sends that are not about numbers: the greeting on a
//! unit's first wake, a notice when the data is stale, and "Almost ready"
//! before the first numbers exist.

use crate::render::canvas::{BLACK, Canvas, Rect, WHITE};
use crate::render::font::Font;
use crate::render::frame::{self, Frame, HEADER_HEIGHT};

const BIG: Font = Font::sans_bold(33);
const BODY: Font = Font::sans(15);
const BODY_BOLD: Font = Font::sans_bold(15);

fn centred(c: &mut Canvas, y: i32, font: Font, text: &str) {
    c.text_center(200, y, font, text, BLACK);
}

// The black band across the top, as on every data screen, this tall. A
// notice's title goes on it in white.
fn band(c: &mut Canvas, height: i32) {
    c.fill(Rect::new(0, 0, 400, height), BLACK);
}

fn title(c: &mut Canvas, y: i32, font: Font, text: &str) {
    c.text_center(200, y, font, text, WHITE);
}

// First wake after provisioning: "Hello, <store name>".
pub fn hello(store: &str, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    // Two lines of title, so a taller band than the data screens have.
    band(&mut c, 118);
    title(&mut c, 18, BIG, "Hello,");
    let font = frame::fit(store, &[33, 27, 24, 21, 18], 372);
    let name = frame::ellipsize(store, font, 372);
    title(&mut c, 64 + (33 - font.1 as i32) / 2, font, &name);
    centred(&mut c, 146, BODY, "Your numbers are on their way.");
    centred(&mut c, 172, BODY, "This screen updates itself.");
    centred(
        &mut c,
        212,
        BODY_BOLD,
        "The side buttons change the screen.",
    );
    frame::footer(&mut c, f);
    c
}

// The warehouse has not rebuilt for hours, so the numbers would mislead.
// `last_updated` is when it last did, in the store's time: `Tue 11:05`.
pub fn data_delayed(last_updated: &str, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    band(&mut c, HEADER_HEIGHT);
    title(&mut c, 17, BIG, "Data delayed");
    centred(&mut c, 108, BODY, "Your numbers last updated");
    centred(&mut c, 132, BODY_BOLD, last_updated);
    centred(&mut c, 176, BODY, "We are on it. There is nothing");
    centred(&mut c, 198, BODY, "you need to do.");
    frame::footer(&mut c, f);
    c
}

// The shop's numbers have not been worked out yet (first minutes only).
pub fn getting_ready(f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    band(&mut c, HEADER_HEIGHT);
    title(&mut c, 17, BIG, "Almost ready");
    centred(&mut c, 124, BODY, "Fetching your store's numbers.");
    centred(&mut c, 150, BODY, "This screen updates itself.");
    frame::footer(&mut c, f);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_screens_have_clean_layouts() {
        let f = Frame {
            store: Some("Tidebreak Outfitters".into()),
            updated: "14:30".into(),
        };
        for canvas in [
            hello("Tidebreak Outfitters", &f),
            hello("A Store With A Really Quite Unreasonably Long Name Ltd", &f),
            data_delayed("Tuesday 11:05", &f),
            getting_ready(&f),
        ] {
            assert_eq!(canvas.layout_problems(), Vec::<String>::new());
        }
    }
}
