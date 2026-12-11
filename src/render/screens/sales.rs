//! Sales dashboard for a paired shop.

use crate::data::metrics::Metrics;
use crate::render::canvas::{BLACK, Canvas};
use crate::render::pack::SCREEN_BYTES;

pub fn render(shop: &str, metrics: &Metrics) -> [u8; SCREEN_BYTES] {
    let mut c = Canvas::new();

    c.draw_text(16, 16, &shop_label(shop), 2, BLACK);
    c.hline(16, 44, 368, BLACK);

    c.draw_text(16, 64, "TODAY", 2, BLACK);
    c.draw_text(16, 96, &metrics.revenue_today_label(), 5, BLACK);

    c.draw_text(16, 184, "ORDERS", 2, BLACK);
    c.draw_text(16, 212, &metrics.orders_today.to_string(), 5, BLACK);

    c.draw_text(16, 280, &metrics.updated_label, 1, BLACK);
    c.into_screen()
}

/// Shop domain, uppercased and trimmed of the `.myshopify.com` suffix, since
/// the font is uppercase-only.
fn shop_label(shop: &str) -> String {
    shop.strip_suffix(".myshopify.com")
        .unwrap_or(shop)
        .to_ascii_uppercase()
}
