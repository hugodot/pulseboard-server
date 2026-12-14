//! Screen 8: how many orders come from customers who have bought before.

use serde::{Deserialize, Serialize};

use crate::data::warehouse::{Param, Warehouse};
use crate::db::shops::Shop;
use crate::error::Result;
use crate::metrics::TimeFrame;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Customers {
    /// `(returning, new)` orders per day for seven complete days, oldest
    /// first. Guest checkouts count as new.
    pub per_day: [(u32, u32); 7],
    /// Weekday of the first day, Monday = 0.
    pub first_weekday: u8,
    pub returning_sales_cents: i64,
    pub new_sales_cents: i64,
    /// The seven days before: returning orders and all orders.
    pub prev_returning: u32,
    pub prev_orders: u32,
    pub currency: String,
}

impl Customers {
    pub fn returning(&self) -> u32 {
        self.per_day.iter().map(|d| d.0).sum()
    }

    pub fn new_orders(&self) -> u32 {
        self.per_day.iter().map(|d| d.1).sum()
    }

    pub fn orders(&self) -> u32 {
        self.returning() + self.new_orders()
    }

    pub fn share_percent(&self) -> Option<f64> {
        (self.orders() > 0).then(|| self.returning() as f64 / self.orders() as f64 * 100.0)
    }

    pub fn prev_share_percent(&self) -> Option<f64> {
        (self.prev_orders > 0).then(|| self.prev_returning as f64 / self.prev_orders as f64 * 100.0)
    }

    pub fn change_points(&self) -> Option<f64> {
        Some(self.share_percent()? - self.prev_share_percent()?)
    }

    pub fn returning_average_cents(&self) -> Option<i64> {
        (self.returning() > 0)
            .then(|| (self.returning_sales_cents as f64 / self.returning() as f64).round() as i64)
    }

    pub fn new_average_cents(&self) -> Option<i64> {
        (self.new_orders() > 0)
            .then(|| (self.new_sales_cents as f64 / self.new_orders() as f64).round() as i64)
    }

    pub fn example() -> Self {
        Self {
            per_day: [
                (33, 55),
                (27, 43),
                (28, 44),
                (19, 29),
                (17, 27),
                (56, 94),
                (53, 87),
            ],
            first_weekday: 2,
            returning_sales_cents: 2_123_000,
            new_sales_cents: 2_769_000,
            prev_returning: 207,
            prev_orders: 590,
            currency: "USD".into(),
        }
    }
}

impl Customers {
    pub async fn compute(w: &dyn Warehouse, shop: &Shop, f: &TimeFrame) -> Result<Self> {
        let params: [Param; 2] = [f.prev_week_start().into(), f.today_start().into()];
        let rows = w
            .query(shop, include_str!("sql/customers.sql"), &params)
            .await?;
        let mut m = Customers {
            per_day: [(0, 0); 7],
            first_weekday: f.weekday_of(-7),
            returning_sales_cents: 0,
            new_sales_cents: 0,
            prev_returning: 0,
            prev_orders: 0,
            currency: shop.currency.clone(),
        };
        for row in &rows {
            let returning = row.flag("is_returning")?;
            let cents = row.cents("total_price")?;
            match f.day_offset(row.time("processed_at")?) {
                day @ -7..=-1 => {
                    let slot = &mut m.per_day[(day + 7) as usize];
                    if returning {
                        slot.0 += 1;
                        m.returning_sales_cents += cents;
                    } else {
                        slot.1 += 1;
                        m.new_sales_cents += cents;
                    }
                }
                -14..=-8 => {
                    m.prev_orders += 1;
                    m.prev_returning += returning as u32;
                }
                _ => {}
            }
        }
        Ok(m)
    }
}
