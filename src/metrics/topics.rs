//! Screen 10: what customers wrote in about, by ticket tag.

use serde::{Deserialize, Serialize};

use crate::data::warehouse::{Param, Warehouse};
use crate::db::shops::Shop;
use crate::error::Result;
use crate::metrics::TimeFrame;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Topics {
    /// Tags on the most tickets in seven days, most first. A ticket with two
    /// tags counts once under each.
    pub tags: Vec<(String, u32)>,
    /// Every ticket in the seven days, tagged or not.
    pub tickets: u32,
    /// Every ticket in the seven days before.
    pub prev_tickets: u32,
}

impl Topics {
    pub fn change_percent(&self) -> Option<f64> {
        (self.prev_tickets > 0)
            .then(|| (self.tickets as f64 / self.prev_tickets as f64 - 1.0) * 100.0)
    }

    /// Share of all tickets carrying the top tag.
    pub fn top_share_percent(&self) -> Option<f64> {
        let top = self.tags.first()?;
        (self.tickets > 0).then(|| top.1 as f64 / self.tickets as f64 * 100.0)
    }

    pub fn example() -> Self {
        Self {
            tags: vec![
                ("Order status".into(), 80),
                ("Returns".into(), 46),
                ("Sizing".into(), 38),
                ("Product question".into(), 31),
                ("Refund".into(), 24),
            ],
            tickets: 281,
            prev_tickets: 270,
        }
    }
}

/// A Gorgias tag as a reader would write it: `order-status` -> `Order status`.
pub fn tag_label(tag: &str) -> String {
    let spaced = tag.trim().replace(['-', '_'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

impl Topics {
    pub async fn compute(w: &dyn Warehouse, shop: &Shop, f: &TimeFrame) -> Result<Self> {
        let params: [Param; 2] = [f.week_start().into(), f.today_start().into()];
        let rows = w
            .query(shop, include_str!("sql/topics.sql"), &params)
            .await?;
        let tags = rows
            .iter()
            .map(|row| {
                Ok((
                    tag_label(&row.text("tag_name")?),
                    row.int("tickets")? as u32,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let params: [Param; 3] = [
            f.prev_week_start().into(),
            f.week_start().into(),
            f.today_start().into(),
        ];
        let totals = w
            .query(shop, include_str!("sql/topics_totals.sql"), &params)
            .await?;
        let (tickets, prev_tickets) = match totals.first() {
            Some(row) => (row.int("this_week")? as u32, row.int("last_week")? as u32),
            None => (0, 0),
        };
        Ok(Topics {
            tags,
            tickets,
            prev_tickets,
        })
    }
}
