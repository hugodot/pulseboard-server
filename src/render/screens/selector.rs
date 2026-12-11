//! Decide which screen a device should see.
//!
//! Pure mapping from device state + the shop's metrics. There is no cycling
//! between screens for now: a paired device always gets the sales screen.

use crate::devices::model::DeviceState;
use crate::render::ScreenView;
use crate::data::metrics::Metrics;

pub fn select(state: &DeviceState, mac: &str, metrics: Option<Metrics>) -> ScreenView {
    match state {
        DeviceState::Unpaired { pair_code } => ScreenView::Pairing {
            code: pair_code.clone(),
        },
        DeviceState::Revoked => ScreenView::NeedsHelp {
            device_id: mac.to_string(),
        },
        DeviceState::Paired { shop } => ScreenView::Sales {
            shop: shop.clone(),
            metrics: metrics.unwrap_or_default(),
        },
    }
}
