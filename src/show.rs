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

/// The screens a shop can show right now, in its own order: the ones it
/// chose that have numbers. Ad return and Conversion only have numbers once
/// an account is connected, so they drop out of the list until then.
pub async fn available(
    state: &AppState,
    shop: &Shop,
    settings: &Settings,
) -> Result<Vec<ScreenKind>> {
    let with_numbers = store::snapshot_kinds(&state.db, shop.id).await?;
    Ok(settings
        .screens
        .iter()
        .copied()
        .filter(|k| with_numbers.contains(k))
        .collect())
}

/// The footer for a shop's screen whose numbers were built at `built`.
pub fn frame(state: &AppState, shop: &Shop, built: DateTime<Utc>) -> Frame {
    Frame {
        // Example data says so instead of naming the store.
        store: (!state.warehouse.is_example()).then(|| shop.name.clone()),
        updated: built
            .with_timezone(&shop.timezone)
            .format("%H:%M")
            .to_string(),
    }
}

/// Are these numbers too old to show?
pub fn is_delayed(state: &AppState, snapshot: &Snapshot, now: DateTime<Utc>) -> bool {
    !state.warehouse.is_example()
        && now - snapshot.build_time > Duration::hours(DELAYED_AFTER_HOURS)
}

/// Draw one data screen for a shop from its snapshot. Returns the name to
/// record for it: the screen's key, or `data_delayed`.
pub fn draw(
    state: &AppState,
    shop: &Shop,
    settings: &Settings,
    snapshot: &Snapshot,
    now: DateTime<Utc>,
) -> (String, Canvas) {
    let frame = frame(state, shop, snapshot.build_time);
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
