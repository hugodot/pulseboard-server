//! The parts every data screen shares: the header (title, subtitle, big
//! number, badge), the footer, and the two kinds of sidebar. Positions are
//! measured from the designed PNGs.

use super::canvas::{BLACK, Canvas, Rect, WHITE};
use super::font::Font;

pub const TITLE: Font = Font::sans_bold(27);
pub const SUBTITLE: Font = Font::sans(13);
pub const BADGE: Font = Font::mono(13);
pub const LABEL: Font = Font::mono_bold(11);
pub const NOTE: Font = Font::mono(11);
pub const VALUE: Font = Font::sans_bold(21);
pub const ROW: Font = Font::sans_bold(15);
pub const FOOTER: Font = Font::mono(12);

/// Left and right edge of everything on the panel.
pub const LEFT: i32 = 14;
pub const RIGHT: i32 = 386;
/// The body sits between the header rule and the footer rule.
pub const BODY_TOP: i32 = 80;
pub const BODY_BOTTOM: i32 = 259;
/// Left edge of the text in either sidebar.
pub const SIDEBAR_X: i32 = 282;
pub const PANEL_X: i32 = 262;

/// What goes in the footer.
#[derive(Clone, Debug)]
pub struct Frame {
    /// The store's name. `None` means the numbers are example data.
    pub store: Option<String>,
    /// When the data was last built, in the store's time zone: `14:30`.
    pub updated: String,
}

impl Frame {
    pub fn example() -> Self {
        Frame {
            store: None,
            updated: "14:30".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trend {
    Up,
    Down,
    Flat,
}

impl Trend {
    /// Up for a positive change, down for a negative one.
    pub fn of(change: f64) -> Self {
        if change > 0.0 {
            Trend::Up
        } else if change < 0.0 {
            Trend::Down
        } else {
            Trend::Flat
        }
    }
}

pub struct Header<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    /// The big number, top right.
    pub number: &'a str,
    /// The black tag under the number: an arrow and a few words.
    pub badge: Option<(Trend, String)>,
    /// The number has crossed the shop's threshold: the header turns black.
    pub loud: bool,
}

/// Widths of the arrow's rows, top to bottom, for an up arrow.
const ARROW_ROWS: [i32; 8] = [1, 3, 3, 5, 5, 7, 7, 9];

fn arrow(c: &mut Canvas, centre_x: i32, top: i32, trend: Trend, color: u8) {
    for (i, &w) in ARROW_ROWS.iter().enumerate() {
        let row = match trend {
            Trend::Up => i as i32,
            Trend::Down => 7 - i as i32,
            Trend::Flat => return,
        };
        c.fill(Rect::new(centre_x - w / 2, top + row, w, 1), color);
    }
}

/// Top of the text origin that puts a font's digits on the given baseline.
fn origin_for_baseline(font: Font, baseline: i32) -> i32 {
    let ink = font.layout("0").ink().expect("digits have ink");
    baseline - ink.3
}

pub fn header(c: &mut Canvas, h: &Header) {
    let (ink, paper) = if h.loud { (WHITE, BLACK) } else { (BLACK, WHITE) };
    if h.loud {
        c.fill(Rect::new(0, 0, 400, 72), BLACK);
    }

    let title = c.text(LEFT, 10, TITLE, h.title, ink);
    c.text(LEFT, 41, SUBTITLE, h.subtitle, ink);

    // The big number shrinks rather than run into the title.
    let room = RIGHT - (title.right() + 10);
    let font = [33, 30, 27, 24, 21]
        .into_iter()
        .map(Font::sans_bold)
        .find(|f| f.width(h.number) <= room)
        .unwrap_or(Font::sans_bold(21));
    c.text_right(RIGHT, origin_for_baseline(font, 35), font, h.number, ink);

    if let Some((trend, text)) = &h.badge {
        let text_x = 378 - BADGE.width(text);
        let box_x = if *trend == Trend::Flat { text_x - 9 } else { text_x - 23 };
        c.fill(Rect::new(box_x, 40, 387 - box_x, 23), ink);
        arrow(c, box_x + 12, 47, *trend, paper);
        c.text(text_x, 43, BADGE, text, paper);
    }

    if !h.loud {
        c.fill(Rect::new(LEFT, 69, 373, 3), BLACK);
    }
}

pub fn footer(c: &mut Canvas, frame: &Frame) {
    c.fill(Rect::new(LEFT, 267, 373, 2), BLACK);
    let updated = format!("UPDATED {}", frame.updated);
    let updated_x = RIGHT - FOOTER.width(&updated);
    c.text(updated_x, 278, FOOTER, &updated, BLACK);
    match &frame.store {
        None => {
            let label = "EXAMPLE DATA";
            c.outline(Rect::new(LEFT, 277, FOOTER.width(label) + 12, 18), 2, BLACK);
            c.text(LEFT + 6, 278, FOOTER, label, BLACK);
        }
        Some(name) => {
            let name = ellipsize(name, FOOTER, updated_x - 16 - LEFT);
            c.text(LEFT, 278, FOOTER, &name, BLACK);
        }
    }
}

/// The thin sidebar: a vertical rule with up to three numbers beside it.
pub fn divider(c: &mut Canvas) {
    c.fill(Rect::new(270, BODY_TOP, 2, BODY_BOTTOM - BODY_TOP), BLACK);
}

/// One number in the thin sidebar: a label, the value, and an optional note.
pub fn stat(c: &mut Canvas, y: i32, label: &str, value: &str, note: Option<&str>) {
    c.text(SIDEBAR_X, y, LABEL, label, BLACK);
    let font = fit(value, &[21, 18, 16, 15], RIGHT - SIDEBAR_X + 1);
    c.text(SIDEBAR_X, y + 16 + (21 - font.1 as i32) / 2, font, value, BLACK);
    if let Some(note) = note {
        let note = ellipsize(note, NOTE, RIGHT - SIDEBAR_X + 2);
        c.text(SIDEBAR_X, y + 40, NOTE, &note, BLACK);
    }
}

/// The black panel that carries the number to act on.
pub fn dark_panel(c: &mut Canvas) {
    c.fill(Rect::new(250, BODY_TOP, 137, BODY_BOTTOM - BODY_TOP), BLACK);
}

/// The thin white rule between the two halves of the black panel.
pub fn panel_rule(c: &mut Canvas, y: i32) {
    c.fill(Rect::new(PANEL_X, y, 113, 1), WHITE);
}

/// A labelled row with a proportion bar under it, as on the late-orders and
/// response screens. `y` is the top of the label; the bar sits `bar_dy` below.
pub fn bar_row(c: &mut Canvas, y: i32, bar_dy: i32, label: &str, value: &str, share: f64, width: i32) {
    let label = ellipsize(label, ROW, width - ROW.width(value) - 12);
    c.text(LEFT, y, ROW, &label, BLACK);
    c.text_right(LEFT + width, y, ROW, value, BLACK);
    proportion_bar(c, LEFT, y + bar_dy, width, share);
}

/// A 6-pixel bar: an outlined track with the left part filled.
pub fn proportion_bar(c: &mut Canvas, x: i32, y: i32, width: i32, share: f64) {
    c.outline(Rect::new(x, y, width, 6), 1, BLACK);
    let inner = (width - 1) as f64 * share.clamp(0.0, 1.0);
    // Python's round(): halves go to the even number.
    let filled = round_half_even(inner) as i32 + 1;
    c.fill(Rect::new(x, y + 1, filled.min(width), 4), BLACK);
}

fn round_half_even(v: f64) -> f64 {
    let floor = v.floor();
    let diff = v - floor;
    if (diff - 0.5).abs() < 1e-9 {
        if (floor as i64) % 2 == 0 { floor } else { floor + 1.0 }
    } else {
        v.round()
    }
}

/// The first of `sizes` (bold sans) at which `text` fits in `max_width`.
pub fn fit(text: &str, sizes: &[u8], max_width: i32) -> Font {
    sizes
        .iter()
        .map(|&s| Font::sans_bold(s))
        .find(|f| f.width(text) <= max_width)
        .unwrap_or(Font::sans_bold(*sizes.last().expect("at least one size")))
}

/// Cut `text` to fit `max_width`, ending in an ellipsis when cut.
pub fn ellipsize(text: &str, font: Font, max_width: i32) -> String {
    if font.width(text) <= max_width {
        return text.to_string();
    }
    let mut kept: Vec<char> = text.chars().collect();
    while !kept.is_empty() {
        kept.pop();
        let candidate: String = kept.iter().collect::<String>().trim_end().to_string() + "…";
        if font.width(&candidate) <= max_width {
            return candidate;
        }
    }
    String::new()
}

/// Break `text` into at most `max_lines` lines of `max_width`, on spaces.
/// The last line is cut with an ellipsis if there is more.
pub fn wrap(text: &str, font: Font, max_width: i32, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if current.is_empty() || font.width(&candidate) <= max_width {
            current = candidate;
        } else {
            lines.push(std::mem::replace(&mut current, word.to_string()));
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            last.push('…');
        }
    }
    lines
        .into_iter()
        .map(|l| ellipsize(&l, font, max_width))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipsize_keeps_short_text_and_cuts_long_text() {
        assert_eq!(ellipsize("Tidebreak", FOOTER, 200), "Tidebreak");
        let cut = ellipsize("A very long store name indeed, far too long", FOOTER, 100);
        assert!(cut.ends_with('…'));
        assert!(FOOTER.width(&cut) <= 100);
    }

    #[test]
    fn wrap_breaks_on_spaces() {
        let lines = wrap("“Refund not received”", SUBTITLE, 113, 2);
        assert_eq!(lines, vec!["“Refund not", "received”"]);
        let lines = wrap("One two three four five six seven eight nine ten", SUBTITLE, 60, 2);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…'));
    }

    #[test]
    fn proportion_bar_matches_the_design() {
        // Late orders: 7 of 12 fills 131 of 223 pixels; 3 of 12 fills 57.
        let mut c = Canvas::new();
        proportion_bar(&mut c, 14, 120, 223, 7.0 / 12.0);
        assert_eq!(c.get(144, 122), BLACK);
        assert_eq!(c.get(145, 122), WHITE);
        let mut c = Canvas::new();
        proportion_bar(&mut c, 14, 156, 223, 3.0 / 12.0);
        assert_eq!(c.get(70, 158), BLACK);
        assert_eq!(c.get(71, 158), WHITE);
    }
}
