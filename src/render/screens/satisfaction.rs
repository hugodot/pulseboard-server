//! Screen 9: Satisfaction. Support ratings by stars.

use crate::metrics::Satisfaction;
use crate::render::canvas::{BLACK, Canvas, WHITE};
use crate::render::font::Font;
use crate::render::frame::{self, Frame, Header, LABEL, LEFT, NOTE, PANEL_X, SUBTITLE, Trend};

// `over_limit` is the warning to show in place of the subtitle when the
// shop's limit is passed: "Over your limit of 10".
pub fn render(m: &Satisfaction, f: &Frame, over_limit: Option<&str>) -> Canvas {
    let mut c = Canvas::new();
    let badge = m.change().map(|d| {
        if d == 0.0 {
            (Trend::Flat, "same as LW".to_string())
        } else {
            (Trend::of(d), format!("{:.1} vs LW", d.abs()))
        }
    });
    frame::header(
        &mut c,
        &Header {
            title: "SATISFACTION",
            subtitle: over_limit.unwrap_or("Support ratings, last 7 days"),
            number: &m
                .average()
                .map(|a| format!("{a:.1}/5"))
                .unwrap_or_else(|| "–".into()),
            badge,
        },
    );

    let surveys = m.surveys();
    c.text(LEFT, 81, LABEL, "RATINGS", BLACK);
    c.text_right(236, 81, LABEL, &format!("{surveys} ANSWERED"), BLACK);
    for (row, stars) in (1..=5usize).rev().enumerate() {
        let n = m.by_star[stars - 1];
        let label = format!("{stars} star{}", if stars == 1 { "" } else { "s" });
        let share = if surveys > 0 {
            n as f64 / surveys as f64
        } else {
            0.0
        };
        frame::bar_row(
            &mut c,
            97 + 31 * row as i32,
            20,
            &label,
            &n.to_string(),
            share,
            223,
        );
    }

    frame::dark_panel(&mut c);
    c.text(PANEL_X, 89, LABEL, "LOW RATINGS", WHITE);
    let low = m.low_ratings();
    c.text(PANEL_X, 104, Font::sans_bold(50), &low.to_string(), WHITE);
    c.text(PANEL_X, 158, SUBTITLE, "1 or 2 stars", WHITE);
    frame::panel_rule(&mut c, 184);
    c.text(PANEL_X, 193, LABEL, "TOP COMPLAINT", WHITE);
    match &m.top_low_tag {
        Some((tag, tickets)) => {
            let font = Font::sans_bold(16);
            for (i, line) in frame::wrap(tag, font, 113, 1).iter().enumerate() {
                c.text(PANEL_X, 212 + 18 * i as i32, font, line, WHITE);
            }
            c.text(
                PANEL_X,
                240,
                NOTE,
                &format!("{tickets} of {low} tickets"),
                WHITE,
            );
        }
        None => {
            c.text(PANEL_X, 212, Font::sans_bold(16), "None", WHITE);
        }
    }

    frame::footer(&mut c, f);
    c
}
