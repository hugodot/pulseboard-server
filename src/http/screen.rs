//! `GET /devices/screen` — the heart of the product (PROTOCOL.md §2).
//!
//! Authenticate → pick a screen → render 15,000 bytes → ETag/304 → sleep hint.
//! This handler only orchestrates; each step is a small function elsewhere.

use axum::body::Body;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::Response;

use crate::devices::model::DeviceState;
use crate::devices::token;
use crate::error::{AppError, AppResult};
use crate::http::extract::{DeviceHeaders, WakeReason};
use crate::refresh;
use crate::render::screens::selector::{self, PAIRED_SCREEN_COUNT};
use crate::render::{self};
use crate::state::AppState;
use crate::etag;

pub async fn screen(State(state): State<AppState>, headers: DeviceHeaders) -> AppResult<Response> {
    // 1. Authenticate: Bearer token → device record (compare hashes).
    let token = headers.bearer.as_deref().ok_or(AppError::Unauthorized)?;
    let token_hash = token::hash(token);
    let device = state
        .devices
        .by_token_hash(&token_hash)
        .ok_or(AppError::Unauthorized)?;

    // Revoked tokens look like 401 so the device re-registers / shows help.
    if device.state == DeviceState::Revoked {
        return Err(AppError::Unauthorized);
    }

    // 2. Telemetry, best effort — never blocks the response.
    state
        .devices
        .record_telemetry(&token_hash, headers.telemetry.clone());

    // 3. DOWN button advances to the next screen; otherwise keep the current one.
    let screen_index = if headers.wake_reason == WakeReason::ButtonNext {
        state.devices.advance_screen(&token_hash, PAIRED_SCREEN_COUNT)
    } else {
        device.screen_index
    };

    // 4. Resolve shop + metrics (from cache, never upstream on this path).
    let (shop, metrics) = match &device.state {
        DeviceState::Paired { shop } => (Some(shop.clone()), Some(state.metrics.get(shop))),
        _ => (None, None),
    };

    // 5. Select and render.
    let view = selector::select(&device.state, &device.mac, screen_index, metrics);
    let bytes = render::render(&view);
    let etag = etag::of(&bytes);
    let refresh_seconds = refresh::seconds_for(shop.as_deref(), state.config.default_refresh_seconds);

    // 6. If the panel already shows this exact image, say so — no flash.
    if etag::matches(headers.if_none_match.as_deref(), &etag) {
        return build_304(&etag, refresh_seconds);
    }

    // 7. Ship the screen. Sized body ⇒ Content-Length, no chunked encoding.
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::ETAG, &etag)
        .header("x-refresh-seconds", refresh_seconds.to_string())
        .body(Body::from(bytes.to_vec()))
        .map_err(|e| AppError::Internal(e.to_string()))
}

fn build_304(etag: &str, refresh_seconds: u32) -> AppResult<Response> {
    Response::builder()
        .status(StatusCode::NOT_MODIFIED)
        .header(header::ETAG, etag)
        .header("x-refresh-seconds", refresh_seconds.to_string())
        .body(Body::empty())
        .map_err(|e| AppError::Internal(e.to_string()))
}
