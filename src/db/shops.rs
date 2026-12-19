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
    // The name on the device's footer, and how a command says which shop it
    // means. No two shops share one.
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

// A name as it is kept: no space at either end, and one space between words.
// So `shop add Tidebreak Outfitters`, typed without quotes, means the same as
// with them.
fn check_name(name: &str) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        Err(invalid("the shop needs a name"))
    } else if name.chars().count() > 120 {
        Err(invalid("the shop's name is too long"))
    } else {
        Ok(name)
    }
}

pub async fn add(pool: &SqlitePool, name: &str, timezone: &str, currency: &str) -> Result<Shop> {
    let name = check_name(name)?;
    let currency = check_currency(currency)?;
    parse_timezone(timezone)?;
    if let Some(taken) = by_name(pool, &name).await? {
        return Err(invalid(format!(
            "there is already a shop called {}",
            taken.name
        )));
    }
    sqlx::query("INSERT INTO shops (name, timezone, currency, created_at) VALUES (?, ?, ?, ?)")
        .bind(&name)
        .bind(timezone)
        .bind(&currency)
        .bind(ts(Utc::now()))
        .execute(pool)
        .await?;
    Ok(by_name(pool, &name).await?.expect("just inserted"))
}

// Change any of the details of the shop called `name`. `None` leaves a field
// as it is.
pub async fn edit(pool: &SqlitePool, name: &str, new_name: Option<&str>, timezone: Option<&str>, currency: Option<&str>, ota_rollout: Option<bool>) -> Result<Shop> {
    let shop = require(pool, name).await?;
    let name = match new_name {
        Some(new) => check_name(new)?,
        None => shop.name.clone(),
    };
    // Changing only the capitals of its own name is fine.
    if let Some(taken) = by_name(pool, &name).await?
        && taken.id != shop.id
    {
        return Err(invalid(format!(
            "there is already a shop called {}",
            taken.name
        )));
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
    sqlx::query("UPDATE shops SET name = ?, timezone = ?, currency = ?, ota_rollout = ? WHERE id = ?")
        .bind(name)
        .bind(timezone)
        .bind(currency)
        .bind(ota_rollout.unwrap_or(shop.ota_rollout) as i64)
        .bind(shop.id)
        .execute(pool)
        .await?;
    Ok(by_id(pool, shop.id).await?.expect("just updated"))
}

// The shop with this name. Capitals do not matter.
pub async fn by_name(pool: &SqlitePool, name: &str) -> Result<Option<Shop>> {
    let row = sqlx::query("SELECT * FROM shops WHERE name = ? COLLATE NOCASE")
        .bind(name.split_whitespace().collect::<Vec<_>>().join(" "))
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

// The shop called `name`, or an error that names it.
pub async fn require(pool: &SqlitePool, name: &str) -> Result<Shop> {
    by_name(pool, name)
        .await?
        .ok_or_else(|| invalid(format!("no shop called {name}. See them with: shop list")))
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<Shop>> {
    let rows = sqlx::query("SELECT * FROM shops ORDER BY name COLLATE NOCASE")
        .fetch_all(pool)
        .await?;
    rows.iter().map(from_row).collect()
}

// The shop's settings. A shop that never saved any gets the defaults.
pub async fn settings(pool: &SqlitePool, shop_id: i64) -> Result<Settings> {
    let row: Option<(String,)> = sqlx::query_as("SELECT settings FROM shop_settings WHERE shop_id = ?")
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
            "  Tidebreak   Outfitters ",
            "America/New_York",
            "usd",
        )
        .await
        .unwrap();
        assert_eq!(shop.name, "Tidebreak Outfitters");
        assert_eq!(shop.currency, "USD");
        // A name is taken whatever its capitals.
        assert!(
            add(&pool, "tidebreak outfitters", "UTC", "USD")
                .await
                .unwrap_err()
                .to_string()
                .contains("already a shop called Tidebreak Outfitters")
        );
        assert!(add(&pool, "Other", "Mars/Olympus", "USD").await.is_err());
        assert!(add(&pool, "  ", "UTC", "USD").await.is_err());

        // A shop is found by its name, however it is typed.
        assert_eq!(
            require(&pool, "TIDEBREAK  outfitters").await.unwrap().id,
            shop.id
        );
        assert!(
            require(&pool, "Nobody")
                .await
                .unwrap_err()
                .to_string()
                .contains("no shop called Nobody")
        );

        // It can change the capitals of its own name, but not take another's.
        let other = add(&pool, "Second Shop", "UTC", "USD").await.unwrap();
        assert!(
            edit(
                &pool,
                "Second Shop",
                Some("tidebreak outfitters"),
                None,
                None,
                None
            )
            .await
            .is_err()
        );
        let shouted = edit(&pool, "Second Shop", Some("SECOND SHOP"), None, None, None)
            .await
            .unwrap();
        assert_eq!(
            (shouted.id, shouted.name.as_str()),
            (other.id, "SECOND SHOP")
        );

        let edited = edit(
            &pool,
            "Tidebreak Outfitters",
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
        // The old name no longer finds it. The list is in order of name.
        assert!(
            by_name(&pool, "Tidebreak Outfitters")
                .await
                .unwrap()
                .is_none()
        );
        let names: Vec<String> = list(&pool)
            .await
            .unwrap()
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(names, ["SECOND SHOP", "Tidebreak"]);
    }

    #[tokio::test]
    async fn settings_default_then_save() {
        let pool = db::open(":memory:").await.unwrap();
        let shop = add(&pool, "A", "UTC", "USD").await.unwrap();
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
