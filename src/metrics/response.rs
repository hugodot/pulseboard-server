//! Screen 4: how fast customers get a first reply, and who is still waiting.

use serde::{Deserialize, Serialize};

use crate::data::warehouse::{Param, Warehouse};
use crate::db::shops::Shop;
use crate::error::Result;
use crate::metrics::TimeFrame;
use crate::settings::Settings;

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

/// The middle value. With an even count, the mean of the middle two.
fn median(values: &mut [i64]) -> Option<i64> {
    values.sort_unstable();
    match values.len() {
        0 => None,
        n if n % 2 == 1 => Some(values[n / 2]),
        n => Some((values[n / 2 - 1] + values[n / 2]) / 2),
    }
}

impl Response {
    pub async fn compute(
        w: &dyn Warehouse,
        shop: &Shop,
        settings: &Settings,
        f: &TimeFrame,
    ) -> Result<Self> {
        let (today_start, yesterday_start) = (f.today_start(), f.day_start(-1));
        let params: [Param; 2] = [f.day_start(-8).into(), f.now.into()];
        let tickets = w
            .query(shop, include_str!("sql/response_tickets.sql"), &params)
            .await?;

        // First replies sent today and yesterday, whenever the ticket came
        // in. A slow reply to an old ticket counts on the day it was sent.
        let (mut today, mut yesterday) = (Vec::new(), Vec::new());
        // Today's tickets: answered within the hour, against all that have
        // had an hour or an answer.
        let (mut within_hour, mut counted) = (0u32, 0u32);
        for row in &tickets {
            let created = row.time("created_at")?;
            let reply_secs = row.opt_int("first_response_time_seconds")?;
            if let Some(secs) = reply_secs {
                let replied = created + chrono::Duration::seconds(secs);
                if replied >= today_start && replied < f.now {
                    today.push(secs);
                } else if replied >= yesterday_start && replied < today_start {
                    yesterday.push(secs);
                }
            }
            if created >= today_start {
                match reply_secs {
                    Some(secs) => {
                        counted += 1;
                        within_hour += (secs < 3600) as u32;
                    }
                    // Still unanswered after an hour counts against the share.
                    None if (f.now - created).num_seconds() >= 3600 => counted += 1,
                    None => {}
                }
            }
        }

        let waiting = w
            .query(
                shop,
                include_str!("sql/waiting_tickets.sql"),
                &[f.now.into()],
            )
            .await?;
        let waiting = super::where_is_it::group_by_ticket(&waiting, "last_received_message_at")?;
        let mut bands = [0u32; 4];
        for ticket in &waiting {
            let hours = (f.now - ticket.at).num_seconds() as f64 / 3600.0;
            let band = if hours < 1.0 {
                0
            } else if hours < 4.0 {
                1
            } else if hours < 8.0 {
                2
            } else {
                3
            };
            bands[band] += 1;
        }
        // Rows come longest wait first.
        let oldest = waiting.first();
        Ok(Response {
            median_first_reply_secs: median(&mut today),
            yesterday_median_secs: median(&mut yesterday),
            waiting: bands,
            oldest_wait_secs: oldest.map(|t| (f.now - t.at).num_seconds()),
            oldest_subject: oldest.map(|t| t.subject.clone()),
            replied_within_hour_percent: (counted > 0)
                .then(|| within_hour as f64 / counted as f64 * 100.0),
            goal_minutes: settings.reply_goal_minutes,
        })
    }
}
