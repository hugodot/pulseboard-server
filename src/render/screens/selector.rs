//! Decide which screen a device should see.
//!
//! Pure mapping from device state + which screen the device has cycled to +
//! the shop's metrics. Cycling itself (the DOWN button) is applied upstream in
//! the handler, which bumps the stored index before calling here.

use crate::devices::model::DeviceState;
use crate::render::ScreenView;
use crate::data::metrics::Metrics;

/// How many distinct screens a paired device cycles through with DOWN.
pub const PAIRED_SCREEN_COUNT: u8 = 2;

pub fn select(
    state: &DeviceState,
    mac: &str,
    screen_index: u8,
    metrics: Option<Metrics>,
) -> ScreenView {
    match state {
        DeviceState::Unpaired { pair_code } => ScreenView::Pairing {
            code: pair_code.clone(),
        },
        DeviceState::Revoked => ScreenView::NeedsHelp {
            device_id: mac.to_string(),
        },
        DeviceState::Paired { shop } => {
            let metrics = metrics.unwrap_or_default();
            match screen_index % PAIRED_SCREEN_COUNT {
                0 => ScreenView::Sales {
                    shop: shop.clone(),
                    metrics,
                },
                _ => ScreenView::Support {
                    shop: shop.clone(),
                    metrics,
                },
            }
        }
    }
}
