//! Keeps every shop's numbers current, in the background.
//!
//! A device request never waits on an upstream: it renders from the last
//! snapshot. This module is what writes the snapshots.
//!
//! - The warehouse's build time is polled every 5 minutes. The screens are
//!   recomputed only when it changes (or a shop's settings do).
//! - The warehouse is the only source. Nothing is fetched from Shopify or
//!   Gorgias directly.
//! - A failed fetch is logged with its shop and source, never with a
//!   credential, and the last good numbers stay in place. Once the data is
//!   more than 3 hours old the device shows "Data delayed".

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::db::shops::{self, Shop};
use crate::db::store;
use crate::error::Result;
use crate::metrics::compute;
use crate::state::AppState;

pub const WAREHOUSE_POLL: Duration = Duration::from_secs(5 * 60);
// Numbers older than this are not shown: the device says "Data delayed".
pub const DELAYED_AFTER_HOURS: i64 = 3;

// The moment the shop's warehouse numbers are for.
async fn build_time(state: &AppState, shop: &Shop) -> Result<DateTime<Utc>> {
    state.warehouse.last_build_time(shop).await
}

// Recompute the shop's screens if the warehouse has rebuilt since the last
// time, or if `force` (after a settings change). Returns whether it
// recomputed.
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
        let computed = compute::warehouse_screens(state.warehouse.as_ref(), shop, &settings, built).await?;
        for screen in &computed.screens {
            store::put_snapshot(&state.db, shop.id, screen, built).await?;
        }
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

// Refresh one shop's numbers, now. Used at start and after a change to the
// shop or its settings. A failure is logged and recorded, not returned: the
// last good numbers stay.
pub async fn refresh_shop(state: &AppState, shop: &Shop, force: bool) {
    if let Err(error) = refresh_warehouse(state, shop, force).await {
        tracing::warn!(shop = %shop.domain, source = "warehouse", %error, "refresh failed");
    }
}

// Refresh every shop once.
pub async fn refresh_all(state: &AppState) -> Result<()> {
    for shop in shops::list(&state.db).await? {
        refresh_shop(state, &shop, false).await;
    }
    Ok(())
}

// One shop's loop: ask the warehouse every 5 minutes.
async fn shop_loop(state: AppState, shop_id: i64) {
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
        // `refresh_warehouse` has already logged and recorded a failure.
        if let Err(error) = refresh_warehouse(&state, &shop, false).await {
            tracing::debug!(shop = %shop.domain, %error, "warehouse poll failed");
        }
        tokio::time::sleep(WAREHOUSE_POLL).await;
    }
}

// Start the background refresh: one task per shop, including shops added
// while the server runs.
pub fn spawn(state: AppState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut running: HashMap<i64, tokio::task::JoinHandle<()>> = HashMap::new();
        loop {
            match shops::list(&state.db).await {
                Ok(list) => {
                    for shop in list {
                        let stopped = running.get(&shop.id).is_none_or(|task| task.is_finished());
                        if stopped {
                            running.insert(shop.id, tokio::spawn(shop_loop(state.clone(), shop.id)));
                        }
                    }
                }
                Err(error) => tracing::warn!(%error, "could not list shops"),
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    })
}
