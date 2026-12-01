//! Instagram OAuth `state` (SPEC §8): 32 random bytes, kept in Redis for 10 minutes
//! and usable once (`GETDEL`). It carries the sanitized `next` path.
//!
//! The same value is also set as a short-lived `HttpOnly` cookie scoped to the
//! Instagram auth routes, and the callback requires both to match. That binds the
//! flow to the browser that started it, so a callback link made by someone else
//! (login CSRF) can't sign a victim into the attacker's account.

use std::time::Duration;

use axum::http::header::COOKIE;
use axum::http::{HeaderMap, HeaderValue};
use redis::aio::ConnectionManager;
use serde::{Deserialize, Serialize};

use super::token::{OpaqueToken, hash_presented};

/// How long a started sign-in may take.
pub const STATE_TTL: Duration = Duration::from_mins(10);
/// Browser-binding cookie.
pub const STATE_COOKIE: &str = "dp_ig_state";
/// The cookie is only sent to the Instagram auth routes.
const STATE_COOKIE_PATH: &str = "/api/v1/auth/instagram";
const KEY_PREFIX: &str = "oauth:ig:";

/// What a state remembers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthState {
    /// Sanitized same-site path to return to after sign-in.
    pub next: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum OAuthStateError {
    #[error("redis error: {0}")]
    Redis(#[from] redis::RedisError),
    #[error("redis did not answer within {0:?}")]
    Timeout(Duration),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

#[derive(Clone)]
pub struct OAuthStateStore {
    redis: ConnectionManager,
    timeout: Duration,
}

impl OAuthStateStore {
    pub fn new(redis: ConnectionManager) -> Self {
        Self {
            redis,
            timeout: Duration::from_secs(1),
        }
    }

    /// Stores a fresh state and returns its token (43 base64url characters).
    pub async fn create(&self, state: &OAuthState) -> Result<String, OAuthStateError> {
        let token = OpaqueToken::generate()?;
        let value = serde_json::to_string(state).map_err(anyhow::Error::from)?;
        let mut cmd = redis::cmd("SET");
        cmd.arg(redis_key(&hex::encode(token.hash)))
            .arg(value)
            .arg("EX")
            .arg(STATE_TTL.as_secs());
        let mut conn = self.redis.clone();
        tokio::time::timeout(self.timeout, cmd.query_async::<()>(&mut conn))
            .await
            .map_err(|_| OAuthStateError::Timeout(self.timeout))??;
        Ok(token.token)
    }

    /// Takes (and deletes) the state behind `token`. `None` if malformed, unknown,
    /// expired or already used.
    pub async fn take(&self, token: &str) -> Result<Option<OAuthState>, OAuthStateError> {
        let Some(hash) = hash_presented(token) else {
            return Ok(None);
        };
        let mut cmd = redis::cmd("GETDEL");
        cmd.arg(redis_key(&hex::encode(hash)));
        let mut conn = self.redis.clone();
        let raw: Option<String> = tokio::time::timeout(self.timeout, cmd.query_async(&mut conn))
            .await
            .map_err(|_| OAuthStateError::Timeout(self.timeout))??;
        Ok(raw.and_then(|raw| serde_json::from_str(&raw).ok()))
    }
}

/// Redis key for a state with SHA-256 hex `hash` (only the hash is stored).
pub fn redis_key(hash: &str) -> String {
    format!("{KEY_PREFIX}{hash}")
}

/// `Set-Cookie` value binding `token` to this browser for [`STATE_TTL`].
pub fn state_cookie(token: &str, secure: bool) -> HeaderValue {
    cookie(token, STATE_TTL.as_secs(), secure)
}

/// `Set-Cookie` value that removes the binding cookie.
pub fn clear_state_cookie(secure: bool) -> HeaderValue {
    cookie("", 0, secure)
}

fn cookie(value: &str, max_age: u64, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    // SameSite=Lax: sent on the top-level redirect back from instagram.com.
    let cookie = format!(
        "{STATE_COOKIE}={value}; HttpOnly{secure}; SameSite=Lax; Path={STATE_COOKIE_PATH}; Max-Age={max_age}"
    );
    HeaderValue::from_str(&cookie)
        .unwrap_or_else(|_| HeaderValue::from_static("dp_ig_state=; Max-Age=0"))
}

/// The binding cookie from the request, if any.
pub fn cookie_state(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == STATE_COOKIE)
        .map(|(_, value)| value.trim().trim_matches('"'))
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_attributes() {
        assert_eq!(
            state_cookie("abc", false),
            "dp_ig_state=abc; HttpOnly; SameSite=Lax; Path=/api/v1/auth/instagram; Max-Age=600"
        );
        assert_eq!(
            clear_state_cookie(true),
            "dp_ig_state=; HttpOnly; Secure; SameSite=Lax; Path=/api/v1/auth/instagram; Max-Age=0"
        );
    }

    #[test]
    fn reads_the_state_cookie() {
        let mut headers = HeaderMap::new();
        headers.append(COOKIE, HeaderValue::from_static("dp_session=x"));
        headers.append(
            COOKIE,
            HeaderValue::from_static("theme=dark; dp_ig_state=st"),
        );
        assert_eq!(cookie_state(&headers), Some("st"));
        assert_eq!(cookie_state(&HeaderMap::new()), None);
    }
}
