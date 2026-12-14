//! Storage: one SQLite file, opened once and shared.
//!
//! The functions in the submodules are the only place SQL for the server's
//! own tables is written. (The warehouse's SQL lives with the metrics.)

pub mod devices;
pub mod shops;
pub mod store;

use std::str::FromStr;
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

use crate::error::Result;

/// Each migration runs once, in order. Add new files; never edit old ones.
const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_init", include_str!("../../migrations/0001_init.sql")),
    (
        "0002_drop_ad_spend",
        include_str!("../../migrations/0002_drop_ad_spend.sql"),
    ),
];

/// Open (and create) the database at `path`. `:memory:` gives a private
/// in-memory database, used by tests.
pub async fn open(path: &str) -> Result<SqlitePool> {
    let pool = if path == ":memory:" {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        // One connection that never closes, or the database would vanish.
        SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await?
    } else {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(10));
        SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(options)
            .await?
    };
    migrate(&pool).await?;
    Ok(pool)
}

async fn migrate(pool: &SqlitePool) -> Result<()> {
    sqlx::query("CREATE TABLE IF NOT EXISTS schema_migrations (name TEXT PRIMARY KEY, applied_at TEXT NOT NULL)")
        .execute(pool)
        .await?;
    for (name, sql) in MIGRATIONS {
        let done: Option<(String,)> =
            sqlx::query_as("SELECT name FROM schema_migrations WHERE name = ?")
                .bind(name)
                .fetch_optional(pool)
                .await?;
        if done.is_some() {
            continue;
        }
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(sql).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO schema_migrations (name, applied_at) VALUES (?, ?)")
            .bind(name)
            .bind(ts(Utc::now()))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        tracing::info!(migration = name, "applied database migration");
    }
    Ok(())
}

/// A time as stored: `2026-12-09T03:30:00Z`.
pub fn ts(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn parse_ts(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn opens_and_migrates_once() {
        let pool = open(":memory:").await.unwrap();
        migrate(&pool).await.unwrap();
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM schema_migrations")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, MIGRATIONS.len() as i64);
    }

    #[tokio::test]
    async fn a_database_from_before_ad_spend_was_dropped_still_opens() {
        // Build it the way the first version did, with that version's rows.
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await
            .unwrap();
        sqlx::raw_sql(MIGRATIONS[0].1).execute(&pool).await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE schema_migrations (name TEXT PRIMARY KEY, applied_at TEXT NOT NULL);
             INSERT INTO schema_migrations VALUES ('0001_init', '2026-12-09T00:00:00Z');
             INSERT INTO shops (id, domain, name, timezone, currency, created_at)
                 VALUES (1, 'a.myshopify.com', 'A', 'UTC', 'USD', '2026-12-09T00:00:00Z');
             INSERT INTO ad_spend VALUES (1, 'meta', '2026-12-08', 153000);
             INSERT INTO metric_snapshots VALUES
                 (1, 'ad_return', '{}', '2026-12-09T00:00:00Z', '2026-12-09T00:00:00Z'),
                 (1, 'late_orders', '{}', '2026-12-09T00:00:00Z', '2026-12-09T00:00:00Z');
             INSERT INTO credentials VALUES
                 (1, 'meta', x'00', x'00', '{}', '2026-12-09T00:00:00Z'),
                 (1, 'google_ads', x'00', x'00', '{}', '2026-12-09T00:00:00Z'),
                 (1, 'shopify', x'00', x'00', '{}', '2026-12-09T00:00:00Z');
             INSERT INTO source_status (shop_id, source) VALUES
                 (1, 'meta'), (1, 'google_ads'), (1, 'shopify'), (1, 'warehouse');",
        )
        .execute(&pool)
        .await
        .unwrap();

        migrate(&pool).await.unwrap();

        let names = |sql: &'static str| {
            let pool = pool.clone();
            async move {
                let rows: Vec<(String,)> = sqlx::query_as(sql).fetch_all(&pool).await.unwrap();
                rows.into_iter().map(|(n,)| n).collect::<Vec<_>>()
            }
        };
        assert!(
            names("SELECT name FROM sqlite_master WHERE name = 'ad_spend'")
                .await
                .is_empty()
        );
        assert_eq!(
            names("SELECT screen FROM metric_snapshots").await,
            ["late_orders"]
        );
        assert_eq!(names("SELECT kind FROM credentials").await, ["shopify"]);
        assert_eq!(
            names("SELECT source FROM source_status ORDER BY source").await,
            ["shopify", "warehouse"]
        );
    }

    #[test]
    fn times_round_trip() {
        let at = parse_ts("2026-12-09T03:30:00Z").unwrap();
        assert_eq!(ts(at), "2026-12-09T03:30:00Z");
        assert!(parse_ts("yesterday").is_none());
    }
}
