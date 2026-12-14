//! Device records and their lifecycle state.

/// Shopify shop domain, e.g. `tidebreak-outfitters.myshopify.com`.
pub type Shop = String;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceState {
    /// Registered but not yet claimed by an owner. Shows the pairing screen.
    Unpaired { pair_code: String },
    /// Linked to a shop; shows that shop's dashboards.
    Paired { shop: Shop },
    /// Token revoked. Treated as `401` so the device re-registers (dev) or
    /// shows "Needs our help" (factory).
    Revoked,
}

#[derive(Clone, Debug)]
pub struct Device {
    /// Wi-Fi MAC, the device's permanent ID (`X-Device-Mac`).
    pub mac: String,
    /// SHA-256 of the bearer token, hex-encoded. The token itself is never stored.
    pub token_hash: String,
    pub state: DeviceState,
    /// Last reported telemetry, for dashboards/ops. Not read by the device.
    pub last_seen: Option<Telemetry>,
    /// Which designed screen the device is on. The DOWN button moves it on.
    pub screen_index: usize,
}

impl Device {
    pub fn new(mac: String, token_hash: String, state: DeviceState) -> Self {
        Self {
            mac,
            token_hash,
            state,
            last_seen: None,
            screen_index: 0,
        }
    }
}

/// Snapshot of the headers a device sends on each screen request.
#[derive(Clone, Debug, Default)]
pub struct Telemetry {
    pub firmware: Option<String>,
    pub battery_mv: Option<u32>,
    pub battery_percent: Option<u8>,
    pub charging: Option<bool>,
    pub wifi_rssi: Option<i32>,
}
