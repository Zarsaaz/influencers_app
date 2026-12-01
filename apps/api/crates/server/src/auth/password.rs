//! argon2id password hashing (default parameters: 19 MiB, 2 passes, 1 lane, which
//! matches the OWASP recommendation). Hashing is CPU-bound, so it runs on the
//! blocking thread pool instead of stalling the async runtime.

use std::sync::LazyLock;

use anyhow::Context as _;
use argon2::password_hash::Error as HashError;
use argon2::{Argon2, PasswordHasher as _, PasswordVerifier as _};
use domain::Password;

/// Verified against when the account doesn't exist (or has no password), so unknown
/// emails take as long as wrong passwords and can't be told apart by timing.
static DUMMY_HASH: LazyLock<Option<String>> = LazyLock::new(|| {
    Argon2::default()
        .hash_password(b"dealpakki-timing-equalizer")
        .ok()
        .map(|hash| hash.to_string())
});

/// Hashes a validated password into a PHC string (`$argon2id$v=19$...`).
pub async fn hash(password: Password) -> anyhow::Result<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.expose().as_bytes())
            .map(|hash| hash.to_string())
            .map_err(|e| anyhow::anyhow!("argon2 hashing failed: {e}"))
    })
    .await
    .context("password hashing task panicked")?
}

/// Checks `password` against `stored` (a PHC string). With no stored hash it still
/// does the same amount of work and returns `false`.
pub async fn verify(password: String, stored: Option<String>) -> anyhow::Result<bool> {
    tokio::task::spawn_blocking(move || {
        let (hash, real) = match stored {
            Some(hash) => (hash, true),
            None => match DUMMY_HASH.as_ref() {
                Some(dummy) => (dummy.clone(), false),
                None => return Ok(false),
            },
        };
        match Argon2::default().verify_password(password.as_bytes(), hash.as_str()) {
            Ok(()) => Ok(real),
            Err(HashError::PasswordInvalid) => Ok(false),
            Err(e) => Err(anyhow::anyhow!("stored password hash is unusable: {e}")),
        }
    })
    .await
    .context("password verification task panicked")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hashes_verify_and_are_salted() {
        let password = Password::parse("Chai-Paratha-2026").unwrap();
        let first = hash(password.clone()).await.unwrap();
        let second = hash(password).await.unwrap();
        assert!(
            first.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "{first}"
        );
        assert_ne!(first, second, "a fresh salt per hash");

        assert!(
            verify("Chai-Paratha-2026".into(), Some(first.clone()))
                .await
                .unwrap()
        );
        assert!(
            !verify("chai-paratha-2026".into(), Some(first))
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn missing_hash_never_verifies() {
        assert!(
            !verify("dealpakki-timing-equalizer".into(), None)
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn corrupt_hash_is_an_error() {
        assert!(
            verify("anything".into(), Some("not-a-phc-string".into()))
                .await
                .is_err()
        );
    }
}
