//! Upstream data: the shop numbers the dashboards show.
//!
//! Screens render from a cache; the cache is refreshed off the request path so
//! a slow or broken upstream degrades to stale numbers rather than a 5xx.

pub mod cache;
pub mod metrics;
pub mod upcroft;
