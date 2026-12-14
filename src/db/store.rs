//! The smaller tables: encrypted credentials, metric snapshots, source
//! status, ad spend, settings links and OAuth hand-offs.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{Row, SqlitePool};

use super::{parse_ts, ts};
use crate::crypto::MasterKey;
use crate::error::{Error, Result};
use crate::metrics::{ScreenData, ScreenKind};
use crate::token;

// ---- Credentials -----------------------------------------------------------

/// Store a credential, encrypted. `secret` is whatever the connector needs
/// (a token, or a small JSON document). `detail` is not secret.
pub async fn put_credential(
    pool: &SqlitePool,
    key: &MasterKey,
    shop_id: i64,
    kind: &str,
    secret: &str,
    detail: &serde_json::Value,
) -> Result<()> {
    let (nonce, ciphertext) = key.encrypt(secret.as_bytes())?;
    sqlx::query(
        "INSERT INTO credentials (shop_id, kind, nonce, ciphertext, detail, updated_at) VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (shop_id, kind) DO UPDATE SET nonce = excluded.nonce, ciphertext = excluded.ciphertext,
             detail = excluded.detail, updated_at = excluded.updated_at",
    )
    .bind(shop_id)
    .bind(kind)
    .bind(nonce)
    .bind(ciphertext)
    .bind(detail.to_string())
    .bind(ts(Utc::now()))
    .execute(pool)
    .await?;
    Ok(())
}

/// The decrypted secret and its detail, if the shop has that credential.
pub async fn credential(
    pool: &SqlitePool,
    key: &MasterKey,
    shop_id: i64,
    kind: &str,
) -> Result<Option<(String, serde_json::Value)>> {
    let row = sqlx::query(
        "SELECT nonce, ciphertext, detail FROM credentials WHERE shop_id = ? AND kind = ?",
    )
    .bind(shop_id)
    .bind(kind)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let plaintext = key.decrypt(
        &row.get::<Vec<u8>, _>("nonce"),
        &row.get::<Vec<u8>, _>("ciphertext"),
    )?;
    let secret = String::from_utf8(plaintext)
        .map_err(|_| Error::Crypto("stored credential is not text".into()))?;
    let detail =
        serde_json::from_str(&row.get::<String, _>("detail")).unwrap_or(serde_json::Value::Null);
    Ok(Some((secret, detail)))
}

/// Which credentials a shop has, with their details. No secrets.
pub async fn credential_kinds(
    pool: &SqlitePool,
    shop_id: i64,
) -> Result<Vec<(String, serde_json::Value)>> {
    let rows = sqlx::query("SELECT kind, detail FROM credentials WHERE shop_id = ? ORDER BY kind")
        .bind(shop_id)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let detail = serde_json::from_str(&r.get::<String, _>("detail"))
                .unwrap_or(serde_json::Value::Null);
            (r.get("kind"), detail)
        })
        .collect())
}

pub async fn delete_credential(pool: &SqlitePool, shop_id: i64, kind: &str) -> Result<()> {
    sqlx::query("DELETE FROM credentials WHERE shop_id = ? AND kind = ?")
        .bind(shop_id)
        .bind(kind)
        .execute(pool)
        .await?;
    Ok(())
}

// ---- Metric snapshots ------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub data: ScreenData,
    /// When the source data was built.
    pub build_time: DateTime<Utc>,
    pub computed_at: DateTime<Utc>,
}

pub async fn put_snapshot(
    pool: &SqlitePool,
    shop_id: i64,
    data: &ScreenData,
    build_time: DateTime<Utc>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO metric_snapshots (shop_id, screen, data, build_time, computed_at) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (shop_id, screen) DO UPDATE SET data = excluded.data, build_time = excluded.build_time,
             computed_at = excluded.computed_at",
    )
    .bind(shop_id)
    .bind(data.kind().key())
    .bind(serde_json::to_string(data)?)
    .bind(ts(build_time))
    .bind(ts(Utc::now()))
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn snapshot(
    pool: &SqlitePool,
    shop_id: i64,
    kind: ScreenKind,
) -> Result<Option<Snapshot>> {
    let row = sqlx::query("SELECT data, build_time, computed_at FROM metric_snapshots WHERE shop_id = ? AND screen = ?")
        .bind(shop_id)
        .bind(kind.key())
        .fetch_optional(pool)
        .await?;
    let Some(row) = row else { return Ok(None) };
    // A snapshot written by an older build may no longer parse. Treat it as
    // missing: the next refresh replaces it.
    let Ok(data) = serde_json::from_str::<ScreenData>(&row.get::<String, _>("data")) else {
        return Ok(None);
    };
    let time = |col: &str| parse_ts(&row.get::<String, _>(col)).unwrap_or_default();
    Ok(Some(Snapshot {
        data,
        build_time: time("build_time"),
        computed_at: time("computed_at"),
    }))
}

pub async fn delete_snapshot(pool: &SqlitePool, shop_id: i64, kind: ScreenKind) -> Result<()> {
    sqlx::query("DELETE FROM metric_snapshots WHERE shop_id = ? AND screen = ?")
        .bind(shop_id)
        .bind(kind.key())
        .execute(pool)
        .await?;
    Ok(())
}

/// The screens a shop has numbers for.
pub async fn snapshot_kinds(pool: &SqlitePool, shop_id: i64) -> Result<Vec<ScreenKind>> {
    let rows: Vec<(String,)> =
        sqlx::query_as("SELECT screen FROM metric_snapshots WHERE shop_id = ?")
            .bind(shop_id)
            .fetch_all(pool)
            .await?;
    Ok(rows
        .iter()
        .filter_map(|(k,)| ScreenKind::from_key(k))
        .collect())
}

// ---- Source status ---------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceStatus {
    pub source: String,
    /// When the warehouse last rebuilt. Other sources leave it empty.
    pub build_time: Option<DateTime<Utc>>,
    pub last_ok_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub last_error_at: Option<DateTime<Utc>>,
}

impl SourceStatus {
    /// How long the source has been failing, if its last attempt failed.
    pub fn failing_since(&self) -> Option<DateTime<Utc>> {
        let error_at = self.last_error_at?;
        match self.last_ok_at {
            Some(ok) if ok >= error_at => None,
            Some(ok) => Some(ok),
            None => Some(error_at),
        }
    }
}

pub async fn source_ok(
    pool: &SqlitePool,
    shop_id: i64,
    source: &str,
    build_time: Option<DateTime<Utc>>,
    at: DateTime<Utc>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO source_status (shop_id, source, build_time, last_ok_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (shop_id, source) DO UPDATE SET
             build_time = COALESCE(excluded.build_time, source_status.build_time), last_ok_at = excluded.last_ok_at",
    )
    .bind(shop_id)
    .bind(source)
    .bind(build_time.map(ts))
    .bind(ts(at))
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn source_failed(
    pool: &SqlitePool,
    shop_id: i64,
    source: &str,
    error: &str,
    at: DateTime<Utc>,
) -> Result<()> {
    let error: String = error.chars().take(300).collect();
    sqlx::query(
        "INSERT INTO source_status (shop_id, source, last_error, last_error_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (shop_id, source) DO UPDATE SET last_error = excluded.last_error, last_error_at = excluded.last_error_at",
    )
    .bind(shop_id)
    .bind(source)
    .bind(error)
    .bind(ts(at))
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn source_statuses(pool: &SqlitePool, shop_id: i64) -> Result<Vec<SourceStatus>> {
    let rows = sqlx::query("SELECT * FROM source_status WHERE shop_id = ? ORDER BY source")
        .bind(shop_id)
        .fetch_all(pool)
        .await?;
    let time = |r: &sqlx::sqlite::SqliteRow, col: &str| {
        r.get::<Option<String>, _>(col)
            .as_deref()
            .and_then(parse_ts)
    };
    Ok(rows
        .iter()
        .map(|r| SourceStatus {
            source: r.get("source"),
            build_time: time(r, "build_time"),
            last_ok_at: time(r, "last_ok_at"),
            last_error: r.get("last_error"),
            last_error_at: time(r, "last_error_at"),
        })
        .collect())
}

pub async fn source_status(
    pool: &SqlitePool,
    shop_id: i64,
    source: &str,
) -> Result<Option<SourceStatus>> {
    Ok(source_statuses(pool, shop_id)
        .await?
        .into_iter()
        .find(|s| s.source == source))
}

// ---- Ad spend --------------------------------------------------------------

pub async fn put_ad_spend(
    pool: &SqlitePool,
    shop_id: i64,
    source: &str,
    day: NaiveDate,
    spend_cents: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO ad_spend (shop_id, source, day, spend_cents) VALUES (?, ?, ?, ?)
         ON CONFLICT (shop_id, source, day) DO UPDATE SET spend_cents = excluded.spend_cents",
    )
    .bind(shop_id)
    .bind(source)
    .bind(day.to_string())
    .bind(spend_cents)
    .execute(pool)
    .await?;
    Ok(())
}

/// Total spend across networks for one local day. `None` if no network has
/// reported that day.
pub async fn ad_spend_on(pool: &SqlitePool, shop_id: i64, day: NaiveDate) -> Result<Option<i64>> {
    let (total,): (Option<i64>,) =
        sqlx::query_as("SELECT SUM(spend_cents) FROM ad_spend WHERE shop_id = ? AND day = ?")
            .bind(shop_id)
            .bind(day.to_string())
            .fetch_one(pool)
            .await?;
    Ok(total)
}

// ---- Settings links --------------------------------------------------------

/// Make a new link token for a shop's settings page. Returned once.
pub async fn create_settings_link(pool: &SqlitePool, shop_id: i64) -> Result<String> {
    let plaintext = token::generate();
    sqlx::query("INSERT INTO settings_links (shop_id, token_hash, created_at) VALUES (?, ?, ?)")
        .bind(shop_id)
        .bind(token::hash(&plaintext))
        .bind(ts(Utc::now()))
        .execute(pool)
        .await?;
    Ok(plaintext)
}

/// The shop a settings link opens, if the link is real and not revoked.
pub async fn shop_for_settings_link(pool: &SqlitePool, link_token: &str) -> Result<Option<i64>> {
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT shop_id FROM settings_links WHERE token_hash = ? AND revoked_at IS NULL",
    )
    .bind(token::hash(link_token))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| r.0))
}

/// Revoke every settings link of a shop. Returns how many stopped working.
pub async fn revoke_settings_links(pool: &SqlitePool, shop_id: i64) -> Result<u64> {
    let done = sqlx::query(
        "UPDATE settings_links SET revoked_at = ? WHERE shop_id = ? AND revoked_at IS NULL",
    )
    .bind(ts(Utc::now()))
    .bind(shop_id)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

// ---- OAuth hand-offs -------------------------------------------------------

/// Start an OAuth hand-off. Returns the `state` value to send to the provider.
pub async fn create_oauth_state(
    pool: &SqlitePool,
    shop_id: i64,
    provider: &str,
    link_token: &str,
) -> Result<String> {
    let state = token::generate();
    sqlx::query("INSERT INTO oauth_states (state_hash, shop_id, provider, link_token, created_at) VALUES (?, ?, ?, ?, ?)")
        .bind(token::hash(&state))
        .bind(shop_id)
        .bind(provider)
        .bind(link_token)
        .bind(ts(Utc::now()))
        .execute(pool)
        .await?;
    Ok(state)
}

/// Finish an OAuth hand-off: returns `(shop_id, link_token)` if `state` was
/// issued for this provider in the last 15 minutes. A state works once.
pub async fn take_oauth_state(
    pool: &SqlitePool,
    state: &str,
    provider: &str,
    now: DateTime<Utc>,
) -> Result<Option<(i64, String)>> {
    let hash = token::hash(state);
    let row = sqlx::query("SELECT shop_id, link_token, created_at FROM oauth_states WHERE state_hash = ? AND provider = ?")
        .bind(&hash)
        .bind(provider)
        .fetch_optional(pool)
        .await?;
    sqlx::query("DELETE FROM oauth_states WHERE state_hash = ?")
        .bind(&hash)
        .execute(pool)
        .await?;
    let Some(row) = row else { return Ok(None) };
    let created = parse_ts(&row.get::<String, _>("created_at")).unwrap_or_default();
    if now - created > chrono::Duration::minutes(15) {
        return Ok(None);
    }
    Ok(Some((row.get("shop_id"), row.get("link_token"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, shops};

    async fn setup() -> (SqlitePool, i64) {
        let pool = db::open(":memory:").await.unwrap();
        let shop = shops::add(&pool, "a.myshopify.com", "A", "UTC", "USD")
            .await
            .unwrap();
        (pool, shop.id)
    }

    #[tokio::test]
    async fn credentials_are_encrypted_at_rest() {
        let (pool, shop) = setup().await;
        let key = MasterKey::from_hex(&"0a".repeat(32)).unwrap();
        let detail = serde_json::json!({"account": "act_123"});
        put_credential(&pool, &key, shop, "meta", "EAAB-secret-token", &detail)
            .await
            .unwrap();

        let (stored,): (Vec<u8>,) = sqlx::query_as("SELECT ciphertext FROM credentials")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(!String::from_utf8_lossy(&stored).contains("secret"));

        let (secret, got) = credential(&pool, &key, shop, "meta")
            .await
            .unwrap()
            .unwrap();
        assert_eq!((secret.as_str(), &got), ("EAAB-secret-token", &detail));
        assert_eq!(
            credential_kinds(&pool, shop).await.unwrap(),
            vec![("meta".to_string(), detail)]
        );

        let wrong = MasterKey::from_hex(&"0b".repeat(32)).unwrap();
        assert!(credential(&pool, &wrong, shop, "meta").await.is_err());
        delete_credential(&pool, shop, "meta").await.unwrap();
        assert!(
            credential(&pool, &key, shop, "meta")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn snapshots_round_trip() {
        let (pool, shop) = setup().await;
        let data = ScreenData::example(ScreenKind::LateOrders);
        let built = db::parse_ts("2026-12-09T19:30:00Z").unwrap();
        put_snapshot(&pool, shop, &data, built).await.unwrap();
        put_snapshot(&pool, shop, &data, built).await.unwrap();
        let got = snapshot(&pool, shop, ScreenKind::LateOrders)
            .await
            .unwrap()
            .unwrap();
        assert_eq!((got.data, got.build_time), (data, built));
        assert!(
            snapshot(&pool, shop, ScreenKind::Topics)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            snapshot_kinds(&pool, shop).await.unwrap(),
            vec![ScreenKind::LateOrders]
        );
    }

    #[tokio::test]
    async fn source_status_tracks_failures() {
        let (pool, shop) = setup().await;
        let t = |s: &str| db::parse_ts(s).unwrap();
        source_ok(
            &pool,
            shop,
            "warehouse",
            Some(t("2026-12-09T19:30:00Z")),
            t("2026-12-09T19:35:00Z"),
        )
        .await
        .unwrap();
        let s = source_status(&pool, shop, "warehouse")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(s.failing_since(), None);
        source_failed(
            &pool,
            shop,
            "warehouse",
            "timed out",
            t("2026-12-09T19:40:00Z"),
        )
        .await
        .unwrap();
        let s = source_status(&pool, shop, "warehouse")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(s.failing_since(), Some(t("2026-12-09T19:35:00Z")));
        assert_eq!(s.build_time, Some(t("2026-12-09T19:30:00Z")));
        source_ok(&pool, shop, "warehouse", None, t("2026-12-09T19:45:00Z"))
            .await
            .unwrap();
        let s = source_status(&pool, shop, "warehouse")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (s.failing_since(), s.build_time),
            (None, Some(t("2026-12-09T19:30:00Z")))
        );
    }

    #[tokio::test]
    async fn settings_links_work_until_revoked() {
        let (pool, shop) = setup().await;
        let link = create_settings_link(&pool, shop).await.unwrap();
        assert_eq!(
            shop_for_settings_link(&pool, &link).await.unwrap(),
            Some(shop)
        );
        assert_eq!(
            shop_for_settings_link(&pool, "made-up").await.unwrap(),
            None
        );
        assert_eq!(revoke_settings_links(&pool, shop).await.unwrap(), 1);
        assert_eq!(shop_for_settings_link(&pool, &link).await.unwrap(), None);
    }

    #[tokio::test]
    async fn oauth_states_work_once_and_expire() {
        let (pool, shop) = setup().await;
        let now = Utc::now();
        let state = create_oauth_state(&pool, shop, "meta", "link")
            .await
            .unwrap();
        assert_eq!(
            take_oauth_state(&pool, &state, "google_ads", now)
                .await
                .unwrap(),
            None
        );
        let state = create_oauth_state(&pool, shop, "meta", "link")
            .await
            .unwrap();
        assert_eq!(
            take_oauth_state(&pool, &state, "meta", now).await.unwrap(),
            Some((shop, "link".into()))
        );
        assert_eq!(
            take_oauth_state(&pool, &state, "meta", now).await.unwrap(),
            None
        );
        let state = create_oauth_state(&pool, shop, "meta", "link")
            .await
            .unwrap();
        let later = now + chrono::Duration::minutes(16);
        assert_eq!(
            take_oauth_state(&pool, &state, "meta", later)
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn ad_spend_sums_networks() {
        let (pool, shop) = setup().await;
        let day = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        assert_eq!(ad_spend_on(&pool, shop, day).await.unwrap(), None);
        put_ad_spend(&pool, shop, "meta", day, 153_000)
            .await
            .unwrap();
        put_ad_spend(&pool, shop, "google_ads", day, 102_000)
            .await
            .unwrap();
        put_ad_spend(&pool, shop, "meta", day, 153_000)
            .await
            .unwrap();
        assert_eq!(ad_spend_on(&pool, shop, day).await.unwrap(), Some(255_000));
    }
}
