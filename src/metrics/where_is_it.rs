//! Screen 3: "where is my order?" tickets.

use serde::{Deserialize, Serialize};

use crate::data::warehouse::{Param, Warehouse};
use crate::db::shops::Shop;
use crate::error::Result;
use crate::metrics::TimeFrame;
use crate::settings::Settings;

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

/// Words in a subject that mark a "where is my order?" ticket with no tag.
const SUBJECT_PHRASES: [&str; 8] = [
    "where is my order",
    "where's my order",
    "wheres my order",
    "tracking",
    "not arrived",
    "hasn't arrived",
    "hasnt arrived",
    "order status",
];

/// Does a ticket ask where an order is? Yes if it carries one of the shop's
/// tags for that, or else if its subject says so.
pub fn is_wismo(subject: &str, tags: &[String], wismo_tags: &[String]) -> bool {
    let tagged = tags
        .iter()
        .any(|t| wismo_tags.iter().any(|w| w.eq_ignore_ascii_case(t)));
    let subject = subject.to_lowercase().replace('’', "'");
    tagged || SUBJECT_PHRASES.iter().any(|p| subject.contains(p))
}

/// A ticket with all its tags, from rows that carry one tag each.
pub struct TaggedTicket {
    pub id: i64,
    pub subject: String,
    pub at: chrono::DateTime<chrono::Utc>,
    pub tags: Vec<String>,
}

/// Fold one-row-per-tag results into tickets, keeping their order.
pub fn group_by_ticket(
    rows: &[crate::data::warehouse::Row],
    time_column: &str,
) -> Result<Vec<TaggedTicket>> {
    let mut out: Vec<TaggedTicket> = Vec::new();
    for row in rows {
        let id = row.int("ticket_id")?;
        if out.last().is_none_or(|t| t.id != id) {
            out.push(TaggedTicket {
                id,
                subject: row.text("subject")?,
                at: row.time(time_column)?,
                tags: Vec::new(),
            });
        }
        if let Some(tag) = row.opt_text("tag_name")? {
            out.last_mut().expect("just pushed").tags.push(tag);
        }
    }
    Ok(out)
}

impl WhereIsIt {
    /// `late_to_ship` comes from screen 2, so the two screens always agree.
    pub async fn compute(
        w: &dyn Warehouse,
        shop: &Shop,
        settings: &Settings,
        f: &TimeFrame,
        late_to_ship: u32,
    ) -> Result<Self> {
        let params: [Param; 2] = [f.week_start().into(), f.now.into()];
        let rows = w
            .query(shop, include_str!("sql/wismo_tickets.sql"), &params)
            .await?;
        let last_week_now = f.same_time_days_ago(7);

        let mut m = WhereIsIt {
            today: 0,
            last_week_to_now: 0,
            per_day: [0; 7],
            weekday: f.weekday(),
            unanswered: 0,
            late_to_ship,
            all_tickets_today: 0,
        };
        for ticket in group_by_ticket(&rows, "created_at")? {
            let wismo = is_wismo(&ticket.subject, &ticket.tags, &settings.wismo_tags);
            match f.day_offset(ticket.at) {
                0 => {
                    m.all_tickets_today += 1;
                    m.today += wismo as u32;
                }
                day @ -7..=-1 if wismo => {
                    m.per_day[(day + 7) as usize] += 1;
                    if day == -7 && ticket.at < last_week_now {
                        m.last_week_to_now += 1;
                    }
                }
                _ => {}
            }
        }

        let waiting = w
            .query(
                shop,
                include_str!("sql/waiting_tickets.sql"),
                &[f.now.into()],
            )
            .await?;
        m.unanswered = group_by_ticket(&waiting, "last_received_message_at")?
            .iter()
            .filter(|t| is_wismo(&t.subject, &t.tags, &settings.wismo_tags))
            .count() as u32;
        Ok(m)
    }
}
