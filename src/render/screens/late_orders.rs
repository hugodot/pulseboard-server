//! Screen 2: Late orders.

use crate::metrics::LateOrders;
use crate::render::canvas::{BLACK, Canvas, Rect, WHITE};
use crate::render::font::Font;
use crate::render::frame::{self, Frame, Header, LABEL, LEFT, NOTE, PANEL_X, SUBTITLE, Trend};

// `over_limit` is the warning to show in place of the subtitle when the
// shop's limit is passed: "Over your limit of 10".
pub fn render(m: &LateOrders, f: &Frame, over_limit: Option<&str>) -> Canvas {
    let mut c = Canvas::new();
    let change = m.change();
    let badge = match change {
        0 => (Trend::Flat, "same as yesterday".to_string()),
        n => (Trend::of(n as f64), format!("{} vs yesterday", n.abs())),
    };
    frame::header(
        &mut c,
        &Header {
            title: "LATE ORDERS",
            subtitle: over_limit.unwrap_or(&format!(
                "Paid, not shipped after {} day{}",
                m.handling_days,
                if m.handling_days == 1 { "" } else { "s" }
            )),
            number: &m.late.to_string(),
            badge: Some(badge),
        },
    );

    c.text(LEFT, 81, LABEL, "DAYS SINCE ORDERED", BLACK);
    for (i, label) in m.band_labels().iter().enumerate() {
        let share = if m.late > 0 {
            m.bands[i] as f64 / m.late as f64
        } else {
            0.0
        };
        frame::bar_row(
            &mut c,
            99 + 36 * i as i32,
            21,
            label,
            &m.bands[i].to_string(),
            share,
            223,
        );
    }
    c.fill(Rect::new(LEFT, 205, 223, 1), BLACK);
    c.text(LEFT, 211, LABEL, "WAITING TO SHIP", BLACK);
    c.text(140, 211, LABEL, "SHIPPED TODAY", BLACK);
    c.text(
        LEFT,
        229,
        Font::sans_bold(24),
        &m.waiting_to_ship.to_string(),
        BLACK,
    );
    c.text(
        140,
        229,
        Font::sans_bold(24),
        &m.shipped_today.to_string(),
        BLACK,
    );

    frame::dark_panel(&mut c);
    c.text(PANEL_X, 89, LABEL, "DUE OUT TODAY", WHITE);
    let due = m.due_today.to_string();
    let font = frame::fit(&due, &[50, 40, 33], 113);
    c.text(
        PANEL_X,
        104 + (50 - font.1 as i32) * 4 / 5,
        font,
        &due,
        WHITE,
    );
    c.text(
        PANEL_X,
        158,
        SUBTITLE,
        &format!("orders, by {}", m.cutoff),
        WHITE,
    );
    frame::panel_rule(&mut c, 184);
    c.text(PANEL_X, 193, LABEL, "OLDEST LATE", WHITE);
    match (m.oldest_days, &m.oldest_order) {
        (Some(days), Some(order)) => {
            let age = format!("{days} day{}", if days == 1 { "" } else { "s" });
            c.text(PANEL_X, 212, Font::sans_bold(26), &age, WHITE);
            let order = frame::ellipsize(&format!("order {order}"), NOTE, 113);
            c.text(PANEL_X, 240, NOTE, &order, WHITE);
        }
        _ => {
            c.text(PANEL_X, 212, Font::sans_bold(26), "None", WHITE);
        }
    }

    frame::footer(&mut c, f);
    c
}
