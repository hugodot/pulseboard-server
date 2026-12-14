//! The numbers each screen shows, as one typed struct per screen.
//!
//! A struct here is everything a renderer needs: it does no queries and
//! reads no clock. The structs are computed from warehouse rows and saved as
//! snapshots, so a device request only ever renders.

pub mod format;
pub mod sales_today;

pub use sales_today::SalesToday;
