//! Token generation and hashing.
//!
//! The server stores only a hash of each device token and compares hashes on
//! every request (PROTOCOL.md §0). A leaked database therefore leaks no usable
//! tokens.

use rand::RngCore;
use sha2::{Digest, Sha256};

/// Generate a fresh device token: 32 random bytes, hex-encoded (64 chars,
/// comfortably under the protocol's 128-char limit).
pub fn generate() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    to_hex(&bytes)
}

/// Hash a token for storage/lookup. Hex-encoded SHA-256.
pub fn hash(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    to_hex(&digest)
}

/// A short, human-friendly pairing code shown on the unpaired screen,
/// e.g. `K7Q-2MX`. Not a secret.
pub fn pair_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // no I/O/0/1
    let mut rng = rand::thread_rng();
    let pick = |rng: &mut dyn RngCore, n: usize| {
        (0..n)
            .map(|_| ALPHABET[(rng.next_u32() as usize) % ALPHABET.len()] as char)
            .collect::<String>()
    };
    format!("{}-{}", pick(&mut rng, 3), pick(&mut rng, 3))
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_stable_and_hex() {
        let h = hash("hello");
        assert_eq!(
            h,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert_eq!(h.len(), 64);
    }

    #[test]
    fn tokens_are_unique_and_sized() {
        let a = generate();
        let b = generate();
        assert_ne!(a, b);
        assert_eq!(a.len(), 64);
        assert!(a.len() < 128);
    }

    #[test]
    fn pair_code_shape() {
        let c = pair_code();
        assert_eq!(c.len(), 7);
        assert_eq!(&c[3..4], "-");
    }
}
