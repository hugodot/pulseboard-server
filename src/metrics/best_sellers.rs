//! Screen 7: the five products that sold the most units in seven days.

use serde::{Deserialize, Serialize};

use crate::data::warehouse::{Param, Warehouse};
use crate::db::shops::Shop;
use crate::error::Result;
use crate::metrics::TimeFrame;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seller {
    pub name: String,
    pub units: u32,
    pub last_week_units: u32,
}

impl Seller {
    /// Change against last week in percent. `None` if it sold nothing then.
    pub fn change_percent(&self) -> Option<f64> {
        (self.last_week_units > 0)
            .then(|| (self.units as f64 / self.last_week_units as f64 - 1.0) * 100.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BestSellers {
    /// Up to five products, most units first.
    pub top: Vec<Seller>,
}

impl BestSellers {
    pub fn units(&self) -> u32 {
        self.top.iter().map(|s| s.units).sum()
    }

    pub fn last_week_units(&self) -> u32 {
        self.top.iter().map(|s| s.last_week_units).sum()
    }

    pub fn change_percent(&self) -> Option<f64> {
        let last = self.last_week_units();
        (last > 0).then(|| (self.units() as f64 / last as f64 - 1.0) * 100.0)
    }

    /// The product in the list that rose the most, if any rose.
    pub fn biggest_rise(&self) -> Option<&Seller> {
        self.top
            .iter()
            .filter(|s| s.change_percent().is_some_and(|c| c > 0.0))
            .max_by(|a, b| a.change_percent().partial_cmp(&b.change_percent()).unwrap())
    }

    /// The product in the list that fell the most, if any fell.
    pub fn biggest_drop(&self) -> Option<&Seller> {
        self.top
            .iter()
            .filter(|s| s.change_percent().is_some_and(|c| c < 0.0))
            .min_by(|a, b| a.change_percent().partial_cmp(&b.change_percent()).unwrap())
    }

    pub fn example() -> Self {
        let seller = |name: &str, units, last_week_units| Seller {
            name: name.into(),
            units,
            last_week_units,
        };
        Self {
            top: vec![
                seller("Merino Crew", 96, 88),
                seller("Linen Shirt", 71, 62),
                seller("Field Jacket", 64, 82),
                seller("Wool Socks", 58, 36),
                seller("Canvas Cap", 44, 38),
            ],
        }
    }
}

impl BestSellers {
    pub async fn compute(w: &dyn Warehouse, shop: &Shop, f: &TimeFrame) -> Result<Self> {
        let params: [Param; 3] = [
            f.prev_week_start().into(),
            f.week_start().into(),
            f.today_start().into(),
        ];
        let rows = w
            .query(shop, include_str!("sql/best_sellers.sql"), &params)
            .await?;
        let top = rows
            .iter()
            .map(|row| {
                Ok(Seller {
                    name: row.text("title")?,
                    units: row.int("this_week")? as u32,
                    last_week_units: row.int("last_week")? as u32,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        // A product that sold nothing this week is not a best seller.
        Ok(BestSellers {
            top: top.into_iter().filter(|s| s.units > 0).collect(),
        })
    }
}
