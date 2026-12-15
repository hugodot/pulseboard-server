//! The example warehouse: a small SQLite database with the real Upcroft
//! table and column names, filled by [`seed`] so that every screen shows the
//! example store's numbers.
//!
//! Every shop reads from it for now. A shop sees the example as if it
//! happened in its own time zone: the data is built once per time zone, so
//! "today" and "14:30" mean the shop's own.

pub mod seed;

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Column, Row as _, SqlitePool, TypeInfo, ValueRef};
use tokio::sync::Mutex;

use super::warehouse::{BoxFuture, Param, Row, Value, Warehouse};
use crate::db::shops::Shop;
use crate::db::ts;
use crate::error::Result;

#[derive(Default)]
pub struct FixtureWarehouse {
    // One in-memory database per time zone, built on first use.
    databases: Mutex<HashMap<Tz, SqlitePool>>,
}

impl FixtureWarehouse {
    pub fn new() -> Self {
        Self::default()
    }

    async fn database(&self, tz: Tz) -> Result<SqlitePool> {
        let mut databases = self.databases.lock().await;
        if let Some(pool) = databases.get(&tz) {
            return Ok(pool.clone());
        }
        let options: SqliteConnectOptions = "sqlite::memory:".parse()?;
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await?;
        seed::seed(&pool, tz).await?;
        databases.insert(tz, pool.clone());
        Ok(pool)
    }
}

fn to_row(row: &sqlx::sqlite::SqliteRow, columns: &Arc<HashMap<String, usize>>) -> Result<Row> {
    let mut values = Vec::with_capacity(row.columns().len());
    for i in 0..row.columns().len() {
        let raw = row.try_get_raw(i)?;
        let value = if raw.is_null() {
            Value::Null
        } else {
            match raw.type_info().name() {
                "INTEGER" | "BOOLEAN" => Value::Int(row.try_get(i)?),
                "REAL" => Value::Real(row.try_get(i)?),
                _ => Value::Text(row.try_get(i)?),
            }
        };
        values.push(value);
    }
    Ok(Row::new(columns.clone(), values))
}

impl Warehouse for FixtureWarehouse {
    fn query<'a>(&'a self, shop: &'a Shop, sql: &'a str, params: &'a [Param]) -> BoxFuture<'a, Result<Vec<Row>>> {
        Box::pin(async move {
            let pool = self.database(shop.timezone).await?;
            let mut query = sqlx::query(sql);
            for param in params {
                query = match param {
                    Param::Text(t) => query.bind(t.clone()),
                    Param::Int(i) => query.bind(*i),
                    Param::Time(t) => query.bind(ts(*t)),
                };
            }
            let rows = query.fetch_all(&pool).await?;
            let Some(first) = rows.first() else {
                return Ok(Vec::new());
            };
            let columns: HashMap<String, usize> = first
                .columns()
                .iter()
                .map(|c| (c.name().to_string(), c.ordinal()))
                .collect();
            let columns = Arc::new(columns);
            rows.iter().map(|r| to_row(r, &columns)).collect()
        })
    }

    fn last_build_time<'a>(&'a self, shop: &'a Shop) -> BoxFuture<'a, Result<DateTime<Utc>>> {
        Box::pin(async move { Ok(seed::now(shop.timezone)) })
    }

    fn is_example(&self) -> bool {
        true
    }
}

// A shop to run the example for, in tests and previews.
pub fn example_shop() -> Shop {
    Shop {
        id: 1,
        domain: "tidebreak-outfitters.myshopify.com".into(),
        name: "Tidebreak Outfitters".into(),
        timezone: chrono_tz::America::New_York,
        currency: "USD".into(),
        upcroft_store_id: None,
        ota_rollout: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn count(w: &FixtureWarehouse, shop: &Shop, sql: &str) -> i64 {
        w.query(shop, sql, &[]).await.unwrap()[0].int("n").unwrap()
    }

    #[tokio::test]
    async fn the_example_has_the_planned_rows() {
        let w = FixtureWarehouse::new();
        let shop = example_shop();
        // 14 full days of orders, today's 49, and 2 voided.
        let orders = count(&w, &shop, "SELECT COUNT(*) AS n FROM shopify_fact_orders").await;
        assert_eq!(orders, 590 + 612 + 49 + 2);
        let units = count(
            &w,
            &shop,
            "SELECT SUM(quantity) AS n FROM shopify_fact_order_line_items",
        )
        .await;
        assert_eq!(units, 639 + 681 + 49 + 2);
        let refunds = count(&w, &shop, "SELECT COUNT(*) AS n FROM shopify_fact_refunds").await;
        assert_eq!(refunds, 42 + 43);
        // 14 full days of tickets, today's 45, and 5 spam or trashed.
        let tickets = count(&w, &shop, "SELECT COUNT(*) AS n FROM gorgias_fact_tickets").await;
        assert_eq!(tickets, 270 + 281 + 45 + 5);
        let surveys = count(
            &w,
            &shop,
            "SELECT COUNT(*) AS n FROM gorgias_fact_csat_surveys WHERE is_scored",
        )
        .await;
        assert_eq!(surveys, 52 + 48);
    }

    #[tokio::test]
    async fn the_oldest_late_order_is_10482() {
        let w = FixtureWarehouse::new();
        let rows = w
            .query(
                &example_shop(),
                "SELECT name FROM shopify_fact_orders WHERE is_paid AND NOT is_fulfilled ORDER BY processed_at LIMIT 1",
                &[],
            )
            .await
            .unwrap();
        assert_eq!(rows[0].text("name").unwrap(), "#10482");
    }

    #[tokio::test]
    async fn each_time_zone_sees_the_same_local_day() {
        let w = FixtureWarehouse::new();
        let mut sydney = example_shop();
        sydney.timezone = chrono_tz::Australia::Sydney;
        let ny = w.last_build_time(&example_shop()).await.unwrap();
        let au = w.last_build_time(&sydney).await.unwrap();
        assert_eq!(ny.to_rfc3339(), "2026-12-09T19:30:00+00:00");
        assert_eq!(au.to_rfc3339(), "2026-12-09T03:30:00+00:00");
        assert!(w.is_example());
    }

    #[tokio::test]
    async fn parameters_bind_by_position() {
        let w = FixtureWarehouse::new();
        let shop = example_shop();
        let rows = w
            .query(
                &shop,
                "SELECT COUNT(*) AS n FROM shopify_fact_orders WHERE processed_at >= ?1 AND financial_status <> ?2",
                &[
                    Param::Time(seed::now(shop.timezone) - chrono::Duration::minutes(870)),
                    Param::Text("voided".into()),
                ],
            )
            .await
            .unwrap();
        assert_eq!(rows[0].int("n").unwrap(), 49);
    }
}
