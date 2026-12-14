//! Screen 10: Topics. What customers wrote in about.

use crate::metrics::Topics;
use crate::metrics::format::{percent0, thousands};
use crate::render::canvas::{BLACK, Canvas, WHITE};
use crate::render::font::Font;
use crate::render::frame::{self, Frame, Header, LABEL, NOTE, PANEL_X, Trend};

pub fn render(m: &Topics, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    let badge = m.change_percent().map(|p| {
        if p.abs().round() == 0.0 {
            (Trend::Flat, "same as LW".to_string())
        } else {
            (Trend::of(p), format!("{} vs LW", percent0(p.abs())))
        }
    });
    frame::header(
        &mut c,
        &Header {
            title: "TOPICS",
            subtitle: "Tickets by topic, last 7 days",
            number: &thousands(m.tickets as i64),
            badge,
            loud: false,
        },
    );

    let most = m.tags.first().map(|t| t.1).unwrap_or(0).max(1) as f64;
    for (i, (tag, tickets)) in m.tags.iter().take(5).enumerate() {
        frame::ranked_row(
            &mut c,
            i as i32,
            tag,
            &tickets.to_string(),
            *tickets as f64 / most,
        );
    }
    if m.tags.is_empty() {
        c.text(frame::LEFT, 86, frame::ROW, "No tagged tickets", BLACK);
    }

    frame::dark_panel(&mut c);
    c.text(PANEL_X, 87, LABEL, "TOP TOPIC", WHITE);
    match m.tags.first() {
        Some((tag, _)) => {
            let name = frame::ellipsize(tag, Font::sans_bold(16), 113);
            c.text(PANEL_X, 103, Font::sans_bold(16), &name, WHITE);
            let share = m.top_share_percent().map(percent0).unwrap_or_default();
            c.text(PANEL_X, 122, Font::sans_bold(24), &share, WHITE);
            c.text(PANEL_X, 149, NOTE, "of all tickets", WHITE);
        }
        None => {
            c.text(PANEL_X, 103, Font::sans_bold(16), "None", WHITE);
        }
    }
    frame::panel_rule(&mut c, 171);
    c.text(PANEL_X, 179, LABEL, "TICKETS A DAY", WHITE);
    let per_day = (m.tickets as f64 / 7.0).round() as i64;
    c.text(
        PANEL_X,
        198,
        Font::sans_bold(30),
        &per_day.to_string(),
        WHITE,
    );
    let before = (m.prev_tickets as f64 / 7.0).round() as i64;
    c.text(PANEL_X, 241, NOTE, &format!("{before} last week"), WHITE);

    frame::footer(&mut c, f);
    c
}
