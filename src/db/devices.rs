//! Devices and their check-ins.

use chrono::{DateTime, Utc};
use sqlx::{Row, SqlitePool};

use super::{parse_ts, ts};
use crate::error::{Result, invalid};
use crate::token;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceState {
    /// A development unit that registered itself and has no shop yet.
    Unpaired,
    /// Linked to a shop; shows that shop's screens.
    Paired,
    /// Its token no longer works. The device gets `401`.
    Revoked,
}

impl DeviceState {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceState::Unpaired => "unpaired",
            DeviceState::Paired => "paired",
            DeviceState::Revoked => "revoked",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "paired" => DeviceState::Paired,
            "revoked" => DeviceState::Revoked,
            _ => DeviceState::Unpaired,
        }
    }
}

/// What a device reports about itself on each screen request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Telemetry {
    pub firmware: Option<String>,
    pub battery_mv: Option<i64>,
    pub battery_percent: Option<i64>,
    pub charging: Option<bool>,
    pub wifi_rssi: Option<i64>,
    pub wake_reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Device {
    pub id: i64,
    /// Wi-Fi MAC, the device's permanent ID.
    pub mac: String,
    pub token_hash: String,
    pub shop_id: Option<i64>,
    pub state: DeviceState,
    pub pair_code: Option<String>,
    pub factory: bool,
    pub screen_pos: i64,
    pub greeted: bool,
    pub ota_rollout: bool,
    pub current_screen: Option<String>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub last: Telemetry,
}

fn from_row(row: &sqlx::sqlite::SqliteRow) -> Device {
    let state: String = row.get("state");
    let last_seen: Option<String> = row.get("last_seen_at");
    Device {
        id: row.get("id"),
        mac: row.get("mac"),
        token_hash: row.get("token_hash"),
        shop_id: row.get("shop_id"),
        state: DeviceState::parse(&state),
        pair_code: row.get("pair_code"),
        factory: row.get::<i64, _>("factory") != 0,
        screen_pos: row.get("screen_pos"),
        greeted: row.get::<i64, _>("greeted") != 0,
        ota_rollout: row.get::<i64, _>("ota_rollout") != 0,
        current_screen: row.get("current_screen"),
        last_seen_at: last_seen.as_deref().and_then(parse_ts),
        last: Telemetry {
            firmware: row.get("firmware"),
            battery_mv: row.get("battery_mv"),
            battery_percent: row.get("battery_percent"),
            charging: row.get::<Option<i64>, _>("charging").map(|c| c != 0),
            wifi_rssi: row.get("wifi_rssi"),
            wake_reason: row.get("wake_reason"),
        },
    }
}

/// `aa-bb-cc-dd-ee-ff` or `AABBCCDDEEFF` -> `AA:BB:CC:DD:EE:FF`.
pub fn normalize_mac(mac: &str) -> Result<String> {
    let hex: String = mac
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect::<String>()
        .to_ascii_uppercase();
    let junk = mac
        .chars()
        .any(|c| !c.is_ascii_hexdigit() && c != ':' && c != '-' && !c.is_whitespace());
    if hex.len() != 12 || junk {
        return Err(invalid(format!(
            "{mac} is not a device ID like AA:BB:CC:DD:EE:FF"
        )));
    }
    Ok(hex
        .as_bytes()
        .chunks(2)
        .map(|p| std::str::from_utf8(p).expect("ascii"))
        .collect::<Vec<_>>()
        .join(":"))
}

pub async fn by_token_hash(pool: &SqlitePool, token_hash: &str) -> Result<Option<Device>> {
    let row = sqlx::query("SELECT * FROM devices WHERE token_hash = ?")
        .bind(token_hash)
        .fetch_optional(pool)
        .await?;
    Ok(row.as_ref().map(from_row))
}

pub async fn by_id(pool: &SqlitePool, id: i64) -> Result<Option<Device>> {
    let row = sqlx::query("SELECT * FROM devices WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row.as_ref().map(from_row))
}

/// Find a device by its ID (MAC) or, for a development unit, its pair code.
/// If a MAC has several records, the newest one that still works wins.
pub async fn find(pool: &SqlitePool, ident: &str) -> Result<Device> {
    let ident = ident.trim();
    let row = match normalize_mac(ident) {
        Ok(mac) => {
            sqlx::query("SELECT * FROM devices WHERE mac = ? ORDER BY (state = 'revoked'), id DESC LIMIT 1")
                .bind(mac)
                .fetch_optional(pool)
                .await?
        }
        Err(_) => {
            sqlx::query("SELECT * FROM devices WHERE pair_code = ? AND state = 'unpaired' ORDER BY id DESC LIMIT 1")
                .bind(ident.to_ascii_uppercase())
                .fetch_optional(pool)
                .await?
        }
    };
    row.as_ref()
        .map(from_row)
        .ok_or_else(|| invalid(format!("no device matches {ident}")))
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<Device>> {
    let rows = sqlx::query("SELECT * FROM devices ORDER BY shop_id IS NULL, shop_id, mac, id")
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(from_row).collect())
}

/// Register a development unit. Returns the record and the token, which is
/// shown exactly once: only its hash is kept. `shop_id` links it straight
/// away (`PULSEBOARD_DEV_SHOP`).
pub async fn register_dev(
    pool: &SqlitePool,
    mac: &str,
    shop_id: Option<i64>,
) -> Result<(Device, String)> {
    let mac = normalize_mac(mac)?;
    let plaintext = token::generate();
    let token_hash = token::hash(&plaintext);
    let (state, pair_code) = match shop_id {
        Some(_) => (DeviceState::Paired, None),
        None => (DeviceState::Unpaired, Some(token::pair_code())),
    };
    sqlx::query(
        "INSERT INTO devices (mac, token_hash, shop_id, state, pair_code, factory, created_at)
         VALUES (?, ?, ?, ?, ?, 0, ?)",
    )
    .bind(&mac)
    .bind(&token_hash)
    .bind(shop_id)
    .bind(state.as_str())
    .bind(pair_code)
    .bind(ts(Utc::now()))
    .execute(pool)
    .await?;
    let device = by_token_hash(pool, &token_hash)
        .await?
        .expect("just inserted");
    Ok((device, plaintext))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Imported {
    Added,
    /// Already there, linked to the same shop.
    Unchanged,
    /// Already there; its shop was changed to match the file.
    Updated,
}

/// Add a factory unit from a `factory_records.csv` row. Safe to repeat.
pub async fn import_factory(
    pool: &SqlitePool,
    mac: &str,
    token_hash: &str,
    shop_id: i64,
) -> Result<Imported> {
    let mac = normalize_mac(mac)?;
    if let Some(existing) = by_token_hash(pool, token_hash).await? {
        if existing.shop_id == Some(shop_id) && existing.factory {
            return Ok(Imported::Unchanged);
        }
        sqlx::query("UPDATE devices SET shop_id = ?, factory = 1, state = CASE state WHEN 'revoked' THEN 'revoked' ELSE 'paired' END, pair_code = NULL WHERE id = ?")
            .bind(shop_id)
            .bind(existing.id)
            .execute(pool)
            .await?;
        return Ok(Imported::Updated);
    }
    sqlx::query(
        "INSERT INTO devices (mac, token_hash, shop_id, state, factory, created_at)
         VALUES (?, ?, ?, 'paired', 1, ?)",
    )
    .bind(mac)
    .bind(token_hash)
    .bind(shop_id)
    .bind(ts(Utc::now()))
    .execute(pool)
    .await?;
    Ok(Imported::Added)
}

/// Link a device to a shop. It starts at the shop's first screen and says
/// hello again.
pub async fn assign(pool: &SqlitePool, device_id: i64, shop_id: i64) -> Result<()> {
    sqlx::query("UPDATE devices SET shop_id = ?, state = 'paired', pair_code = NULL, screen_pos = 0, greeted = 0 WHERE id = ?")
        .bind(shop_id)
        .bind(device_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Replace a broken unit: `new` takes over `old`'s shop and place in the
/// screen list, and `old`'s token stops working.
pub async fn swap(pool: &SqlitePool, old: &Device, new: &Device) -> Result<()> {
    let shop_id = old
        .shop_id
        .ok_or_else(|| invalid("the old device is not linked to a shop"))?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE devices SET shop_id = ?, state = 'paired', pair_code = NULL, screen_pos = ?, greeted = 0 WHERE id = ?")
        .bind(shop_id)
        .bind(old.screen_pos)
        .bind(new.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE devices SET state = 'revoked' WHERE id = ?")
        .bind(old.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn revoke(pool: &SqlitePool, device_id: i64) -> Result<()> {
    sqlx::query("UPDATE devices SET state = 'revoked' WHERE id = ?")
        .bind(device_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Turn the firmware rollout on or off for one device.
pub async fn set_rollout(pool: &SqlitePool, device_id: i64, on: bool) -> Result<()> {
    sqlx::query("UPDATE devices SET ota_rollout = ? WHERE id = ?")
        .bind(on as i64)
        .bind(device_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Record a screen request: the latest values on the device row, and a line
/// of history.
pub async fn check_in(
    pool: &SqlitePool,
    device_id: i64,
    telemetry: &Telemetry,
    screen: &str,
    screen_pos: i64,
    greeted: bool,
    at: DateTime<Utc>,
) -> Result<()> {
    let at = ts(at);
    let charging = telemetry.charging.map(|c| c as i64);
    sqlx::query(
        "UPDATE devices SET current_screen = ?, screen_pos = ?, greeted = ?, last_seen_at = ?,
                battery_mv = ?, battery_percent = ?, charging = ?, wifi_rssi = ?, firmware = ?, wake_reason = ?
         WHERE id = ?",
    )
    .bind(screen)
    .bind(screen_pos)
    .bind(greeted as i64)
    .bind(&at)
    .bind(telemetry.battery_mv)
    .bind(telemetry.battery_percent)
    .bind(charging)
    .bind(telemetry.wifi_rssi)
    .bind(&telemetry.firmware)
    .bind(&telemetry.wake_reason)
    .bind(device_id)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO device_telemetry (device_id, at, battery_mv, battery_percent, charging, wifi_rssi, firmware, wake_reason, screen)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(device_id)
    .bind(&at)
    .bind(telemetry.battery_mv)
    .bind(telemetry.battery_percent)
    .bind(charging)
    .bind(telemetry.wifi_rssi)
    .bind(&telemetry.firmware)
    .bind(&telemetry.wake_reason)
    .bind(screen)
    .execute(pool)
    .await?;
    Ok(())
}

/// How many check-ins a device has made.
pub async fn check_in_count(pool: &SqlitePool, device_id: i64) -> Result<i64> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM device_telemetry WHERE device_id = ?")
        .bind(device_id)
        .fetch_one(pool)
        .await?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, shops};

    #[test]
    fn mac_addresses_are_normalised() {
        assert_eq!(
            normalize_mac("7c:4f:ad:b8:a3:80").unwrap(),
            "7C:4F:AD:B8:A3:80"
        );
        assert_eq!(normalize_mac("7C4FADB8A380").unwrap(), "7C:4F:AD:B8:A3:80");
        assert_eq!(
            normalize_mac("7c-4f-ad-b8-a3-80").unwrap(),
            "7C:4F:AD:B8:A3:80"
        );
        assert!(normalize_mac("K7Q-2MX").is_err());
        assert!(normalize_mac("7c:4f:ad").is_err());
    }

    #[tokio::test]
    async fn register_assign_swap_revoke() {
        let pool = db::open(":memory:").await.unwrap();
        let shop = shops::add(&pool, "a.myshopify.com", "A", "UTC", "USD")
            .await
            .unwrap();

        let (dev, token) = register_dev(&pool, "aa:bb:cc:dd:ee:01", None)
            .await
            .unwrap();
        assert_eq!(dev.state, DeviceState::Unpaired);
        assert_eq!(token.len(), 64);
        assert_eq!(dev.token_hash, token::hash(&token));
        let code = dev.pair_code.clone().unwrap();
        assert_eq!(find(&pool, &code).await.unwrap().id, dev.id);
        assert_eq!(find(&pool, "AA-BB-CC-DD-EE-01").await.unwrap().id, dev.id);

        assign(&pool, dev.id, shop.id).await.unwrap();
        let dev = by_id(&pool, dev.id).await.unwrap().unwrap();
        assert_eq!(
            (dev.state, dev.shop_id, dev.pair_code.clone()),
            (DeviceState::Paired, Some(shop.id), None)
        );

        let (spare, _) = register_dev(&pool, "aa:bb:cc:dd:ee:02", None)
            .await
            .unwrap();
        swap(&pool, &dev, &spare).await.unwrap();
        assert_eq!(
            by_id(&pool, dev.id).await.unwrap().unwrap().state,
            DeviceState::Revoked
        );
        assert_eq!(
            by_id(&pool, spare.id).await.unwrap().unwrap().shop_id,
            Some(shop.id)
        );

        revoke(&pool, spare.id).await.unwrap();
        assert_eq!(
            by_id(&pool, spare.id).await.unwrap().unwrap().state,
            DeviceState::Revoked
        );
    }

    #[tokio::test]
    async fn factory_import_is_idempotent() {
        let pool = db::open(":memory:").await.unwrap();
        let a = shops::add(&pool, "a.myshopify.com", "A", "UTC", "USD")
            .await
            .unwrap();
        let b = shops::add(&pool, "b.myshopify.com", "B", "UTC", "USD")
            .await
            .unwrap();
        let hash = token::hash("factory-token");
        assert_eq!(
            import_factory(&pool, "AA:BB:CC:DD:EE:03", &hash, a.id)
                .await
                .unwrap(),
            Imported::Added
        );
        assert_eq!(
            import_factory(&pool, "AA:BB:CC:DD:EE:03", &hash, a.id)
                .await
                .unwrap(),
            Imported::Unchanged
        );
        assert_eq!(
            import_factory(&pool, "AA:BB:CC:DD:EE:03", &hash, b.id)
                .await
                .unwrap(),
            Imported::Updated
        );
        let dev = by_token_hash(&pool, &hash).await.unwrap().unwrap();
        assert!(dev.factory);
        assert_eq!(dev.shop_id, Some(b.id));
        assert_eq!(list(&pool).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn check_ins_update_the_device_and_keep_history() {
        let pool = db::open(":memory:").await.unwrap();
        let (dev, _) = register_dev(&pool, "aa:bb:cc:dd:ee:04", None)
            .await
            .unwrap();
        let telemetry = Telemetry {
            firmware: Some("0.2.0".into()),
            battery_mv: Some(3984),
            battery_percent: Some(78),
            charging: Some(false),
            wifi_rssi: Some(-61),
            wake_reason: Some("timer".into()),
        };
        let at = db::parse_ts("2026-12-09T19:30:00Z").unwrap();
        check_in(&pool, dev.id, &telemetry, "late_orders", 2, true, at)
            .await
            .unwrap();
        check_in(&pool, dev.id, &telemetry, "late_orders", 2, true, at)
            .await
            .unwrap();
        let dev = by_id(&pool, dev.id).await.unwrap().unwrap();
        assert_eq!(dev.last, telemetry);
        assert_eq!(
            (dev.screen_pos, dev.greeted, dev.last_seen_at),
            (2, true, Some(at))
        );
        assert_eq!(check_in_count(&pool, dev.id).await.unwrap(), 2);
    }
}
