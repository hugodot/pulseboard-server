//! `GET /devices/screens`: the shop's screens in one answer (PROTOCOL.md
//! section 2).
//!
//! The device keeps the screens and steps through them by itself, with Wi-Fi
//! off: forwards on the timer or DOWN, backwards on UP, wrapping round. It
//! keeps its own place. It asks again only for fresh numbers, about every
//! fifty minutes, or when OK is pressed.
//!
//! So the answer is always the same screens in the same order: the first
//! few of the shop's list. Nothing here waits on an upstream: the numbers
//! come from the last snapshots, and every screen is drawn now.

use axum::body::Body;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::Response;

use super::extract::{DeviceHeaders, WakeReason};
use super::screen::{HELLO_SECONDS, who};
use crate::db::devices::{self, Sent};
use crate::db::store;
use crate::error::{AppError, AppResult};
use crate::render::pack::SCREEN_BYTES;
use crate::render::screens::status;
use crate::state::AppState;
use crate::{etag, ota, show, sleep};

// How many screens a device is sent: the first this many of the shop's list.
// A placeholder while the product is in development. Hugo will choose the
// final screens later; until then "the first five" is the whole rule, and
// this is the one place to change it.
pub const BATCH_SCREENS: usize = 5;
// The most we will ever send, whatever a device says it can keep.
const MOST_SCREENS: usize = 16;
// How old a device lets its screens get before it fetches fresh ones
// (`X-Batch-Seconds`): fifty minutes.
pub const BATCH_FRESH_SECONDS: u32 = 3000;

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
    // Where the device says it is among the screens it holds. Only recorded.
    let place = headers.screen_index.unwrap_or(0) as usize;

    // 2. Pick and draw the screens. Each entry is a screen's name and picture.
    let mut greeted = device.greeted;
    let mut plan = sleep::BatchPlan {
        count: 1,
        each_seconds: sleep::refresh_seconds(Some((&settings, shop.timezone)), now, each),
        batch_seconds: BATCH_FRESH_SECONDS,
    };
    let mut batch: Vec<(String, [u8; SCREEN_BYTES])> = Vec::new();

    let list = show::available(&state, &shop, &settings).await?;
    let first_wake = headers.wake == WakeReason::Boot && headers.if_none_match.is_none() && !device.greeted;
    if first_wake {
        // The very first wake after provisioning: say hello, briefly.
        greeted = true;
        plan.each_seconds = HELLO_SECONDS;
        let hello = status::hello(&shop.name, &show::frame(&state, &shop, now));
        batch.push(("hello".to_string(), hello.into_screen()));
    } else if !list.is_empty() {
        // Always the first screens of the list, in order. Screens after
        // them stay in the shop's list but are not sent.
        let wanted = BATCH_SCREENS.min(can_keep).min(list.len());
        plan = sleep::batch_plan(
            &settings,
            shop.timezone,
            now,
            each,
            BATCH_FRESH_SECONDS,
            wanted,
        );
        // Overnight only one screen is sent: the one the device has up.
        let first = if plan.count == 1 && wanted > 1 {
            place.min(wanted - 1)
        } else {
            0
        };
        for kind in list.iter().skip(first).take(plan.count) {
            let drawn = match store::snapshot(&state.db, shop.id, *kind).await? {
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
                plan.each_seconds = sleep::refresh_seconds(Some((&settings, shop.timezone)), now, each);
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

    // 3. Record the check-in: the screen that is up, by the device's own
    //    account. Best effort: a full disk must not blank a panel.
    let place = place.min(batch.len() - 1);
    let sent = Sent {
        screen: &batch[place].0,
        screen_pos: place as i64,
        batch_count: batch.len() as i64,
        greeted,
    };
    if let Err(error) = devices::check_in(&state.db, device.id, &headers.telemetry, &sent, now).await {
        tracing::warn!(mac = %device.mac, %error, "could not record check-in");
    }

    // 4. Answer. The device already holds exactly these: 304, and it keeps
    //    its place.
    let unchanged = etag::matches(headers.if_none_match.as_deref(), &etag);
    let mut response = Response::builder()
        .status(if unchanged {
            StatusCode::NOT_MODIFIED
        } else {
            StatusCode::OK
        })
        .header(header::ETAG, &etag)
        .header("x-refresh-seconds", plan.each_seconds.to_string())
        .header("x-batch-seconds", plan.batch_seconds.to_string())
        // Whether the timer moves on to the next screen. The device does the
        // moving, so the shop's choice travels with the screens.
        .header("x-rotate", if settings.rotate_screens { "1" } else { "0" });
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
