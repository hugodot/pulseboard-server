//! Encryption at rest for store credentials: AES-256-GCM under one master
//! key from the environment (`PULSEBOARD_MASTER_KEY`, 64 hex characters).
//!
//! Device tokens are not handled here. They are stored as SHA-256 hashes and
//! never need to be read back.

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Key, Nonce};

use crate::error::{Error, Result};

#[derive(Clone)]
pub struct MasterKey([u8; 32]);

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(..)")
    }
}

impl MasterKey {
    /// Parse 64 hex characters, as `openssl rand -hex 32` prints them.
    pub fn from_hex(hex: &str) -> Result<Self> {
        let hex = hex.trim();
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Crypto(
                "the master key must be 64 hex characters".into(),
            ));
        }
        let mut key = [0u8; 32];
        for (i, byte) in key.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).expect("checked above");
        }
        Ok(Self(key))
    }

    /// Returns `(nonce, ciphertext)`. A fresh random nonce every time.
    pub fn encrypt(&self, plaintext: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.0));
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = cipher
            .encrypt(&nonce, plaintext)
            .map_err(|_| Error::Crypto("could not encrypt".into()))?;
        Ok((nonce.to_vec(), ciphertext))
    }

    pub fn decrypt(&self, nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>> {
        if nonce.len() != 12 {
            return Err(Error::Crypto("stored credential has a bad nonce".into()));
        }
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.0));
        cipher
            .decrypt(Nonce::from_slice(nonce), ciphertext)
            .map_err(|_| {
                Error::Crypto("could not decrypt: wrong master key or damaged data".into())
            })
    }
}

/// HMAC-SHA256, for checking that an OAuth callback really came from Shopify.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner = Sha256::new()
        .chain_update(block.map(|b| b ^ 0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(block.map(|b| b ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

/// Compare two strings without stopping at the first difference, so the
/// time taken says nothing about where they differ.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    #[test]
    fn round_trips() {
        let key = MasterKey::from_hex(KEY).unwrap();
        let (nonce, ciphertext) = key.encrypt(b"shpat_example").unwrap();
        assert_ne!(ciphertext, b"shpat_example");
        assert_eq!(key.decrypt(&nonce, &ciphertext).unwrap(), b"shpat_example");
    }

    #[test]
    fn nonces_are_fresh() {
        let key = MasterKey::from_hex(KEY).unwrap();
        assert_ne!(
            key.encrypt(b"same").unwrap().0,
            key.encrypt(b"same").unwrap().0
        );
    }

    #[test]
    fn a_wrong_key_or_changed_data_is_refused() {
        let key = MasterKey::from_hex(KEY).unwrap();
        let other = MasterKey::from_hex(&KEY.replace("00", "ff")).unwrap();
        let (nonce, mut ciphertext) = key.encrypt(b"secret").unwrap();
        assert!(other.decrypt(&nonce, &ciphertext).is_err());
        ciphertext[0] ^= 1;
        assert!(key.decrypt(&nonce, &ciphertext).is_err());
    }

    #[test]
    fn hmac_matches_the_rfc_4231_test_vector() {
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            to_hex(&mac),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // A key longer than one block is hashed first.
        let mac = hmac_sha256(
            &[0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First",
        );
        assert_eq!(
            to_hex(&mac),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "abcd"));
    }

    #[test]
    fn bad_keys_are_refused_and_never_printed() {
        assert!(MasterKey::from_hex("abc").is_err());
        assert!(MasterKey::from_hex(&"zz".repeat(32)).is_err());
        let key = MasterKey::from_hex(KEY).unwrap();
        assert_eq!(format!("{key:?}"), "MasterKey(..)");
    }
}
