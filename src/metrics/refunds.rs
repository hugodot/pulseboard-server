//! Screen 5: refunds over the last seven complete days.

use serde::{Deserialize, Serialize};

use crate::data::warehouse::{Param, Warehouse};
use crate::db::shops::Shop;
use crate::error::Result;
use crate::metrics::TimeFrame;
use crate::metrics::orders::DailyOrders;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Refunds {
    /// Orders with at least one refund in the seven days.
    pub refunded_orders: u32,
    /// Orders placed in the same seven days.
    pub orders: u32,
    /// The same two numbers for the seven days before.
    pub prev_refunded_orders: u32,
    pub prev_orders: u32,
    pub refunded_cents: i64,
    /// Sales in the same seven days, for the share.
    pub sales_cents: i64,
    /// Refunds that gave back the whole order.
    pub full_refunds: u32,
    /// Items refunded most, by units, largest first.
    pub top_items: Vec<(String, u32)>,
    pub currency: String,
}

impl Refunds {
    pub fn rate_percent(&self) -> Option<f64> {
        (self.orders > 0).then(|| self.refunded_orders as f64 / self.orders as f64 * 100.0)
    }

    pub fn prev_rate_percent(&self) -> Option<f64> {
        (self.prev_orders > 0)
            .then(|| self.prev_refunded_orders as f64 / self.prev_orders as f64 * 100.0)
    }

    /// Change in the rate, in percentage points.
    pub fn change_points(&self) -> Option<f64> {
        Some(self.rate_percent()? - self.prev_rate_percent()?)
    }

    pub fn share_of_sales_percent(&self) -> Option<f64> {
        (self.sales_cents > 0).then(|| self.refunded_cents as f64 / self.sales_cents as f64 * 100.0)
    }

    pub fn example() -> Self {
        Self {
            refunded_orders: 42,
            orders: 612,
            prev_refunded_orders: 43,
            prev_orders: 590,
            refunded_cents: 218_400,
            sales_cents: 4_892_000,
            full_refunds: 17,
            top_items: vec![
                ("Field Jacket".into(), 9),
                ("Linen Shirt".into(), 7),
                ("Merino Crew".into(), 6),
                ("Wool Socks".into(), 5),
            ],
            currency: "USD".into(),
        }
    }
}

impl Refunds {
    pub async fn compute(
        w: &dyn Warehouse,
        shop: &Shop,
        f: &TimeFrame,
        daily: &DailyOrders,
    ) -> Result<Self> {
        let params: [Param; 2] = [f.prev_week_start().into(), f.today_start().into()];
        let rows = w
            .query(shop, include_str!("sql/refunds.sql"), &params)
            .await?;
        let (mut this_week, mut last_week, mut full) = (
            std::collections::HashSet::new(),
            std::collections::HashSet::new(),
            std::collections::HashSet::new(),
        );
        let mut refunded_cents = 0;
        for row in &rows {
            let order = row.int("order_id")?;
            if row.time("created_at")? >= f.week_start() {
                this_week.insert(order);
                refunded_cents += row.cents("amount")?;
                if row.flag("is_full_refund")? {
                    full.insert(order);
                }
            } else {
                last_week.insert(order);
            }
        }
        let params: [Param; 2] = [f.week_start().into(), f.today_start().into()];
        let items = w
            .query(shop, include_str!("sql/refund_items.sql"), &params)
            .await?;
        let top_items = items
            .iter()
            .map(|row| Ok((row.text("title")?, row.int("units")? as u32)))
            .collect::<Result<Vec<_>>>()?;
        Ok(Refunds {
            refunded_orders: this_week.len() as u32,
            orders: daily.week_orders(),
            prev_refunded_orders: last_week.len() as u32,
            prev_orders: daily.prev_week_orders(),
            refunded_cents,
            sales_cents: daily.week_sales().iter().sum(),
            full_refunds: full.len() as u32,
            top_items,
            currency: shop.currency.clone(),
        })
    }
}
