//! Screen 1: Sales today. A running total against the same weekday last week.

use crate::metrics::SalesToday;
use crate::metrics::format::{money, money_exact, percent1, weekday_long, weekday_short};
use crate::render::canvas::{BLACK, Canvas, Rect};
use crate::render::font::Font;
use crate::render::frame::{self, Frame, Header, LABEL, LEFT, NOTE, Trend};

/// Chart geometry: hour 0 is at x = 24 and each hour is 9.5 pixels wide.
const X0: f64 = 24.0;
const HOUR_W: f64 = 9.5;
const BASELINE: i32 = 229;
const PLOT_H: f64 = 116.0;

fn x_at(hour: f64) -> i32 {
    (X0 + HOUR_W * hour).round() as i32
}

pub fn render(m: &SalesToday, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    let day = weekday_short(m.weekday);
    let cur = m.currency.as_str();

    let badge = m
        .change_percent()
        .map(|p| (Trend::of(p), format!("{} vs last {day}", percent1(p.abs()))));
    frame::header(
        &mut c,
        &Header {
            title: "SALES TODAY",
            subtitle: &format!("So far today vs last {}", weekday_long(m.weekday)),
            number: &money(m.sales_cents, cur),
            badge,
            loud: false,
        },
    );

    chart(&mut c, m, day);

    frame::divider(&mut c);
    let last_week_orders = format!("{} last {day}", m.last_week_to_now_orders);
    frame::stat(
        &mut c,
        81,
        "ORDERS",
        &m.orders.to_string(),
        Some(&last_week_orders),
    );
    let average = m
        .average_order_cents()
        .map(|a| money_exact(a, cur))
        .unwrap_or_else(|| "–".into());
    frame::stat(&mut c, 141, "AVG ORDER", &average, None);
    let pace = m
        .on_pace_for_cents()
        .map(|p| money(p, cur))
        .unwrap_or_else(|| "–".into());
    let last_week_total = format!("{} last {day}", money(m.last_week_total_cents, cur));
    frame::stat(&mut c, 189, "ON PACE FOR", &pace, Some(&last_week_total));

    frame::footer(&mut c, f);
    c
}

fn chart(c: &mut Canvas, m: &SalesToday, day: &str) {
    // Legend.
    c.text(LEFT, 81, LABEL, "TODAY", BLACK);
    c.fill(Rect::new(54, 87, 19, 3), BLACK);
    c.text(
        84,
        81,
        LABEL,
        &format!("LAST {}", day.to_uppercase()),
        BLACK,
    );
    for x in [145, 152, 159] {
        c.fill(Rect::new(x, 88, 4, 1), BLACK);
    }
    c.text(175, 81, LABEL, "PACE", BLACK);
    for x in [208, 212, 216, 220, 224] {
        c.fill(Rect::new(x, 87, 2, 2), BLACK);
    }

    // Axis and hour labels.
    c.fill(Rect::new(LEFT, BASELINE, 241, 2), BLACK);
    for hour in [0, 6, 12, 18, 24] {
        c.text(
            x_at(hour as f64) - 7,
            235,
            NOTE,
            &format!("{hour:02}"),
            BLACK,
        );
    }

    let pace_total = m.on_pace_for_cents().unwrap_or(0);
    let top = pace_total
        .max(m.last_week_total_cents)
        .max(m.sales_cents)
        .max(1) as f64;
    let y_at = |cents: i64| BASELINE - (cents as f64 / top * PLOT_H).round() as i32;

    // Last week: a dashed line across the whole day.
    let mut points = vec![(x_at(0.0), y_at(0))];
    for (i, &cents) in m.last_week_by_hour_cents.iter().enumerate() {
        points.push((x_at(i as f64 + 1.0), y_at(cents)));
    }
    let mut phase = 0;
    for pair in points.windows(2) {
        c.dashed_line(
            pair[0].0, pair[0].1, pair[1].0, pair[1].1, 4, 2, &mut phase, BLACK,
        );
    }

    let now_x = x_at(m.now_hour);
    let now_y = y_at(m.sales_cents);

    // Pace: dots from now to the end of the day.
    if m.last_week_to_now_cents > 0 {
        let mut pace = vec![(now_x, now_y)];
        for (i, &cents) in m.last_week_by_hour_cents.iter().enumerate() {
            let hour = i as f64 + 1.0;
            if hour > m.now_hour
                && let Some(p) = m.pace_at_hour_cents(cents)
            {
                pace.push((x_at(hour), y_at(p)));
            }
        }
        for pair in pace.windows(2) {
            let (x0, y0, x1, y1) = (pair[0].0, pair[0].1, pair[1].0, pair[1].1);
            for x in x0..=x1 {
                if (x - now_x).rem_euclid(4) == 0 && x1 > x0 {
                    let y = y0 + (y1 - y0) * (x - x0) / (x1 - x0);
                    c.fill(Rect::new(x, y, 2, 2), BLACK);
                }
            }
        }
    }

    // Today: a thick line up to now.
    let mut today = vec![(x_at(0.0), y_at(0))];
    for (i, &cents) in m.today_by_hour_cents.iter().enumerate() {
        let hour = i as f64 + 1.0;
        if hour < m.now_hour {
            today.push((x_at(hour), y_at(cents)));
        }
    }
    today.push((now_x, now_y));
    for pair in today.windows(2) {
        c.thick_line(pair[0].0, pair[0].1, pair[1].0, pair[1].1, 3, BLACK);
    }

    // Now: a dot, and a dotted drop to the axis.
    c.disc(now_x, now_y, 4, BLACK);
    let mut y = now_y + 6;
    while y + 1 < BASELINE - 2 {
        c.fill(Rect::new(now_x - 1, y, 1, 2), BLACK);
        y += 4;
    }
    c.text_center(now_x, 248, Font::mono_bold(10), "NOW", BLACK);
}
