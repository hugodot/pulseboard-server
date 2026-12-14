//! Screen 9: support ratings from Gorgias satisfaction surveys. Product
//! reviews are not part of it.

use serde::{Deserialize, Serialize};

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
        let sum: u32 = self.by_star.iter().enumerate().map(|(i, c)| (i as u32 + 1) * c).sum();
        (n > 0).then(|| sum as f64 / n as f64)
    }

    pub fn prev_average(&self) -> Option<f64> {
        (self.prev_surveys > 0).then(|| self.prev_score_sum as f64 / self.prev_surveys as f64)
    }

    /// Change in the average, compared at one decimal as it is shown.
    pub fn change(&self) -> Option<f64> {
        let round1 = |v: f64| (v * 10.0).round() / 10.0;
        Some(round1(round1(self.average()?) - round1(self.prev_average()?)))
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
