//! Upstream client: fetches a shop's numbers from Upcroft (Shopify + Gorgias)
//! and maps them into [`Metrics`].
//!
//! Stubbed for now. The device never talks to these services — only the server
//! does, with keys from the environment (never on the device).
//!
//! TODO(data): add `reqwest` (rustls, json), read the Upcroft/Shopify/Gorgias
//! credentials from [`crate::config::Config`], implement `fetch`, and call it
//! from the cache's background refresh. Keep this the ONLY place that knows the
//! upstream wire shapes.

use super::metrics::Metrics;

/// Fetch the latest metrics for a shop. Returns demo data until wired up.
pub async fn fetch(_shop: &str) -> Result<Metrics, FetchError> {
    Ok(Metrics::sample())
}

#[derive(Debug)]
pub enum FetchError {
    Upstream(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Upstream(m) => write!(f, "upstream error: {m}"),
        }
    }
}

impl std::error::Error for FetchError {}
