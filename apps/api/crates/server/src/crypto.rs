//! Encryption at rest for third-party access tokens (SPEC §8): AES-256-GCM with
//! `TOKEN_ENCRYPTION_KEY`, a fresh random 96-bit nonce per value, stored as
//! `nonce || ciphertext` (the ciphertext ends with the 16-byte tag).
//!
//! Callers pass associated data (for example the owning user id), so a ciphertext
//! copied onto another row fails to decrypt.

use std::fmt;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use secrecy::{ExposeSecret, SecretString};

use crate::config::TOKEN_KEY_LEN;

/// Nonce length in bytes (96 bits).
pub const NONCE_LEN: usize = 12;
/// GCM tag length in bytes.
pub const TAG_LEN: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("the OS random number generator failed")]
    Random,
    #[error("encryption failed")]
    Encrypt,
    /// Wrong key, wrong associated data, truncated or tampered ciphertext.
    #[error("ciphertext could not be decrypted")]
    Decrypt,
}

#[derive(Clone)]
pub struct TokenCipher {
    cipher: Aes256Gcm,
}

impl fmt::Debug for TokenCipher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenCipher").finish_non_exhaustive()
    }
}

impl TokenCipher {
    pub fn new(key: &[u8; TOKEN_KEY_LEN]) -> Self {
        Self {
            cipher: Aes256Gcm::new(key.into()),
        }
    }

    /// Encrypts `secret` bound to `aad`; returns `nonce || ciphertext`.
    pub fn encrypt(&self, secret: &SecretString, aad: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let mut nonce = [0_u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| CryptoError::Random)?;
        let ciphertext = self
            .cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: secret.expose_secret().as_bytes(),
                    aad,
                },
            )
            .map_err(|_| CryptoError::Encrypt)?;
        let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Reverses [`Self::encrypt`] (same `aad`).
    pub fn decrypt(&self, stored: &[u8], aad: &[u8]) -> Result<SecretString, CryptoError> {
        if stored.len() < NONCE_LEN + TAG_LEN {
            return Err(CryptoError::Decrypt);
        }
        let (nonce, ciphertext) = stored.split_at(NONCE_LEN);
        let plaintext = self
            .cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad,
                },
            )
            .map_err(|_| CryptoError::Decrypt)?;
        String::from_utf8(plaintext)
            .map(SecretString::from)
            .map_err(|_| CryptoError::Decrypt)
    }
}

/// A purpose-specific 32-byte key derived from the master key: HMAC-SHA256 with the
/// master key over `label`. Different labels give independent keys, so a key handed to
/// one feature (e.g. the mock checkout signatures) reveals nothing about the others.
pub fn derive_key(master: &[u8; TOKEN_KEY_LEN], label: &str) -> [u8; 32] {
    use hmac::{Hmac, Mac as _};
    let mut mac = <Hmac<sha2::Sha256> as hmac::KeyInit>::new_from_slice(master)
        .unwrap_or_else(|_| unreachable!("HMAC accepts any key length"));
    mac.update(label.as_bytes());
    mac.finalize().into_bytes().into()
}

/// Label of the key that signs mock checkout forms.
pub const MOCK_PAYMENTS_KEY_LABEL: &str = "dealpakki/mock-payments/v1";

/// Associated data for a user's Instagram access token.
pub fn instagram_token_aad(user_id: uuid::Uuid) -> Vec<u8> {
    let mut aad = b"instagram_token:".to_vec();
    aad.extend_from_slice(user_id.as_bytes());
    aad
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn cipher() -> TokenCipher {
        TokenCipher::new(&[7_u8; TOKEN_KEY_LEN])
    }

    fn secret(s: &str) -> SecretString {
        SecretString::from(s)
    }

    #[test]
    fn round_trips() {
        let stored = cipher().encrypt(&secret("IGQVJ-token"), b"aad").unwrap();
        assert_eq!(stored.len(), NONCE_LEN + "IGQVJ-token".len() + TAG_LEN);
        assert!(!stored.windows(5).any(|w| w == b"IGQVJ"), "not plaintext");
        let back = cipher().decrypt(&stored, b"aad").unwrap();
        assert_eq!(back.expose_secret(), "IGQVJ-token");
        // Empty secrets work too.
        let stored = cipher().encrypt(&secret(""), b"").unwrap();
        assert_eq!(cipher().decrypt(&stored, b"").unwrap().expose_secret(), "");
    }

    #[test]
    fn tampering_fails() {
        let stored = cipher().encrypt(&secret("token"), b"aad").unwrap();
        for i in 0..stored.len() {
            let mut bad = stored.clone();
            bad[i] ^= 0x01;
            assert!(cipher().decrypt(&bad, b"aad").is_err(), "byte {i}");
        }
        assert!(
            cipher()
                .decrypt(&stored[..stored.len() - 1], b"aad")
                .is_err()
        );
        assert!(cipher().decrypt(&stored[..NONCE_LEN], b"aad").is_err());
        assert!(cipher().decrypt(&[], b"aad").is_err());
    }

    #[test]
    fn wrong_key_or_associated_data_fails() {
        let stored = cipher().encrypt(&secret("token"), b"user-a").unwrap();
        assert!(cipher().decrypt(&stored, b"user-b").is_err());
        let other = TokenCipher::new(&[8_u8; TOKEN_KEY_LEN]);
        assert!(other.decrypt(&stored, b"user-a").is_err());
    }

    #[test]
    fn nonces_are_unique() {
        let c = cipher();
        let nonces: HashSet<Vec<u8>> = (0..200)
            .map(|_| c.encrypt(&secret("same"), b"aad").unwrap()[..NONCE_LEN].to_vec())
            .collect();
        assert_eq!(nonces.len(), 200);
    }

    #[test]
    fn derived_keys_are_per_label_and_per_master() {
        let master = [7_u8; TOKEN_KEY_LEN];
        let a = derive_key(&master, MOCK_PAYMENTS_KEY_LABEL);
        assert_eq!(a, derive_key(&master, MOCK_PAYMENTS_KEY_LABEL));
        assert_ne!(a, derive_key(&master, "something-else"));
        assert_ne!(
            a,
            derive_key(&[8_u8; TOKEN_KEY_LEN], MOCK_PAYMENTS_KEY_LABEL)
        );
        assert_ne!(a, master);
    }

    #[test]
    fn aad_is_per_user() {
        let a = instagram_token_aad(uuid::Uuid::now_v7());
        let b = instagram_token_aad(uuid::Uuid::now_v7());
        assert_ne!(a, b);
        assert!(a.starts_with(b"instagram_token:"));
        assert!(!format!("{:?}", cipher()).contains('7'));
    }
}
