//! Screen 2: orders that are paid, not shipped, and past the shop's handling
//! time.

use serde::{Deserialize, Serialize};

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
