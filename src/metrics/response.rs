//! Screen 4: how fast customers get a first reply, and who is still waiting.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    /// Median time to a first reply, over the first replies sent today.
    pub median_first_reply_secs: Option<i64>,
    /// The same for yesterday.
    pub yesterday_median_secs: Option<i64>,
    /// Open tickets waiting for a reply, by wait: under 1 h, 1 to 4 h, 4 to
    /// 8 h, longer.
    pub waiting: [u32; 4],
    pub oldest_wait_secs: Option<i64>,
    pub oldest_subject: Option<String>,
    /// Share of today's tickets answered within an hour. Tickets still
    /// unanswered after an hour count against it.
    pub replied_within_hour_percent: Option<f64>,
    /// The shop's goal for a first reply, in minutes.
    pub goal_minutes: u32,
}

impl Response {
    pub fn waiting_total(&self) -> u32 {
        self.waiting.iter().sum()
    }

    /// Seconds faster (negative) or slower (positive) than yesterday.
    pub fn change_secs(&self) -> Option<i64> {
        Some(self.median_first_reply_secs? - self.yesterday_median_secs?)
    }

    pub fn example() -> Self {
        Self {
            median_first_reply_secs: Some(3840),
            yesterday_median_secs: Some(4320),
            waiting: [17, 12, 6, 3],
            oldest_wait_secs: Some(40_800),
            oldest_subject: Some("Refund not received".into()),
            replied_within_hour_percent: Some(26.0 / 42.0 * 100.0),
            goal_minutes: 60,
        }
    }
}
