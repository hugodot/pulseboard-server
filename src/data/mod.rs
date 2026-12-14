//! Where the numbers come from. Each kind of source sits behind a trait, and
//! each upstream wire format is confined to one module.
//!
//! - [`warehouse`]: the Upcroft warehouse (Shopify and Gorgias tables),
//!   queried with fixed SQL. Only the example implementation exists.
//! - `ads`, `meta`, `google_ads`: daily ad spend.
//! - `shopify`: store sessions, from ShopifyQL.

pub mod fixture;
pub mod warehouse;
