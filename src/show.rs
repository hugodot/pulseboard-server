//! Deciding what a shop's device shows, and drawing it. Shared by the device
//! endpoint, the settings page's previews and `render-previews`.

use chrono::{DateTime, Duration, Utc};

use crate::db::shops::Shop;
use crate::db::store::{self, Snapshot};
use crate::error::Result;
use crate::metrics::ScreenKind;
use crate::refresher::DELAYED_AFTER_HOURS;
use crate::render::canvas::Canvas;
use crate::render::frame::Frame;
use crate::render::screens;
use crate::settings::Settings;
use crate::state::AppState;

// The screens a shop can show right now, in its own order: the ones it
// chose that have numbers. Before the first refresh there are none.
pub async fn available(state: &AppState, shop: &Shop, settings: &Settings) -> Result<Vec<ScreenKind>> {
    let with_numbers = store::snapshot_kinds(&state.db, shop.id).await?;
    Ok(settings
        .screens
        .iter()
        .copied()
        .filter(|k| with_numbers.contains(k))
        .collect())
}

// The footer for a shop's screen: its name, and `updated` as the UPDATED
// time, in the shop's own time zone.
pub fn frame(shop: &Shop, updated: DateTime<Utc>) -> Frame {
    Frame {
        store: Some(shop.name.clone()),
        updated: updated
            .with_timezone(&shop.timezone)
            .format("%H:%M")
            .to_string(),
    }
}

// The time a screen's footer gives as UPDATED.
//
// For a shop's own numbers it is when the warehouse last rebuilt them. The
// example store's numbers are one fixed moment, 14:30, and are never
// rebuilt, so that time would never move. A screen of example data says
// when it was drawn instead, which is when the device fetched it (Hugo,
// 19 Dec 2026). That moves, and it shows when a unit was last online.
pub fn updated_at(state: &AppState, snapshot: &Snapshot, now: DateTime<Utc>) -> DateTime<Utc> {
    if state.warehouse.is_example() {
        now
    } else {
        snapshot.build_time
    }
}

// Are these numbers too old to show?
pub fn is_delayed(state: &AppState, snapshot: &Snapshot, now: DateTime<Utc>) -> bool {
    !state.warehouse.is_example() && now - snapshot.build_time > Duration::hours(DELAYED_AFTER_HOURS)
}

// Draw one data screen for a shop from its snapshot. Returns the name to
// record for it: the screen's key, or `data_delayed`.
pub fn draw(state: &AppState, shop: &Shop, settings: &Settings, snapshot: &Snapshot, now: DateTime<Utc>) -> (String, Canvas) {
    let frame = frame(shop, updated_at(state, snapshot, now));
    if is_delayed(state, snapshot, now) {
        let last = snapshot
            .build_time
            .with_timezone(&shop.timezone)
            .format("%A %H:%M")
            .to_string();
        return (
            "data_delayed".into(),
            screens::status::data_delayed(&last, &frame),
        );
    }
    (
        snapshot.data.kind().key().into(),
        screens::render(&snapshot.data, &frame, &settings.thresholds),
    )
}
