//! Per-shop metrics cache.
//!
//! The screen handler reads from here and never blocks on upstream. For now
//! a cache miss returns demo data.
//!
//! TODO(data): spawn a background refresh on a stale/missing entry via
//! [`super::upcroft`], keyed by shop, with a TTL (e.g. 5 min). Serve the last
//! good value while the refresh runs; only the first-ever fetch waits.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::metrics::Metrics;

#[derive(Clone)]
pub struct MetricsCache {
    inner: Arc<Mutex<HashMap<String, Metrics>>>, // shop -> latest metrics
}

impl MetricsCache {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Latest metrics for a shop. Never blocks on upstream; returns demo data
    /// on a miss until the real refresh path exists.
    pub fn get(&self, shop: &str) -> Metrics {
        self.inner
            .lock()
            .unwrap()
            .get(shop)
            .cloned()
            .unwrap_or_else(Metrics::sample)
    }

    /// Store freshly-fetched metrics for a shop.
    pub fn put(&self, shop: String, metrics: Metrics) {
        self.inner.lock().unwrap().insert(shop, metrics);
    }
}

impl Default for MetricsCache {
    fn default() -> Self {
        Self::new()
    }
}
