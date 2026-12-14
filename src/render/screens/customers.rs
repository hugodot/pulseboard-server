//! Screen 8: Customers. Returning against new, per day.

use crate::metrics::Customers;
use crate::metrics::format::{money, percent0};
use crate::render::canvas::{BLACK, Canvas, Rect};
use crate::render::frame::{
    self, CHART_FLOOR, Frame, Header, LABEL, LEFT, Trend, WEEK_BAR_W, WEEK_BAR_X, round_half_even,
};

const PLOT_H: f64 = 118.0;

pub fn render(m: &Customers, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    let cur = m.currency.as_str();
    let badge = m.change_points().map(|p| {
        let rounded = p.abs().round() as i64;
        if rounded == 0 {
            (Trend::Flat, "same as LW".to_string())
        } else {
            (Trend::of(p), format!("{rounded} pts vs LW"))
        }
    });
    frame::header(
        &mut c,
        &Header {
            title: "CUSTOMERS",
            subtitle: "Orders from returning customers",
            number: &m
                .share_percent()
                .map(percent0)
                .unwrap_or_else(|| "–".into()),
            badge,
            loud: false,
        },
    );

    c.text(LEFT, 81, LABEL, "ORDERS PER DAY", BLACK);
    c.fill(Rect::new(128, 83, 9, 9), BLACK);
    c.text(140, 81, LABEL, "RETURNING", BLACK);
    c.hatch(Rect::new(210, 83, 9, 9), 3);
    c.text(222, 81, LABEL, "NEW", BLACK);

    let top = m
        .per_day
        .iter()
        .map(|d| d.0 + d.1)
        .max()
        .unwrap_or(0)
        .max(1) as f64;
    let rows = |n: u32| round_half_even(n as f64 / top * PLOT_H) as i32;
    for (i, x) in WEEK_BAR_X.iter().enumerate() {
        let (returning, new) = m.per_day[i];
        let all = rows(returning + new);
        if all > 0 {
            c.hatch(Rect::new(*x, CHART_FLOOR - all, WEEK_BAR_W, all), 4);
        }
        let solid = rows(returning);
        c.fill(Rect::new(*x, CHART_FLOOR - solid, WEEK_BAR_W, solid), BLACK);
    }
    frame::chart_floor(&mut c);
    frame::week_letters(&mut c, m.first_weekday);

    frame::divider(&mut c);
    let note = |cents: Option<i64>| cents.map(|a| format!("avg order {}", money(a, cur)));
    frame::stat(
        &mut c,
        81,
        "RETURNING",
        &m.returning().to_string(),
        note(m.returning_average_cents()).as_deref(),
    );
    frame::stat(
        &mut c,
        141,
        "NEW",
        &m.new_orders().to_string(),
        note(m.new_average_cents()).as_deref(),
    );
    frame::stat(&mut c, 201, "ORDERS", &m.orders().to_string(), None);

    frame::footer(&mut c, f);
    c
}
