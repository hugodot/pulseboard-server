//! Support dashboard — "what our team resolved for you this week". This is the
//! differentiator: helpdesk data no competitor can show.

use crate::data::metrics::Metrics;
use crate::render::canvas::{BLACK, Canvas};
use crate::render::pack::SCREEN_BYTES;

pub fn render(shop: &str, metrics: &Metrics) -> [u8; SCREEN_BYTES] {
    let mut c = Canvas::new();

    c.draw_text(16, 16, &shop_label(shop), 2, BLACK);
    c.hline(16, 44, 368, BLACK);

    c.draw_text(16, 64, "RESOLVED THIS WEEK", 2, BLACK);
    c.draw_text(16, 96, &metrics.support_resolved_week.to_string(), 5, BLACK);

    c.draw_text(16, 184, "STILL OPEN", 2, BLACK);
    c.draw_text(16, 212, &metrics.support_open.to_string(), 5, BLACK);

    c.draw_text(16, 280, &metrics.updated_label, 1, BLACK);
    c.into_screen()
}

fn shop_label(shop: &str) -> String {
    shop.strip_suffix(".myshopify.com")
        .unwrap_or(shop)
        .to_ascii_uppercase()
}
