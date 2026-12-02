//! Server-side sessions in Redis (SPEC §2).
//!
//! - The `dp_session` cookie holds a random 32-byte token (base64url).
//! - `sess:{sha256hex(token)}` → `{user_id, role, created_at}` with a 7-day idle TTL,
//!   refreshed on every use; sessions older than 30 days are rejected and deleted.
//! - `user_sess:{user_id}` is a set of that user's session hashes, so a password
//!   reset, password change or suspension can revoke all of them.
//!
//! Every Redis call has a timeout. Callers treat errors as 503 (fail closed).

use std::fmt;
use std::sync::LazyLock;
use std::time::Duration;

use axum::http::header::COOKIE;
use axum::http::{HeaderMap, HeaderValue};
use domain::Role;
use redis::aio::ConnectionManager;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::token::{OpaqueToken, hash_presented};
use crate::error::AppError;

pub const SESSION_COOKIE: &str = "dp_session";
/// A session not used for this long expires.
pub const IDLE_TTL: Duration = Duration::from_hours(7 * 24);
/// A session never outlives this, however active.
pub const ABSOLUTE_TTL: Duration = Duration::from_hours(30 * 24);

const SESSION_PREFIX: &str = "sess:";
const USER_SESSIONS_PREFIX: &str = "user_sess:";

/// Deletes every session in a user's set, then the set itself, atomically.
static REVOKE_ALL: LazyLock<redis::Script> = LazyLock::new(|| {
    redis::Script::new(
        r"
local hashes = redis.call('SMEMBERS', KEYS[1])
for _, hash in ipairs(hashes) do
  redis.call('DEL', ARGV[1] .. hash)
end
redis.call('DEL', KEYS[1])
return #hashes
",
    )
});

/// What Redis stores per session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionData {
    pub user_id: Uuid,
    pub role: Role,
    /// Unix seconds.
    pub created_at: i64,
}

impl SessionData {
    /// Whether the session is past its absolute lifetime at `now` (unix seconds).
    pub fn is_expired_at(&self, now: i64) -> bool {
        let max_age = i64::try_from(ABSOLUTE_TTL.as_secs()).unwrap_or(i64::MAX);
        now.saturating_sub(self.created_at) >= max_age
    }
}

/// A live session found from a cookie.
#[derive(Clone, PartialEq, Eq)]
pub struct LoadedSession {
    pub data: SessionData,
    /// Hex SHA-256 of the token (the Redis key suffix); not secret on its own.
    pub key: String,
}

impl fmt::Debug for LoadedSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedSession")
            .field("data", &self.data)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("redis error: {0}")]
    Redis(#[from] redis::RedisError),
    #[error("redis did not answer within {0:?}")]
    Timeout(Duration),
    #[error("could not encode session: {0}")]
    Encode(#[from] serde_json::Error),
    #[error(transparent)]
    Token(#[from] anyhow::Error),
}

impl From<SessionError> for AppError {
    fn from(error: SessionError) -> Self {
        match error {
            SessionError::Redis(_) | SessionError::Timeout(_) => {
                tracing::error!(%error, "session store unavailable; failing closed");
                Self::Unavailable("session store")
            }
            SessionError::Encode(e) => Self::Internal(e.into()),
            SessionError::Token(e) => Self::Internal(e),
        }
    }
}

#[derive(Clone)]
pub struct SessionStore {
    redis: ConnectionManager,
    timeout: Duration,
}

impl SessionStore {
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

    /// Starts a session and returns the token for the cookie.
    pub async fn create(&self, user_id: Uuid, role: Role) -> Result<String, SessionError> {
        let token = OpaqueToken::generate()?;
        let key = hex::encode(token.hash);
        let data = serde_json::to_string(&SessionData {
            user_id,
            role,
            created_at: OffsetDateTime::now_utc().unix_timestamp(),
        })?;
        let mut pipe = redis::pipe();
        pipe.atomic()
            .cmd("SET")
            .arg(session_key(&key))
            .arg(data)
            .arg("EX")
            .arg(IDLE_TTL.as_secs())
            .ignore()
            .cmd("SADD")
            .arg(user_sessions_key(user_id))
            .arg(&key)
            .ignore()
            // The set can't outlive the newest session it lists.
            .cmd("EXPIRE")
            .arg(user_sessions_key(user_id))
            .arg(ABSOLUTE_TTL.as_secs())
            .ignore();
        let mut conn = self.redis.clone();
        self.run::<()>(pipe.query_async(&mut conn)).await?;
        Ok(token.token)
    }

    /// Looks up the session for a cookie token and refreshes its idle TTL. `None` for
    /// malformed, unknown, idle-expired or too-old sessions.
    pub async fn load(&self, token: &str) -> Result<Option<LoadedSession>, SessionError> {
        let Some(hash) = hash_presented(token) else {
            return Ok(None);
        };
        let key = hex::encode(hash);
        let mut conn = self.redis.clone();
        let mut cmd = redis::cmd("GETEX");
        cmd.arg(session_key(&key)).arg("EX").arg(IDLE_TTL.as_secs());
        let Some(raw) = self
            .run::<Option<String>>(cmd.query_async(&mut conn))
            .await?
        else {
            return Ok(None);
        };
        let Ok(data) = serde_json::from_str::<SessionData>(&raw) else {
            tracing::warn!("discarding unreadable session");
            self.destroy(&key, None).await?;
            return Ok(None);
        };
        if data.is_expired_at(OffsetDateTime::now_utc().unix_timestamp()) {
            self.destroy(&key, Some(data.user_id)).await?;
            return Ok(None);
        }
        Ok(Some(LoadedSession { data, key }))
    }

    /// Ends one session (by its key from [`LoadedSession::key`]).
    pub async fn destroy(&self, key: &str, user_id: Option<Uuid>) -> Result<(), SessionError> {
        let mut pipe = redis::pipe();
        pipe.atomic().cmd("DEL").arg(session_key(key)).ignore();
        if let Some(user_id) = user_id {
            pipe.cmd("SREM")
                .arg(user_sessions_key(user_id))
                .arg(key)
                .ignore();
        }
        let mut conn = self.redis.clone();
        self.run::<()>(pipe.query_async(&mut conn)).await
    }

    /// Ends the session a cookie token points at, if any (sign-out, rotation on sign-in).
    pub async fn destroy_token(&self, token: &str) -> Result<(), SessionError> {
        let Some(hash) = hash_presented(token) else {
            return Ok(());
        };
        let key = hex::encode(hash);
        let mut conn = self.redis.clone();
        let mut cmd = redis::cmd("GETDEL");
        cmd.arg(session_key(&key));
        let raw = self
            .run::<Option<String>>(cmd.query_async(&mut conn))
            .await?;
        let user_id = raw
            .and_then(|raw| serde_json::from_str::<SessionData>(&raw).ok())
            .map(|data| data.user_id);
        if let Some(user_id) = user_id {
            let mut cmd = redis::cmd("SREM");
            cmd.arg(user_sessions_key(user_id)).arg(&key);
            self.run::<()>(cmd.query_async(&mut conn)).await?;
        }
        Ok(())
    }

    /// Checks that the session store answers (the `create-admin` CLI asks before it
    /// changes a password, so the revocation that follows can't silently fail).
    pub async fn ping(&self) -> Result<(), SessionError> {
        let mut conn = self.redis.clone();
        let cmd = redis::cmd("PING");
        self.run::<String>(cmd.query_async(&mut conn))
            .await
            .map(drop)
    }

    /// Ends every session of `user_id`. Returns how many were listed.
    pub async fn revoke_all(&self, user_id: Uuid) -> Result<u64, SessionError> {
        let mut conn = self.redis.clone();
        let mut invocation = REVOKE_ALL.key(user_sessions_key(user_id));
        invocation.arg(SESSION_PREFIX);
        let revoked = self.run::<u64>(invocation.invoke_async(&mut conn)).await?;
        tracing::info!(user_id = %user_id, revoked, "revoked all sessions");
        Ok(revoked)
    }
}

fn session_key(key: &str) -> String {
    format!("{SESSION_PREFIX}{key}")
}

fn user_sessions_key(user_id: Uuid) -> String {
    format!("{USER_SESSIONS_PREFIX}{user_id}")
}

/// The `dp_session` value from the request's `Cookie` header(s), if present.
pub fn cookie_token(headers: &HeaderMap) -> Option<&str> {
    named_cookie(headers, SESSION_COOKIE)
}

/// The value of cookie `cookie` from the request's `Cookie` header(s), if present and
/// not empty.
pub fn named_cookie<'h>(headers: &'h HeaderMap, cookie: &str) -> Option<&'h str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == cookie)
        .map(|(_, value)| value.trim().trim_matches('"'))
        .filter(|value| !value.is_empty())
}

/// `Set-Cookie` value that stores a session token.
pub fn session_cookie(token: &str, secure: bool) -> HeaderValue {
    cookie_header(token, ABSOLUTE_TTL.as_secs(), secure)
}

/// `Set-Cookie` value that removes the session cookie.
pub fn clear_session_cookie(secure: bool) -> HeaderValue {
    cookie_header("", 0, secure)
}

fn cookie_header(value: &str, max_age: u64, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    let cookie = format!(
        "{SESSION_COOKIE}={value}; HttpOnly{secure}; SameSite=Lax; Path=/; Max-Age={max_age}"
    );
    // Tokens are base64url, so the value is always a valid header.
    HeaderValue::from_str(&cookie)
        .unwrap_or_else(|_| HeaderValue::from_static("dp_session=; Max-Age=0"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_session_cookie_among_others() {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("theme=dark; dp_session=abc_-123; lang=ur"),
        );
        assert_eq!(cookie_token(&headers), Some("abc_-123"));

        let mut headers = HeaderMap::new();
        headers.append(COOKIE, HeaderValue::from_static("theme=dark"));
        headers.append(COOKIE, HeaderValue::from_static("dp_session=xyz"));
        assert_eq!(cookie_token(&headers), Some("xyz"));

        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("not_dp_session=1; dp_session="),
        );
        assert_eq!(cookie_token(&headers), None);
        assert_eq!(cookie_token(&HeaderMap::new()), None);
    }

    #[test]
    fn cookie_attributes() {
        let cookie = session_cookie("tok", false);
        assert_eq!(
            cookie,
            "dp_session=tok; HttpOnly; SameSite=Lax; Path=/; Max-Age=2592000"
        );
        let cookie = session_cookie("tok", true);
        assert_eq!(
            cookie,
            "dp_session=tok; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=2592000"
        );
        assert_eq!(
            clear_session_cookie(true),
            "dp_session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0"
        );
    }

    #[test]
    fn sessions_expire_after_thirty_days() {
        let data = SessionData {
            user_id: Uuid::now_v7(),
            role: Role::Brand,
            created_at: 1_000_000,
        };
        let thirty_days = 30 * 24 * 60 * 60;
        assert!(!data.is_expired_at(1_000_000));
        assert!(!data.is_expired_at(1_000_000 + thirty_days - 1));
        assert!(data.is_expired_at(1_000_000 + thirty_days));
    }

    #[test]
    fn session_data_is_compact_json() {
        let data = SessionData {
            user_id: Uuid::nil(),
            role: Role::Admin,
            created_at: 42,
        };
        assert_eq!(
            serde_json::to_value(&data).unwrap(),
            serde_json::json!({"user_id": Uuid::nil(), "role": "admin", "created_at": 42})
        );
    }
}
