//! Orders per day over the last fourteen complete days. Several screens start
//! from this.

use crate::data::warehouse::{Param, Warehouse};
use crate::db::shops::Shop;
use crate::error::Result;
use crate::metrics::TimeFrame;

#[derive(Clone, Debug, PartialEq)]
pub struct DailyOrders {
    /// Orders per local day, oldest first: index 0 is fourteen days ago,
    /// index 13 is yesterday.
    pub orders: [u32; 14],
    pub sales_cents: [i64; 14],
}

impl DailyOrders {
    pub async fn load(w: &dyn Warehouse, shop: &Shop, f: &TimeFrame) -> Result<Self> {
        let params: [Param; 2] = [f.prev_week_start().into(), f.today_start().into()];
        let rows = w
            .query(shop, include_str!("sql/orders_in_range.sql"), &params)
            .await?;
        let mut out = DailyOrders {
            orders: [0; 14],
            sales_cents: [0; 14],
        };
        for row in &rows {
            let day = f.day_offset(row.time("processed_at")?) + 14;
            if (0..14).contains(&day) {
                out.orders[day as usize] += 1;
                out.sales_cents[day as usize] += row.cents("total_price")?;
            }
        }
        Ok(out)
    }

    /// The last seven complete days.
    pub fn week_sales(&self) -> [i64; 7] {
        self.sales_cents[7..].try_into().expect("seven days")
    }

    /// The seven days before those.
    pub fn prev_week_sales(&self) -> [i64; 7] {
        self.sales_cents[..7].try_into().expect("seven days")
    }

    pub fn week_orders(&self) -> u32 {
        self.orders[7..].iter().sum()
    }

    pub fn prev_week_orders(&self) -> u32 {
        self.orders[..7].iter().sum()
    }
}
