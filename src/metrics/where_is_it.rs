//! Screen 3: "where is my order?" tickets.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WhereIsIt {
    /// Tickets so far today.
    pub today: u32,
    /// The same weekday last week, up to the same time of day.
    pub last_week_to_now: u32,
    /// The last seven complete days, oldest first.
    pub per_day: [u32; 7],
    /// Today's weekday, Monday = 0.
    pub weekday: u8,
    /// These tickets still waiting for a reply.
    pub unanswered: u32,
    /// Late orders, from screen 2: the likely cause.
    pub late_to_ship: u32,
    /// Every ticket today, for the share.
    pub all_tickets_today: u32,
}

impl WhereIsIt {
    pub fn change(&self) -> i64 {
        self.today as i64 - self.last_week_to_now as i64
    }

    pub fn average(&self) -> f64 {
        self.per_day.iter().sum::<u32>() as f64 / 7.0
    }

    pub fn share_percent(&self) -> Option<f64> {
        (self.all_tickets_today > 0)
            .then(|| self.today as f64 / self.all_tickets_today as f64 * 100.0)
    }

    pub fn example() -> Self {
        Self {
            today: 14,
            last_week_to_now: 9,
            per_day: [11, 10, 13, 16, 14, 12, 11],
            weekday: 2,
            unanswered: 9,
            late_to_ship: 12,
            all_tickets_today: 45,
        }
    }
}
