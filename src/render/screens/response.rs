//! Screen 4: Response. Time to a first reply, and who is still waiting.

use crate::metrics::Response;
use crate::metrics::format::{duration, percent0};
use crate::render::canvas::{BLACK, Canvas, WHITE};
use crate::render::font::Font;
use crate::render::frame::{self, Frame, Header, LABEL, LEFT, PANEL_X, SUBTITLE, Trend};

const BANDS: [&str; 4] = [
    "Under 1 hour",
    "1 to 4 hours",
    "4 to 8 hours",
    "Over 8 hours",
];

fn goal(minutes: u32) -> String {
    if minutes.is_multiple_of(60) {
        format!("{}h", minutes / 60)
    } else {
        duration(minutes as i64 * 60)
    }
}

// `over_limit` is the warning to show in place of the subtitle when the
// shop's limit is passed: "Over your limit of 10".
pub fn render(m: &Response, f: &Frame, over_limit: Option<&str>) -> Canvas {
    let mut c = Canvas::new();
    let badge = m.change_secs().map(|secs| {
        let amount = duration(secs.abs());
        match secs {
            0 => (Trend::Flat, "same as yesterday".to_string()),
            s if s < 0 => (Trend::Down, format!("{amount} faster")),
            _ => (Trend::Up, format!("{amount} slower")),
        }
    });
    frame::header(
        &mut c,
        &Header {
            title: "RESPONSE",
            subtitle: over_limit.unwrap_or(&format!(
                "First reply time today, goal {}",
                goal(m.goal_minutes)
            )),
            number: &m
                .median_first_reply_secs
                .map(duration)
                .unwrap_or_else(|| "–".into()),
            badge,
        },
    );

    let total = m.waiting_total();
    c.text(LEFT, 81, LABEL, "WAITING FOR A REPLY", BLACK);
    c.text_right(236, 81, LABEL, &format!("{total} OPEN"), BLACK);
    for (i, label) in BANDS.iter().enumerate() {
        let share = if total > 0 {
            m.waiting[i] as f64 / total as f64
        } else {
            0.0
        };
        frame::bar_row(
            &mut c,
            102 + 38 * i as i32,
            21,
            label,
            &m.waiting[i].to_string(),
            share,
            223,
        );
    }

    frame::dark_panel(&mut c);
    c.text(PANEL_X, 89, LABEL, "OLDEST WAIT", WHITE);
    match m.oldest_wait_secs {
        Some(secs) => {
            let wait = duration(secs);
            let font = frame::fit(&wait, &[26, 24, 21], 113);
            c.text(PANEL_X, 107, font, &wait, WHITE);
            if let Some(subject) = &m.oldest_subject {
                let quoted = format!("“{}”", subject.trim());
                for (i, line) in frame::wrap(&quoted, SUBTITLE, 113, 2).iter().enumerate() {
                    c.text(PANEL_X, 138 + 16 * i as i32, SUBTITLE, line, WHITE);
                }
            }
        }
        None => {
            c.text(PANEL_X, 107, Font::sans_bold(26), "None", WHITE);
            c.text(PANEL_X, 138, SUBTITLE, "Nobody is waiting", WHITE);
        }
    }
    frame::panel_rule(&mut c, 182);
    c.text(PANEL_X, 191, LABEL, "REPLIED IN 1H", WHITE);
    let share = m
        .replied_within_hour_percent
        .map(percent0)
        .unwrap_or_else(|| "–".into());
    c.text(PANEL_X, 208, Font::sans_bold(30), &share, WHITE);
    c.text(PANEL_X, 241, Font::mono(10), "of tickets today", WHITE);

    frame::footer(&mut c, f);
    c
}
