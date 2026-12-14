//! Screen 2: orders that are paid, not shipped, and past the shop's handling
//! time.

use serde::{Deserialize, Serialize};

use crate::data::warehouse::{Param, Warehouse};
use crate::db::shops::Shop;
use crate::error::Result;
use crate::metrics::TimeFrame;
use crate::settings::Settings;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LateOrders {
    pub late: u32,
    /// The same count as it stood at the start of today.
    pub late_at_midnight: u32,
    /// The shop's handling time. An order is late once it is older than this.
    pub handling_days: u32,
    /// Late orders by how long they have waited: under one day late, one to
    /// three days late, longer.
    pub bands: [u32; 3],
    /// Every paid order not yet shipped, late or not.
    pub waiting_to_ship: u32,
    pub shipped_today: u32,
    /// Orders that reach the handling time later today.
    pub due_today: u32,
    /// The shop's daily cut-off for shipping, `16:00`.
    pub cutoff: String,
    pub oldest_days: Option<u32>,
    /// The oldest late order's number, `#10482`.
    pub oldest_order: Option<String>,
}

impl LateOrders {
    pub fn change(&self) -> i64 {
        self.late as i64 - self.late_at_midnight as i64
    }

    /// Row labels for `bands`, from the handling time: `2 to 3 days`.
    pub fn band_labels(&self) -> [String; 3] {
        let h = self.handling_days;
        [
            format!("{} to {} days", h, h + 1),
            format!("{} to {} days", h + 1, h + 3),
            format!("Over {} days", h + 3),
        ]
    }

    pub fn example() -> Self {
        Self {
            late: 12,
            late_at_midnight: 7,
            handling_days: 2,
            bands: [7, 3, 2],
            waiting_to_ship: 186,
            shipped_today: 131,
            due_today: 23,
            cutoff: "16:00".into(),
            oldest_days: Some(6),
            oldest_order: Some("#10482".into()),
        }
    }
}

impl LateOrders {
    pub async fn compute(
        w: &dyn Warehouse,
        shop: &Shop,
        settings: &Settings,
        f: &TimeFrame,
    ) -> Result<Self> {
        let days = settings.handling_days as i64;
        // Late: older than the handling time. Due today: reaches it before
        // the day ends.
        let late_before = f.same_time_days_ago(days);
        let due_before = f.day_start(1 - days);

        let open = w
            .query(shop, include_str!("sql/late_orders_open.sql"), &[])
            .await?;
        let mut m = LateOrders {
            late: 0,
            late_at_midnight: 0,
            handling_days: settings.handling_days,
            bands: [0; 3],
            waiting_to_ship: open.len() as u32,
            shipped_today: 0,
            due_today: 0,
            cutoff: settings.ship_cutoff.clone(),
            oldest_days: None,
            oldest_order: None,
        };
        for row in &open {
            let processed = row.time("processed_at")?;
            if processed < late_before {
                if m.late == 0 {
                    // Rows come oldest first.
                    m.oldest_days = Some((f.now - processed).num_days() as u32);
                    m.oldest_order = Some(row.text("name")?);
                }
                m.late += 1;
                let age_days = (f.now - processed).num_seconds() as f64 / 86_400.0;
                let band = if age_days < (days + 1) as f64 {
                    0
                } else if age_days < (days + 3) as f64 {
                    1
                } else {
                    2
                };
                m.bands[band] += 1;
            } else if processed < due_before {
                m.due_today += 1;
            }
        }

        let params: [Param; 2] = [f.today_start().into(), f.day_start(-days).into()];
        let shipped = w
            .query(shop, include_str!("sql/late_orders_shipped.sql"), &params)
            .await?;
        if let Some(row) = shipped.first() {
            m.shipped_today = row.int("shipped_today")? as u32;
            m.late_at_midnight = row.int("late_at_midnight")? as u32;
        }
        Ok(m)
    }
}
