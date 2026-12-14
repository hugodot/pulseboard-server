//! Where the numbers come from. Each kind of source sits behind a trait, and
//! each upstream wire format is confined to one module.
//!
//! - [`warehouse`]: the Upcroft warehouse (Shopify and Gorgias tables),
//!   queried with fixed SQL. Only the example implementation exists.
//! - [`shopify`]: store sessions, from ShopifyQL.
//!
//! There is no source of ad spend, so nothing here reads any.

pub mod example;
pub mod fixture;
pub mod shopify;
pub mod warehouse;
