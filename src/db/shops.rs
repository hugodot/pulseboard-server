//! Shops and their settings.

use chrono::Utc;
use chrono_tz::Tz;
use sqlx::{Row, SqlitePool};

use super::ts;
use crate::error::{Result, invalid};
use crate::settings::Settings;

#[derive(Clone, Debug, PartialEq)]
pub struct Shop {
    pub id: i64,
    /// The Shopify domain: `tidebreak-outfitters.myshopify.com`.
    pub domain: String,
    /// The name on the device's footer.
    pub name: String,
    pub timezone: Tz,
    pub currency: String,
    pub upcroft_store_id: Option<String>,
    pub ota_rollout: bool,
}

fn from_row(row: &sqlx::sqlite::SqliteRow) -> Result<Shop> {
    let timezone: String = row.get("timezone");
    Ok(Shop {
        id: row.get("id"),
        domain: row.get("domain"),
        name: row.get("name"),
        timezone: parse_timezone(&timezone)?,
        currency: row.get("currency"),
        upcroft_store_id: row.get("upcroft_store_id"),
        ota_rollout: row.get::<i64, _>("ota_rollout") != 0,
    })
}

pub fn parse_timezone(name: &str) -> Result<Tz> {
    name.parse::<Tz>().map_err(|_| {
        invalid(format!(
            "{name} is not a time zone name like America/New_York"
        ))
    })
}

fn check_currency(code: &str) -> Result<String> {
    let code = code.trim().to_ascii_uppercase();
    if code.len() == 3 && code.bytes().all(|b| b.is_ascii_alphabetic()) {
        Ok(code)
    } else {
        Err(invalid("the currency must be a three-letter code like USD"))
    }
}

fn check_domain(domain: &str) -> Result<String> {
    let domain = domain.trim().to_ascii_lowercase();
    let ok = !domain.is_empty()
        && domain.len() <= 120
        && domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    if ok {
        Ok(domain)
    } else {
        Err(invalid("the shop domain looks wrong"))
    }
}

pub async fn add(
    pool: &SqlitePool,
    domain: &str,
    name: &str,
    timezone: &str,
    currency: &str,
) -> Result<Shop> {
    let domain = check_domain(domain)?;
    let currency = check_currency(currency)?;
    parse_timezone(timezone)?;
    if name.trim().is_empty() {
        return Err(invalid("the shop needs a name"));
    }
    if by_domain(pool, &domain).await?.is_some() {
        return Err(invalid(format!("{domain} already exists")));
    }
    sqlx::query(
        "INSERT INTO shops (domain, name, timezone, currency, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&domain)
    .bind(name.trim())
    .bind(timezone)
    .bind(&currency)
    .bind(ts(Utc::now()))
    .execute(pool)
    .await?;
    Ok(by_domain(pool, &domain).await?.expect("just inserted"))
}

/// Change any of a shop's details. `None` leaves a field as it is.
pub async fn edit(
    pool: &SqlitePool,
    domain: &str,
    name: Option<&str>,
    timezone: Option<&str>,
    currency: Option<&str>,
    ota_rollout: Option<bool>,
) -> Result<Shop> {
    let shop = require(pool, domain).await?;
    let name = name.map(str::trim).unwrap_or(&shop.name).to_string();
    if name.is_empty() {
        return Err(invalid("the shop needs a name"));
    }
    let timezone = match timezone {
        Some(tz) => {
            parse_timezone(tz)?;
            tz.to_string()
        }
        None => shop.timezone.name().to_string(),
    };
    let currency = match currency {
        Some(c) => check_currency(c)?,
        None => shop.currency.clone(),
    };
    sqlx::query(
        "UPDATE shops SET name = ?, timezone = ?, currency = ?, ota_rollout = ? WHERE id = ?",
    )
    .bind(name)
    .bind(timezone)
    .bind(currency)
    .bind(ota_rollout.unwrap_or(shop.ota_rollout) as i64)
    .bind(shop.id)
    .execute(pool)
    .await?;
    require(pool, domain).await
}

pub async fn by_domain(pool: &SqlitePool, domain: &str) -> Result<Option<Shop>> {
    let row = sqlx::query("SELECT * FROM shops WHERE domain = ?")
        .bind(domain.trim().to_ascii_lowercase())
        .fetch_optional(pool)
        .await?;
    row.as_ref().map(from_row).transpose()
}

pub async fn by_id(pool: &SqlitePool, id: i64) -> Result<Option<Shop>> {
    let row = sqlx::query("SELECT * FROM shops WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    row.as_ref().map(from_row).transpose()
}

/// The shop, or an error that names it.
pub async fn require(pool: &SqlitePool, domain: &str) -> Result<Shop> {
    by_domain(pool, domain)
        .await?
        .ok_or_else(|| invalid(format!("no shop called {domain}. Add it with: shop add")))
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<Shop>> {
    let rows = sqlx::query("SELECT * FROM shops ORDER BY domain")
        .fetch_all(pool)
        .await?;
    rows.iter().map(from_row).collect()
}

/// The shop's settings. A shop that never saved any gets the defaults.
pub async fn settings(pool: &SqlitePool, shop_id: i64) -> Result<Settings> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT settings FROM shop_settings WHERE shop_id = ?")
            .bind(shop_id)
            .fetch_optional(pool)
            .await?;
    Ok(match row {
        Some((json,)) => serde_json::from_str(&json)?,
        None => Settings::default(),
    })
}

pub async fn save_settings(pool: &SqlitePool, shop_id: i64, settings: &Settings) -> Result<()> {
    settings.validate()?;
    sqlx::query(
        "INSERT INTO shop_settings (shop_id, settings, updated_at) VALUES (?, ?, ?)
         ON CONFLICT (shop_id) DO UPDATE SET settings = excluded.settings, updated_at = excluded.updated_at",
    )
    .bind(shop_id)
    .bind(serde_json::to_string(settings)?)
    .bind(ts(Utc::now()))
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[tokio::test]
    async fn add_edit_list() {
        let pool = db::open(":memory:").await.unwrap();
        let shop = add(
            &pool,
            "Tidebreak-Outfitters.myshopify.com",
            "Tidebreak Outfitters",
            "America/New_York",
            "usd",
        )
        .await
        .unwrap();
        assert_eq!(shop.domain, "tidebreak-outfitters.myshopify.com");
        assert_eq!(shop.currency, "USD");
        assert!(
            add(&pool, &shop.domain, "Again", "UTC", "USD")
                .await
                .is_err()
        );
        assert!(
            add(&pool, "other.myshopify.com", "Other", "Mars/Olympus", "USD")
                .await
                .is_err()
        );

        let edited = edit(
            &pool,
            &shop.domain,
            Some("Tidebreak"),
            None,
            Some("CAD"),
            Some(true),
        )
        .await
        .unwrap();
        assert_eq!(
            (
                edited.name.as_str(),
                edited.currency.as_str(),
                edited.ota_rollout
            ),
            ("Tidebreak", "CAD", true)
        );
        assert_eq!(edited.timezone, chrono_tz::America::New_York);
        assert_eq!(list(&pool).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn settings_default_then_save() {
        let pool = db::open(":memory:").await.unwrap();
        let shop = add(&pool, "a.myshopify.com", "A", "UTC", "USD")
            .await
            .unwrap();
        assert_eq!(settings(&pool, shop.id).await.unwrap(), Settings::default());
        let mut s = Settings {
            handling_days: 3,
            ..Settings::default()
        };
        save_settings(&pool, shop.id, &s).await.unwrap();
        assert_eq!(settings(&pool, shop.id).await.unwrap().handling_days, 3);
        s.handling_days = 0;
        assert!(save_settings(&pool, shop.id, &s).await.is_err());
    }
}
