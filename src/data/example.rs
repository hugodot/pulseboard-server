//! Example ad spend and store sessions, to go with the example warehouse.
//!
//! A shop marked with example connections (`shop example-connections`) gets
//! these instead of calling Meta, Google or Shopify, so all twelve screens
//! can be shown before any account is connected.

use chrono::NaiveDate;

use super::ads::DaySpend;
use super::fixture::seed;
use crate::metrics::Conversion;

/// The stored secret that marks an example connection. It is not a token.
pub const SECRET: &str = "example";

/// The credential detail stored for an example connection.
pub fn detail() -> serde_json::Value {
    serde_json::json!({ "example": true, "accounts": [] })
}

pub fn is_example(detail: &serde_json::Value) -> bool {
    detail["example"].as_bool().unwrap_or(false)
}

/// Example spend for one network between two dates, both included. Meta
/// takes three fifths of each day's spend and Google the rest.
pub fn spend(network: &str, from: NaiveDate, to: NaiveDate) -> Vec<DaySpend> {
    let mut out = Vec::new();
    for (i, dollars) in seed::AD_SPEND.iter().enumerate() {
        let day = seed::today() + chrono::Duration::days(i as i64 - 14);
        if day < from || day > to {
            continue;
        }
        let meta = dollars * 3 / 5;
        let cents = if network == "meta" {
            meta
        } else {
            dollars - meta
        } * 100;
        out.push(DaySpend { day, cents });
    }
    out
}

/// Example sessions for today so far.
pub fn conversion() -> Conversion {
    Conversion::example()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_networks_add_up_to_the_planned_spend() {
        let from = seed::today() - chrono::Duration::days(7);
        let to = seed::today() - chrono::Duration::days(1);
        let total: i64 = ["meta", "google_ads"]
            .iter()
            .flat_map(|n| spend(n, from, to))
            .map(|d| d.cents)
            .sum();
        assert_eq!(total, 1_165_000);
        assert_eq!(spend("meta", from, to).len(), 7);
        assert!(is_example(&detail()));
        assert!(!is_example(&serde_json::json!({ "accounts": [] })));
    }
}
