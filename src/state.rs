//! Shared application state, cloned into every handler (all fields are cheap
//! `Arc` clones).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::config::Config;
use crate::data::cache::MetricsCache;
use crate::devices::repo::DeviceStore;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub devices: DeviceStore,
    pub metrics: MetricsCache,
    /// Set once a connection test has been received. Shared across handlers.
    pub connected: Arc<AtomicBool>,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        Self {
            config: Arc::new(config),
            devices: DeviceStore::new(),
            metrics: MetricsCache::new(),
            connected: Arc::new(AtomicBool::new(false)),
        }
    }
}
