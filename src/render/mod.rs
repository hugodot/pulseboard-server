//! Rendering: turn a [`ScreenView`] into the 15,000-byte screen the device draws.
//!
//! A [`ScreenView`] is a fully-resolved description of *what* to show — the
//! selection logic (device state, wake reason, screen index) lives in
//! [`screens::selector`], and the upstream data it carries comes from
//! [`crate::data`]. Everything here is pure: same view in, same bytes out.

pub mod canvas;
pub mod font;
pub mod pack;
pub mod screens;

use crate::data::metrics::Metrics;
use pack::SCREEN_BYTES;

/// A resolved screen, ready to render. No I/O, no clock.
#[derive(Clone, Debug)]
pub enum ScreenView {
    /// Unpaired device: tell the owner how to claim it.
    Pairing { code: String },
    /// Sales dashboard for a paired shop.
    Sales { shop: String, metrics: Metrics },
    /// Support dashboard — "what our team resolved this week".
    Support { shop: String, metrics: Metrics },
    /// Something is wrong; show the device's id so support can find it.
    NeedsHelp { device_id: String },
}

/// Render a view to the exact wire format. Total function.
pub fn render(view: &ScreenView) -> [u8; SCREEN_BYTES] {
    match view {
        ScreenView::Pairing { code } => screens::pairing::render(code),
        ScreenView::Sales { shop, metrics } => screens::sales::render(shop, metrics),
        ScreenView::Support { shop, metrics } => screens::support::render(shop, metrics),
        ScreenView::NeedsHelp { device_id } => screens::needs_help::render(device_id),
    }
}
