//! `POST /devices/register`: development units only (PROTOCOL.md section 1).
//!
//! Creates a device record and returns a fresh token. Factory units never
//! call this. With `PULSEBOARD_ALLOW_REGISTRATION=0` it answers 404, which is
//! how production runs.

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};

use crate::config::EXAMPLE_SHOP;
use crate::db::devices;
use crate::db::shops::{self, Shop};
use crate::error::{AppError, AppResult, Result};
use crate::refresher;
use crate::settings::Settings;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub mac: String,
    #[allow(dead_code)]
    pub model: Option<String>,
    #[allow(dead_code)]
    pub firmware: Option<String>,
}

#[derive(Serialize)]
pub struct RegisterResponse {
    pub device_token: String,
}

/// The shop a newly registered development unit is linked to, if any.
/// The built-in example shop is made the first time it is needed.
async fn dev_shop(state: &AppState) -> Result<Option<Shop>> {
    let Some(domain) = &state.config.dev_shop else {
        return Ok(None);
    };
    if let Some(shop) = shops::by_domain(&state.db, domain).await? {
        return Ok(Some(shop));
    }
    if domain != EXAMPLE_SHOP {
        tracing::warn!(shop = %domain, "PULSEBOARD_DEV_SHOP names a shop that does not exist; the unit is left unlinked");
        return Ok(None);
    }
    let shop = shops::add(&state.db, EXAMPLE_SHOP, "Example Store", "UTC", "USD").await?;
    // A bench device should answer at any hour: no quiet hours here.
    let settings = Settings {
        quiet_hours: false,
        ..Settings::default()
    };
    shops::save_settings(&state.db, shop.id, &settings).await?;
    tracing::info!(
        shop = EXAMPLE_SHOP,
        "made the example shop for development units"
    );
    Ok(Some(shop))
}

pub async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterRequest>,
) -> AppResult<Json<RegisterResponse>> {
    if !state.config.allow_registration {
        return Err(AppError::NotFound);
    }
    let shop = dev_shop(&state).await?;
    let (device, device_token) =
        devices::register_dev(&state.db, &req.mac, shop.as_ref().map(|s| s.id)).await?;
    if let Some(shop) = &shop {
        refresher::refresh_shop(&state, shop, false).await;
    }
    tracing::info!(
        mac = %device.mac,
        shop = shop.as_ref().map(|s| s.domain.as_str()).unwrap_or("none"),
        "registered a development unit"
    );
    Ok(Json(RegisterResponse { device_token }))
}
