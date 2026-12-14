//! Screen 11: Ad return. Sales per dollar of ads, blended across networks.

use crate::metrics::AdReturn;
use crate::metrics::format::{currency_symbol, money, money_exact};
use crate::render::canvas::{BLACK, Canvas, Rect};
use crate::render::frame::{
    self, CHART_FLOOR, Frame, Header, LABEL, LEFT, Trend, WEEK_BAR_W, WEEK_BAR_X, round_half_even,
};

const PLOT_H: f64 = 118.0;

fn times(ratio: f64) -> String {
    format!("{ratio:.1}x")
}

pub fn render(m: &AdReturn, f: &Frame, loud: bool) -> Canvas {
    let mut c = Canvas::new();
    let cur = m.currency.as_str();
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
            title: "AD RETURN",
            subtitle: &format!("Sales per {}1 of ads, last 7 days", currency_symbol(cur)),
            number: &m.ratio().map(times).unwrap_or_else(|| "–".into()),
            badge,
            loud,
        },
    );

    c.text(LEFT, 81, LABEL, "RETURN PER DAY", BLACK);
    c.dashed_hline(140, 157, 88, 3, 2, BLACK);
    c.text(
        160,
        81,
        LABEL,
        &format!("TARGET {}", times(m.target)),
        BLACK,
    );

    let best = (0..7).filter_map(|i| m.day_ratio(i)).fold(0.0, f64::max);
    let top = best.max(m.target * 1.15).max(0.1);
    let rows = |ratio: f64| round_half_even(ratio / top * PLOT_H) as i32;
    c.dashed_hline(16, 256, CHART_FLOOR - 1 - rows(m.target), 4, 3, BLACK);
    for (i, x) in WEEK_BAR_X.iter().enumerate() {
        if let Some(ratio) = m.day_ratio(i) {
            let h = rows(ratio).max(1);
            c.fill(Rect::new(*x, CHART_FLOOR - h, WEEK_BAR_W, h), BLACK);
        }
    }
    frame::chart_floor(&mut c);
    frame::week_letters(&mut c, m.first_weekday);

    frame::divider(&mut c);
    frame::stat(
        &mut c,
        81,
        "AD SPEND",
        &money(m.spend_cents(), cur),
        Some("Meta + Google"),
    );
    frame::stat(&mut c, 141, "SALES", &money(m.sales_cents(), cur), None);
    let cost = m
        .cost_per_new_customer_cents()
        .map(|cents| money_exact(cents, cur))
        .unwrap_or_else(|| "–".into());
    frame::stat(&mut c, 189, "NEW CUSTOMER", &cost, Some("ad cost each"));

    frame::footer(&mut c, f);
    c
}
