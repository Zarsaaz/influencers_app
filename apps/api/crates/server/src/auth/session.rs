//! Server-side sessions in Redis (SPEC §2).
//!
//! - The `dp_session` cookie holds a random 32-byte token (base64url).
//! - `sess:{sha256hex(token)}` → `{user_id, role, created_at, created_at_ms}` with an
//!   idle TTL refreshed on every use; sessions past their absolute lifetime are
//!   rejected and deleted. Brands and creators: 7 days idle, 30 days absolute. Admins:
//!   2 hours idle, 12 hours absolute (the role is in the session, so one atomic script
//!   refreshes the right TTL).
//! - `user_sess:{user_id}` is a set of that user's session hashes, so a password
//!   reset, password change, unsuspension or account deletion can revoke all of them.
//!   The same events also set `users.sessions_valid_after` ([`revocation_instant`]),
//!   and the session extractor refuses older sessions, so revocation holds even if
//!   Redis loses the set.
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
/// A brand or creator session not used for this long expires.
pub const IDLE_TTL: Duration = Duration::from_hours(7 * 24);
/// A brand or creator session never outlives this, however active.
pub const ABSOLUTE_TTL: Duration = Duration::from_hours(30 * 24);
/// An admin session not used for this long expires.
pub const ADMIN_IDLE_TTL: Duration = Duration::from_hours(2);
/// An admin session never outlives this, however active.
pub const ADMIN_ABSOLUTE_TTL: Duration = Duration::from_hours(12);

/// Idle lifetime of a session for `role`.
pub const fn idle_ttl(role: Role) -> Duration {
    match role {
        Role::Admin => ADMIN_IDLE_TTL,
        _ => IDLE_TTL,
    }
}

/// Absolute lifetime of a session for `role`.
pub const fn absolute_ttl(role: Role) -> Duration {
    match role {
        Role::Admin => ADMIN_ABSOLUTE_TTL,
        _ => ABSOLUTE_TTL,
    }
}

/// Now, truncated to whole milliseconds: what `users.sessions_valid_after` is set to
/// when every session of a user is revoked. Sessions created at or after it (same
/// millisecond included) stay valid, so a session issued right after a password change
/// works.
pub fn revocation_instant() -> OffsetDateTime {
    let millis = OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000;
    OffsetDateTime::from_unix_timestamp_nanos(millis * 1_000_000)
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
}

/// Unix milliseconds of `at` (floor).
pub fn unix_millis(at: OffsetDateTime) -> i64 {
    i64::try_from(at.unix_timestamp_nanos().div_euclid(1_000_000)).unwrap_or(i64::MAX)
}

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

/// Refreshes a session's idle TTL (admins get theirs) and returns it, in one round
/// trip. `nil` when the session does not exist.
static LOAD: LazyLock<redis::Script> = LazyLock::new(|| {
    redis::Script::new(
        r"
local raw = redis.call('GET', KEYS[1])
if not raw then
  return false
end
local ttl = ARGV[1]
local ok, data = pcall(cjson.decode, raw)
if ok and type(data) == 'table' and data['role'] == ARGV[3] then
  ttl = ARGV[2]
end
redis.call('EXPIRE', KEYS[1], ttl)
return raw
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
    /// Unix milliseconds (sessions created before C9 only have `created_at`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at_ms: Option<i64>,
}

impl SessionData {
    /// Whether the session is past its absolute lifetime at `now` (unix seconds).
    pub fn is_expired_at(&self, now: i64) -> bool {
        let max_age = i64::try_from(absolute_ttl(self.role).as_secs()).unwrap_or(i64::MAX);
        now.saturating_sub(self.created_at) >= max_age
    }

    /// When the session was created, in unix milliseconds.
    pub fn created_at_millis(&self) -> i64 {
        self.created_at_ms
            .unwrap_or_else(|| self.created_at.saturating_mul(1000))
    }

    /// Whether the session predates `valid_after` (a revocation of all sessions).
    pub fn is_revoked_by(&self, valid_after: OffsetDateTime) -> bool {
        self.created_at_millis() < unix_millis(valid_after)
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
        let now = OffsetDateTime::now_utc();
        let data = serde_json::to_string(&SessionData {
            user_id,
            role,
            created_at: now.unix_timestamp(),
            created_at_ms: Some(unix_millis(now)),
        })?;
        let mut pipe = redis::pipe();
        pipe.atomic()
            .cmd("SET")
            .arg(session_key(&key))
            .arg(data)
            .arg("EX")
            .arg(idle_ttl(role).as_secs())
            .ignore()
            .cmd("SADD")
            .arg(user_sessions_key(user_id))
            .arg(&key)
            .ignore()
            // The set can't outlive the newest session it lists.
            .cmd("EXPIRE")
            .arg(user_sessions_key(user_id))
            .arg(absolute_ttl(role).as_secs())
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
        let mut invocation = LOAD.key(session_key(&key));
        invocation
            .arg(IDLE_TTL.as_secs())
            .arg(ADMIN_IDLE_TTL.as_secs())
            .arg(Role::Admin.as_str());
        let Some(raw) = self
            .run::<Option<String>>(invocation.invoke_async(&mut conn))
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

/// `Set-Cookie` value that stores a session token (kept as long as a `role` session
/// can live).
pub fn session_cookie(token: &str, role: Role, secure: bool) -> HeaderValue {
    cookie_header(token, absolute_ttl(role).as_secs(), secure)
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
        let cookie = session_cookie("tok", Role::Brand, false);
        assert_eq!(
            cookie,
            "dp_session=tok; HttpOnly; SameSite=Lax; Path=/; Max-Age=2592000"
        );
        let cookie = session_cookie("tok", Role::Creator, true);
        assert_eq!(
            cookie,
            "dp_session=tok; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=2592000"
        );
        assert_eq!(
            session_cookie("tok", Role::Admin, true),
            "dp_session=tok; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=43200"
        );
        assert_eq!(
            clear_session_cookie(true),
            "dp_session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0"
        );
    }

    #[test]
    fn sessions_expire_after_thirty_days_or_twelve_hours_for_admins() {
        let data = SessionData {
            user_id: Uuid::now_v7(),
            role: Role::Brand,
            created_at: 1_000_000,
            created_at_ms: None,
        };
        let thirty_days = 30 * 24 * 60 * 60;
        assert!(!data.is_expired_at(1_000_000));
        assert!(!data.is_expired_at(1_000_000 + thirty_days - 1));
        assert!(data.is_expired_at(1_000_000 + thirty_days));

        let admin = SessionData {
            role: Role::Admin,
            ..data
        };
        let twelve_hours = 12 * 60 * 60;
        assert!(!admin.is_expired_at(1_000_000 + twelve_hours - 1));
        assert!(admin.is_expired_at(1_000_000 + twelve_hours));
        assert_eq!(idle_ttl(Role::Admin), Duration::from_hours(2));
        assert_eq!(idle_ttl(Role::Creator), Duration::from_hours(7 * 24));
    }

    #[test]
    fn session_data_is_compact_json() {
        let data = SessionData {
            user_id: Uuid::nil(),
            role: Role::Admin,
            created_at: 42,
            created_at_ms: Some(42_123),
        };
        assert_eq!(
            serde_json::to_value(&data).unwrap(),
            serde_json::json!({
                "user_id": Uuid::nil(), "role": "admin", "created_at": 42, "created_at_ms": 42_123
            })
        );
        // Sessions written before C9 still load.
        let old: SessionData = serde_json::from_value(
            serde_json::json!({"user_id": Uuid::nil(), "role": "brand", "created_at": 42}),
        )
        .unwrap();
        assert_eq!(old.created_at_ms, None);
        assert_eq!(old.created_at_millis(), 42_000);
    }

    #[test]
    fn revocation_compares_milliseconds() {
        let at = revocation_instant();
        assert_eq!(at.nanosecond() % 1_000_000, 0, "whole milliseconds");
        let ms = unix_millis(at);
        let session = |created_at_ms: i64| SessionData {
            user_id: Uuid::nil(),
            role: Role::Brand,
            created_at: created_at_ms.div_euclid(1000),
            created_at_ms: Some(created_at_ms),
        };
        assert!(session(ms - 1).is_revoked_by(at));
        assert!(!session(ms).is_revoked_by(at), "same millisecond survives");
        assert!(!session(ms + 1).is_revoked_by(at));
        // Without milliseconds, a session from the same second counts as older.
        let old = SessionData {
            created_at_ms: None,
            ..session(ms)
        };
        assert_eq!(old.is_revoked_by(at), ms % 1000 != 0);
    }
}
