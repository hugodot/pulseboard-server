//! Screen 9: support ratings from Gorgias satisfaction surveys. Product
//! reviews are not part of it.

use serde::{Deserialize, Serialize};

use crate::data::warehouse::{Param, Warehouse};
use crate::db::shops::Shop;
use crate::error::Result;
use crate::metrics::TimeFrame;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Satisfaction {
    /// Surveys answered in seven days, by score: index 0 is one star.
    pub by_star: [u32; 5],
    /// The seven days before: sum of scores and number of surveys.
    pub prev_score_sum: u32,
    pub prev_surveys: u32,
    /// The tag seen most on tickets rated one or two stars, and on how many.
    pub top_low_tag: Option<(String, u32)>,
}

impl Satisfaction {
    pub fn surveys(&self) -> u32 {
        self.by_star.iter().sum()
    }

    pub fn average(&self) -> Option<f64> {
        let n = self.surveys();
        let sum: u32 = self
            .by_star
            .iter()
            .enumerate()
            .map(|(i, c)| (i as u32 + 1) * c)
            .sum();
        (n > 0).then(|| sum as f64 / n as f64)
    }

    pub fn prev_average(&self) -> Option<f64> {
        (self.prev_surveys > 0).then(|| self.prev_score_sum as f64 / self.prev_surveys as f64)
    }

    /// Change in the average, compared at one decimal as it is shown.
    pub fn change(&self) -> Option<f64> {
        let round1 = |v: f64| (v * 10.0).round() / 10.0;
        Some(round1(
            round1(self.average()?) - round1(self.prev_average()?),
        ))
    }

    /// Surveys rated one or two stars.
    pub fn low_ratings(&self) -> u32 {
        self.by_star[0] + self.by_star[1]
    }

    pub fn example() -> Self {
        Self {
            by_star: [2, 2, 1, 5, 42],
            prev_score_sum: 216,
            prev_surveys: 48,
            top_low_tag: Some(("Late delivery".into(), 3)),
        }
    }
}

impl Satisfaction {
    pub async fn compute(w: &dyn Warehouse, shop: &Shop, f: &TimeFrame) -> Result<Self> {
        let params: [Param; 2] = [f.prev_week_start().into(), f.today_start().into()];
        let rows = w
            .query(shop, include_str!("sql/satisfaction.sql"), &params)
            .await?;
        let mut m = Satisfaction {
            by_star: [0; 5],
            prev_score_sum: 0,
            prev_surveys: 0,
            top_low_tag: None,
        };
        for row in &rows {
            let score = row.int("score")?.clamp(1, 5) as u32;
            if row.time("scored_at")? >= f.week_start() {
                m.by_star[score as usize - 1] += 1;
            } else {
                m.prev_score_sum += score;
                m.prev_surveys += 1;
            }
        }
        let params: [Param; 2] = [f.week_start().into(), f.today_start().into()];
        let low = w
            .query(shop, include_str!("sql/satisfaction_low_tags.sql"), &params)
            .await?;
        if let Some(row) = low.first() {
            m.top_low_tag = Some((
                super::topics::tag_label(&row.text("tag_name")?),
                row.int("low_ratings")? as u32,
            ));
        }
        Ok(m)
    }
}
