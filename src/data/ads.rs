//! Ad spend, whichever network it comes from.
//!
//! Ad return is blended: all Shopify sales divided by all ad spend for the
//! same days. Shopify cannot supply the spend, so it is read straight from
//! each network, per day, and kept in the `ad_spend` table.

use chrono::NaiveDate;

use super::warehouse::BoxFuture;
use crate::db::shops::Shop;
use crate::error::Result;

/// One day's spend on one network, in the shop's currency.
#[derive(Clone, Debug, PartialEq)]
pub struct DaySpend {
    pub day: NaiveDate,
    pub cents: i64,
}

/// An ad account a shop has connected. Not secret.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AdAccount {
    pub id: String,
    pub name: String,
    pub currency: String,
    pub timezone: String,
}

pub trait AdNetwork: Send + Sync {
    /// The name used in the database: `meta` or `google_ads`.
    fn key(&self) -> &'static str;

    /// Spend per day from `from` to `to`, both included, summed over the
    /// shop's connected accounts. `secret` and `detail` are the stored
    /// credential.
    fn daily_spend<'a>(
        &'a self,
        shop: &'a Shop,
        secret: &'a str,
        detail: &'a serde_json::Value,
        from: NaiveDate,
        to: NaiveDate,
    ) -> BoxFuture<'a, Result<Vec<DaySpend>>>;
}

/// The accounts stored in a credential's detail, under `accounts`.
pub fn accounts(detail: &serde_json::Value) -> Vec<AdAccount> {
    detail
        .get("accounts")
        .and_then(|a| serde_json::from_value(a.clone()).ok())
        .unwrap_or_default()
}

/// Only accounts in the shop's currency can be added to its sales. Spend in
/// another currency is left out rather than mixed in at the wrong value.
pub fn usable<'a>(accounts: &'a [AdAccount], shop: &Shop) -> Vec<&'a AdAccount> {
    accounts
        .iter()
        .filter(|a| a.currency.eq_ignore_ascii_case(&shop.currency))
        .collect()
}

/// A decimal amount as text, `"5339.5"`, in cents.
pub fn parse_amount_cents(text: &str) -> Option<i64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .map(|v| (v * 100.0).round() as i64)
}

/// Add up rows that share a day.
pub fn sum_by_day(mut rows: Vec<DaySpend>) -> Vec<DaySpend> {
    rows.sort_by_key(|r| r.day);
    let mut out: Vec<DaySpend> = Vec::new();
    for row in rows {
        match out.last_mut() {
            Some(last) if last.day == row.day => last.cents += row.cents,
            _ => out.push(row),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_parse_to_cents() {
        assert_eq!(parse_amount_cents("5339.5"), Some(533_950));
        assert_eq!(parse_amount_cents("0"), Some(0));
        assert_eq!(parse_amount_cents("12.345"), Some(1235));
        assert_eq!(parse_amount_cents("n/a"), None);
    }

    #[test]
    fn days_are_summed() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let rows = vec![
            DaySpend {
                day: day(2),
                cents: 100,
            },
            DaySpend {
                day: day(1),
                cents: 50,
            },
            DaySpend {
                day: day(2),
                cents: 25,
            },
        ];
        assert_eq!(
            sum_by_day(rows),
            vec![
                DaySpend {
                    day: day(1),
                    cents: 50
                },
                DaySpend {
                    day: day(2),
                    cents: 125
                }
            ]
        );
    }
}
