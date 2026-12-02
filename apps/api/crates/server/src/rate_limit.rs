//! Redis-backed fixed-window rate limiting, reusable by any route.
//!
//! Each `(policy, subject)` pair gets a Redis counter that is incremented and given
//! a TTL atomically by a small Lua script. When Redis is unreachable each policy
//! chooses to fail *open* (allow, log a warning: right for low-risk features such as
//! chat, where availability matters more than strict limits) or *closed* (reject with
//! 503: right for auth, payments and offers).
//!
//! Two ways to apply a policy:
//! - per client IP, before the body is parsed: the [`guard`] middleware;
//! - per account or email, inside a handler: [`RateLimiter::enforce`] with a subject
//!   such as a user id or [`hashed_subject`] of an email.

use std::sync::LazyLock;
use std::time::Duration;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use redis::aio::ConnectionManager;
use sha2::{Digest as _, Sha256};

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

/// `POST /api/v1/auth/signin`: 10 per 15 minutes per client IP.
pub const SIGNIN_IP: RateLimitPolicy = RateLimitPolicy {
    name: "signin_ip",
    max_requests: 10,
    window: Duration::from_mins(15),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/auth/signin`: 5 per 15 minutes per email address *and* client IP (the
/// strict tier: guessing from one place).
pub const SIGNIN_EMAIL_IP: RateLimitPolicy = RateLimitPolicy {
    name: "signin_email_ip",
    max_requests: 5,
    window: Duration::from_mins(15),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/auth/signin`: 30 per 15 minutes per email address from anywhere (the
/// loose tier: slows distributed guessing, but one attacker can't lock the owner of
/// the address out with a handful of junk attempts).
pub const SIGNIN_EMAIL: RateLimitPolicy = RateLimitPolicy {
    name: "signin_email",
    max_requests: 30,
    window: Duration::from_mins(15),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/auth/brand/signup`: 5 per hour per client IP.
pub const SIGNUP_IP: RateLimitPolicy = RateLimitPolicy {
    name: "signup_ip",
    max_requests: 5,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/auth/forgot-password`: 3 per hour per email address.
pub const FORGOT_PASSWORD_EMAIL: RateLimitPolicy = RateLimitPolicy {
    name: "forgot_password_email",
    max_requests: 3,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/auth/forgot-password`: 10 per hour per client IP, so one address can't
/// mail a list of accounts (and burn the SMTP sender's reputation).
pub const FORGOT_PASSWORD_IP: RateLimitPolicy = RateLimitPolicy {
    name: "forgot_password_ip",
    max_requests: 10,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/auth/reset-password`: 10 per 15 minutes per client IP.
pub const RESET_PASSWORD_IP: RateLimitPolicy = RateLimitPolicy {
    name: "reset_password_ip",
    max_requests: 10,
    window: Duration::from_mins(15),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/auth/verify-email`: 20 per 15 minutes per client IP.
pub const VERIFY_EMAIL_IP: RateLimitPolicy = RateLimitPolicy {
    name: "verify_email_ip",
    max_requests: 20,
    window: Duration::from_mins(15),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/auth/resend-verification`: 3 per hour per user.
pub const RESEND_VERIFICATION_USER: RateLimitPolicy = RateLimitPolicy {
    name: "resend_verification_user",
    max_requests: 3,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/me/password`: 5 per 15 minutes per user, so a stolen session can't be
/// used to brute-force the current password (same budget as sign-in per email).
pub const PASSWORD_CHANGE_USER: RateLimitPolicy = RateLimitPolicy {
    name: "password_change_user",
    max_requests: 5,
    window: Duration::from_mins(15),
    on_backend_error: FailureMode::Closed,
};

/// `GET /api/v1/auth/instagram/start`: 30 per 10 minutes per client IP (each start
/// stores an OAuth state in Redis).
pub const INSTAGRAM_START_IP: RateLimitPolicy = RateLimitPolicy {
    name: "instagram_start_ip",
    max_requests: 30,
    window: Duration::from_mins(10),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/me/instagram/refresh`: 1 per 10 minutes per user (SPEC §2).
pub const INSTAGRAM_REFRESH_USER: RateLimitPolicy = RateLimitPolicy {
    name: "instagram_refresh_user",
    max_requests: 1,
    window: Duration::from_mins(10),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/me/email`: 5 per hour per user (each one sends a verification email).
pub const EMAIL_CHANGE_USER: RateLimitPolicy = RateLimitPolicy {
    name: "email_change_user",
    max_requests: 5,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `DELETE /api/v1/me`: 5 per hour per user (a brand's attempt verifies a password, so
/// a stolen session can't use it to guess one).
pub const ACCOUNT_DELETE_USER: RateLimitPolicy = RateLimitPolicy {
    name: "account_delete_user",
    max_requests: 5,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/billing/checkout`: 20 per hour per user (each one creates an order).
pub const CHECKOUT_USER: RateLimitPolicy = RateLimitPolicy {
    name: "checkout_user",
    max_requests: 20,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/deals`: 20 offers per hour per brand (each one spends a Spark).
pub const OFFER_BRAND: RateLimitPolicy = RateLimitPolicy {
    name: "offer_brand",
    max_requests: 20,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/campaigns`: 10 campaigns per day per brand.
pub const CAMPAIGN_BRAND: RateLimitPolicy = RateLimitPolicy {
    name: "campaign_brand",
    max_requests: 10,
    window: Duration::from_hours(24),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/campaigns/{id}/applications`: 30 per hour per creator, against bursts
/// (the monthly quota is the real limit).
pub const APPLICATION_CREATOR: RateLimitPolicy = RateLimitPolicy {
    name: "application_creator",
    max_requests: 30,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/reports`: 10 reports per day per user (against report spam).
pub const REPORT_USER: RateLimitPolicy = RateLimitPolicy {
    name: "report_user",
    max_requests: 10,
    window: Duration::from_hours(24),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/deals/{id}/messages`: 30 messages per minute per user. Fails *open*:
/// chat is low risk, and a Redis outage should not silence deal rooms.
pub const CHAT_USER: RateLimitPolicy = RateLimitPolicy {
    name: "chat_user",
    max_requests: 30,
    window: Duration::from_mins(1),
    on_backend_error: FailureMode::Open,
};

/// `POST /api/v1/deals/{id}/submit`: 10 post verifications per 10 minutes per user, so
/// retries can't burn through the Instagram API quota. Fails closed like the other
/// provider-facing limits.
pub const POST_VERIFY_USER: RateLimitPolicy = RateLimitPolicy {
    name: "post_verify_user",
    max_requests: 10,
    window: Duration::from_mins(10),
    on_backend_error: FailureMode::Closed,
};

/// Payment provider returns (`POST /api/v1/payments/jazzcash/return`): 60 per 10 minutes
/// per client IP, so junk posts can't flood `payment_events`. Fails *open*: a buyer
/// coming back from a real payment must never be turned away because Redis is down.
pub const PAYMENT_CALLBACK_IP: RateLimitPolicy = RateLimitPolicy {
    name: "payment_callback_ip",
    max_requests: 60,
    window: Duration::from_mins(10),
    on_backend_error: FailureMode::Open,
};

/// `POST /api/v1/platform/signin`: 5 per 15 minutes per client IP (owner console).
pub const PLATFORM_SIGNIN_IP: RateLimitPolicy = RateLimitPolicy {
    name: "platform_signin_ip",
    max_requests: 5,
    window: Duration::from_mins(15),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/platform/signin`: 50 *failed* sign-ins per hour overall (one shared
/// bucket), so a distributed guessing attempt stays slow too. Successful sign-ins don't
/// count, so junk attempts from one address (5 / 15 min) can't use the budget up.
pub const PLATFORM_SIGNIN_FAILURES: RateLimitPolicy = RateLimitPolicy {
    name: "platform_signin_failures",
    max_requests: 50,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// Owner console admin changes (create, delete, password reset): 30 per hour for the
/// one owner (shared bucket).
pub const PLATFORM_ADMIN_WRITES: RateLimitPolicy = RateLimitPolicy {
    name: "platform_admin_writes",
    max_requests: 30,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// Owner console actions on people (suspend, unsuspend, verify, unverify, delete): 60
/// per hour for the one owner.
pub const PLATFORM_PEOPLE_ACTIONS: RateLimitPolicy = RateLimitPolicy {
    name: "platform_people_actions",
    max_requests: 60,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// Owner console messages to people (each may send an email): 30 per hour for the one
/// owner.
pub const PLATFORM_MESSAGES: RateLimitPolicy = RateLimitPolicy {
    name: "platform_messages",
    max_requests: 30,
    window: Duration::from_hours(1),
    on_backend_error: FailureMode::Closed,
};

/// `POST /api/v1/t` (page-view beacon): 60 per minute per client IP. Over the limit,
/// views are dropped silently (still 204). Fails *open* in the sense that a Redis
/// outage only means views are not counted.
pub const BEACON_IP: RateLimitPolicy = RateLimitPolicy {
    name: "beacon_ip",
    max_requests: 60,
    window: Duration::from_mins(1),
    on_backend_error: FailureMode::Open,
};

/// The Redis key of `policy`'s counter for `subject`.
pub fn key_for(policy: &RateLimitPolicy, subject: &str) -> String {
    format!("{KEY_PREFIX}:{}:{subject}", policy.name)
}

/// Rate-limit subject for personal data such as an email address: its SHA-256 (hex),
/// so Redis keys never contain the raw value.
pub fn hashed_subject(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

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
        let key = key_for(policy, subject);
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

    /// Reports whether `subject` is still within `policy` *without* counting a hit (for
    /// budgets that only count some outcomes, such as failed sign-ins; count those with
    /// [`record`](Self::record)).
    pub async fn peek(
        &self,
        policy: &RateLimitPolicy,
        subject: &str,
    ) -> Result<Decision, RateLimitError> {
        let key = key_for(policy, subject);
        let mut conn = self.redis.clone();
        let mut pipe = redis::pipe();
        pipe.cmd("GET").arg(&key).cmd("TTL").arg(&key);
        let (count, ttl): (Option<u64>, i64) =
            tokio::time::timeout(self.timeout, pipe.query_async(&mut conn))
                .await
                .map_err(|_| RateLimitError::Timeout(self.timeout))??;
        let count = count.unwrap_or(0);
        let max = u64::from(policy.max_requests);
        Ok(if count < max {
            Decision::Allowed {
                remaining: u32::try_from(max - count).unwrap_or(0),
            }
        } else {
            Decision::Limited {
                retry_after: Duration::from_secs(ttl.max(1).unsigned_abs()),
            }
        })
    }

    /// Like [`peek`](Self::peek), with the policy's failure mode applied.
    pub async fn ensure_within(
        &self,
        policy: &RateLimitPolicy,
        subject: &str,
    ) -> Result<(), AppError> {
        Self::decide(policy, self.peek(policy, subject).await)
    }

    /// Counts one hit for `subject` (e.g. a failed sign-in). A Redis problem is only
    /// logged: the caller is already answering with an error of its own.
    pub async fn record(&self, policy: &RateLimitPolicy, subject: &str) {
        if let Err(error) = self.check(policy, subject).await {
            tracing::warn!(policy = policy.name, %error, "could not count a rate-limited event");
        }
    }

    /// Like [`check`](Self::check), but applies the policy's failure mode and maps
    /// the outcome to an [`AppError`].
    pub async fn enforce(&self, policy: &RateLimitPolicy, subject: &str) -> Result<(), AppError> {
        Self::decide(policy, self.check(policy, subject).await)
    }

    fn decide(
        policy: &RateLimitPolicy,
        result: Result<Decision, RateLimitError>,
    ) -> Result<(), AppError> {
        match result {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashed_subjects_hide_the_value() {
        let subject = hashed_subject("brand@example.com");
        assert_eq!(subject.len(), 64);
        assert!(!subject.contains("brand"));
        assert_eq!(subject, hashed_subject("brand@example.com"));
        assert_ne!(subject, hashed_subject("other@example.com"));
    }

    #[test]
    fn auth_policies_fail_closed_and_have_unique_names() {
        let policies = [
            SIGNIN_IP,
            SIGNIN_EMAIL_IP,
            SIGNIN_EMAIL,
            SIGNUP_IP,
            FORGOT_PASSWORD_EMAIL,
            FORGOT_PASSWORD_IP,
            RESET_PASSWORD_IP,
            VERIFY_EMAIL_IP,
            RESEND_VERIFICATION_USER,
            PASSWORD_CHANGE_USER,
            INSTAGRAM_START_IP,
            INSTAGRAM_REFRESH_USER,
            EMAIL_CHANGE_USER,
            ACCOUNT_DELETE_USER,
            CHECKOUT_USER,
            OFFER_BRAND,
            POST_VERIFY_USER,
            CAMPAIGN_BRAND,
            APPLICATION_CREATOR,
            REPORT_USER,
            PLATFORM_SIGNIN_IP,
            PLATFORM_SIGNIN_FAILURES,
            PLATFORM_ADMIN_WRITES,
            PLATFORM_PEOPLE_ACTIONS,
            PLATFORM_MESSAGES,
        ];
        for policy in policies {
            assert_eq!(
                policy.on_backend_error,
                FailureMode::Closed,
                "{}",
                policy.name
            );
        }
        let mut names: Vec<_> = policies
            .iter()
            .chain([&PAYMENT_CALLBACK_IP, &CHAT_USER, &BEACON_IP])
            .map(|p| p.name)
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), policies.len() + 3);
        assert_eq!(CHAT_USER.on_backend_error, FailureMode::Open);
    }
}
