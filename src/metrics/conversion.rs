//! Screen 12: the share of store visits that end in an order, from Shopify's
//! own analytics.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Conversion {
    /// Sessions so far today, and how many ended in an order.
    pub sessions: u32,
    pub converted: u32,
    /// The same weekday last week, up to the same time of day.
    pub last_week_sessions: u32,
    pub last_week_converted: u32,
    /// Sessions today that added something to the cart.
    pub added_to_cart: u32,
    /// Where today's sessions came from, most first.
    pub channels: Vec<(String, u32)>,
    /// Today's weekday, Monday = 0.
    pub weekday: u8,
}

impl Conversion {
    pub fn rate_percent(&self) -> Option<f64> {
        (self.sessions > 0).then(|| self.converted as f64 / self.sessions as f64 * 100.0)
    }

    pub fn last_week_rate_percent(&self) -> Option<f64> {
        (self.last_week_sessions > 0)
            .then(|| self.last_week_converted as f64 / self.last_week_sessions as f64 * 100.0)
    }

    pub fn change_points(&self) -> Option<f64> {
        Some(self.rate_percent()? - self.last_week_rate_percent()?)
    }

    pub fn add_to_cart_percent(&self) -> Option<f64> {
        (self.sessions > 0).then(|| self.added_to_cart as f64 / self.sessions as f64 * 100.0)
    }

    pub fn example() -> Self {
        Self {
            sessions: 1960,
            converted: 49,
            last_week_sessions: 1900,
            last_week_converted: 44,
            added_to_cart: 172,
            channels: vec![
                ("Direct".into(), 610),
                ("Organic search".into(), 520),
                ("Paid social".into(), 430),
                ("Email".into(), 240),
                ("Paid search".into(), 160),
            ],
            weekday: 2,
        }
    }
}
