//! Example store sessions, to go with the example warehouse.
//!
//! A shop marked with an example connection (`shop example-connections`)
//! gets these instead of calling Shopify, so the Conversion screen can be
//! shown before Shopify is connected.

use crate::metrics::Conversion;

/// The stored secret that marks an example connection. It is not a token.
pub const SECRET: &str = "example";

/// The credential detail stored for an example connection.
pub fn detail() -> serde_json::Value {
    serde_json::json!({ "example": true })
}

pub fn is_example(detail: &serde_json::Value) -> bool {
    detail["example"].as_bool().unwrap_or(false)
}

/// Example sessions for today so far.
pub fn conversion() -> Conversion {
    Conversion::example()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_example_connection_is_told_apart_from_a_real_one() {
        assert!(is_example(&detail()));
        assert!(!is_example(
            &serde_json::json!({ "shop": "a.myshopify.com" })
        ));
    }
}
