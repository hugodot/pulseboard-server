//! Owner-facing pairing: claim an unpaired device and link it to a shop.
//!
//! Not wired into the router yet — this is the human side (the owner enters the
//! pair code at pulseboard.app/pair), not a device endpoint.
//!
//! TODO(pair): add `POST /pair` that takes a pair code + shop, flips the
//! device's state from `Unpaired` to `Paired { shop }`, and expose it behind
//! the owner's auth (not a device token).
