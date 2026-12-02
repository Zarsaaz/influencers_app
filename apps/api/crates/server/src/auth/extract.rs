//! Authentication extractors. Role checks live here, never ad hoc in handlers.
//!
//! - [`AuthUser`]: any signed-in, active account.
//! - [`BrandUser`], [`CreatorUser`], [`AdminUser`]: that role, else 403 `forbidden`.
//! - [`VerifiedBrand`]: a brand with a verified email, else 403 `email_unverified`.
//! - [`DealParty`]: a brand or a creator (the two sides of a deal), else 403
//!   `forbidden`. Whether they are a participant of a given deal is checked by the deal
//!   query itself (non-participants get 404).
//! - [`SessionCookie`]: the raw cookie, for sign-in rotation and sign-out.

use std::fmt;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use domain::{AccountStatus, Role};
use uuid::Uuid;

use super::session::cookie_token;
use crate::error::{AppError, Forbidden};
use crate::repo;
use crate::state::AppState;

/// The signed-in account behind a valid `dp_session` cookie.
///
/// Rejections: 401 `unauthenticated` (no, unknown, expired or revoked session, or an
/// anonymized account), 403 `account_suspended`, 503 `service_unavailable` (session
/// store down: fail closed).
///
/// A session created before `users.sessions_valid_after` (set when every session of
/// the account is revoked) is deleted and refused, even if Redis still has it.
///
/// Suspension does not revoke sessions: a still-valid session of a suspended account
/// gets 403 `account_suspended` (so the browser can say why) and is deleted on the
/// spot, so each open session sees the notice once. Unsuspending revokes every older
/// session, so none of them can come back.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthUser {
    pub id: Uuid,
    pub role: Role,
    pub email_verified: bool,
    session_key: String,
}

impl AuthUser {
    /// Redis key suffix of the session that authenticated this request.
    pub fn session_key(&self) -> &str {
        &self.session_key
    }
}

impl fmt::Debug for AuthUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthUser")
            .field("id", &self.id)
            .field("role", &self.role)
            .field("email_verified", &self.email_verified)
            .finish_non_exhaustive()
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        // Several extractors in one handler share one lookup.
        if let Some(user) = parts.extensions.get::<Self>() {
            return Ok(user.clone());
        }
        let token = cookie_token(&parts.headers).ok_or(AppError::Unauthenticated)?;
        let session = state
            .sessions
            .load(token)
            .await?
            .ok_or(AppError::Unauthenticated)?;
        let user_id = session.data.user_id;

        let account = repo::users::session_account(&state.db, user_id)
            .await?
            .filter(|account| account.deleted_at.is_none());
        let Some(account) = account else {
            state.sessions.destroy(&session.key, Some(user_id)).await?;
            return Err(AppError::Unauthenticated);
        };
        if account
            .sessions_valid_after
            .is_some_and(|valid_after| session.data.is_revoked_by(valid_after))
        {
            tracing::info!(user_id = %user_id, "refusing a revoked session");
            state.sessions.destroy(&session.key, Some(user_id)).await?;
            return Err(AppError::Unauthenticated);
        }
        // Only a session that is valid in every other respect learns about the
        // suspension (a session revoked by a password reset stays a plain 401).
        let status: AccountStatus = account.status.parse().map_err(anyhow::Error::msg)?;
        if status == AccountStatus::Suspended {
            tracing::info!(user_id = %user_id, "refusing a session of a suspended account");
            state.sessions.destroy(&session.key, Some(user_id)).await?;
            return Err(AppError::Forbidden(Forbidden::AccountSuspended));
        }
        let role: Role = account.role.parse().map_err(anyhow::Error::new)?;

        let user = Self {
            id: user_id,
            role,
            email_verified: account.email_verified_at.is_some(),
            session_key: session.key,
        };
        parts.extensions.insert(user.clone());
        // Daily active users for the owner console (in memory; flushed every minute).
        state.analytics.record_active_user(user_id);
        Ok(user)
    }
}

/// Generates a newtype extractor that requires one role.
macro_rules! role_extractor {
    ($(#[$doc:meta])* $name:ident, $role:path) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $name(pub AuthUser);

        impl FromRequestParts<AppState> for $name {
            type Rejection = AppError;

            async fn from_request_parts(
                parts: &mut Parts,
                state: &AppState,
            ) -> Result<Self, AppError> {
                let user = AuthUser::from_request_parts(parts, state).await?;
                if user.role == $role {
                    Ok(Self(user))
                } else {
                    Err(AppError::Forbidden(Forbidden::NotAllowed))
                }
            }
        }
    };
}

role_extractor!(
    /// A signed-in brand (403 `forbidden` for other roles).
    BrandUser,
    Role::Brand
);
role_extractor!(
    /// A signed-in creator (403 `forbidden` for other roles).
    CreatorUser,
    Role::Creator
);
role_extractor!(
    /// A signed-in admin (403 `forbidden` for other roles).
    AdminUser,
    Role::Admin
);

/// A signed-in brand whose email is verified: required to send offers, buy and post
/// campaigns. 403 `forbidden` for other roles, 403 `email_unverified` until verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedBrand(pub AuthUser);

impl FromRequestParts<AppState> for VerifiedBrand {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let BrandUser(user) = BrandUser::from_request_parts(parts, state).await?;
        if user.email_verified {
            Ok(Self(user))
        } else {
            Err(AppError::Forbidden(Forbidden::EmailUnverified))
        }
    }
}

/// A signed-in brand or creator: the roles that take part in deals (403 `forbidden`
/// for admins, who use the admin endpoints instead).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DealParty(pub AuthUser);

impl FromRequestParts<AppState> for DealParty {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if matches!(user.role, Role::Brand | Role::Creator) {
            Ok(Self(user))
        } else {
            Err(AppError::Forbidden(Forbidden::NotAllowed))
        }
    }
}

/// The signed-in account if there is a valid session, else `None`. Never fails: for
/// public endpoints that show more to some viewers (an unavailable session store
/// or a suspended account just means "anonymous").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaybeAuthUser(pub Option<AuthUser>);

impl FromRequestParts<AppState> for MaybeAuthUser {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if cookie_token(&parts.headers).is_none() {
            return Ok(Self(None));
        }
        Ok(Self(AuthUser::from_request_parts(parts, state).await.ok()))
    }
}

/// The raw `dp_session` cookie value, if any. Never fails.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SessionCookie(pub Option<String>);

impl fmt::Debug for SessionCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SessionCookie")
            .field(&self.0.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

impl<S: Send + Sync> FromRequestParts<S> for SessionCookie {
    type Rejection = std::convert::Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(Ok(Self(cookie_token(&parts.headers).map(str::to_owned))))
    }
}
