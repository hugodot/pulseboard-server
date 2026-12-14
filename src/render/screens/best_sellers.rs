//! Screen 7: Best sellers. Top five products by units.

use crate::metrics::format::percent0;
use crate::metrics::{BestSellers, Seller};
use crate::render::canvas::{BLACK, Canvas, WHITE};
use crate::render::font::Font;
use crate::render::frame::{self, Frame, Header, LABEL, NOTE, PANEL_X, Trend};

fn mover(c: &mut Canvas, y: i32, label: &str, seller: Option<&Seller>, trend: Trend) {
    c.text(PANEL_X, y, LABEL, label, WHITE);
    let Some(seller) = seller else {
        c.text(PANEL_X, y + 16, Font::sans_bold(16), "None", WHITE);
        return;
    };
    let name = frame::ellipsize(&seller.name, Font::sans_bold(16), 113);
    c.text(PANEL_X, y + 16, Font::sans_bold(16), &name, WHITE);
    frame::panel_arrow(c, y + 41, trend);
    let change = seller
        .change_percent()
        .map(|p| percent0(p.abs()))
        .unwrap_or_default();
    c.text(PANEL_X + 14, y + 35, Font::sans_bold(24), &change, WHITE);
    c.text(
        PANEL_X,
        y + 62,
        NOTE,
        &format!("{} last week", seller.last_week_units),
        WHITE,
    );
}

pub fn render(m: &BestSellers, f: &Frame) -> Canvas {
    let mut c = Canvas::new();
    let badge = m
        .change_percent()
        .map(|p| (Trend::of(p), format!("{} vs LW", percent0(p.abs()))));
    frame::header(
        &mut c,
        &Header {
            title: "BEST SELLERS",
            subtitle: "Top 5 by units, last 7 days",
            number: &m.units().to_string(),
            badge,
            loud: false,
        },
    );

    let most = m.top.first().map(|s| s.units).unwrap_or(0).max(1) as f64;
    for (i, seller) in m.top.iter().take(5).enumerate() {
        frame::ranked_row(
            &mut c,
            i as i32,
            &seller.name,
            &seller.units.to_string(),
            seller.units as f64 / most,
        );
    }
    if m.top.is_empty() {
        c.text(frame::LEFT, 86, frame::ROW, "Nothing sold this week", BLACK);
    }

    frame::dark_panel(&mut c);
    mover(&mut c, 87, "BIGGEST RISE", m.biggest_rise(), Trend::Up);
    frame::panel_rule(&mut c, 171);
    mover(&mut c, 179, "BIGGEST DROP", m.biggest_drop(), Trend::Down);

    frame::footer(&mut c, f);
    c
}
