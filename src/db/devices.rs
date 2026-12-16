//! Devices and their check-ins.

use chrono::{DateTime, Utc};
use sqlx::{Row, SqlitePool};

use super::{parse_ts, ts};
use crate::error::{Result, invalid};
use crate::token;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceState {
    // Registered with a shop; shows that shop's screens.
    Registered,
    // Its token no longer works. The device gets `401`.
    Revoked,
}

impl DeviceState {
    // As stored. `paired` is the name from when devices paired themselves.
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceState::Registered => "paired",
            DeviceState::Revoked => "revoked",
        }
    }

    // As shown to people.
    pub fn label(self) -> &'static str {
        match self {
            DeviceState::Registered => "registered",
            DeviceState::Revoked => "revoked",
        }
    }

    // Anything unknown counts as revoked: it is the state that shows nothing.
    fn parse(text: &str) -> Self {
        match text {
            "paired" => DeviceState::Registered,
            _ => DeviceState::Revoked,
        }
    }
}

// What a device reports about itself on each screen request.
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
    // Wi-Fi MAC, the device's permanent ID.
    pub mac: String,
    pub token_hash: String,
    pub shop_id: Option<i64>,
    pub state: DeviceState,
    // Which of the screens it holds was on its panel when it last checked
    // in, counting from 0. (For firmware before 0.5.0, which holds one: its
    // place in the shop's list.)
    pub screen_pos: i64,
    // How many screens it was last sent in one go.
    pub batch_count: i64,
    pub greeted: bool,
    pub ota_rollout: bool,
    // The screen that was on its panel when it last checked in.
    pub current_screen: Option<String>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub last: Telemetry,
}

impl Device {
    // What it was showing when it last checked in, for the admin page and
    // `status`: `late_orders`, or `late_orders (2 of 5)` when it holds five.
    // A device steps through its screens by itself between check-ins, so
    // this is where it was, not where it is.
    pub fn showing(&self) -> String {
        match (&self.current_screen, self.batch_count) {
            (None, _) => "-".to_string(),
            (Some(screen), held) if held > 1 => format!("{screen} ({} of {held})", self.screen_pos + 1),
            (Some(screen), _) => screen.clone(),
        }
    }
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
        screen_pos: row.get("screen_pos"),
        batch_count: row.get("batch_count"),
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

// `aa-bb-cc-dd-ee-ff` or `AABBCCDDEEFF` -> `AA:BB:CC:DD:EE:FF`.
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

// Find a device by its ID (MAC). A unit has one record.
pub async fn find(pool: &SqlitePool, ident: &str) -> Result<Device> {
    let mac = normalize_mac(ident.trim())?;
    let row = sqlx::query("SELECT * FROM devices WHERE mac = ? ORDER BY (state = 'revoked'), id DESC LIMIT 1")
        .bind(&mac)
        .fetch_optional(pool)
        .await?;
    row.as_ref()
        .map(from_row)
        .ok_or_else(|| invalid(format!("no device is registered as {mac}")))
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<Device>> {
    let rows = sqlx::query("SELECT * FROM devices ORDER BY shop_id IS NULL, shop_id, mac, id")
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(from_row).collect())
}

// What registering a device gives back.
#[derive(Debug)]
pub struct NewDevice {
    pub device: Device,
    // The device's token. This is the only time it exists outside the
    // device: only its hash is kept.
    pub token: String,
    // The device was registered before. Its old token no longer works.
    pub replaced: bool,
}

// Register a device with a shop: make its record and its token. This is
// the only way a device gets a token.
//
// A unit has one record. Registering it again, which is what
// re-provisioning a unit needs, makes a new record with a new token. The
// new record takes over the old one's check-in history, and the old one is
// deleted, so its token stops working and the unit is still listed once.
pub async fn register(pool: &SqlitePool, mac: &str, shop_id: i64) -> Result<NewDevice> {
    let mac = normalize_mac(mac)?;
    let token = token::generate();
    let token_hash = token::hash(&token);
    let mut tx = pool.begin().await?;
    // Did it have a token that worked until now?
    let (working,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM devices WHERE mac = ? AND state != 'revoked'")
        .bind(&mac)
        .fetch_one(&mut *tx)
        .await?;
    let id = sqlx::query(
        "INSERT INTO devices (mac, token_hash, shop_id, state, created_at)
         VALUES (?, ?, ?, 'paired', ?)",
    )
    .bind(&mac)
    .bind(&token_hash)
    .bind(shop_id)
    .bind(ts(Utc::now()))
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    sqlx::query("UPDATE device_telemetry SET device_id = ? WHERE device_id IN (SELECT id FROM devices WHERE mac = ? AND id != ?)")
        .bind(id)
        .bind(&mac)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM devices WHERE mac = ? AND id != ?")
        .bind(&mac)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let device = by_id(pool, id).await?.expect("just inserted");
    Ok(NewDevice {
        device,
        token,
        replaced: working > 0,
    })
}

// Move a registered device to another shop. It keeps its token, starts at
// the shop's first screen and says hello again.
pub async fn assign(pool: &SqlitePool, device_id: i64, shop_id: i64) -> Result<()> {
    sqlx::query("UPDATE devices SET shop_id = ?, screen_pos = 0, greeted = 0 WHERE id = ?")
        .bind(shop_id)
        .bind(device_id)
        .execute(pool)
        .await?;
    Ok(())
}

// Replace a broken unit: `new` takes over `old`'s shop and place in the
// screen list, and `old`'s token stops working.
pub async fn swap(pool: &SqlitePool, old: &Device, new: &Device) -> Result<()> {
    let shop_id = old
        .shop_id
        .ok_or_else(|| invalid("the old device is not linked to a shop"))?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE devices SET shop_id = ?, screen_pos = ?, greeted = 0 WHERE id = ?")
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

// Forget a revoked unit: its record and its check-in history. A unit that
// is still registered is left alone. Returns whether one was removed.
pub async fn remove(pool: &SqlitePool, device_id: i64) -> Result<bool> {
    let done = sqlx::query("DELETE FROM devices WHERE id = ? AND state = 'revoked'")
        .bind(device_id)
        .execute(pool)
        .await?;
    Ok(done.rows_affected() > 0)
}

// Turn the firmware rollout on or off for one device.
pub async fn set_rollout(pool: &SqlitePool, device_id: i64, on: bool) -> Result<()> {
    sqlx::query("UPDATE devices SET ota_rollout = ? WHERE id = ?")
        .bind(on as i64)
        .bind(device_id)
        .execute(pool)
        .await?;
    Ok(())
}

// What is known about a device's screens at one check-in.
#[derive(Clone, Copy, Debug)]
pub struct Sent<'a> {
    // The screen on its panel.
    pub screen: &'a str,
    // Its place among the screens the device holds.
    pub screen_pos: i64,
    // How many screens the batch held.
    pub batch_count: i64,
    // The device has now shown "Hello".
    pub greeted: bool,
}

// Record a screen request: the latest values on the device row, and a line
// of history.
pub async fn check_in(pool: &SqlitePool, device_id: i64, telemetry: &Telemetry, sent: &Sent<'_>, at: DateTime<Utc>) -> Result<()> {
    let Sent {
        screen,
        screen_pos,
        batch_count,
        greeted,
    } = *sent;
    let at = ts(at);
    let charging = telemetry.charging.map(|c| c as i64);
    sqlx::query(
        "UPDATE devices SET current_screen = ?, screen_pos = ?, batch_count = ?, greeted = ?, last_seen_at = ?,
                battery_mv = ?, battery_percent = ?, charging = ?, wifi_rssi = ?, firmware = ?, wake_reason = ?
         WHERE id = ?",
    )
    .bind(screen)
    .bind(screen_pos)
    .bind(batch_count)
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

// How many check-ins a device has made.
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
    async fn register_move_swap_revoke() {
        let pool = db::open(":memory:").await.unwrap();
        let shop = shops::add(&pool, "a.myshopify.com", "A", "UTC", "USD")
            .await
            .unwrap();
        let other = shops::add(&pool, "b.myshopify.com", "B", "UTC", "USD")
            .await
            .unwrap();

        let new = register(&pool, "aa:bb:cc:dd:ee:01", shop.id).await.unwrap();
        let dev = new.device;
        assert!(!new.replaced);
        assert_eq!(new.token.len(), 64);
        assert_eq!(dev.token_hash, token::hash(&new.token));
        assert_eq!(
            (dev.state, dev.shop_id, dev.mac.as_str()),
            (DeviceState::Registered, Some(shop.id), "AA:BB:CC:DD:EE:01")
        );
        assert_eq!(find(&pool, "AA-BB-CC-DD-EE-01").await.unwrap().id, dev.id);
        assert!(find(&pool, "AA:BB:CC:DD:EE:99").await.is_err());
        assert!(find(&pool, "K7Q-2MX").await.is_err());

        assign(&pool, dev.id, other.id).await.unwrap();
        let dev = by_id(&pool, dev.id).await.unwrap().unwrap();
        assert_eq!(
            (dev.state, dev.shop_id),
            (DeviceState::Registered, Some(other.id))
        );
        assert_eq!(dev.token_hash, token::hash(&new.token), "same token");

        let spare = register(&pool, "aa:bb:cc:dd:ee:02", shop.id)
            .await
            .unwrap()
            .device;
        swap(&pool, &dev, &spare).await.unwrap();
        assert_eq!(
            by_id(&pool, dev.id).await.unwrap().unwrap().state,
            DeviceState::Revoked
        );
        assert_eq!(
            by_id(&pool, spare.id).await.unwrap().unwrap().shop_id,
            Some(other.id)
        );

        revoke(&pool, spare.id).await.unwrap();
        assert_eq!(
            by_id(&pool, spare.id).await.unwrap().unwrap().state,
            DeviceState::Revoked
        );
    }

    #[tokio::test]
    async fn registering_again_gives_a_new_token_and_stops_the_old_one() {
        let pool = db::open(":memory:").await.unwrap();
        let a = shops::add(&pool, "a.myshopify.com", "A", "UTC", "USD")
            .await
            .unwrap();
        let b = shops::add(&pool, "b.myshopify.com", "B", "UTC", "USD")
            .await
            .unwrap();
        let first = register(&pool, "AA:BB:CC:DD:EE:03", a.id).await.unwrap();
        let sent = Sent {
            screen: "late_orders",
            screen_pos: 0,
            batch_count: 1,
            greeted: true,
        };
        let at = db::parse_ts("2026-12-09T19:30:00Z").unwrap();
        check_in(&pool, first.device.id, &Telemetry::default(), &sent, at)
            .await
            .unwrap();

        let second = register(&pool, "AA:BB:CC:DD:EE:03", b.id).await.unwrap();
        assert!(second.replaced);
        assert_ne!(first.token, second.token);
        // The old record is gone, and its token with it.
        assert!(by_id(&pool, first.device.id).await.unwrap().is_none());
        assert!(
            by_token_hash(&pool, &token::hash(&first.token))
                .await
                .unwrap()
                .is_none()
        );
        // The unit is listed once, under the record that works, and keeps
        // its check-in history. It starts afresh otherwise.
        let found = find(&pool, "AA:BB:CC:DD:EE:03").await.unwrap();
        assert_eq!((found.id, found.shop_id), (second.device.id, Some(b.id)));
        assert_eq!((found.greeted, found.last_seen_at), (false, None));
        assert_eq!(list(&pool).await.unwrap().len(), 1);
        assert_eq!(check_in_count(&pool, second.device.id).await.unwrap(), 1);
        assert!(register(&pool, "not a device", a.id).await.is_err());
    }

    #[tokio::test]
    async fn a_revoked_unit_comes_back_or_is_removed() {
        let pool = db::open(":memory:").await.unwrap();
        let shop = shops::add(&pool, "a.myshopify.com", "A", "UTC", "USD")
            .await
            .unwrap();
        let unit = register(&pool, "AA:BB:CC:DD:EE:05", shop.id)
            .await
            .unwrap()
            .device;
        // A unit that is still registered cannot be removed.
        assert!(!remove(&pool, unit.id).await.unwrap());
        assert_eq!(list(&pool).await.unwrap().len(), 1);

        // Registering a revoked unit again replaces nothing that worked,
        // and still leaves one record.
        revoke(&pool, unit.id).await.unwrap();
        let back = register(&pool, "AA:BB:CC:DD:EE:05", shop.id).await.unwrap();
        assert!(!back.replaced);
        assert_eq!(back.device.state, DeviceState::Registered);
        assert_eq!(list(&pool).await.unwrap().len(), 1);

        // Revoked for good: the record and its history go.
        let sent = Sent {
            screen: "late_orders",
            screen_pos: 0,
            batch_count: 1,
            greeted: true,
        };
        let at = db::parse_ts("2026-12-09T19:30:00Z").unwrap();
        check_in(&pool, back.device.id, &Telemetry::default(), &sent, at)
            .await
            .unwrap();
        revoke(&pool, back.device.id).await.unwrap();
        assert!(remove(&pool, back.device.id).await.unwrap());
        assert!(list(&pool).await.unwrap().is_empty());
        assert_eq!(check_in_count(&pool, back.device.id).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn check_ins_update_the_device_and_keep_history() {
        let pool = db::open(":memory:").await.unwrap();
        let shop = shops::add(&pool, "a.myshopify.com", "A", "UTC", "USD")
            .await
            .unwrap();
        let dev = register(&pool, "aa:bb:cc:dd:ee:04", shop.id)
            .await
            .unwrap()
            .device;
        let telemetry = Telemetry {
            firmware: Some("0.2.0".into()),
            battery_mv: Some(3984),
            battery_percent: Some(78),
            charging: Some(false),
            wifi_rssi: Some(-61),
            wake_reason: Some("timer".into()),
        };
        let at = db::parse_ts("2026-12-09T19:30:00Z").unwrap();
        let sent = Sent {
            screen: "late_orders",
            screen_pos: 2,
            batch_count: 5,
            greeted: true,
        };
        check_in(&pool, dev.id, &telemetry, &sent, at)
            .await
            .unwrap();
        check_in(&pool, dev.id, &telemetry, &sent, at)
            .await
            .unwrap();
        let dev = by_id(&pool, dev.id).await.unwrap().unwrap();
        assert_eq!(dev.last, telemetry);
        assert_eq!(
            (
                dev.screen_pos,
                dev.batch_count,
                dev.greeted,
                dev.last_seen_at
            ),
            (2, 5, true, Some(at))
        );
        assert_eq!(dev.showing(), "late_orders (3 of 5)");
        assert_eq!(check_in_count(&pool, dev.id).await.unwrap(), 2);
    }
}
