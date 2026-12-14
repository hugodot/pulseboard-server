//! Screen 11: sales per dollar of advertising, blended across Meta and
//! Google: all Shopify sales divided by all ad spend for the same days.

use serde::{Deserialize, Serialize};

use crate::db::shops::Shop;
use crate::metrics::TimeFrame;
use crate::metrics::orders::DailyOrders;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdReturn {
    /// `(sales, ad spend)` in cents per day for seven complete days, oldest
    /// first.
    pub days: [(i64, i64); 7],
    /// Weekday of the first day, Monday = 0.
    pub first_weekday: u8,
    pub prev_sales_cents: i64,
    pub prev_spend_cents: i64,
    /// The shop's target return, `4.0`.
    pub target: f64,
    /// Orders from first-time customers in the seven days.
    pub new_customers: u32,
    pub currency: String,
}

impl AdReturn {
    pub fn sales_cents(&self) -> i64 {
        self.days.iter().map(|d| d.0).sum()
    }

    pub fn spend_cents(&self) -> i64 {
        self.days.iter().map(|d| d.1).sum()
    }

    pub fn ratio(&self) -> Option<f64> {
        let spend = self.spend_cents();
        (spend > 0).then(|| self.sales_cents() as f64 / spend as f64)
    }

    pub fn prev_ratio(&self) -> Option<f64> {
        (self.prev_spend_cents > 0)
            .then(|| self.prev_sales_cents as f64 / self.prev_spend_cents as f64)
    }

    /// Change in the return, compared at one decimal as it is shown.
    pub fn change(&self) -> Option<f64> {
        let round1 = |v: f64| (v * 10.0).round() / 10.0;
        Some(round1(round1(self.ratio()?) - round1(self.prev_ratio()?)))
    }

    /// Return for one day. `None` on a day with no spend.
    pub fn day_ratio(&self, i: usize) -> Option<f64> {
        let (sales, spend) = self.days[i];
        (spend > 0).then(|| sales as f64 / spend as f64)
    }

    pub fn cost_per_new_customer_cents(&self) -> Option<i64> {
        (self.new_customers > 0)
            .then(|| (self.spend_cents() as f64 / self.new_customers as f64).round() as i64)
    }

    pub fn example() -> Self {
        let sales = [6960, 5530, 5690, 3790, 3480, 12000, 11470];
        let spend = [1590, 1420, 1480, 1010, 950, 2650, 2550];
        let mut days = [(0, 0); 7];
        for i in 0..7 {
            days[i] = (sales[i] * 100, spend[i] * 100);
        }
        Self {
            days,
            first_weekday: 2,
            prev_sales_cents: 4_635_000,
            prev_spend_cents: 1_030_000,
            target: 4.0,
            new_customers: 379,
            currency: "USD".into(),
        }
    }
}

impl AdReturn {
    /// `spend_cents` is ad spend per local day for the same fourteen days as
    /// `daily`, oldest first; `None` where no network has reported. Returns
    /// `None` if there is no spend at all in the last seven days.
    pub fn compute(
        shop: &Shop,
        f: &TimeFrame,
        daily: &DailyOrders,
        spend_cents: &[Option<i64>; 14],
        target: f64,
        new_customers: u32,
    ) -> Option<Self> {
        if spend_cents[7..].iter().all(|s| s.is_none()) {
            return None;
        }
        let sales = daily.week_sales();
        let mut days = [(0, 0); 7];
        for i in 0..7 {
            days[i] = (sales[i], spend_cents[7 + i].unwrap_or(0));
        }
        Some(AdReturn {
            days,
            first_weekday: f.weekday_of(-7),
            prev_sales_cents: daily.prev_week_sales().iter().sum(),
            prev_spend_cents: spend_cents[..7].iter().map(|s| s.unwrap_or(0)).sum(),
            target,
            new_customers,
            currency: shop.currency.clone(),
        })
    }
}
