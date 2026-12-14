//! Screen 12: Conversion. Visits that ended in an order, today.

use crate::metrics::Conversion;
use crate::metrics::format::{percent1, thousands, weekday_short};
use crate::render::canvas::{BLACK, Canvas};
use crate::render::frame::{self, Frame, Header, LABEL, LEFT, Trend};

pub fn render(m: &Conversion, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    let day = weekday_short(m.weekday);
    let badge = m.change_points().map(|p| {
        let rounded = (p.abs() * 10.0).round() / 10.0;
        if rounded == 0.0 {
            (Trend::Flat, format!("same as last {day}"))
        } else {
            (Trend::of(p), format!("{rounded:.1} pts vs LW"))
        }
    });
    frame::header(
        &mut c,
        &Header {
            title: "CONVERSION",
            subtitle: "Visits that ended in an order",
            number: &m.rate_percent().map(percent1).unwrap_or_else(|| "–".into()),
            badge,
            loud: false,
        },
    );

    c.text(LEFT, 81, LABEL, "WHERE VISITS CAME FROM", BLACK);
    let total = m.sessions.max(1) as f64;
    for (i, (channel, sessions)) in m.channels.iter().take(4).enumerate() {
        frame::bar_row(
            &mut c,
            99 + 36 * i as i32,
            21,
            channel,
            &thousands(*sessions as i64),
            *sessions as f64 / total,
            243,
        );
    }
    let shown: u32 = m.channels.iter().take(4).map(|c| c.1).sum();
    if m.sessions > shown {
        let rest = format!(
            "EVERYTHING ELSE: {}",
            thousands((m.sessions - shown) as i64)
        );
        c.text(LEFT, 241, LABEL, &rest, BLACK);
    }

    frame::divider(&mut c);
    let last_week = format!("{} last {day}", thousands(m.last_week_sessions as i64));
    frame::stat(
        &mut c,
        81,
        "VISITS",
        &thousands(m.sessions as i64),
        Some(&last_week),
    );
    let cart = m
        .add_to_cart_percent()
        .map(percent1)
        .unwrap_or_else(|| "–".into());
    frame::stat(&mut c, 141, "ADD TO CART", &cart, None);
    frame::stat(&mut c, 193, "ORDERS", &thousands(m.converted as i64), None);

    frame::footer(&mut c, f);
    c
}
