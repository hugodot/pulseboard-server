//! `POST /devices/register` — development units only (PROTOCOL.md §1).
//!
//! Creates an unpaired device record and returns a fresh token. Factory units
//! never call this. Disabled when `allow_registration` is false.

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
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
    if req.mac.trim().is_empty() {
        return Err(AppError::BadRequest("missing mac".into()));
    }

    let device_token = state.devices.register(req.mac.clone());
    tracing::info!(mac = %req.mac, "registered dev unit");
    Ok(Json(RegisterResponse { device_token }))
}
