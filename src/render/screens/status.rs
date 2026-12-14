//! Screens the server sends that are not about numbers: the greeting on a
//! unit's first wake, a notice when the data is stale, and the two a
//! development unit can see before it belongs to a shop.

use crate::render::canvas::{BLACK, Canvas, Rect};
use crate::render::font::Font;
use crate::render::frame::{self, Frame, LEFT};

const BIG: Font = Font::sans_bold(33);
const BODY: Font = Font::sans(15);
const BODY_BOLD: Font = Font::sans_bold(15);

fn centred(c: &mut Canvas, y: i32, font: Font, text: &str) {
    c.text_center(200, y, font, text, BLACK);
}

/// First wake after provisioning: "Hello, <store name>".
pub fn hello(store: &str, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    centred(&mut c, 38, BIG, "Hello,");
    let font = frame::fit(store, &[33, 27, 24, 21, 18], 372);
    let name = frame::ellipsize(store, font, 372);
    centred(&mut c, 84 + (33 - font.1 as i32) / 2, font, &name);
    c.fill(Rect::new(LEFT, 138, 373, 3), BLACK);
    centred(&mut c, 160, BODY, "Your numbers are on their way.");
    centred(&mut c, 186, BODY, "This screen updates itself.");
    centred(&mut c, 222, BODY_BOLD, "Press DOWN for the next screen.");
    frame::footer(&mut c, f);
    c
}

/// The warehouse has not rebuilt for hours, so the numbers would mislead.
/// `last_updated` is when it last did, in the store's time: `Tue 11:05`.
pub fn data_delayed(last_updated: &str, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    centred(&mut c, 46, BIG, "Data delayed");
    c.fill(Rect::new(LEFT, 102, 373, 3), BLACK);
    centred(&mut c, 126, BODY, "Your numbers last updated");
    centred(&mut c, 150, BODY_BOLD, last_updated);
    centred(&mut c, 190, BODY, "We are on it. There is nothing");
    centred(&mut c, 212, BODY, "you need to do.");
    frame::footer(&mut c, f);
    c
}

/// The shop's numbers have not been worked out yet (first minutes only).
pub fn getting_ready(f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    centred(&mut c, 46, BIG, "Almost ready");
    c.fill(Rect::new(LEFT, 102, 373, 3), BLACK);
    centred(&mut c, 136, BODY, "Fetching your store's numbers.");
    centred(&mut c, 162, BODY, "This screen updates itself.");
    frame::footer(&mut c, f);
    c
}

/// A development unit that registered itself and has no shop yet.
pub fn pairing(code: &str, device_id: &str) -> Canvas {
    let mut c = Canvas::new();
    centred(&mut c, 28, Font::sans_bold(27), "Not linked to a shop");
    c.fill(Rect::new(LEFT, 72, 373, 3), BLACK);
    centred(&mut c, 92, BODY, "On the server, run:");
    centred(
        &mut c,
        118,
        Font::mono_bold(12),
        "pulseboardserver device assign",
    );
    centred(&mut c, 134, Font::mono_bold(12), &format!("{code} <shop>"));
    centred(&mut c, 164, Font::sans_bold(50), code);
    c.fill(Rect::new(LEFT, 267, 373, 2), BLACK);
    c.text(
        LEFT,
        278,
        frame::FOOTER,
        &format!("DEVICE {device_id}"),
        BLACK,
    );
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
            pairing("K7Q-2MX", "7C:4F:AD:B8:A3:80"),
        ] {
            assert_eq!(canvas.layout_problems(), Vec::<String>::new());
        }
    }
}
