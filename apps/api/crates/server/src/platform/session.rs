//! The platform owner's session (SPEC §17), separate from user sessions:
//!
//! - cookie `dp_owner` (random 32-byte token, base64url): `HttpOnly; Secure` when
//!   deployed; `SameSite=Strict; Path=/`;
//! - Redis `owner_sess:{sha256hex(token)}` → `{created_at}`, 30-minute idle TTL
//!   refreshed on use, rejected (and deleted) after 12 hours.
//!
//! The owner session never authenticates `/api/v1/*` user routes (those read only
//! `dp_session`), and a user session never authenticates the console ([`OwnerSession`]
//! reads only `dp_owner`). Lookups fail closed (503).

use std::fmt;
use std::time::Duration;

use axum::extract::FromRequestParts;
use axum::http::HeaderValue;
use axum::http::request::Parts;
use redis::aio::ConnectionManager;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::auth::session::{SessionError, named_cookie};
use crate::auth::token::{OpaqueToken, hash_presented};
use crate::error::AppError;
use crate::state::AppState;

pub const OWNER_COOKIE: &str = "dp_owner";
/// An owner session not used for this long expires.
pub const OWNER_IDLE_TTL: Duration = Duration::from_mins(30);
/// An owner session never outlives this, however active.
pub const OWNER_ABSOLUTE_TTL: Duration = Duration::from_hours(12);

const PREFIX: &str = "owner_sess:";

/// What Redis stores per owner session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerSessionData {
    /// Unix seconds.
    pub created_at: i64,
}

impl OwnerSessionData {
    pub fn is_expired_at(self, now: i64) -> bool {
        let max_age = i64::try_from(OWNER_ABSOLUTE_TTL.as_secs()).unwrap_or(i64::MAX);
        now.saturating_sub(self.created_at) >= max_age
    }

    /// When the session ends at the latest (12 hours after sign-in).
    pub fn expires_at(self) -> OffsetDateTime {
        let max_age = i64::try_from(OWNER_ABSOLUTE_TTL.as_secs()).unwrap_or(i64::MAX);
        OffsetDateTime::from_unix_timestamp(self.created_at.saturating_add(max_age))
            .unwrap_or(OffsetDateTime::UNIX_EPOCH)
    }
}

/// Redis-backed owner sessions. Every call has a timeout.
#[derive(Clone)]
pub struct OwnerSessionStore {
    redis: ConnectionManager,
    timeout: Duration,
}

impl OwnerSessionStore {
    pub fn new(redis: ConnectionManager) -> Self {
        Self {
            redis,
            timeout: Duration::from_secs(1),
        }
    }

    async fn run<T: redis::FromRedisValue>(
        &self,
        query: impl Future<Output = redis::RedisResult<T>>,
    ) -> Result<T, SessionError> {
        Ok(tokio::time::timeout(self.timeout, query)
            .await
            .map_err(|_| SessionError::Timeout(self.timeout))??)
    }

    /// Starts a session; returns the cookie token and the stored data.
    pub async fn create(&self) -> Result<(String, OwnerSessionData), SessionError> {
        let token = OpaqueToken::generate()?;
        let data = OwnerSessionData {
            created_at: OffsetDateTime::now_utc().unix_timestamp(),
        };
        let mut cmd = redis::cmd("SET");
        cmd.arg(key(&hex::encode(token.hash)))
            .arg(serde_json::to_string(&data)?)
            .arg("EX")
            .arg(OWNER_IDLE_TTL.as_secs());
        let mut conn = self.redis.clone();
        self.run::<()>(cmd.query_async(&mut conn)).await?;
        Ok((token.token, data))
    }

    /// The live session for a cookie token (idle TTL refreshed), or `None`.
    pub async fn load(&self, token: &str) -> Result<Option<OwnerSessionData>, SessionError> {
        let Some(hash) = hash_presented(token) else {
            return Ok(None);
        };
        let key = key(&hex::encode(hash));
        let mut cmd = redis::cmd("GETEX");
        cmd.arg(&key).arg("EX").arg(OWNER_IDLE_TTL.as_secs());
        let mut conn = self.redis.clone();
        let Some(raw) = self
            .run::<Option<String>>(cmd.query_async(&mut conn))
            .await?
        else {
            return Ok(None);
        };
        let data = serde_json::from_str::<OwnerSessionData>(&raw).ok();
        match data {
            Some(data) if !data.is_expired_at(OffsetDateTime::now_utc().unix_timestamp()) => {
                Ok(Some(data))
            }
            _ => {
                let mut cmd = redis::cmd("DEL");
                cmd.arg(&key);
                self.run::<()>(cmd.query_async(&mut conn)).await?;
                Ok(None)
            }
        }
    }

    /// Ends the session a cookie token points at, if any.
    pub async fn destroy_token(&self, token: &str) -> Result<(), SessionError> {
        let Some(hash) = hash_presented(token) else {
            return Ok(());
        };
        let mut cmd = redis::cmd("DEL");
        cmd.arg(key(&hex::encode(hash)));
        let mut conn = self.redis.clone();
        self.run::<()>(cmd.query_async(&mut conn)).await
    }
}

fn key(hash_hex: &str) -> String {
    format!("{PREFIX}{hash_hex}")
}

/// `Set-Cookie` value that stores an owner session token.
pub fn owner_cookie(token: &str, secure: bool) -> HeaderValue {
    cookie_header(token, OWNER_ABSOLUTE_TTL.as_secs(), secure)
}

/// `Set-Cookie` value that removes the owner cookie.
pub fn clear_owner_cookie(secure: bool) -> HeaderValue {
    cookie_header("", 0, secure)
}

fn cookie_header(value: &str, max_age: u64, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    let cookie = format!(
        "{OWNER_COOKIE}={value}; HttpOnly{secure}; SameSite=Strict; Path=/; Max-Age={max_age}"
    );
    HeaderValue::from_str(&cookie)
        .unwrap_or_else(|_| HeaderValue::from_static("dp_owner=; Max-Age=0"))
}

/// The signed-in platform owner (a valid `dp_owner` cookie).
///
/// Rejections: 404 `not_found` (console disabled), 401 `unauthenticated` (no, unknown
/// or expired owner session; a `dp_session` user cookie never counts), 503
/// `service_unavailable` (session store down: fail closed).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct OwnerSession(pub OwnerSessionData);

impl fmt::Debug for OwnerSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("OwnerSession").field(&self.0).finish()
    }
}

impl FromRequestParts<AppState> for OwnerSession {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        if state.config.platform_admin.is_none() {
            return Err(AppError::NotFound);
        }
        let token = named_cookie(&parts.headers, OWNER_COOKIE).ok_or(AppError::Unauthenticated)?;
        let data = state
            .owner_sessions
            .load(token)
            .await?
            .ok_or(AppError::Unauthenticated)?;
        Ok(Self(data))
    }
}

/// The raw `dp_owner` cookie value, if any (sign-in rotation, sign-out). Never fails.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct OwnerCookie(pub Option<String>);

impl fmt::Debug for OwnerCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("OwnerCookie")
            .field(&self.0.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

impl<S: Send + Sync> FromRequestParts<S> for OwnerCookie {
    type Rejection = std::convert::Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(Ok(Self(
            named_cookie(&parts.headers, OWNER_COOKIE).map(str::to_owned),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_attributes() {
        assert_eq!(
            owner_cookie("tok", false),
            "dp_owner=tok; HttpOnly; SameSite=Strict; Path=/; Max-Age=43200"
        );
        assert_eq!(
            owner_cookie("tok", true),
            "dp_owner=tok; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=43200"
        );
        assert_eq!(
            clear_owner_cookie(false),
            "dp_owner=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"
        );
    }

    #[test]
    fn owner_sessions_end_after_twelve_hours() {
        let data = OwnerSessionData {
            created_at: 1_000_000,
        };
        assert!(!data.is_expired_at(1_000_000 + 12 * 3600 - 1));
        assert!(data.is_expired_at(1_000_000 + 12 * 3600));
        assert_eq!(data.expires_at().unix_timestamp(), 1_000_000 + 12 * 3600);
    }
}
