//! Screen 10: what customers wrote in about, by ticket tag.

use serde::{Deserialize, Serialize};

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
