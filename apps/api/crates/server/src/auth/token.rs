//! Opaque secrets (session tokens, email tokens): 32 random bytes shown to the
//! client as unpadded base64url; only their SHA-256 is ever stored.

use std::fmt;

use anyhow::Context as _;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use domain::token::{TOKEN_BYTES, is_well_formed};
use sha2::{Digest as _, Sha256};

/// SHA-256 of a token's raw bytes.
pub type TokenHash = [u8; 32];

/// A freshly generated token: give `token` to the client once, store only `hash`.
pub struct OpaqueToken {
    pub token: String,
    pub hash: TokenHash,
}

impl fmt::Debug for OpaqueToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpaqueToken").finish_non_exhaustive()
    }
}

impl OpaqueToken {
    /// Draws 32 bytes from the operating system's CSPRNG.
    pub fn generate() -> anyhow::Result<Self> {
        let mut bytes = [0_u8; TOKEN_BYTES];
        getrandom::fill(&mut bytes)
            .map_err(|e| anyhow::anyhow!("{e}"))
            .context("the OS random number generator failed")?;
        Ok(Self {
            token: URL_SAFE_NO_PAD.encode(bytes),
            hash: Sha256::digest(bytes).into(),
        })
    }
}

/// Hash of a token presented by a client, or `None` if it can't be one of ours.
pub fn hash_presented(raw: &str) -> Option<TokenHash> {
    if !is_well_formed(raw) {
        return None;
    }
    let bytes: [u8; TOKEN_BYTES] = URL_SAFE_NO_PAD.decode(raw).ok()?.try_into().ok()?;
    Some(Sha256::digest(bytes).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_are_unique_and_verifiable() {
        let a = OpaqueToken::generate().unwrap();
        let b = OpaqueToken::generate().unwrap();
        assert_eq!(a.token.len(), 43);
        assert_ne!(a.token, b.token);
        assert_eq!(hash_presented(&a.token), Some(a.hash));
        assert_ne!(a.hash, b.hash);
        assert!(!format!("{a:?}").contains(&a.token));
    }

    #[test]
    fn rejects_malformed_tokens() {
        assert_eq!(hash_presented(""), None);
        assert_eq!(hash_presented("not a token"), None);
        // 43 characters, but the last one has non-zero trailing bits.
        assert_eq!(hash_presented(&format!("{}B", "A".repeat(42))), None);
        assert!(hash_presented(&format!("{}A", "A".repeat(42))).is_some());
    }
}
