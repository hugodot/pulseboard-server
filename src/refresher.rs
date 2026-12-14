//! Keeps every shop's numbers current, in the background.
//!
//! A device request never waits on an upstream: it renders from the last
//! snapshot. This module is what writes the snapshots.
//!
//! - The warehouse's build time is polled every 5 minutes. The screens are
//!   recomputed only when it changes (or a shop's settings do).
//! - Ad spend and store sessions are fetched every 30 minutes.
//! - A failed fetch is logged with its shop and source, never with a
//!   credential, and the last good numbers stay in place. Once the data is
//!   more than 3 hours old the device shows "Data delayed".

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::data::ads::{AdNetwork, DaySpend};
use crate::data::example;
use crate::data::shopify::Tokens;
use crate::db::shops::{self, Shop};
use crate::db::store;
use crate::error::Result;
use crate::metrics::orders::DailyOrders;
use crate::metrics::{AdReturn, Customers, ScreenData, ScreenKind, TimeFrame, compute};
use crate::state::AppState;

pub const WAREHOUSE_POLL: Duration = Duration::from_secs(5 * 60);
pub const CONNECTOR_POLL: Duration = Duration::from_secs(30 * 60);
/// Numbers older than this are not shown: the device says "Data delayed".
pub const DELAYED_AFTER_HOURS: i64 = 3;

/// The moment the shop's warehouse numbers are for.
async fn build_time(state: &AppState, shop: &Shop) -> Result<DateTime<Utc>> {
    state.warehouse.last_build_time(shop).await
}

/// Recompute the warehouse screens if the warehouse has rebuilt since the
/// last time, or if `force` (after a settings change). Returns whether it
/// recomputed.
pub async fn refresh_warehouse(state: &AppState, shop: &Shop, force: bool) -> Result<bool> {
    let now = state.clock.now();
    let result: Result<bool> = async {
        let built = build_time(state, shop).await?;
        let known = store::source_status(&state.db, shop.id, "warehouse")
            .await?
            .and_then(|s| s.build_time);
        if !force && known == Some(built) {
            store::source_ok(&state.db, shop.id, "warehouse", None, now).await?;
            return Ok(false);
        }
        let settings = shops::settings(&state.db, shop.id).await?;
        let computed =
            compute::warehouse_screens(state.warehouse.as_ref(), shop, &settings, built).await?;
        for screen in &computed.screens {
            store::put_snapshot(&state.db, shop.id, screen, built).await?;
        }
        save_ad_return(
            state,
            shop,
            &computed.frame,
            &computed.daily,
            computed.new_customers,
            settings.ad_return_target,
        )
        .await?;
        store::source_ok(&state.db, shop.id, "warehouse", Some(built), now).await?;
        Ok(true)
    }
    .await;
    if let Err(error) = &result {
        tracing::warn!(shop = %shop.domain, source = "warehouse", %error, "refresh failed");
        store::source_failed(&state.db, shop.id, "warehouse", &error.to_string(), now).await?;
    }
    result
}

/// Work out the ad return screen from sales and stored spend, and save it.
/// With no spend on record the screen has nothing to show and is removed.
async fn save_ad_return(
    state: &AppState,
    shop: &Shop,
    f: &TimeFrame,
    daily: &DailyOrders,
    new_customers: u32,
    target: f64,
) -> Result<()> {
    let mut spend = [None; 14];
    for (i, slot) in spend.iter_mut().enumerate() {
        *slot = store::ad_spend_on(&state.db, shop.id, f.date(i as i64 - 14)).await?;
    }
    match AdReturn::compute(shop, f, daily, &spend, target, new_customers) {
        Some(ad) => store::put_snapshot(&state.db, shop.id, &ScreenData::AdReturn(ad), f.now).await,
        None => store::delete_snapshot(&state.db, shop.id, ScreenKind::AdReturn).await,
    }
}

/// Fetch daily spend from each ad network the shop has connected, then
/// rework the ad return screen.
pub async fn refresh_ads(state: &AppState, shop: &Shop) -> Result<()> {
    let Some(key) = &state.config.master_key else {
        return Ok(());
    };
    let now = state.clock.now();
    let f = TimeFrame::new(shop.timezone, build_time(state, shop).await?);
    let (from, to) = (f.date(-14), f.date(-1));

    let networks: [&dyn AdNetwork; 2] = [state.meta.as_ref(), state.google.as_ref()];
    let mut connected = false;
    for network in networks {
        let source = network.key();
        let Some((secret, detail)) = store::credential(&state.db, key, shop.id, source).await?
        else {
            continue;
        };
        connected = true;
        let fetched: Result<Vec<DaySpend>> = if example::is_example(&detail) {
            Ok(example::spend(source, from, to))
        } else {
            network.daily_spend(shop, &secret, &detail, from, to).await
        };
        match fetched {
            Ok(rows) => {
                for row in rows {
                    store::put_ad_spend(&state.db, shop.id, source, row.day, row.cents).await?;
                }
                store::source_ok(&state.db, shop.id, source, None, now).await?;
            }
            Err(error) => {
                tracing::warn!(shop = %shop.domain, source, %error, "refresh failed");
                store::source_failed(&state.db, shop.id, source, &error.to_string(), now).await?;
            }
        }
    }
    if connected {
        let settings = shops::settings(&state.db, shop.id).await?;
        let daily = DailyOrders::load(state.warehouse.as_ref(), shop, &f).await?;
        let customers = Customers::compute(state.warehouse.as_ref(), shop, &f).await?;
        save_ad_return(
            state,
            shop,
            &f,
            &daily,
            customers.new_orders(),
            settings.ad_return_target,
        )
        .await?;
    } else {
        store::delete_snapshot(&state.db, shop.id, ScreenKind::AdReturn).await?;
    }
    Ok(())
}

/// Fetch today's sessions from Shopify, if the shop has connected it.
pub async fn refresh_shopify(state: &AppState, shop: &Shop) -> Result<()> {
    let Some(key) = &state.config.master_key else {
        return Ok(());
    };
    let now = state.clock.now();
    let Some((secret, detail)) = store::credential(&state.db, key, shop.id, "shopify").await?
    else {
        return store::delete_snapshot(&state.db, shop.id, ScreenKind::Conversion).await;
    };
    let fetched: Result<(ScreenData, DateTime<Utc>)> = async {
        if example::is_example(&detail) {
            // Example sessions belong to the example day.
            return Ok((
                ScreenData::Conversion(example::conversion()),
                build_time(state, shop).await?,
            ));
        }
        let mut tokens: Tokens = serde_json::from_str(&secret)?;
        if let Some(renewed) = state
            .shopify
            .renew_if_needed(&shop.domain, &tokens, now)
            .await?
        {
            store::put_credential(
                &state.db,
                key,
                shop.id,
                "shopify",
                &serde_json::to_string(&renewed)?,
                &detail,
            )
            .await?;
            tokens = renewed;
        }
        // Shopify's own analytics are live, so "now" is the real time.
        let f = TimeFrame::new(shop.timezone, now);
        let conversion = state
            .shopify
            .conversion(shop, &tokens.access_token, &f)
            .await?;
        Ok((ScreenData::Conversion(conversion), now))
    }
    .await;
    match fetched {
        Ok((data, as_of)) => {
            store::put_snapshot(&state.db, shop.id, &data, as_of).await?;
            store::source_ok(&state.db, shop.id, "shopify", None, now).await?;
        }
        Err(error) => {
            tracing::warn!(shop = %shop.domain, source = "shopify", %error, "refresh failed");
            store::source_failed(&state.db, shop.id, "shopify", &error.to_string(), now).await?;
        }
    }
    Ok(())
}

/// Refresh everything for one shop, now. Used at start, after a settings
/// change, and after an account is connected. Failures are logged and
/// recorded, not returned: the last good numbers stay.
pub async fn refresh_shop(state: &AppState, shop: &Shop, force: bool) {
    // Ad spend first, so the warehouse pass can use it.
    for (source, result) in [
        ("ads", refresh_ads(state, shop).await),
        ("shopify", refresh_shopify(state, shop).await),
        (
            "warehouse",
            refresh_warehouse(state, shop, force).await.map(|_| ()),
        ),
    ] {
        if let Err(error) = result {
            tracing::warn!(shop = %shop.domain, source, %error, "refresh failed");
        }
    }
}

/// Refresh every shop once.
pub async fn refresh_all(state: &AppState) -> Result<()> {
    for shop in shops::list(&state.db).await? {
        refresh_shop(state, &shop, false).await;
    }
    Ok(())
}

/// One shop's loop: the warehouse every 5 minutes, the connectors every 30.
async fn shop_loop(state: AppState, shop_id: i64) {
    let mut ticks = 0u64;
    let connector_every = CONNECTOR_POLL.as_secs() / WAREHOUSE_POLL.as_secs();
    loop {
        // Read the shop afresh each time: its details can change.
        let shop = match shops::by_id(&state.db, shop_id).await {
            Ok(Some(shop)) => shop,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(shop_id, %error, "could not load shop");
                tokio::time::sleep(WAREHOUSE_POLL).await;
                continue;
            }
        };
        if ticks.is_multiple_of(connector_every) {
            refresh_shop(&state, &shop, false).await;
        } else if let Err(error) = refresh_warehouse(&state, &shop, false).await {
            tracing::debug!(shop = %shop.domain, %error, "warehouse poll failed");
        }
        ticks += 1;
        tokio::time::sleep(WAREHOUSE_POLL).await;
    }
}

/// Start the background refresh: one task per shop, including shops added
/// while the server runs.
pub fn spawn(state: AppState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut running: HashMap<i64, tokio::task::JoinHandle<()>> = HashMap::new();
        loop {
            match shops::list(&state.db).await {
                Ok(list) => {
                    for shop in list {
                        let stopped = running.get(&shop.id).is_none_or(|task| task.is_finished());
                        if stopped {
                            running
                                .insert(shop.id, tokio::spawn(shop_loop(state.clone(), shop.id)));
                        }
                    }
                }
                Err(error) => tracing::warn!(%error, "could not list shops"),
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    })
}
