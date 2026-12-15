//! Registering a device with a business.
//!
//! A device never registers itself. We do it, for a named shop, before the
//! unit is boxed: on the command line (`device register`) or from the bench
//! tool (`POST /admin/devices`). Both end up here.
//!
//! Registering makes the device's token. It is handed back once and only its
//! hash is kept, so it must go straight onto the device.

use crate::db::devices::{self, Device};
use crate::db::shops::{self, Shop};
use crate::error::Result;
use crate::refresher;
use crate::state::AppState;

pub struct Registration {
    pub device: Device,
    pub shop: Shop,
    /// The device's token, to write onto the device. Never logged.
    pub token: String,
    /// The device was registered before; its old token no longer works.
    pub replaced: bool,
}

/// Register the device with ID `device_id` (its Wi-Fi MAC) for the shop at
/// `shop_domain`. The shop must exist already.
pub async fn register(
    state: &AppState,
    device_id: &str,
    shop_domain: &str,
) -> Result<Registration> {
    // Check the ID before the shop, so a typo in either is named exactly.
    let mac = devices::normalize_mac(device_id)?;
    let shop = shops::require(&state.db, shop_domain).await?;
    let new = devices::register(&state.db, &mac, shop.id).await?;
    // Have the shop's numbers ready before the device first asks.
    refresher::refresh_shop(state, &shop, false).await;
    tracing::info!(
        mac = %new.device.mac,
        shop = %shop.domain,
        replaced = new.replaced,
        "registered a device"
    );
    Ok(Registration {
        device: new.device,
        shop,
        token: new.token,
        replaced: new.replaced,
    })
}
