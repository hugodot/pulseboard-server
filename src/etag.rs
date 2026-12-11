//! ETag handling for the screen endpoint.
//!
//! The device sends `If-None-Match` with the ETag of whatever is on the panel.
//! If the screen we'd send hashes to the same value, we answer `304` and the
//! panel is left alone (no flash). The ETag is a hash of the image bytes, under
//! 64 chars, wrapped in quotes per HTTP.

use sha2::{Digest, Sha256};

/// Quoted ETag for a screen, e.g. `"d054b2e7"` (first 8 hex of SHA-256).
pub fn of(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(8);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for &b in &digest[..4] {
        hex.push(HEX[(b >> 4) as usize] as char);
        hex.push(HEX[(b & 0x0f) as usize] as char);
    }
    format!("\"{hex}\"")
}

/// Does the client's `If-None-Match` header match this ETag? Tolerates a weak
/// (`W/`) prefix and surrounding quotes.
pub fn matches(if_none_match: Option<&str>, etag: &str) -> bool {
    match if_none_match {
        Some(h) => normalize(h) == normalize(etag),
        None => false,
    }
}

fn normalize(s: &str) -> &str {
    s.trim().trim_start_matches("W/").trim_matches('"')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etag_is_stable_and_quoted() {
        let a = of(b"hello");
        let b = of(b"hello");
        assert_eq!(a, b);
        assert!(a.starts_with('"') && a.ends_with('"'));
        assert_ne!(of(b"hello"), of(b"world"));
    }

    #[test]
    fn matching_ignores_quotes_and_weak_prefix() {
        let etag = of(b"screen");
        let inner = etag.trim_matches('"').to_string();
        assert!(matches(Some(&etag), &etag));
        assert!(matches(Some(&inner), &etag));
        assert!(matches(Some(&format!("W/{etag}")), &etag));
        assert!(!matches(Some("\"deadbeef\""), &etag));
        assert!(!matches(None, &etag));
    }
}
