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

// Each migration runs once, in order. Add new files; never edit old ones.
const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_init", include_str!("../../migrations/0001_init.sql")),
    (
        "0002_drop_ad_spend",
        include_str!("../../migrations/0002_drop_ad_spend.sql"),
    ),
    (
        "0003_manual_registration",
        include_str!("../../migrations/0003_manual_registration.sql"),
    ),
    (
        "0004_admin_sessions",
        include_str!("../../migrations/0004_admin_sessions.sql"),
    ),
    (
        "0005_upcroft_only",
        include_str!("../../migrations/0005_upcroft_only.sql"),
    ),
    (
        "0006_screen_batches",
        include_str!("../../migrations/0006_screen_batches.sql"),
    ),
    (
        "0007_one_record_per_unit",
        include_str!("../../migrations/0007_one_record_per_unit.sql"),
    ),
];

// Open (and create) the database at `path`. `:memory:` gives a private
// in-memory database, used by tests.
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
        let done: Option<(String,)> = sqlx::query_as("SELECT name FROM schema_migrations WHERE name = ?")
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

// A time as stored: `2026-12-09T03:30:00Z`.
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
    async fn a_database_from_the_first_version_still_opens() {
        // Build it the way the first version did, with that version's rows:
        // ad spend, and accounts connected for Meta, Google Ads and Shopify.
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
                 (1, 'conversion', '{}', '2026-12-09T00:00:00Z', '2026-12-09T00:00:00Z'),
                 (1, 'late_orders', '{}', '2026-12-09T00:00:00Z', '2026-12-09T00:00:00Z');
             INSERT INTO credentials VALUES
                 (1, 'meta', x'00', x'00', '{}', '2026-12-09T00:00:00Z'),
                 (1, 'google_ads', x'00', x'00', '{}', '2026-12-09T00:00:00Z'),
                 (1, 'shopify', x'00', x'00', '{}', '2026-12-09T00:00:00Z');
             INSERT INTO source_status (shop_id, source) VALUES
                 (1, 'meta'), (1, 'google_ads'), (1, 'shopify'), (1, 'warehouse');
             INSERT INTO oauth_states VALUES ('hash', 1, 'shopify', 'link', '2026-12-09T00:00:00Z');",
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
        // Everything kept for ad spend and for connected accounts is gone.
        assert!(
            names("SELECT name FROM sqlite_master WHERE name IN ('ad_spend', 'credentials', 'oauth_states')")
                .await
                .is_empty()
        );
        // Only the warehouse's screens and the warehouse's status are left.
        assert_eq!(
            names("SELECT screen FROM metric_snapshots").await,
            ["late_orders"]
        );
        assert_eq!(
            names("SELECT source FROM source_status ORDER BY source").await,
            ["warehouse"]
        );
    }

    #[tokio::test]
    async fn a_database_with_self_registered_devices_still_opens() {
        // As the first two versions left it: units that registered
        // themselves, one linked to a shop and one still showing a pair code.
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
        sqlx::raw_sql(MIGRATIONS[1].1).execute(&pool).await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE schema_migrations (name TEXT PRIMARY KEY, applied_at TEXT NOT NULL);
             INSERT INTO schema_migrations VALUES
                 ('0001_init', '2026-12-09T00:00:00Z'), ('0002_drop_ad_spend', '2026-12-14T00:00:00Z');
             INSERT INTO shops (id, domain, name, timezone, currency, created_at)
                 VALUES (1, 'example-store.myshopify.com', 'Example Store', 'UTC', 'USD', '2026-12-09T00:00:00Z');
             INSERT INTO devices (id, mac, token_hash, shop_id, state, pair_code, factory, created_at) VALUES
                 (1, 'AA:BB:CC:DD:EE:01', 'hash-linked', 1, 'paired', NULL, 0, '2026-12-09T00:00:00Z'),
                 (2, 'AA:BB:CC:DD:EE:02', 'hash-unlinked', NULL, 'unpaired', 'K7Q-2MX', 0, '2026-12-09T00:00:00Z'),
                 (3, 'AA:BB:CC:DD:EE:03', 'hash-factory', 1, 'paired', NULL, 1, '2026-12-09T00:00:00Z');
             INSERT INTO device_telemetry (device_id, at) VALUES (1, '2026-12-09T00:10:00Z');",
        )
        .execute(&pool)
        .await
        .unwrap();

        migrate(&pool).await.unwrap();

        // Units that had a shop keep working with the token they have.
        for (hash, id) in [("hash-linked", 1), ("hash-factory", 3)] {
            let device = devices::by_token_hash(&pool, hash).await.unwrap().unwrap();
            assert_eq!(
                (device.id, device.state, device.shop_id),
                (id, devices::DeviceState::Registered, Some(1))
            );
        }
        // The one nobody linked has nothing to show: its token is dead.
        let unlinked = devices::by_token_hash(&pool, "hash-unlinked")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(unlinked.state, devices::DeviceState::Revoked);
        // History is kept, and the old columns are gone.
        assert_eq!(devices::check_in_count(&pool, 1).await.unwrap(), 1);
        let columns: Vec<(String,)> = sqlx::query_as("SELECT name FROM pragma_table_info('devices')")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert!(
            !columns
                .iter()
                .any(|(c,)| c == "pair_code" || c == "factory")
        );
    }

    #[tokio::test]
    async fn a_unit_registered_twice_is_left_with_one_record() {
        // As the versions before this one left it: registering a unit again
        // kept its old record, marked revoked, next to the new one.
        let pool = open(":memory:").await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO shops (id, domain, name, timezone, currency, created_at)
                 VALUES (1, 'a.myshopify.com', 'A', 'UTC', 'USD', '2026-12-09T00:00:00Z');
             INSERT INTO devices (id, mac, token_hash, shop_id, state, created_at) VALUES
                 (1, 'AA:BB:CC:DD:EE:01', 'old-token', 1, 'revoked', '2026-12-09T00:00:00Z'),
                 (2, 'AA:BB:CC:DD:EE:01', 'new-token', 1, 'paired', '2026-12-10T00:00:00Z'),
                 (3, 'AA:BB:CC:DD:EE:02', 'swapped-out', 1, 'revoked', '2026-12-09T00:00:00Z'),
                 (4, 'AA:BB:CC:DD:EE:03', 'older', 1, 'revoked', '2026-12-09T00:00:00Z'),
                 (5, 'AA:BB:CC:DD:EE:03', 'newer', 1, 'revoked', '2026-12-10T00:00:00Z'),
                 (6, 'AA:BB:CC:DD:EE:04', 'only', 1, 'paired', '2026-12-09T00:00:00Z');
             INSERT INTO device_telemetry (device_id, at) VALUES
                 (1, '2026-12-09T00:10:00Z'), (1, '2026-12-09T00:20:00Z'), (2, '2026-12-10T00:10:00Z'),
                 (3, '2026-12-09T00:10:00Z'), (4, '2026-12-09T00:10:00Z'), (6, '2026-12-09T00:10:00Z');",
        )
        .execute(&pool)
        .await
        .unwrap();
        let (name, sql) = MIGRATIONS[6];
        assert_eq!(name, "0007_one_record_per_unit");
        sqlx::raw_sql(sql).execute(&pool).await.unwrap();

        // One record per unit: the one that works, or else the newest.
        let kept: Vec<(i64, String)> = sqlx::query_as("SELECT id, token_hash FROM devices ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        let kept: Vec<(i64, &str)> = kept.iter().map(|(id, t)| (*id, t.as_str())).collect();
        assert_eq!(
            kept,
            [
                (2, "new-token"),
                (3, "swapped-out"),
                (5, "newer"),
                (6, "only")
            ]
        );
        // A unit that was revoked on purpose is still listed as revoked.
        let revoked = devices::by_id(&pool, 3).await.unwrap().unwrap();
        assert_eq!(revoked.state, devices::DeviceState::Revoked);
        // No check-in is lost: each kept record has its unit's whole history.
        for (id, count) in [(2, 3), (3, 1), (5, 1), (6, 1)] {
            assert_eq!(
                devices::check_in_count(&pool, id).await.unwrap(),
                count,
                "device {id}"
            );
        }
    }

    #[test]
    fn times_round_trip() {
        let at = parse_ts("2026-12-09T03:30:00Z").unwrap();
        assert_eq!(ts(at), "2026-12-09T03:30:00Z");
        assert!(parse_ts("yesterday").is_none());
    }
}
