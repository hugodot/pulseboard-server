//! `POST /devices/register`: development units only (PROTOCOL.md section 1).
//!
//! Creates a device record and returns a fresh token. Factory units never
//! call this. With `PULSEBOARD_ALLOW_REGISTRATION=0` it answers 404, which is
//! how production runs.

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};

use crate::db::{devices, shops};
use crate::error::{AppError, AppResult};
use crate::refresher;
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

pub async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterRequest>,
) -> AppResult<Json<RegisterResponse>> {
    if !state.config.allow_registration {
        return Err(AppError::NotFound);
    }
    // PULSEBOARD_DEV_SHOP links a bench device straight to a shop.
    let shop = match &state.config.dev_shop {
        Some(domain) => shops::by_domain(&state.db, domain).await?,
        None => None,
    };
    let (device, device_token) =
        devices::register_dev(&state.db, &req.mac, shop.as_ref().map(|s| s.id)).await?;
    if let Some(shop) = &shop {
        refresher::refresh_shop(&state, shop, false).await;
    }
    tracing::info!(mac = %device.mac, shop = shop.as_ref().map(|s| s.domain.as_str()).unwrap_or("none"), "registered a development unit");
    Ok(Json(RegisterResponse { device_token }))
}
