//! Device storage.
//!
//! In-memory for now, keyed by token hash. The public surface is deliberately
//! small so this can be swapped for a `sqlx` + SQLite implementation without
//! touching the handlers.
//!
//! TODO(storage): replace the `Mutex<HashMap>` with a SQLite-backed store
//! (device records + a telemetry history table). Import `factory_records.csv`
//! token hashes at startup so factory units resolve on their first request.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::model::{Device, DeviceState, Telemetry};
use super::token;

#[derive(Clone)]
pub struct DeviceStore {
    inner: Arc<Mutex<HashMap<String, Device>>>, // token_hash -> Device
}

impl DeviceStore {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Look up a device by its (already hashed) token.
    pub fn by_token_hash(&self, token_hash: &str) -> Option<Device> {
        self.inner.lock().unwrap().get(token_hash).cloned()
    }

    /// Register a fresh dev unit. Returns the plaintext token exactly once;
    /// only its hash is retained.
    pub fn register(&self, mac: String) -> String {
        let plaintext = token::generate();
        let token_hash = token::hash(&plaintext);
        let device = Device::new(
            mac,
            token_hash.clone(),
            DeviceState::Unpaired {
                pair_code: token::pair_code(),
            },
        );
        self.inner.lock().unwrap().insert(token_hash, device);
        plaintext
    }

    /// Move a device on to its next screen, wrapping after the last one.
    /// Returns the new index. A missing device or an empty set gives 0.
    pub fn advance_screen(&self, token_hash: &str, screen_count: usize) -> usize {
        match self.inner.lock().unwrap().get_mut(token_hash) {
            Some(device) if screen_count > 0 => {
                device.screen_index = (device.screen_index + 1) % screen_count;
                device.screen_index
            }
            _ => 0,
        }
    }

    /// Record the latest telemetry for a device. Best-effort; a missing device
    /// is a no-op.
    pub fn record_telemetry(&self, token_hash: &str, telemetry: Telemetry) {
        if let Some(device) = self.inner.lock().unwrap().get_mut(token_hash) {
            device.last_seen = Some(telemetry);
        }
    }

    pub fn mac_addresses(&self) -> Vec<String> {
        let devices = self.inner.lock().unwrap();
        devices.values().map(|d| d.mac.clone()).collect()
    }
}

impl Default for DeviceStore {
    fn default() -> Self {
        Self::new()
    }
}
