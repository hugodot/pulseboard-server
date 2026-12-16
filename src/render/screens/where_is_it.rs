//! Screen 3: Where is it? Tickets asking where an order is.

use crate::metrics::WhereIsIt;
use crate::metrics::format::{percent0, weekday_letter, weekday_short};
use crate::render::canvas::{BLACK, Canvas, Rect};
use crate::render::frame::{self, CHART_FLOOR, Frame, Header, LABEL, LEFT, NOTE, Trend, round_half_even};

const BAR_W: i32 = 21;
const PLOT_H: f64 = 112.0;

// `over_limit` is the warning to show in place of the subtitle when the
// shop's limit is passed: "Over your limit of 10".
pub fn render(m: &WhereIsIt, f: &Frame, over_limit: Option<&str>) -> Canvas {
    let mut c = Canvas::new();
    let day = weekday_short(m.weekday);
    let badge = match m.change() {
        0 => (Trend::Flat, format!("same as last {day}")),
        n => (Trend::of(n as f64), format!("{} vs last {day}", n.abs())),
    };
    frame::header(
        &mut c,
        &Header {
            title: "WHERE IS IT?",
            subtitle: over_limit.unwrap_or("Where is my order? tickets today"),
            number: &m.today.to_string(),
            badge: Some(badge),
        },
    );

    // Legend.
    let average = m.average();
    c.text(LEFT, 81, LABEL, "TICKETS PER DAY", BLACK);
    c.dashed_hline(140, 157, 88, 3, 2, BLACK);
    c.text(
        160,
        81,
        LABEL,
        &format!("AVG {}", average.round() as i64),
        BLACK,
    );
    c.hatch(Rect::new(214, 83, 9, 9), 3);
    c.text(226, 81, LABEL, "NOW", BLACK);

    let top = m
        .per_day
        .iter()
        .copied()
        .max()
        .unwrap_or(0)
        .max(m.today)
        .max(1) as f64;
    let rows = |n: f64| round_half_even(n / top * PLOT_H) as i32;

    // The average, behind the bars, up to the line that sets today apart.
    c.dashed_hline(16, 222, CHART_FLOOR - 1 - rows(average), 4, 3, BLACK);
    c.dashed_vline(225, 104, CHART_FLOOR, 2, 3, BLACK);

    // Seven full days, then today so far. The first of the seven is the same
    // weekday as today.
    for (i, &n) in m.per_day.iter().enumerate() {
        let x = 21 + 30 * i as i32;
        let h = rows(n as f64) + 1;
        c.fill(Rect::new(x, CHART_FLOOR - h, BAR_W, h), BLACK);
        c.text(x + 6, 237, NOTE, weekday_letter(m.weekday + i as u8), BLACK);
    }
    let h = rows(m.today as f64) + 1;
    c.hatch(Rect::new(231, CHART_FLOOR - h, BAR_W, h), 4);
    c.text(237, 237, NOTE, weekday_letter(m.weekday), BLACK);
    frame::chart_floor(&mut c);

    frame::divider(&mut c);
    frame::stat(
        &mut c,
        81,
        "UNANSWERED",
        &m.unanswered.to_string(),
        Some("need a reply"),
    );
    frame::stat(
        &mut c,
        141,
        "LATE TO SHIP",
        &m.late_to_ship.to_string(),
        None,
    );
    let share = m
        .share_percent()
        .map(percent0)
        .unwrap_or_else(|| "–".into());
    frame::stat(&mut c, 193, "OF ALL TICKETS", &share, None);

    frame::footer(&mut c, f);
    c
}
