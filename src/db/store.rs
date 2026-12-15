//! The smaller tables: encrypted credentials, metric snapshots, source
//! status, settings links and OAuth hand-offs.

use chrono::{DateTime, Duration, Utc};
use sqlx::{Row, SqlitePool};

use super::{parse_ts, ts};
use crate::crypto::MasterKey;
use crate::error::{Error, Result};
use crate::metrics::{ScreenData, ScreenKind};
use crate::token;

// ---- Credentials -----------------------------------------------------------

// Store a credential, encrypted. `secret` is whatever the connector needs
// (a token, or a small JSON document). `detail` is not secret.
pub async fn put_credential(pool: &SqlitePool, key: &MasterKey, shop_id: i64, kind: &str, secret: &str, detail: &serde_json::Value) -> Result<()> {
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

// The decrypted secret and its detail, if the shop has that credential.
pub async fn credential(pool: &SqlitePool, key: &MasterKey, shop_id: i64, kind: &str) -> Result<Option<(String, serde_json::Value)>> {
    let row = sqlx::query("SELECT nonce, ciphertext, detail FROM credentials WHERE shop_id = ? AND kind = ?")
        .bind(shop_id)
        .bind(kind)
        .fetch_optional(pool)
        .await?;
    let Some(row) = row else { return Ok(None) };
    let plaintext = key.decrypt(
        &row.get::<Vec<u8>, _>("nonce"),
        &row.get::<Vec<u8>, _>("ciphertext"),
    )?;
    let secret = String::from_utf8(plaintext).map_err(|_| Error::Crypto("stored credential is not text".into()))?;
    let detail = serde_json::from_str(&row.get::<String, _>("detail")).unwrap_or(serde_json::Value::Null);
    Ok(Some((secret, detail)))
}

// Which credentials a shop has, with their details. No secrets.
pub async fn credential_kinds(pool: &SqlitePool, shop_id: i64) -> Result<Vec<(String, serde_json::Value)>> {
    let rows = sqlx::query("SELECT kind, detail FROM credentials WHERE shop_id = ? ORDER BY kind")
        .bind(shop_id)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let detail = serde_json::from_str(&r.get::<String, _>("detail")).unwrap_or(serde_json::Value::Null);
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
    // When the source data was built.
    pub build_time: DateTime<Utc>,
    pub computed_at: DateTime<Utc>,
}

pub async fn put_snapshot(pool: &SqlitePool, shop_id: i64, data: &ScreenData, build_time: DateTime<Utc>) -> Result<()> {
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

pub async fn snapshot(pool: &SqlitePool, shop_id: i64, kind: ScreenKind) -> Result<Option<Snapshot>> {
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

// The screens a shop has numbers for.
pub async fn snapshot_kinds(pool: &SqlitePool, shop_id: i64) -> Result<Vec<ScreenKind>> {
    let rows: Vec<(String,)> = sqlx::query_as("SELECT screen FROM metric_snapshots WHERE shop_id = ?")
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
    // When the warehouse last rebuilt. Other sources leave it empty.
    pub build_time: Option<DateTime<Utc>>,
    pub last_ok_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub last_error_at: Option<DateTime<Utc>>,
}

impl SourceStatus {
    // How long the source has been failing, if its last attempt failed.
    pub fn failing_since(&self) -> Option<DateTime<Utc>> {
        let error_at = self.last_error_at?;
        match self.last_ok_at {
            Some(ok) if ok >= error_at => None,
            Some(ok) => Some(ok),
            None => Some(error_at),
        }
    }
}

pub async fn source_ok(pool: &SqlitePool, shop_id: i64, source: &str, build_time: Option<DateTime<Utc>>, at: DateTime<Utc>) -> Result<()> {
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

pub async fn source_failed(pool: &SqlitePool, shop_id: i64, source: &str, error: &str, at: DateTime<Utc>) -> Result<()> {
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

pub async fn source_status(pool: &SqlitePool, shop_id: i64, source: &str) -> Result<Option<SourceStatus>> {
    Ok(source_statuses(pool, shop_id)
        .await?
        .into_iter()
        .find(|s| s.source == source))
}

// ---- Signing in to /admin --------------------------------------------------

// How long a sign-in to /admin lasts.
pub const ADMIN_SESSION_DAYS: i64 = 7;

// Start a session for someone who has just given the admin token. Returns
// the value for their cookie. Only its hash is kept, next to a hash of the
// token it was made under: change the token and every session ends.
pub async fn create_admin_session(pool: &SqlitePool, admin_token: &str, now: DateTime<Utc>) -> Result<String> {
    // Clear out the ones that have run out, while we are here.
    sqlx::query("DELETE FROM admin_sessions WHERE expires_at <= ?")
        .bind(ts(now))
        .execute(pool)
        .await?;
    let value = token::generate();
    sqlx::query("INSERT INTO admin_sessions (session_hash, token_hash, created_at, expires_at) VALUES (?, ?, ?, ?)")
        .bind(token::hash(&value))
        .bind(token::hash(admin_token))
        .bind(ts(now))
        .bind(ts(now + Duration::days(ADMIN_SESSION_DAYS)))
        .execute(pool)
        .await?;
    Ok(value)
}

// Is this cookie value a session that still counts: known, not run out, and
// made under the admin token that is set now?
pub async fn admin_session_is_live(pool: &SqlitePool, value: &str, admin_token: &str, now: DateTime<Utc>) -> Result<bool> {
    let row: Option<(String,)> = sqlx::query_as("SELECT expires_at FROM admin_sessions WHERE session_hash = ? AND token_hash = ?")
        .bind(token::hash(value))
        .bind(token::hash(admin_token))
        .fetch_optional(pool)
        .await?;
    Ok(row
        .and_then(|(expires,)| parse_ts(&expires))
        .is_some_and(|expires| expires > now))
}

// Sign out: forget the session.
pub async fn end_admin_session(pool: &SqlitePool, value: &str) -> Result<()> {
    sqlx::query("DELETE FROM admin_sessions WHERE session_hash = ?")
        .bind(token::hash(value))
        .execute(pool)
        .await?;
    Ok(())
}

// ---- Settings links --------------------------------------------------------

// Make a new link token for a shop's settings page. Returned once.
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

// The shop a settings link opens, if the link is real and not revoked.
pub async fn shop_for_settings_link(pool: &SqlitePool, link_token: &str) -> Result<Option<i64>> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT shop_id FROM settings_links WHERE token_hash = ? AND revoked_at IS NULL")
        .bind(token::hash(link_token))
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| r.0))
}

// Revoke every settings link of a shop. Returns how many stopped working.
pub async fn revoke_settings_links(pool: &SqlitePool, shop_id: i64) -> Result<u64> {
    let done = sqlx::query("UPDATE settings_links SET revoked_at = ? WHERE shop_id = ? AND revoked_at IS NULL")
        .bind(ts(Utc::now()))
        .bind(shop_id)
        .execute(pool)
        .await?;
    Ok(done.rows_affected())
}

// ---- OAuth hand-offs -------------------------------------------------------

// Start an OAuth hand-off. Returns the `state` value to send to the provider.
pub async fn create_oauth_state(pool: &SqlitePool, shop_id: i64, provider: &str, link_token: &str) -> Result<String> {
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

// Finish an OAuth hand-off: returns `(shop_id, link_token)` if `state` was
// issued for this provider in the last 15 minutes. A state works once.
pub async fn take_oauth_state(pool: &SqlitePool, state: &str, provider: &str, now: DateTime<Utc>) -> Result<Option<(i64, String)>> {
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
    async fn admin_sessions_last_a_week_and_die_with_the_token() {
        let pool = db::open(":memory:").await.unwrap();
        let now = parse_ts("2026-12-15T04:00:00Z").unwrap();
        let cookie = create_admin_session(&pool, "the-admin-token", now)
            .await
            .unwrap();
        assert_eq!(cookie.len(), 64);
        // The database holds neither the cookie's value nor the token.
        let (stored,): (String,) = sqlx::query_as("SELECT session_hash || token_hash FROM admin_sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(!stored.contains(&cookie) && !stored.contains("the-admin-token"));

        let later = |days: i64| now + Duration::days(days);
        assert!(
            admin_session_is_live(&pool, &cookie, "the-admin-token", now)
                .await
                .unwrap()
        );
        assert!(
            admin_session_is_live(&pool, &cookie, "the-admin-token", later(6))
                .await
                .unwrap()
        );
        // It has run out.
        assert!(
            !admin_session_is_live(&pool, &cookie, "the-admin-token", later(7))
                .await
                .unwrap()
        );
        // The token was changed.
        assert!(
            !admin_session_is_live(&pool, &cookie, "a-new-admin-token", now)
                .await
                .unwrap()
        );
        assert!(
            !admin_session_is_live(&pool, "made-up", "the-admin-token", now)
                .await
                .unwrap()
        );

        // Signed out.
        end_admin_session(&pool, &cookie).await.unwrap();
        assert!(
            !admin_session_is_live(&pool, &cookie, "the-admin-token", now)
                .await
                .unwrap()
        );

        // Signing in again clears out the ones that have run out.
        create_admin_session(&pool, "the-admin-token", now)
            .await
            .unwrap();
        create_admin_session(&pool, "the-admin-token", now + Duration::days(8))
            .await
            .unwrap();
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM admin_sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn credentials_are_encrypted_at_rest() {
        let (pool, shop) = setup().await;
        let key = MasterKey::from_hex(&"0a".repeat(32)).unwrap();
        let detail = serde_json::json!({"shop": "a.myshopify.com"});
        put_credential(&pool, &key, shop, "shopify", "shpat-secret-token", &detail)
            .await
            .unwrap();

        let (stored,): (Vec<u8>,) = sqlx::query_as("SELECT ciphertext FROM credentials")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(!String::from_utf8_lossy(&stored).contains("secret"));

        let (secret, got) = credential(&pool, &key, shop, "shopify")
            .await
            .unwrap()
            .unwrap();
        assert_eq!((secret.as_str(), &got), ("shpat-secret-token", &detail));
        assert_eq!(
            credential_kinds(&pool, shop).await.unwrap(),
            vec![("shopify".to_string(), detail)]
        );

        let wrong = MasterKey::from_hex(&"0b".repeat(32)).unwrap();
        assert!(credential(&pool, &wrong, shop, "shopify").await.is_err());
        delete_credential(&pool, shop, "shopify").await.unwrap();
        assert!(
            credential(&pool, &key, shop, "shopify")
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
        let state = create_oauth_state(&pool, shop, "shopify", "link")
            .await
            .unwrap();
        assert_eq!(
            take_oauth_state(&pool, &state, "someone_else", now)
                .await
                .unwrap(),
            None
        );
        let state = create_oauth_state(&pool, shop, "shopify", "link")
            .await
            .unwrap();
        assert_eq!(
            take_oauth_state(&pool, &state, "shopify", now)
                .await
                .unwrap(),
            Some((shop, "link".into()))
        );
        assert_eq!(
            take_oauth_state(&pool, &state, "shopify", now)
                .await
                .unwrap(),
            None
        );
        let state = create_oauth_state(&pool, shop, "shopify", "link")
            .await
            .unwrap();
        let later = now + chrono::Duration::minutes(16);
        assert_eq!(
            take_oauth_state(&pool, &state, "shopify", later)
                .await
                .unwrap(),
            None
        );
    }
}
