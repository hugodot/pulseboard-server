//! `GET /devices/screen`: the heart of the product (PROTOCOL.md section 2).
//!
//! Authenticate, pick the screen, draw 15,000 bytes, answer `304` if the
//! panel already shows them, and say how long to sleep. Nothing here waits
//! on an upstream: the numbers come from the last snapshot.

use axum::body::Body;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::Response;

use super::extract::{DeviceHeaders, WakeReason};
use crate::db::devices::{self, DeviceState};
use crate::db::{shops, store};
use crate::error::{AppError, AppResult};
use crate::render::screens::status;
use crate::state::AppState;
use crate::{etag, ota, show, sleep, token};

/// How long the greeting stays before the first numbers replace it.
const HELLO_SECONDS: u32 = 60;

pub async fn screen(State(state): State<AppState>, headers: DeviceHeaders) -> AppResult<Response> {
    // 1. Authenticate: bearer token -> device record, by hash.
    let bearer = headers.bearer.as_deref().ok_or(AppError::Unauthorized)?;
    let device = devices::by_token_hash(&state.db, &token::hash(bearer))
        .await?
        .ok_or(AppError::Unauthorized)?;
    // A revoked token looks unknown: a development unit registers again, a
    // factory unit shows "Needs our help".
    if device.state == DeviceState::Revoked {
        return Err(AppError::Unauthorized);
    }
    let now = state.clock.now();

    // 2. Pick and draw the screen.
    let mut pos = device.screen_pos;
    let mut greeted = device.greeted;
    let mut refresh = sleep::refresh_seconds(None, now, state.config.default_refresh_seconds);
    let mut rollout = device.ota_rollout;
    let (name, canvas) = match (device.state, device.shop_id) {
        (DeviceState::Paired, Some(shop_id)) => {
            let shop = shops::by_id(&state.db, shop_id)
                .await?
                .ok_or_else(|| AppError::Internal("device points at a missing shop".into()))?;
            let settings = shops::settings(&state.db, shop.id).await?;
            rollout |= shop.ota_rollout;
            refresh = sleep::refresh_seconds(
                Some((&settings, shop.timezone)),
                now,
                state.config.default_refresh_seconds,
            );

            let list = show::available(&state, &shop, &settings).await?;
            let first_wake = headers.wake == WakeReason::Boot
                && headers.if_none_match.is_none()
                && !device.greeted;
            if first_wake {
                // The very first wake after provisioning: say hello.
                greeted = true;
                refresh = HELLO_SECONDS;
                (
                    "hello".to_string(),
                    status::hello(&shop.name, &show::frame(&state, &shop, now)),
                )
            } else if list.is_empty() {
                (
                    "getting_ready".to_string(),
                    status::getting_ready(&show::frame(&state, &shop, now)),
                )
            } else {
                let len = list.len() as i64;
                pos = pos.rem_euclid(len);
                // DOWN moves on; any other wake-up keeps the current screen.
                if headers.wake == WakeReason::ButtonNext {
                    pos = (pos + 1) % len;
                }
                match store::snapshot(&state.db, shop.id, list[pos as usize]).await? {
                    Some(snapshot) => show::draw(&state, &shop, &settings, &snapshot, now),
                    None => (
                        "getting_ready".to_string(),
                        status::getting_ready(&show::frame(&state, &shop, now)),
                    ),
                }
            }
        }
        // A development unit nobody has linked to a shop yet.
        _ => {
            let code = device.pair_code.clone().unwrap_or_else(|| "------".into());
            ("pairing".to_string(), status::pairing(&code, &device.mac))
        }
    };
    let bytes = canvas.into_screen();
    let etag = etag::of(&bytes);

    // 3. Record the check-in. Best effort: a full disk must not blank a panel.
    if let Err(error) = devices::check_in(
        &state.db,
        device.id,
        &headers.telemetry,
        &name,
        pos,
        greeted,
        now,
    )
    .await
    {
        tracing::warn!(mac = %device.mac, %error, "could not record check-in");
    }

    // 4. Answer. Same image as on the panel: 304, and the panel does not flash.
    let unchanged = etag::matches(headers.if_none_match.as_deref(), &etag);
    let mut response = Response::builder()
        .status(if unchanged {
            StatusCode::NOT_MODIFIED
        } else {
            StatusCode::OK
        })
        .header(header::ETAG, &etag)
        .header("x-refresh-seconds", refresh.to_string());
    if let Some(url) = ota::firmware_url(
        &state.config,
        headers.telemetry.firmware.as_deref(),
        rollout,
    ) {
        response = response.header("x-firmware-url", url);
    }
    let body = if unchanged {
        Body::empty()
    } else {
        // A sized body gives Content-Length and no chunked encoding.
        response = response.header(header::CONTENT_TYPE, "application/octet-stream");
        Body::from(bytes.to_vec())
    };
    response
        .body(body)
        .map_err(|e| AppError::Internal(e.to_string()))
}
