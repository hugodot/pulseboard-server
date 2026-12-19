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
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{ConnectOptions, Connection, SqliteConnection, SqlitePool};

use crate::error::{Error, Result};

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
    (
        "0008_shops_have_no_domain",
        include_str!("../../migrations/0008_shops_have_no_domain.sql"),
    ),
];

// Migrations that make a table again which other tables point at. Dropping
// the old table with foreign keys on would delete the rows that point at it,
// so these run with foreign keys off, and are kept only if every row still
// points at something afterwards.
const REBUILDS: &[&str] = &["0008_shops_have_no_domain"];

// Open (and create) the database at `path`. `:memory:` gives a private
// in-memory database, used by tests.
pub async fn open(path: &str) -> Result<SqlitePool> {
    if path == ":memory:" {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        // One connection that never closes, or the database would vanish.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await?;
        let mut conn = pool.acquire().await?;
        migrate(&mut conn).await?;
        drop(conn);
        return Ok(pool);
    }
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10));
    // Migrate on a connection of its own, closed before the shared ones
    // open. A connection that saw a table before a migration changed it can
    // go on reading that table's columns in their old places.
    let mut conn = options.connect().await?;
    migrate(&mut conn).await?;
    conn.close().await?;
    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await?;
    Ok(pool)
}

async fn migrate(conn: &mut SqliteConnection) -> Result<()> {
    sqlx::query("CREATE TABLE IF NOT EXISTS schema_migrations (name TEXT PRIMARY KEY, applied_at TEXT NOT NULL)")
        .execute(&mut *conn)
        .await?;
    for (name, sql) in MIGRATIONS {
        let done: Option<(String,)> = sqlx::query_as("SELECT name FROM schema_migrations WHERE name = ?")
            .bind(name)
            .fetch_optional(&mut *conn)
            .await?;
        if done.is_some() {
            continue;
        }
        let rebuild = REBUILDS.contains(name);
        // SQLite ignores this inside a transaction, so it comes first.
        if rebuild {
            sqlx::query("PRAGMA foreign_keys = OFF")
                .execute(&mut *conn)
                .await?;
        }
        let applied = apply(conn, name, sql, rebuild).await;
        if rebuild {
            sqlx::query("PRAGMA foreign_keys = ON")
                .execute(&mut *conn)
                .await?;
        }
        applied?;
        tracing::info!(migration = name, "applied database migration");
    }
    Ok(())
}

// One migration, all of it or none of it.
async fn apply(conn: &mut SqliteConnection, name: &str, sql: &str, rebuild: bool) -> Result<()> {
    let mut tx = conn.begin().await?;
    sqlx::raw_sql(sql).execute(&mut *tx).await?;
    if rebuild {
        let orphans = sqlx::query("PRAGMA foreign_key_check")
            .fetch_all(&mut *tx)
            .await?;
        if !orphans.is_empty() {
            // Leaving here undoes the migration: nothing was committed.
            return Err(Error::Invalid(format!(
                "migration {name} would leave {} rows pointing at nothing. Nothing was changed",
                orphans.len()
            )));
        }
    }
    sqlx::query("INSERT INTO schema_migrations (name, applied_at) VALUES (?, ?)")
        .bind(name)
        .bind(ts(Utc::now()))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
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

    // Bring a test database up to date, as `open` does.
    async fn migrate_all(pool: &SqlitePool) {
        let mut conn = pool.acquire().await.unwrap();
        migrate(&mut conn).await.unwrap();
    }

    #[tokio::test]
    async fn opens_and_migrates_once() {
        let pool = open(":memory:").await.unwrap();
        migrate_all(&pool).await;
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

        migrate_all(&pool).await;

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

        migrate_all(&pool).await;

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
            "INSERT INTO shops (id, name, timezone, currency, created_at)
                 VALUES (1, 'A', 'UTC', 'USD', '2026-12-09T00:00:00Z');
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

    // A database as every version before 0008 left it: each shop has a
    // domain, and settings, numbers, a settings link and devices that point
    // at the shop. Two of the shops share a name.
    async fn shops_with_domains(pool: &SqlitePool) {
        sqlx::raw_sql("CREATE TABLE schema_migrations (name TEXT PRIMARY KEY, applied_at TEXT NOT NULL)")
            .execute(pool)
            .await
            .unwrap();
        let (last, earlier) = MIGRATIONS.split_last().unwrap();
        assert_eq!(last.0, "0008_shops_have_no_domain");
        for (name, sql) in earlier {
            sqlx::raw_sql(sql).execute(pool).await.unwrap();
            sqlx::query("INSERT INTO schema_migrations VALUES (?, '2026-12-16T00:00:00Z')")
                .bind(name)
                .execute(pool)
                .await
                .unwrap();
        }
        sqlx::raw_sql(
            "INSERT INTO shops (id, domain, name, timezone, currency, upcroft_store_id, ota_rollout, created_at) VALUES
                 (1, 'tidebreak-outfitters.myshopify.com', 'Tidebreak Outfitters', 'America/New_York', 'USD', 'store-7', 1, '2026-12-09T00:00:00Z'),
                 (2, 'example-store.myshopify.com', 'Example Store', 'Australia/Sydney', 'AUD', NULL, 0, '2026-12-10T00:00:00Z'),
                 (3, 'example-store-2.myshopify.com', 'example store', 'UTC', 'USD', NULL, 0, '2026-12-11T00:00:00Z');
             INSERT INTO shop_settings VALUES (1, '{\"handling_days\":3}', '2026-12-09T00:00:00Z');
             INSERT INTO metric_snapshots VALUES
                 (1, 'late_orders', '{}', '2026-12-09T00:00:00Z', '2026-12-09T00:00:00Z'),
                 (2, 'late_orders', '{}', '2026-12-09T00:00:00Z', '2026-12-09T00:00:00Z');
             INSERT INTO source_status (shop_id, source) VALUES (1, 'warehouse'), (3, 'warehouse');
             INSERT INTO settings_links (id, shop_id, token_hash, created_at) VALUES (1, 1, 'link-hash', '2026-12-09T00:00:00Z');
             INSERT INTO devices (id, mac, token_hash, shop_id, state, created_at) VALUES
                 (1, 'AA:BB:CC:DD:EE:01', 'token-1', 1, 'paired', '2026-12-09T00:00:00Z'),
                 (2, 'AA:BB:CC:DD:EE:02', 'token-2', 3, 'paired', '2026-12-09T00:00:00Z');
             INSERT INTO device_telemetry (device_id, at) VALUES (1, '2026-12-09T00:10:00Z');",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_database_whose_shops_had_domains_keeps_everything_else() {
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
        shops_with_domains(&pool).await;

        migrate_all(&pool).await;

        // The domain is gone, and nothing else about a shop has changed.
        let columns: Vec<(String,)> = sqlx::query_as("SELECT name FROM pragma_table_info('shops')")
            .fetch_all(&pool)
            .await
            .unwrap();
        let columns: Vec<&str> = columns.iter().map(|(c,)| c.as_str()).collect();
        assert_eq!(
            columns,
            [
                "id",
                "name",
                "timezone",
                "currency",
                "upcroft_store_id",
                "ota_rollout",
                "created_at"
            ]
        );
        let shop = shops::by_id(&pool, 1).await.unwrap().unwrap();
        assert_eq!(shop.name, "Tidebreak Outfitters");
        assert_eq!(shop.timezone, chrono_tz::America::New_York);
        assert_eq!(shop.currency, "USD");
        assert_eq!(shop.upcroft_store_id.as_deref(), Some("store-7"));
        assert!(shop.ota_rollout);

        // Of two shops with one name, the older keeps it.
        let names: Vec<(i64, String)> = sqlx::query_as("SELECT id, name FROM shops ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        let names: Vec<(i64, &str)> = names.iter().map(|(id, n)| (*id, n.as_str())).collect();
        assert_eq!(
            names,
            [
                (1, "Tidebreak Outfitters"),
                (2, "Example Store"),
                (3, "example store (3)")
            ]
        );
        assert_eq!(
            shops::require(&pool, "tidebreak outfitters")
                .await
                .unwrap()
                .id,
            1
        );

        // Everything that pointed at a shop still does.
        let count = |sql: &'static str| {
            let pool = pool.clone();
            async move {
                let (n,): (i64,) = sqlx::query_as(sql).fetch_one(&pool).await.unwrap();
                n
            }
        };
        assert_eq!(shops::settings(&pool, 1).await.unwrap().handling_days, 3);
        assert_eq!(count("SELECT COUNT(*) FROM metric_snapshots").await, 2);
        assert_eq!(count("SELECT COUNT(*) FROM source_status").await, 2);
        assert_eq!(count("SELECT COUNT(*) FROM settings_links").await, 1);
        for (hash, shop_id) in [("token-1", 1), ("token-2", 3)] {
            let device = devices::by_token_hash(&pool, hash).await.unwrap().unwrap();
            assert_eq!(device.shop_id, Some(shop_id));
        }
        assert_eq!(devices::check_in_count(&pool, 1).await.unwrap(), 1);

        // Foreign keys are back on: what belongs to a shop goes with it, and
        // nothing can point at a shop that is not there.
        assert_eq!(count("PRAGMA foreign_keys").await, 1);
        sqlx::query("DELETE FROM shops WHERE id = 2")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(count("SELECT COUNT(*) FROM metric_snapshots").await, 1);
        assert!(
            sqlx::query("INSERT INTO source_status (shop_id, source) VALUES (99, 'warehouse')")
                .execute(&pool)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn a_database_file_whose_shops_had_domains_reads_right_on_every_connection() {
        // A file, so the server's several connections. One that had seen the
        // shops table before it changed read every shop's columns one place
        // along: its currency where its time zone should be.
        let path = std::env::temp_dir().join(format!("pulseboard-db-domains-{}.db", std::process::id()));
        let path = path.to_str().unwrap();
        let remove = || {
            for suffix in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{path}{suffix}"));
            }
        };
        remove();
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true);
        let old = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        shops_with_domains(&old).await;
        old.close().await;

        let pool = open(path).await.unwrap();
        let reads: Vec<_> = (0..16)
            .map(|_| {
                let pool = pool.clone();
                tokio::spawn(async move { shops::list(&pool).await })
            })
            .collect();
        for read in reads {
            let all = read.await.unwrap().unwrap();
            let seen: Vec<(&str, &str, &str)> = all
                .iter()
                .map(|s| (s.name.as_str(), s.timezone.name(), s.currency.as_str()))
                .collect();
            assert_eq!(
                seen,
                [
                    ("Example Store", "Australia/Sydney", "AUD"),
                    ("example store (3)", "UTC", "USD"),
                    ("Tidebreak Outfitters", "America/New_York", "USD")
                ]
            );
        }
        // Each of the shared connections has foreign keys on.
        assert!(pool.size() > 1, "the reads shared one connection");
        pool.close().await;
        remove();
    }

    #[test]
    fn times_round_trip() {
        let at = parse_ts("2026-12-09T03:30:00Z").unwrap();
        assert_eq!(ts(at), "2026-12-09T03:30:00Z");
        assert!(parse_ts("yesterday").is_none());
    }
}
