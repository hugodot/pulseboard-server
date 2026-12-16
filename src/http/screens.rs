//! `GET /devices/screens`: a batch of screens in one answer (PROTOCOL.md
//! section 2).
//!
//! The device keeps the batch and steps through it by itself, one screen
//! every ten minutes, with Wi-Fi off. It asks again when the last one has
//! had its time. So changing screen needs no connection, and the device
//! connects once in fifty minutes instead of every ten.
//!
//! Nothing here waits on an upstream: the numbers come from the last
//! snapshots, and every screen in a batch is drawn now.

use axum::body::Body;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::Response;

use super::extract::{DeviceHeaders, WakeReason};
use super::screen::{HELLO_SECONDS, who};
use crate::db::devices::{self, Sent};
use crate::db::store;
use crate::error::{AppError, AppResult};
use crate::metrics::ScreenKind;
use crate::render::pack::SCREEN_BYTES;
use crate::render::screens::status;
use crate::state::AppState;
use crate::{etag, ota, show, sleep};

// How many screens go in one batch.
pub const BATCH_SCREENS: usize = 5;
// The most we will ever send, whatever a device says it can keep.
const MOST_SCREENS: usize = 16;

pub async fn screens(State(state): State<AppState>, headers: DeviceHeaders) -> AppResult<Response> {
    // 1. Authenticate.
    let (device, shop, settings) = who(&state, &headers).await?;
    let now = state.clock.now();
    let rollout = device.ota_rollout || shop.ota_rollout;
    let each = state.config.default_refresh_seconds;
    let can_keep = headers
        .max_screens
        .unwrap_or(1)
        .clamp(1, MOST_SCREENS as u32) as usize;

    // 2. Pick and draw the screens. Each entry is a screen's name and picture.
    let mut pos = device.screen_pos;
    let mut greeted = device.greeted;
    let mut seconds = sleep::refresh_seconds(Some((&settings, shop.timezone)), now, each);
    let mut batch: Vec<(String, [u8; SCREEN_BYTES])> = Vec::new();

    let list = show::available(&state, &shop, &settings).await?;
    let first_wake = headers.wake == WakeReason::Boot && headers.if_none_match.is_none() && !device.greeted;
    if first_wake {
        // The very first wake after provisioning: say hello, briefly.
        greeted = true;
        seconds = HELLO_SECONDS;
        let hello = status::hello(&shop.name, &show::frame(&state, &shop, now));
        batch.push(("hello".to_string(), hello.into_screen()));
    } else if !list.is_empty() {
        let len = list.len();
        pos = pos.rem_euclid(len as i64);
        // Carry on after the screens the device says it is done with. Only
        // from the shop's own screens: after "Hello" or "Data delayed" the
        // screen at the current place has not been seen yet. A shop that
        // keeps one screen up moves on only when DOWN is pressed.
        let on_shop_screens = device
            .current_screen
            .as_deref()
            .and_then(ScreenKind::from_key)
            .is_some();
        let stays = headers.wake == WakeReason::Timer && !settings.rotate_screens;
        if on_shop_screens && !stays {
            let done = headers
                .screens_shown
                .unwrap_or(0)
                .min(device.batch_count.max(0) as u32);
            pos = (pos + done as i64) % len as i64;
        }

        let wanted = if settings.rotate_screens {
            BATCH_SCREENS.min(can_keep).min(len)
        } else {
            1
        };
        let (count, per_screen) = sleep::batch_plan(&settings, shop.timezone, now, each, wanted);
        seconds = per_screen;
        for step in 0..count {
            let kind = list[(pos as usize + step) % len];
            let drawn = match store::snapshot(&state.db, shop.id, kind).await? {
                Some(snapshot) => show::draw(&state, &shop, &settings, &snapshot, now),
                None => (
                    "getting_ready".to_string(),
                    status::getting_ready(&show::frame(&state, &shop, now)),
                ),
            };
            // A notice, not the screen asked for ("Data delayed", "Almost
            // ready"): it stands alone, and the device asks again soon.
            if drawn.0 != kind.key() {
                batch.clear();
                batch.push((drawn.0, drawn.1.into_screen()));
                seconds = sleep::refresh_seconds(Some((&settings, shop.timezone)), now, each);
                break;
            }
            batch.push((drawn.0, drawn.1.into_screen()));
        }
    }
    if batch.is_empty() {
        let ready = status::getting_ready(&show::frame(&state, &shop, now));
        batch.push(("getting_ready".to_string(), ready.into_screen()));
    }

    let mut body = Vec::with_capacity(batch.len() * SCREEN_BYTES);
    for (_, picture) in &batch {
        body.extend_from_slice(picture);
    }
    let etag = etag::of(&body);

    // 3. Record the check-in. Best effort: a full disk must not blank a panel.
    let sent = Sent {
        screen: &batch[0].0,
        screen_pos: pos,
        batch_count: batch.len() as i64,
        greeted,
    };
    if let Err(error) = devices::check_in(&state.db, device.id, &headers.telemetry, &sent, now).await {
        tracing::warn!(mac = %device.mac, %error, "could not record check-in");
    }

    // 4. Answer. The device already holds exactly this batch: 304.
    let unchanged = etag::matches(headers.if_none_match.as_deref(), &etag);
    let mut response = Response::builder()
        .status(if unchanged {
            StatusCode::NOT_MODIFIED
        } else {
            StatusCode::OK
        })
        .header(header::ETAG, &etag)
        .header("x-refresh-seconds", seconds.to_string());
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
        Body::from(body)
    };
    response
        .body(body)
        .map_err(|e| AppError::Internal(e.to_string()))
}
