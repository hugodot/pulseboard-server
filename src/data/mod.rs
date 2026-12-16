//! Where the numbers come from: the Upcroft warehouse, and nothing else.
//!
//! - [`warehouse`]: the warehouse (Shopify and Gorgias tables), queried with
//!   fixed SQL through one trait.
//! - [`fixture`]: the example warehouse, the only implementation so far.
//!
//! The server never talks to Shopify or Gorgias itself, and there is no
//! source of ad spend, so nothing here reads either.

pub mod fixture;
pub mod warehouse;
