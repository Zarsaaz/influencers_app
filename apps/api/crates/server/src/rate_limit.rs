//! Redis-backed fixed-window rate limiting, reusable by any route.
//!
//! Each `(policy, subject)` pair gets a Redis counter that is incremented and given
//! a TTL atomically by a small Lua script. When Redis is unreachable each policy
//! chooses to fail *open* (allow, log a warning: right for low-risk public forms such
//! as the waitlist, where availability matters more than strict limits) or *closed*
//! (reject with 503: right for expensive or abuse-prone endpoints such as login).

use std::sync::LazyLock;
use std::time::Duration;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use redis::aio::ConnectionManager;

use crate::client_ip;
use crate::error::AppError;
use crate::state::AppState;

/// `INCR` + first-hit `EXPIRE`, returning `{count, ttl_seconds}`. Also repairs a key
/// that somehow lost its TTL so a client can never be locked out forever.
static FIXED_WINDOW: LazyLock<redis::Script> = LazyLock::new(|| {
    redis::Script::new(
        r"
local count = redis.call('INCR', KEYS[1])
local ttl = redis.call('TTL', KEYS[1])
if ttl < 0 then
  redis.call('EXPIRE', KEYS[1], ARGV[1])
  ttl = tonumber(ARGV[1])
end
return {count, ttl}
",
    )
});

const KEY_PREFIX: &str = "dealpakki:rl";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureMode {
    /// Allow the request when Redis is unavailable.
    Open,
    /// Reject the request with 503 when Redis is unavailable.
    Closed,
}

#[derive(Debug, Clone, Copy)]
pub struct RateLimitPolicy {
    /// Namespaces the counters; must be unique per policy.
    pub name: &'static str,
    pub max_requests: u32,
    pub window: Duration,
    pub on_backend_error: FailureMode,
}

/// `POST /api/v1/waitlist`: 5 requests per minute per client IP.
pub const WAITLIST: RateLimitPolicy = RateLimitPolicy {
    name: "waitlist",
    max_requests: 5,
    window: Duration::from_mins(1),
    on_backend_error: FailureMode::Open,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allowed { remaining: u32 },
    Limited { retry_after: Duration },
}

#[derive(Debug, thiserror::Error)]
pub enum RateLimitError {
    #[error("redis error: {0}")]
    Redis(#[from] redis::RedisError),
    #[error("redis did not answer within {0:?}")]
    Timeout(Duration),
}

#[derive(Clone)]
pub struct RateLimiter {
    redis: ConnectionManager,
    /// Hard cap on how long a rate-limit check may delay a request.
    timeout: Duration,
}

impl RateLimiter {
    pub fn new(redis: ConnectionManager) -> Self {
        Self {
            redis,
            timeout: Duration::from_secs(1),
        }
    }

    /// Counts one hit for `subject` and reports whether it is within the policy.
    pub async fn check(
        &self,
        policy: &RateLimitPolicy,
        subject: &str,
    ) -> Result<Decision, RateLimitError> {
        let key = format!("{KEY_PREFIX}:{}:{subject}", policy.name);
        let mut conn = self.redis.clone();
        let mut invocation = FIXED_WINDOW.key(&key);
        invocation.arg(policy.window.as_secs().max(1));
        let (count, ttl): (u64, i64) =
            tokio::time::timeout(self.timeout, invocation.invoke_async(&mut conn))
                .await
                .map_err(|_| RateLimitError::Timeout(self.timeout))??;

        let max = u64::from(policy.max_requests);
        Ok(if count <= max {
            Decision::Allowed {
                remaining: u32::try_from(max - count).unwrap_or(0),
            }
        } else {
            Decision::Limited {
                retry_after: Duration::from_secs(ttl.max(1).unsigned_abs()),
            }
        })
    }

    /// Like [`check`](Self::check), but applies the policy's failure mode and maps
    /// the outcome to an [`AppError`].
    pub async fn enforce(&self, policy: &RateLimitPolicy, subject: &str) -> Result<(), AppError> {
        match self.check(policy, subject).await {
            Ok(Decision::Allowed { .. }) => Ok(()),
            Ok(Decision::Limited { retry_after }) => {
                tracing::info!(policy = policy.name, "rate limit exceeded");
                Err(AppError::RateLimited {
                    retry_after_secs: retry_after.as_secs(),
                })
            }
            Err(error) => match policy.on_backend_error {
                FailureMode::Open => {
                    tracing::warn!(policy = policy.name, %error, "rate limiter unavailable; failing open");
                    Ok(())
                }
                FailureMode::Closed => {
                    tracing::error!(policy = policy.name, %error, "rate limiter unavailable; failing closed");
                    Err(AppError::Unavailable("rate limiter"))
                }
            },
        }
    }
}

/// State for the [`guard`] middleware.
#[derive(Clone)]
pub struct Guard {
    limiter: RateLimiter,
    policy: &'static RateLimitPolicy,
    trust_proxy: bool,
}

impl Guard {
    pub fn new(state: &AppState, policy: &'static RateLimitPolicy) -> Self {
        Self {
            limiter: state.rate_limiter.clone(),
            policy,
            trust_proxy: state.config.trust_proxy,
        }
    }
}

/// Per-client-IP rate limiting middleware. Attach with
/// `route_layer(axum::middleware::from_fn_with_state(Guard::new(&state, &POLICY), guard))`.
/// It runs before body parsing, so malformed requests count towards the limit too.
pub async fn guard(State(guard): State<Guard>, request: Request, next: Next) -> Response {
    let client = client_ip::resolve(request.headers(), request.extensions(), guard.trust_proxy);
    let subject = client.map_or_else(
        || {
            tracing::warn!("no client address available; using shared rate-limit bucket");
            "unknown".to_owned()
        },
        client_ip::rate_limit_subject,
    );
    match guard.limiter.enforce(guard.policy, &subject).await {
        Ok(()) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}
