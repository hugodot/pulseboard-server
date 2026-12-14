//! Screen 1: sales so far today against the same weekday last week.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SalesToday {
    /// Sales so far today, in cents. Sales are order totals, so they include
    /// tax and shipping.
    pub sales_cents: i64,
    pub orders: u32,
    /// The same weekday last week, up to the same time of day.
    pub last_week_to_now_cents: i64,
    pub last_week_to_now_orders: u32,
    /// The whole of that day last week.
    pub last_week_total_cents: i64,
    /// Running total today at the end of each full hour so far. Starts at
    /// hour 1; the current part-hour is `sales_cents` at `now_hour`.
    pub today_by_hour_cents: Vec<i64>,
    /// Running total last week at the end of each hour, 24 values.
    pub last_week_by_hour_cents: Vec<i64>,
    /// Time of day the numbers are for, in hours: 14.5 is 14:30.
    pub now_hour: f64,
    /// Monday = 0.
    pub weekday: u8,
    pub currency: String,
}

impl SalesToday {
    /// Change against last week to the same time, in percent.
    pub fn change_percent(&self) -> Option<f64> {
        (self.last_week_to_now_cents > 0).then(|| {
            (self.sales_cents as f64 / self.last_week_to_now_cents as f64 - 1.0) * 100.0
        })
    }

    pub fn average_order_cents(&self) -> Option<i64> {
        (self.orders > 0).then(|| (self.sales_cents as f64 / self.orders as f64).round() as i64)
    }

    /// Today so far, plus the rest of last week's day scaled by today's lead.
    pub fn on_pace_for_cents(&self) -> Option<i64> {
        (self.last_week_to_now_cents > 0).then(|| {
            let lead = self.sales_cents as f64 / self.last_week_to_now_cents as f64;
            let rest = (self.last_week_total_cents - self.last_week_to_now_cents) as f64;
            self.sales_cents + (rest * lead).round() as i64
        })
    }

    /// Where the pace line would be at `hour`, for hours after now.
    pub fn pace_at_hour_cents(&self, last_week_running_cents: i64) -> Option<i64> {
        (self.last_week_to_now_cents > 0).then(|| {
            let lead = self.sales_cents as f64 / self.last_week_to_now_cents as f64;
            let since = (last_week_running_cents - self.last_week_to_now_cents) as f64;
            self.sales_cents + (since * lead).round() as i64
        })
    }

    /// The numbers on the design PNG.
    pub fn example() -> Self {
        Self {
            sales_cents: 388_000,
            orders: 49,
            last_week_to_now_cents: 348_000,
            last_week_to_now_orders: 44,
            last_week_total_cents: 696_000,
            today_by_hour_cents: [
                200, 270, 335, 360, 400, 470, 600, 800, 1200, 1600, 2140, 2680, 3210, 3680,
            ]
            .iter()
            .map(|d| d * 100)
            .collect(),
            last_week_by_hour_cents: [
                180, 240, 300, 320, 360, 420, 540, 720, 1080, 1440, 1920, 2400, 2880, 3300, 3740,
                4150, 4580, 4950, 5330, 5750, 6220, 6590, 6820, 6960,
            ]
            .iter()
            .map(|d| d * 100)
            .collect(),
            now_hour: 14.5,
            weekday: 2,
            currency: "USD".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_numbers_match_the_design() {
        let m = SalesToday::example();
        assert!((m.change_percent().unwrap() - 11.49).abs() < 0.01);
        assert_eq!(m.average_order_cents(), Some(7918));
        assert_eq!(m.on_pace_for_cents(), Some(776_000));
    }

    #[test]
    fn nothing_to_compare_with_is_not_an_error() {
        let m = SalesToday {
            last_week_to_now_cents: 0,
            orders: 0,
            ..SalesToday::example()
        };
        assert_eq!(m.change_percent(), None);
        assert_eq!(m.average_order_cents(), None);
        assert_eq!(m.on_pace_for_cents(), None);
    }
}
