//! Screen 6: sales per day for the last seven complete days, against the
//! seven before.

use serde::{Deserialize, Serialize};

use crate::db::shops::Shop;
use crate::metrics::TimeFrame;
use crate::metrics::orders::DailyOrders;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThisWeek {
    /// Sales per day in cents, oldest first.
    pub days_cents: [i64; 7],
    /// The seven days before those, oldest first.
    pub prev_days_cents: [i64; 7],
    /// Weekday of the first day, Monday = 0.
    pub first_weekday: u8,
    pub orders: u32,
    pub prev_orders: u32,
    pub currency: String,
}

impl ThisWeek {
    pub fn total_cents(&self) -> i64 {
        self.days_cents.iter().sum()
    }

    pub fn prev_total_cents(&self) -> i64 {
        self.prev_days_cents.iter().sum()
    }

    pub fn change_percent(&self) -> Option<f64> {
        let prev = self.prev_total_cents();
        (prev > 0).then(|| (self.total_cents() as f64 / prev as f64 - 1.0) * 100.0)
    }

    pub fn average_order_cents(&self) -> Option<i64> {
        (self.orders > 0).then(|| (self.total_cents() as f64 / self.orders as f64).round() as i64)
    }

    /// Index and sales of the best of the seven days.
    pub fn best_day(&self) -> (usize, i64) {
        let mut best = (0, self.days_cents[0]);
        for (i, &cents) in self.days_cents.iter().enumerate() {
            if cents > best.1 {
                best = (i, cents);
            }
        }
        best
    }

    pub fn example() -> Self {
        Self {
            days_cents: [6960, 5530, 5690, 3790, 3480, 12000, 11470].map(|d| d * 100),
            prev_days_cents: [6620, 6180, 8940, 6410, 5820, 6890, 5490].map(|d| d * 100),
            first_weekday: 2,
            orders: 612,
            prev_orders: 590,
            currency: "USD".into(),
        }
    }
}

impl ThisWeek {
    pub fn compute(shop: &Shop, f: &TimeFrame, daily: &DailyOrders) -> Self {
        ThisWeek {
            days_cents: daily.week_sales(),
            prev_days_cents: daily.prev_week_sales(),
            first_weekday: f.weekday_of(-7),
            orders: daily.week_orders(),
            prev_orders: daily.prev_week_orders(),
            currency: shop.currency.clone(),
        }
    }
}
