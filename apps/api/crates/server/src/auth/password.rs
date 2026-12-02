//! argon2id password hashing (default parameters: 19 MiB, 2 passes, 1 lane, which
//! matches the OWASP recommendation). Hashing is CPU-bound, so it runs on the
//! blocking thread pool instead of stalling the async runtime.
//!
//! Request handlers go through [`PasswordHasher`] (one per `AppState`): every hash and
//! verify needs one of a few permits (`ARGON2_MAX_CONCURRENCY`, default 3), so memory
//! for argon2 is bounded (permits x 19 MiB) however many requests arrive. A request
//! that can't get a permit within [`ACQUIRE_TIMEOUT`] gets 503 `service_unavailable`
//! with `Retry-After: 1`. The permit moves into the blocking task, so it stays taken
//! until the hash really finishes, even if the request was cancelled meanwhile.
//!
//! The free functions [`hash`] and [`verify`] are unbounded; only the CLI commands
//! (`create-admin`, `seed-demo`) use them, one at a time.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::Context as _;
use argon2::password_hash::Error as HashError;
use argon2::{Argon2, PasswordHasher as _, PasswordVerifier as _};
use domain::Password;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::error::AppError;

/// Default `ARGON2_MAX_CONCURRENCY`: sized for a 512-768 MiB API container.
pub const DEFAULT_MAX_CONCURRENCY: usize = 3;
/// How long a request waits for a permit before it gets 503.
pub const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(2);

/// Verified against when the account doesn't exist (or has no password), so unknown
/// emails take as long as wrong passwords and can't be told apart by timing.
static DUMMY_HASH: LazyLock<Option<String>> = LazyLock::new(|| {
    Argon2::default()
        .hash_password(b"dealpakki-timing-equalizer")
        .ok()
        .map(|hash| hash.to_string())
});

/// Bounded argon2 work for request handlers (see the module docs).
#[derive(Clone)]
pub struct PasswordHasher {
    permits: Arc<Semaphore>,
    acquire_timeout: Duration,
    /// Hashes and verifies started (tests check that cheap rejections do none).
    operations: Arc<AtomicU64>,
}

impl std::fmt::Debug for PasswordHasher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PasswordHasher")
            .field("available", &self.permits.available_permits())
            .field("acquire_timeout", &self.acquire_timeout)
            .finish_non_exhaustive()
    }
}

impl PasswordHasher {
    /// At most `max_concurrency` (at least 1) hashes at a time; a request waits up to
    /// `acquire_timeout` for its turn.
    pub fn new(max_concurrency: usize, acquire_timeout: Duration) -> Self {
        Self {
            permits: Arc::new(Semaphore::new(max_concurrency.max(1))),
            acquire_timeout,
            operations: Arc::new(AtomicU64::new(0)),
        }
    }

    async fn permit(&self) -> Result<OwnedSemaphorePermit, AppError> {
        let acquire = self.permits.clone().acquire_owned();
        // The semaphore is never closed, so `Ok(Err(_))` can't happen; it counts as busy.
        if let Ok(Ok(permit)) = tokio::time::timeout(self.acquire_timeout, acquire).await {
            self.operations.fetch_add(1, Ordering::Relaxed);
            Ok(permit)
        } else {
            tracing::warn!("password hashing is saturated; answering 503");
            Err(AppError::Busy("password hashing"))
        }
    }

    /// Hashes a validated password into a PHC string (`$argon2id$v=19$...`).
    pub async fn hash(&self, password: Password) -> Result<String, AppError> {
        let permit = self.permit().await?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            hash_now(&password)
        })
        .await
        .context("password hashing task panicked")?
        .map_err(AppError::Internal)
    }

    /// Checks `password` against `stored` (a PHC string). With no stored hash it still
    /// does the same amount of work and returns `false`.
    pub async fn verify(&self, password: String, stored: Option<String>) -> Result<bool, AppError> {
        let permit = self.permit().await?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            verify_now(&password, stored)
        })
        .await
        .context("password verification task panicked")?
        .map_err(AppError::Internal)
    }

    /// How many hashes and verifies have started.
    pub fn operations(&self) -> u64 {
        self.operations.load(Ordering::Relaxed)
    }

    /// Takes a permit without hashing, if one is free right now. Tests use it to make
    /// the hasher look saturated.
    pub fn try_reserve(&self) -> Option<OwnedSemaphorePermit> {
        self.permits.clone().try_acquire_owned().ok()
    }
}

fn hash_now(password: &Password) -> anyhow::Result<String> {
    Argon2::default()
        .hash_password(password.expose().as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| anyhow::anyhow!("argon2 hashing failed: {e}"))
}

fn verify_now(password: &str, stored: Option<String>) -> anyhow::Result<bool> {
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
}

/// Hashes a validated password into a PHC string, without a concurrency limit (CLI
/// commands only; handlers use [`PasswordHasher::hash`]).
pub async fn hash(password: Password) -> anyhow::Result<String> {
    tokio::task::spawn_blocking(move || hash_now(&password))
        .await
        .context("password hashing task panicked")?
}

/// Checks `password` against `stored`, without a concurrency limit (CLI commands and
/// tests only; handlers use [`PasswordHasher::verify`]).
pub async fn verify(password: String, stored: Option<String>) -> anyhow::Result<bool> {
    tokio::task::spawn_blocking(move || verify_now(&password, stored))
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

    #[tokio::test]
    async fn the_hasher_bounds_concurrent_work() {
        let hasher = PasswordHasher::new(1, Duration::from_millis(50));
        let held = hasher.try_reserve().expect("a free permit");
        assert!(hasher.try_reserve().is_none(), "only one permit");

        let started = std::time::Instant::now();
        let busy = hasher
            .verify("Chai-Paratha-2026".into(), None)
            .await
            .unwrap_err();
        assert!(matches!(busy, AppError::Busy(_)), "{busy:?}");
        assert!(started.elapsed() < Duration::from_secs(1));
        let password = Password::parse("Chai-Paratha-2026").unwrap();
        assert!(matches!(
            hasher.hash(password.clone()).await,
            Err(AppError::Busy(_))
        ));
        assert_eq!(hasher.operations(), 0, "refused calls do no work");

        drop(held);
        let phc = hasher.hash(password).await.unwrap();
        assert!(
            hasher
                .verify("Chai-Paratha-2026".into(), Some(phc))
                .await
                .unwrap()
        );
        assert_eq!(hasher.operations(), 2);
        assert!(hasher.try_reserve().is_some(), "permits are given back");
    }

    #[tokio::test]
    async fn concurrent_calls_beyond_the_permits_are_refused_quickly() {
        let hasher = PasswordHasher::new(2, Duration::from_millis(100));
        let _a = hasher.try_reserve().unwrap();
        let _b = hasher.try_reserve().unwrap();
        let started = std::time::Instant::now();
        let mut calls = tokio::task::JoinSet::new();
        for _ in 0..8 {
            let hasher = hasher.clone();
            calls.spawn(async move { hasher.verify("x".repeat(12), None).await });
        }
        while let Some(result) = calls.join_next().await {
            assert!(matches!(result.unwrap(), Err(AppError::Busy(_))));
        }
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
