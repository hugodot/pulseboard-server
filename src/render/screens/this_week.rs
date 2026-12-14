//! Screen 6: This week. Sales per day against the seven days before.

use crate::metrics::ThisWeek;
use crate::metrics::format::{money, money_exact, percent1, thousands, weekday_long};
use crate::render::canvas::{BLACK, Canvas, Rect};
use crate::render::frame::{
    self, CHART_FLOOR, Frame, Header, LABEL, LEFT, Trend, WEEK_BAR_X, round_half_even,
};

const PLOT_H: f64 = 118.0;

pub fn render(m: &ThisWeek, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    let cur = m.currency.as_str();
    let badge = m
        .change_percent()
        .map(|p| (Trend::of(p), format!("{} vs LW", percent1(p.abs()))));
    frame::header(
        &mut c,
        &Header {
            title: "THIS WEEK",
            subtitle: "Sales per day, last 7 days",
            number: &money(m.total_cents(), cur),
            badge,
            loud: false,
        },
    );

    c.text(LEFT, 81, LABEL, "PER DAY", BLACK);
    c.fill(Rect::new(128, 83, 9, 9), BLACK);
    c.text(140, 81, LABEL, "LAST 7", BLACK);
    c.hatch(Rect::new(196, 83, 9, 9), 3);
    c.text(208, 81, LABEL, "BEFORE", BLACK);

    let top = m
        .days_cents
        .iter()
        .chain(m.prev_days_cents.iter())
        .copied()
        .max()
        .unwrap_or(0)
        .max(1) as f64;
    let rows = |cents: i64| round_half_even(cents as f64 / top * PLOT_H) as i32;
    for (i, x) in WEEK_BAR_X.iter().enumerate() {
        let before = rows(m.prev_days_cents[i]).max(1);
        c.hatch(Rect::new(*x, CHART_FLOOR - before, 10, before), 4);
        let now = rows(m.days_cents[i]).max(1);
        c.fill(Rect::new(x + 11, CHART_FLOOR - now, 12, now), BLACK);
    }
    frame::chart_floor(&mut c);
    frame::week_letters(&mut c, m.first_weekday);

    frame::divider(&mut c);
    let before = format!("{} before", thousands(m.prev_orders as i64));
    frame::stat(
        &mut c,
        81,
        "ORDERS",
        &thousands(m.orders as i64),
        Some(&before),
    );
    let average = m
        .average_order_cents()
        .map(|a| money_exact(a, cur))
        .unwrap_or_else(|| "–".into());
    frame::stat(&mut c, 141, "AVG ORDER", &average, None);
    let (best, cents) = m.best_day();
    frame::stat(
        &mut c,
        189,
        "BEST DAY",
        weekday_long(m.first_weekday + best as u8),
        Some(&money(cents, cur)),
    );

    frame::footer(&mut c, f);
    c
}
