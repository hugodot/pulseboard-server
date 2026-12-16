//! `GET /devices/screen`: one screen at a time (PROTOCOL.md section 3), for
//! firmware before 0.5.0. Newer firmware asks for a batch: see `screens.rs`.
//!
//! Authenticate, pick the screen, draw 15,000 bytes, answer `304` if the
//! panel already shows them, and say how long to sleep. Nothing here waits
//! on an upstream: the numbers come from the last snapshot.

use axum::body::Body;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::Response;

use super::extract::{DeviceHeaders, WakeReason};
use crate::db::devices::{self, Device, DeviceState, Sent};
use crate::db::shops::Shop;
use crate::db::{shops, store};
use crate::error::{AppError, AppResult};
use crate::metrics::ScreenKind;
use crate::render::screens::status;
use crate::settings::Settings;
use crate::state::AppState;
use crate::{etag, ota, show, sleep, token};

// How long the greeting stays before the first numbers replace it.
pub(super) const HELLO_SECONDS: u32 = 60;

// Who is asking: the device its token names, with its shop and the shop's
// settings. Shared with the batch request in `screens.rs`.
pub(super) async fn who(state: &AppState, headers: &DeviceHeaders) -> AppResult<(Device, Shop, Settings)> {
    // Bearer token -> device record, by hash.
    let bearer = headers.bearer.as_deref().ok_or(AppError::Unauthorized)?;
    let device = devices::by_token_hash(&state.db, &token::hash(bearer))
        .await?
        .ok_or(AppError::Unauthorized)?;
    // A revoked token looks unknown: the device shows "Needs our help".
    // So does a device with no shop, which registering never produces.
    let (DeviceState::Registered, Some(shop_id)) = (device.state, device.shop_id) else {
        return Err(AppError::Unauthorized);
    };
    let shop = shops::by_id(&state.db, shop_id)
        .await?
        .ok_or_else(|| AppError::Internal("device points at a missing shop".into()))?;
    let settings = shops::settings(&state.db, shop.id).await?;
    Ok((device, shop, settings))
}

pub async fn screen(State(state): State<AppState>, headers: DeviceHeaders) -> AppResult<Response> {
    // 1. Authenticate.
    let (device, shop, settings) = who(&state, &headers).await?;
    let now = state.clock.now();

    // 2. Pick and draw the screen.
    let rollout = device.ota_rollout || shop.ota_rollout;
    let mut pos = device.screen_pos;
    let mut greeted = device.greeted;
    let mut refresh = sleep::refresh_seconds(
        Some((&settings, shop.timezone)),
        now,
        state.config.default_refresh_seconds,
    );

    let list = show::available(&state, &shop, &settings).await?;
    let first_wake = headers.wake == WakeReason::Boot && headers.if_none_match.is_none() && !device.greeted;
    let (name, canvas) = if first_wake {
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
        // DOWN moves on to the next screen. So does the timer, if the shop
        // has its screens rotating. OK and a power-on keep the screen.
        let moves_on = match headers.wake {
            WakeReason::ButtonNext => true,
            WakeReason::Timer => settings.rotate_screens,
            _ => false,
        };
        // Only move on from one of the shop's own screens. After "Hello" or
        // "Data delayed" the screen at the current place has not been seen
        // yet, so it is shown first.
        let on_a_shop_screen = device
            .current_screen
            .as_deref()
            .and_then(ScreenKind::from_key)
            .is_some();
        if moves_on && on_a_shop_screen {
            pos = (pos + 1) % len;
        }
        match store::snapshot(&state.db, shop.id, list[pos as usize]).await? {
            Some(snapshot) => show::draw(&state, &shop, &settings, &snapshot, now),
            None => (
                "getting_ready".to_string(),
                status::getting_ready(&show::frame(&state, &shop, now)),
            ),
        }
    };
    let bytes = canvas.into_screen();
    let etag = etag::of(&bytes);

    // 3. Record the check-in. Best effort: a full disk must not blank a panel.
    let sent = Sent {
        screen: &name,
        screen_pos: pos,
        batch_count: 1,
        greeted,
    };
    if let Err(error) = devices::check_in(&state.db, device.id, &headers.telemetry, &sent, now).await {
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
