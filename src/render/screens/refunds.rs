//! Screen 5: Refunds over the last seven days.

use crate::metrics::Refunds;
use crate::metrics::format::{money, percent1};
use crate::render::canvas::{BLACK, Canvas};
use crate::render::frame::{self, Frame, Header, LABEL, LEFT, Trend};

// `over_limit` is the warning to show in place of the subtitle when the
// shop's limit is passed: "Over your limit of 10".
pub fn render(m: &Refunds, f: &Frame, over_limit: Option<&str>) -> Canvas {
    let mut c = Canvas::new();
    let badge = m.change_points().map(|p| {
        let rounded = (p.abs() * 10.0).round() / 10.0;
        if rounded == 0.0 {
            (Trend::Flat, "same as LW".to_string())
        } else {
            (Trend::of(p), format!("{rounded:.1} pts vs LW"))
        }
    });
    frame::header(
        &mut c,
        &Header {
            title: "REFUNDS",
            subtitle: over_limit.unwrap_or("Orders refunded, last 7 days"),
            number: &m.rate_percent().map(percent1).unwrap_or_else(|| "–".into()),
            badge,
        },
    );

    c.text(LEFT, 81, LABEL, "MOST REFUNDED ITEMS", BLACK);
    let most = m.top_items.first().map(|i| i.1).unwrap_or(0).max(1) as f64;
    for (i, (name, units)) in m.top_items.iter().take(4).enumerate() {
        frame::bar_row(
            &mut c,
            99 + 36 * i as i32,
            21,
            name,
            &units.to_string(),
            *units as f64 / most,
            243,
        );
    }
    if m.top_items.is_empty() {
        c.text(LEFT, 99, frame::ROW, "No refunds this week", BLACK);
    }
    c.text(
        LEFT,
        241,
        LABEL,
        &format!("FULL REFUNDS: {} OF {}", m.full_refunds, m.refunded_orders),
        BLACK,
    );

    frame::divider(&mut c);
    let of_orders = format!("of {} orders", m.orders);
    frame::stat(
        &mut c,
        81,
        "REFUNDED",
        &m.refunded_orders.to_string(),
        Some(&of_orders),
    );
    frame::stat(
        &mut c,
        141,
        "AMOUNT",
        &money(m.refunded_cents, &m.currency),
        None,
    );
    let share = m
        .share_of_sales_percent()
        .map(percent1)
        .unwrap_or_else(|| "–".into());
    frame::stat(&mut c, 193, "OF SALES", &share, None);

    frame::footer(&mut c, f);
    c
}
